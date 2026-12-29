//! Finding and rewriting the notes of a clip: overlaps, doubling, quantizing.

use super::*;
pub(super) fn find_track(
    timeline: &TimelineContent,
    track_id: TrackId,
) -> Option<&TrackTimelineContent> {
    timeline.get(track_id)
}

pub(super) fn find_track_mut(
    timeline: &mut TimelineContent,
    track_id: TrackId,
) -> Option<&mut TrackTimelineContent> {
    timeline.get_mut(track_id)
}

pub(super) fn find_note_clip_mut(
    timeline: &mut TimelineContent,
    track_id: TrackId,
    clip_id: ClipId,
) -> Option<&mut UiNoteClip> {
    find_track_mut(timeline, track_id)?
        .note_clips
        .iter_mut()
        .find(|clip| clip.id == clip_id)
}

/// Apply `edit` to each indexed note of a clip with its value, and send
/// every note it reached to the engine.
pub(super) fn edit_notes<T>(
    tracks: &mut TimelineContent,
    engine: &mut impl EngineHandle,
    track_id: TrackId,
    clip_id: ClipId,
    values: impl IntoIterator<Item = (usize, T)>,
    edit: impl Fn(&mut MidiNote, T),
) {
    let Some(clip) = find_note_clip_mut(tracks, track_id, clip_id) else {
        return;
    };
    for (note_index, value) in values {
        let Some(note) = clip.notes.get_mut(note_index) else {
            continue;
        };
        edit(note, value);
        engine.send(EngineCommand::EditNote {
            track_id,
            clip_id,
            note_index,
            note: *note,
        });
    }
}

/// The most notes a doubling may leave in one Clip: each press doubles them,
/// and a few presses past this the application would stall.
pub(super) const MOST_DOUBLED_NOTES: usize = 20_000;

/// Halving stops at this length, in beats.
pub(super) const SHORTEST_HALVED_BEATS: f64 = 0.25;

/// Notes of one pitch never play over each other: of two starting together the
/// longer stays, and an earlier one stops where the next begins.
pub(super) fn without_overlaps(notes: &mut Vec<MidiNote>) {
    notes.sort_by(|a, b| {
        a.pitch
            .cmp(&b.pitch)
            .then(a.start_beat.total_cmp(&b.start_beat))
            .then(b.duration_beats.total_cmp(&a.duration_beats))
    });
    notes.dedup_by(|later, first| {
        later.pitch == first.pitch && (later.start_beat - first.start_beat).abs() < 1e-9
    });
    for index in 1..notes.len() {
        let (pitch, start) = (notes[index].pitch, notes[index].start_beat);
        let earlier = &mut notes[index - 1];
        if earlier.pitch == pitch {
            earlier.duration_beats = earlier.duration_beats.min(start - earlier.start_beat);
        }
    }
    notes.sort_by(|a, b| {
        a.start_beat
            .total_cmp(&b.start_beat)
            .then(a.pitch.cmp(&b.pitch))
    });
}

/// The notes quantizing to `grid` moves, with where each goes. As Live: the
/// selected notes, or all of them when none is.
pub(super) fn quantized_starts(clip: &UiNoteClip, grid: SnapGrid) -> Vec<(usize, f64)> {
    let end = if clip.loop_enabled {
        clip.loop_end_beats
    } else {
        clip.start_marker_beats + clip.duration_beats
    };
    let chosen = &clip.selected_notes;
    clip.notes
        .iter()
        .enumerate()
        .filter(|(index, _)| chosen.is_empty() || chosen.contains(index))
        .filter_map(|(index, note)| {
            let mut snapped = grid.snap_beat(note.start_beat).max(0.0);
            // A note that played must not be rounded past the end.
            if note.start_beat < end && snapped >= end - 1e-9 {
                snapped = (snapped - grid.beat_size()).max(0.0);
            }
            ((snapped - note.start_beat).abs() > f64::EPSILON).then_some((index, snapped))
        })
        .collect()
}

/// Snap every note start to the grid and sync changed notes to the
/// engine.
pub(super) fn quantize_note_clip(
    tracks: &mut TimelineContent,
    track_id: TrackId,
    clip_id: ClipId,
    grid: SnapGrid,
    engine: &mut impl EngineHandle,
    action: &mut PianoRollAction,
) {
    let mut changes: Vec<(usize, MidiNote)> = Vec::new();
    let Some(clip) = find_note_clip_mut(tracks, track_id, clip_id) else {
        return;
    };
    for (idx, snapped) in quantized_starts(clip, grid) {
        clip.notes[idx].start_beat = snapped;
        changes.push((idx, clip.notes[idx]));
    }
    let count = changes.len();
    let mut notes = clip.notes.clone();
    without_overlaps(&mut notes);
    // Two hits rounded onto one step would sound twice as loud: the Clip is
    // then sent again, its notes no longer where the engine counts them.
    let stacked = notes.len() != clip.notes.len()
        || notes.iter().map(|note| note.duration_beats).sum::<f64>()
            < clip.notes.iter().map(|note| note.duration_beats).sum();
    if count > 0 && stacked {
        clip.notes = notes;
        clip.selected_notes.clear();
        engine.send(EngineCommand::RemoveNoteClip(track_id, clip_id));
        engine.send(clip.add_command(track_id));
        changes.clear();
    }
    for (idx, note) in changes {
        engine.send(EngineCommand::EditNote {
            track_id,
            clip_id,
            note_index: idx,
            note,
        });
    }
    action.status = Some(format!("Quantized {count} note(s) to {}", grid.label()));
}

/// A seed that differs from one ask to the next.
fn fresh_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |elapsed| elapsed.as_nanos() as u64)
}

/// Replace the Clip's notes with a made-up part, over its loop when it has
/// one (so the loop plays the part) and over its whole length otherwise.
pub(super) fn generate_note_clip(
    tracks: &mut TimelineContent,
    (track_id, clip_id): (TrackId, ClipId),
    (kind, seed): (foniq_core::melody_generator::GeneratorKind, Option<u64>),
    (project_key, meter): (Option<Scale>, &foniq_core::meter::MeterMap),
    engine: &mut impl EngineHandle,
    action: &mut PianoRollAction,
) {
    use foniq_core::melody_generator::{generate, scale_for, GeneratorSettings};
    let Some(clip) = find_note_clip_mut(tracks, track_id, clip_id) else {
        return;
    };
    let looped = clip.loop_enabled && clip.loop_end_beats > clip.loop_start_beats;
    let (offset, length) = if looped {
        (
            clip.loop_start_beats,
            clip.loop_end_beats - clip.loop_start_beats,
        )
    } else {
        (0.0, clip.duration_beats)
    };
    let scale = scale_for(clip.scale, project_key);
    let mut notes = generate(&GeneratorSettings {
        kind,
        scale,
        length_beats: length,
        bar_beats: meter.bar_length_at(clip.position_beats),
        density: 0.55,
        seed: seed.unwrap_or_else(fresh_seed),
    });
    for note in &mut notes {
        note.start_beat += offset;
    }
    let count = notes.len();
    clip.notes = notes;
    clip.selected_notes.clear();
    engine.send(EngineCommand::RemoveNoteClip(track_id, clip_id));
    engine.send(clip.add_command(track_id));
    action.status = Some(format!(
        "Generated a {} of {count} note(s) in {} {:?}",
        kind.label(),
        foniq_core::scale::ROOT_NAMES[usize::from(scale.root % 12)],
        scale.kind,
    ));
}
