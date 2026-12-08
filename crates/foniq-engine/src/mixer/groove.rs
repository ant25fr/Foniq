//! Shared event-read boundary for non-destructive MIDI clip Groove.

use super::*;
use foniq_core::id::ClipId;
use foniq_core::midi::MidiNote;
use foniq_core::perform::GrooveGrid;

/// A scheduled note-on: frame offset, pitch, velocity and the Clip it
/// belongs to.
pub(super) type TimedNoteOn = (u32, u8, u8, ClipId);

#[inline]
pub(super) fn mapped_note_start(clip: &EngineNoteClip, note: &MidiNote, swing: SwingAmount) -> f64 {
    clip.groove_grid.map_beat(note.start_beat, swing)
}

pub(super) fn mapped_note_end(clip: &EngineNoteClip, note_index: usize, swing: SwingAmount) -> f64 {
    let note = &clip.notes[note_index];
    let mapped_end = clip.groove_grid.map_beat(note.end_beat(), swing);
    if clip.groove_grid == GrooveGrid::Off {
        return mapped_end;
    }
    let next_same_pitch = clip
        .next_same_pitch_start_beat(note_index)
        .map(|start_beat| clip.groove_grid.map_beat(start_beat, swing));
    next_same_pitch.map_or(mapped_end, |next_start| mapped_end.min(next_start))
}

/// The source beats where one hit of a note starts and ends. A note with
/// repeats is divided into that many equal hits.
fn hit_bounds(clip: &EngineNoteClip, note_index: usize, hit: u8, swing: SwingAmount) -> (f64, f64) {
    let note = &clip.notes[note_index];
    let end = mapped_note_end(clip, note_index, swing);
    let hits = note.play.repeats();
    if hits <= 1 {
        return (mapped_note_start(clip, note, swing), end);
    }
    let boundary = |hit: u8| {
        let beat = note.start_beat + note.duration_beats * f64::from(hit) / f64::from(hits);
        clip.groove_grid.map_beat(beat, swing)
    };
    let hit_end = if hit + 1 == hits {
        end
    } else {
        boundary(hit + 1).min(end)
    };
    (boundary(hit), hit_end)
}

/// Whether this hit sounds: the first draws the note's chance, the others
/// follow it. `pass_offset` is where the hit falls against the note's place in
/// the Clip.
fn hit_plays(clip: &EngineNoteClip, note: &MidiNote, hit: u8, pass_offset: f64) -> bool {
    if hit == 0 {
        clip.roll(note, pass_offset)
    } else {
        !clip.is_skipped(note.pitch)
    }
}

/// Schedule clip MIDI once per audio block instead of scanning every note for
/// every frame. Event beats are converted to the first sample whose timeline
/// position reaches them, preserving the old `previous < event <= current`
/// boundary and sample-accurate plugin offsets.
pub(super) fn collect_timed_note_events(
    clips: &[EngineNoteClip],
    pos: u64,
    frames: usize,
    samples_per_beat: f64,
    swing: SwingAmount,
    note_ons: &mut Vec<TimedNoteOn>,
    note_offs: &mut Vec<(u32, u8)>,
) {
    if frames == 0 || samples_per_beat <= 0.0 {
        return;
    }
    let last_sample = pos.saturating_add(frames as u64).saturating_sub(1);
    let previous_beat = if pos > 0 {
        (pos - 1) as f64 / samples_per_beat
    } else {
        -1.0
    };
    let first_beat = pos as f64 / samples_per_beat;
    let last_beat = last_sample as f64 / samples_per_beat;

    for clip in clips.iter().filter(|clip| !clip.muted) {
        let clip_start = clip.position_beats;
        let clip_end = clip.position_beats + clip.duration_beats;
        if clip_end <= previous_beat || clip_start > last_beat {
            continue;
        }

        let local_at_start = (first_beat - clip_start).max(0.0);
        let timeline = clip.timeline();
        let effective_at_start = timeline.source_at(local_at_start);
        let entering_clip = previous_beat < clip_start;
        let clip_swing = clip.swing_for_pair(effective_at_start, swing, entering_clip);

        if timeline.is_looping() {
            collect_looping_clip_events(
                clip,
                previous_beat - clip_start,
                last_beat - clip_start,
                pos,
                frames,
                samples_per_beat,
                clip_swing,
                note_ons,
                note_offs,
            );
        } else {
            for (note_index, note) in clip.notes.iter().enumerate() {
                for hit in 0..note.play.repeats() {
                    let (start, end) = hit_bounds(clip, note_index, hit, clip_swing);
                    if start >= end && hit > 0 {
                        continue;
                    }
                    if let Some(local) = timeline.occurrences_of(start).next() {
                        let beat = clip_start + local;
                        if frame_for_beat(beat, pos, frames, samples_per_beat).is_some()
                            && hit_plays(clip, note, hit, local - start)
                        {
                            push_note_on(
                                beat,
                                clip.id,
                                note,
                                pos,
                                frames,
                                samples_per_beat,
                                note_ons,
                            );
                        }
                    }
                    // A skipped note still sends its release, which finds
                    // nothing to release.
                    if let Some(end) = timeline.occurrences_of(end).next() {
                        push_note_off(
                            clip_start + end,
                            note.pitch,
                            pos,
                            frames,
                            samples_per_beat,
                            note_offs,
                        );
                    }
                }
            }
        }

        // Leaving a clip kills anything still sounding, including notes whose
        // mapped end falls beyond the clip or loop boundary.
        if let Some(frame) = frame_for_beat(clip_end, pos, frames, samples_per_beat) {
            for note in &clip.notes {
                schedule_off(note_offs, (frame, note.pitch));
            }
        }
    }

    note_ons.sort_by_key(|event| event.0);
    note_offs.sort_by_key(|event| event.0);
}

/// Note-ons at the first frame for notes that began before `pos` and are
/// still held there, as when a Clip starts mid-pattern.
pub(super) fn collect_sounding_note_ons(
    clips: &[EngineNoteClip],
    pos: u64,
    samples_per_beat: f64,
    swing: SwingAmount,
    note_ons: &mut Vec<TimedNoteOn>,
) {
    if pos == 0 || samples_per_beat <= 0.0 {
        return;
    }
    let previous_beat = (pos - 1) as f64 / samples_per_beat;
    let first_beat = pos as f64 / samples_per_beat;
    for clip in clips.iter().filter(|clip| !clip.muted) {
        let clip_start = clip.position_beats;
        if previous_beat < clip_start || first_beat >= clip_start + clip.duration_beats {
            continue;
        }
        let timeline = clip.timeline();
        let previous = timeline.source_at(previous_beat - clip_start);
        let current = timeline.source_at(first_beat - clip_start);
        // A loop wrap here retriggers from the loop start on its own.
        if current < previous {
            continue;
        }
        let swing = clip.swing_for_pair(current, swing, false);
        for (note_index, note) in clip.notes.iter().enumerate() {
            let mapped = mapped_note_start(clip, note, swing);
            // The pass now holding the note began this far before the Clip's
            // present position.
            let offset = (previous_beat - clip_start) - previous;
            // Notes starting in (previous, current] fire through the normal
            // edge, and notes ending there are already released.
            if mapped <= previous
                && mapped_note_end(clip, note_index, swing) > current
                && clip.roll(note, offset)
            {
                schedule_on(note_ons, (0, note.pitch, note.velocity, clip.id));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_looping_clip_events(
    clip: &EngineNoteClip,
    previous_local: f64,
    last_local: f64,
    pos: u64,
    frames: usize,
    samples_per_beat: f64,
    swing: SwingAmount,
    note_ons: &mut Vec<TimedNoteOn>,
    note_offs: &mut Vec<(u32, u8)>,
) {
    let timeline = clip.timeline();

    for (note_index, note) in clip.notes.iter().enumerate() {
        for hit in 0..note.play.repeats() {
            let (start, end) = hit_bounds(clip, note_index, hit, swing);
            if start >= end && hit > 0 {
                continue;
            }
            for local in timeline
                .occurrences_of(start)
                .starting_after(previous_local)
                .take_while(|local| *local <= last_local)
            {
                let beat = clip.position_beats + local;
                if frame_for_beat(beat, pos, frames, samples_per_beat).is_some()
                    && hit_plays(clip, note, hit, local - start)
                {
                    push_note_on(beat, clip.id, note, pos, frames, samples_per_beat, note_ons);
                }
            }

            if end < timeline.loop_end {
                for local in timeline
                    .occurrences_of(end)
                    .starting_after(previous_local)
                    .take_while(|local| *local <= last_local)
                {
                    push_note_off(
                        clip.position_beats + local,
                        note.pitch,
                        pos,
                        frames,
                        samples_per_beat,
                        note_offs,
                    );
                }
            }
        }
    }

    // The previous renderer flushed all pitches at each loop wrap before
    // retriggering notes at loop_start on the same frame.
    for local in timeline
        .wraps()
        .starting_after(previous_local)
        .take_while(|local| *local <= last_local)
    {
        if let Some(frame) =
            frame_for_beat(clip.position_beats + local, pos, frames, samples_per_beat)
        {
            for note in &clip.notes {
                schedule_off(note_offs, (frame, note.pitch));
            }
        }
    }
}

/// Most note starts, and most releases, one block schedules. The scratch is
/// allocated at this size, so the audio thread never grows it.
pub(super) const SCHEDULED_NOTES_PER_BLOCK: usize = 1_024;

/// The highest MIDI pitch. A note past it (a corrupt project, a broken
/// controller recorded into a clip) is never scheduled: every per-pitch table
/// and mask downstream holds 128 keys.
const LAST_PITCH: u8 = 127;

/// A start past the block's room is dropped; its release finds nothing.
fn schedule_on(note_ons: &mut Vec<TimedNoteOn>, event: TimedNoteOn) {
    if event.1 > LAST_PITCH {
        return;
    }
    if note_ons.len() < SCHEDULED_NOTES_PER_BLOCK {
        note_ons.push(event);
    }
}

/// A release is never lost: past the block's room it joins a release of the
/// same pitch, keeping the later frame, or takes the place of a pitch that
/// is listed more than once.
fn schedule_off(note_offs: &mut Vec<(u32, u8)>, event: (u32, u8)) {
    if event.1 > LAST_PITCH {
        return;
    }
    if note_offs.len() < SCHEDULED_NOTES_PER_BLOCK {
        note_offs.push(event);
        return;
    }
    if let Some(listed) = note_offs
        .iter_mut()
        .filter(|listed| listed.1 == event.1)
        .max_by_key(|listed| listed.0)
    {
        listed.0 = listed.0.max(event.0);
        return;
    }
    // Fewer than 128 pitches fill the whole list, so some repeat.
    let mut seen = 0u128;
    let repeated = note_offs.iter_mut().find(|listed| {
        let bit = 1u128 << (listed.1 & 127);
        let again = seen & bit != 0;
        seen |= bit;
        again
    });
    if let Some(listed) = repeated {
        *listed = event;
    }
}

fn push_note_on(
    beat: f64,
    clip_id: ClipId,
    note: &MidiNote,
    pos: u64,
    frames: usize,
    samples_per_beat: f64,
    note_ons: &mut Vec<TimedNoteOn>,
) {
    if let Some(frame) = frame_for_beat(beat, pos, frames, samples_per_beat) {
        schedule_on(note_ons, (frame, note.pitch, note.velocity, clip_id));
    }
}

fn push_note_off(
    beat: f64,
    pitch: u8,
    pos: u64,
    frames: usize,
    samples_per_beat: f64,
    note_offs: &mut Vec<(u32, u8)>,
) {
    if let Some(frame) = frame_for_beat(beat, pos, frames, samples_per_beat) {
        schedule_off(note_offs, (frame, pitch));
    }
}

pub(crate) fn frame_for_beat(
    beat: f64,
    pos: u64,
    frames: usize,
    samples_per_beat: f64,
) -> Option<u32> {
    let sample = (beat * samples_per_beat).ceil();
    if !sample.is_finite() || sample < 0.0 {
        return None;
    }
    let sample = sample as u64;
    let end = pos.saturating_add(frames as u64);
    (sample >= pos && sample < end).then(|| (sample - pos) as u32)
}

impl EngineTrack {
    pub(super) fn reset_groove_latches(&self) {
        for clip in self
            .playback_source
            .note_clips
            .iter()
            .chain(self.section_playback_source.note_clips.iter())
        {
            clip.reset_groove_latch();
        }
    }
}

#[cfg(test)]
mod scratch_tests {
    use super::*;

    #[test]
    fn a_crowded_block_neither_grows_the_scratch_nor_loses_a_release() {
        let mut offs = Vec::with_capacity(SCHEDULED_NOTES_PER_BLOCK);
        let capacity = offs.capacity();
        for index in 0..SCHEDULED_NOTES_PER_BLOCK as u32 {
            schedule_off(&mut offs, (index, 60));
        }
        schedule_off(&mut offs, (5_000, 60));
        schedule_off(&mut offs, (7, 72));
        assert_eq!(offs.len(), SCHEDULED_NOTES_PER_BLOCK);
        assert_eq!(offs.capacity(), capacity);
        assert!(offs.contains(&(5_000, 60)));
        assert!(offs.contains(&(7, 72)));

        let mut ons = Vec::with_capacity(SCHEDULED_NOTES_PER_BLOCK);
        let capacity = ons.capacity();
        for _ in 0..SCHEDULED_NOTES_PER_BLOCK + 10 {
            schedule_on(&mut ons, (0, 60, 100, ClipId::new()));
        }
        assert_eq!(
            (ons.len(), ons.capacity()),
            (SCHEDULED_NOTES_PER_BLOCK, capacity)
        );
    }
}
