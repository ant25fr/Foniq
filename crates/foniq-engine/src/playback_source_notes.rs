//! The note clips of a prepared source: their schedules, groove and edits.

use super::*;

impl NoteInsertionStorage {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            notes: Vec::with_capacity(capacity),
            clamps: Vec::with_capacity(capacity),
            sort_indices: Vec::with_capacity(capacity),
        }
    }

    pub(crate) fn install_if_needed(&mut self, clip: &mut EngineNoteClip) -> bool {
        debug_assert_eq!(clip.notes.len(), clip.next_same_pitch_start_beats.len());
        debug_assert_eq!(clip.notes.len(), clip.note_sort_indices.len());
        let required = clip.notes.len().saturating_add(1);
        if clip.notes.capacity() >= required
            && clip.next_same_pitch_start_beats.capacity() >= required
            && clip.note_sort_indices.capacity() >= required
        {
            return true;
        }
        if self.notes.capacity() < required
            || self.clamps.capacity() < required
            || self.sort_indices.capacity() < required
        {
            return false;
        }
        // Clamp changes affect sounding notes, so no cache mutation precedes
        // complete capacity admission for all three arrays and the original delta.
        debug_assert!(
            self.notes.is_empty() && self.clamps.is_empty() && self.sort_indices.is_empty()
        );
        self.notes.append(&mut clip.notes);
        self.clamps.append(&mut clip.next_same_pitch_start_beats);
        self.sort_indices.append(&mut clip.note_sort_indices);
        std::mem::swap(&mut self.notes, &mut clip.notes);
        std::mem::swap(&mut self.clamps, &mut clip.next_same_pitch_start_beats);
        std::mem::swap(&mut self.sort_indices, &mut clip.note_sort_indices);
        true
    }
}

impl EngineNoteClip {
    #[cfg(test)]
    pub(crate) fn retirement_storage(&self) -> [usize; 3] {
        [
            self.notes.as_ptr() as usize,
            self.next_same_pitch_start_beats.as_ptr() as usize,
            self.note_sort_indices.as_ptr() as usize,
        ]
    }

    pub(crate) fn same_retired_owner(&self, other: &Self) -> bool {
        self.id == other.id
            && self.position_beats == other.position_beats
            && self.duration_beats == other.duration_beats
            && std::ptr::eq(self.notes.as_slice(), other.notes.as_slice())
            && std::ptr::eq(
                self.next_same_pitch_start_beats.as_slice(),
                other.next_same_pitch_start_beats.as_slice(),
            )
            && std::ptr::eq(
                self.note_sort_indices.as_slice(),
                other.note_sort_indices.as_slice(),
            )
            && self.start_marker_beats == other.start_marker_beats
            && self.loop_enabled == other.loop_enabled
            && self.loop_start_beats == other.loop_start_beats
            && self.loop_end_beats == other.loop_end_beats
            && self.groove_grid == other.groove_grid
            && self.groove_latch == other.groove_latch
    }
    pub(crate) fn same_pitch_schedule(&self, other: &Self, pitch: u8) -> bool {
        self.position_beats == other.position_beats
            && self.duration_beats == other.duration_beats
            && self.start_marker_beats == other.start_marker_beats
            && self.loop_enabled == other.loop_enabled
            && self.loop_start_beats == other.loop_start_beats
            && self.loop_end_beats == other.loop_end_beats
            && self.groove_grid == other.groove_grid
            && self
                .notes
                .iter()
                .filter(|n| n.pitch == pitch)
                .eq(other.notes.iter().filter(|n| n.pitch == pitch))
    }

    pub(crate) fn inherit_groove_latch(&self, old: &Self) {
        if self.groove_grid == old.groove_grid {
            self.groove_latch.set(old.groove_latch.get());
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: ClipId,
        position_beats: f64,
        duration_beats: f64,
        notes: Vec<MidiNote>,
        start_marker_beats: f64,
        loop_enabled: bool,
        loop_start_beats: f64,
        loop_end_beats: f64,
        groove_grid: GrooveGrid,
    ) -> Self {
        let mut next_same_pitch_start_beats = Vec::with_capacity(notes.len());
        let mut note_sort_indices = Vec::with_capacity(notes.len());
        rebuild_next_same_pitch_start_beats(
            &notes,
            &mut note_sort_indices,
            &mut next_same_pitch_start_beats,
        );
        Self {
            muted: false,
            id,
            position_beats,
            duration_beats,
            notes,
            controllers: Vec::new(),
            start_marker_beats,
            loop_enabled,
            loop_start_beats,
            loop_end_beats,
            groove_grid,
            next_same_pitch_start_beats,
            note_sort_indices,
            groove_latch: Cell::new(None),
            skipped_pitches: Cell::new(0),
            loop_pass: Cell::new(0),
        }
    }

    /// Sets the Arrangement loop's pass the next draws belong to.
    pub(crate) fn set_loop_pass(&self, pass: u32) {
        self.loop_pass.set(pass);
    }

    /// Draws whether a note starting now sounds, `pass_offset` beats from its
    /// own place in the Clip. Each pass of the Arrangement loop draws apart;
    /// the first, as an export, adds nothing.
    pub(crate) fn roll(&self, note: &MidiNote, pass_offset: f64) -> bool {
        let pass_offset =
            pass_offset + f64::from(self.loop_pass.get()) * foniq_core::note_play::LOOP_PASS_BEATS;
        let plays = foniq_core::note_play::sounds(
            self.id.raw(),
            note.pitch,
            note.start_beat,
            pass_offset,
            note.play.chance(),
        );
        let bit = 1u128 << (note.pitch & 127);
        let skipped = self.skipped_pitches.get();
        self.skipped_pitches
            .set(if plays { skipped & !bit } else { skipped | bit });
        plays
    }

    /// Whether the note now on `pitch` lost its draw.
    pub(crate) fn is_skipped(&self, pitch: u8) -> bool {
        self.skipped_pitches.get() & (1u128 << (pitch & 127)) != 0
    }

    pub fn timeline(&self) -> BeatClipTimeline {
        BeatClipTimeline::new(
            self.start_marker_beats,
            self.loop_start_beats,
            self.loop_end_beats,
            self.duration_beats,
            self.loop_enabled,
        )
    }

    /// Whether a note of `pitch` in this Clip lies under Arrangement `beat`.
    pub(crate) fn holds_note_at(&self, pitch: u8, beat: f64) -> bool {
        let local = beat - self.position_beats;
        if !(0.0..self.duration_beats).contains(&local) {
            return false;
        }
        let source = self.timeline().source_at(local);
        self.notes.iter().any(|note| {
            note.pitch == pitch && note.start_beat <= source && source < note.end_beat()
        })
    }

    #[inline]
    pub(crate) fn next_same_pitch_start_beat(&self, note_index: usize) -> Option<f64> {
        #[cfg(test)]
        AUDIO_THREAD_NOTE_END_LOOKUPS.set(AUDIO_THREAD_NOTE_END_LOOKUPS.get() + 1);
        self.next_same_pitch_start_beats
            .get(note_index)
            .copied()
            .flatten()
    }

    pub(crate) fn push_note(&mut self, note: MidiNote) {
        let next_same_pitch_start = self
            .notes
            .iter()
            .filter(|existing| {
                existing.pitch == note.pitch && existing.start_beat > note.start_beat
            })
            .map(|existing| existing.start_beat)
            .min_by(f64::total_cmp);
        for (index, existing) in self.notes.iter().enumerate() {
            if existing.pitch == note.pitch && existing.start_beat < note.start_beat {
                let cached_next = &mut self.next_same_pitch_start_beats[index];
                if cached_next.is_none_or(|start| note.start_beat < start) {
                    *cached_next = Some(note.start_beat);
                }
            }
        }
        self.notes.push(note);
        self.next_same_pitch_start_beats.push(next_same_pitch_start);
        self.note_sort_indices.push(self.notes.len() - 1);
    }

    pub(crate) fn remove_note(&mut self, note_index: usize) -> bool {
        if note_index >= self.notes.len() {
            return false;
        }
        self.notes.remove(note_index);
        self.rebuild_note_end_clamps();
        true
    }

    pub(crate) fn edit_note(&mut self, note_index: usize, note: MidiNote) -> bool {
        let Some(existing) = self.notes.get_mut(note_index) else {
            return false;
        };
        *existing = note;
        self.rebuild_note_end_clamps();
        true
    }

    /// Off callback only: the note indices grow to fit.
    pub(crate) fn replace_notes(&mut self, notes: Vec<MidiNote>) {
        self.notes = notes;
        self.rebuild_note_end_clamps();
    }

    pub(super) fn rebuild_note_end_clamps(&mut self) {
        rebuild_next_same_pitch_start_beats(
            &self.notes,
            &mut self.note_sort_indices,
            &mut self.next_same_pitch_start_beats,
        );
    }

    pub fn reset_groove_latch(&self) {
        self.groove_latch.set(None);
    }

    pub fn swing_for_pair(
        &self,
        local_beat: f64,
        current: foniq_core::perform::SwingAmount,
        force_new_pair: bool,
    ) -> foniq_core::perform::SwingAmount {
        let Some(pair_beats) = self.groove_grid.pair_beats() else {
            return current;
        };
        let pair_index = (local_beat / pair_beats).floor() as i64;
        if !force_new_pair {
            if let Some((latched_pair, latched_swing)) = self.groove_latch.get() {
                if latched_pair == pair_index {
                    return latched_swing;
                }
            }
        }
        self.groove_latch.set(Some((pair_index, current)));
        current
    }
}

pub(super) fn rebuild_next_same_pitch_start_beats(
    notes: &[MidiNote],
    by_descending_start: &mut Vec<usize>,
    result: &mut Vec<Option<f64>>,
) {
    by_descending_start.clear();
    by_descending_start.extend(0..notes.len());
    // Equal-start notes share one group, so its internal order cannot affect
    // clamps. Unstable sorting avoids allocating stable-sort scratch.
    by_descending_start.sort_unstable_by(|left, right| {
        notes[*right].start_beat.total_cmp(&notes[*left].start_beat)
    });
    result.resize(notes.len(), None);
    let mut next_by_pitch = [None; 256];
    let mut group_start = 0;
    while group_start < by_descending_start.len() {
        let start_beat = notes[by_descending_start[group_start]].start_beat;
        let mut group_end = group_start + 1;
        while group_end < by_descending_start.len()
            && notes[by_descending_start[group_end]]
                .start_beat
                .total_cmp(&start_beat)
                .is_eq()
        {
            group_end += 1;
        }
        for &index in &by_descending_start[group_start..group_end] {
            result[index] = next_by_pitch[notes[index].pitch as usize];
        }
        for &index in &by_descending_start[group_start..group_end] {
            next_by_pitch[notes[index].pitch as usize] = Some(start_beat);
        }
        group_start = group_end;
    }
}
