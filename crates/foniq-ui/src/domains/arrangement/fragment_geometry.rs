//! Pure geometry shared by clip split, trim and join operations.

use super::media_ops::SHORTEST_PIECE_BEATS;
use foniq_core::automation::AutomationLane;
use foniq_core::id::ClipId;
use foniq_core::midi::MidiNote;
use foniq_core::midi_expression::{played_controllers, ControllerEvent};
use foniq_core::warp_marker::WarpMarkers;

use crate::state::{UiClip, UiNoteClip};

/// Resolve the source phase at which a fragment must begin so its audible
/// result exactly matches `[local_start, local_start + duration)` of the
/// original clip. Reverse playback traverses clip time from the opposite edge,
/// so its phase is measured from the original clip's right edge.
pub(super) fn audio_fragment_geometry(
    clip: &UiClip,
    local_start: u64,
    duration: u64,
) -> (u64, u64, WarpMarkers) {
    clip.warp_geometry_for_fragment(local_start, duration)
}

/// Build one independently editable view over an audible fragment of an Audio
/// Clip. All split, slice and Track Mute trim operations use this constructor
/// so identity, timing, fades, markers and Warp geometry cannot drift apart.
pub(super) fn audio_fragment(
    clip: &UiClip,
    name: String,
    local_start: u64,
    duration: u64,
) -> UiClip {
    let mut fragment = clip.clone();
    fragment.id = ClipId::new();
    fragment.name = name;
    fragment.position = clip.position.saturating_add(local_start);
    fragment.duration = duration;
    (
        fragment.source_offset,
        fragment.start_marker,
        fragment.warp_markers,
    ) = audio_fragment_geometry(clip, local_start, duration);
    fragment.fades = clip
        .fades
        .for_fragment(clip.duration, local_start, duration);
    if clip.duration > 0 {
        let whole = clip.duration as f64;
        fragment.gain_envelope = clip.gain_envelope.segment(
            (local_start as f64 / whole) as f32,
            ((local_start.saturating_add(duration)) as f64 / whole) as f32,
        );
    }
    fragment
        .transient_markers
        .retain_source_range(fragment.source_offset, fragment.source_end());
    fragment
}

pub(crate) fn visible_notes(clip: &UiNoteClip, local_start: f64, local_end: f64) -> Vec<MidiNote> {
    let mut visible = Vec::new();
    for note in &clip.notes {
        for occurrence in clip.note_occurrences(note.start_beat) {
            let note_end = occurrence + note.duration_beats;
            let kept_start = occurrence.max(local_start);
            let kept_end = note_end.min(local_end);
            if kept_end - kept_start > SHORTEST_PIECE_BEATS {
                // The cut keeps the hits' length: the part left holds as
                // many of them as fit it, not all of them squeezed in.
                let kept = (kept_end - kept_start) / note.duration_beats;
                let repeats = (f64::from(note.play.repeats()) * kept).round() as u8;
                visible.push(MidiNote {
                    start_beat: kept_start - local_start,
                    duration_beats: kept_end - kept_start,
                    play: note.play.with_repeats(repeats),
                    ..*note
                });
            }
        }
    }
    visible.sort_by(|a, b| a.start_beat.total_cmp(&b.start_beat));
    visible
}

/// The wheels and aftertouch `clip` plays over `[local_start, local_end)`,
/// loop passes written out and counted from `local_start`, as
/// [`visible_notes`] does for its notes.
pub(crate) fn visible_controllers(
    clip: &UiNoteClip,
    local_start: f64,
    local_end: f64,
) -> Vec<ControllerEvent> {
    played_controllers(
        &clip.controllers,
        clip.timeline(),
        clip.loop_enabled.then_some(clip.loop_start_beats),
        local_start,
        local_end,
    )
}

/// Unmuted portions of `[start, end)` in project beats. Track Mute is a
/// stepped lane and deliberately imposes no state before its first point, so
/// uncaptured material before the first event is retained.
pub(super) fn unmuted_beat_ranges(lane: &AutomationLane, start: f64, end: f64) -> Vec<(f64, f64)> {
    if end <= start {
        return Vec::new();
    }

    let mut boundaries = vec![start];
    boundaries.extend(
        lane.points
            .iter()
            .map(|point| point.beat)
            .filter(|beat| *beat > start && *beat < end),
    );
    boundaries.push(end);

    let mut ranges: Vec<(f64, f64)> = Vec::new();
    for window in boundaries.windows(2) {
        let range_start = window[0];
        let range_end = window[1];
        let muted = lane.value_at(range_start).is_some_and(|value| value >= 0.5);
        if muted || range_end <= range_start {
            continue;
        }
        if let Some((_, previous_end)) = ranges.last_mut() {
            if *previous_end == range_start {
                *previous_end = range_end;
                continue;
            }
        }
        ranges.push((range_start, range_end));
    }
    ranges
}

#[cfg(test)]
mod repeat_tests {
    use super::*;
    use foniq_core::note_play::NotePlay;

    #[test]
    fn a_cut_note_keeps_the_hits_that_fit_what_is_left() {
        let clip: UiNoteClip = UiNoteClip {
            controllers: Default::default(),
            muted: false,
            id: ClipId::new(),
            name: "Roll".into(),
            position_beats: 0.0,
            duration_beats: 4.0,
            notes: vec![MidiNote {
                pitch: 60,
                velocity: 100,
                start_beat: 0.0,
                duration_beats: 4.0,
                play: NotePlay::new(80, 8),
            }],
            selected_notes: Default::default(),
            start_marker_beats: 0.0,
            loop_enabled: false,
            loop_start_beats: 0.0,
            loop_end_beats: 4.0,
            groove_grid: Default::default(),
            scale: None,
            color_index: None,
        };
        for (from, to, repeats) in [(0.0, 4.0, 8), (0.0, 1.0, 2), (1.0, 4.0, 6), (0.0, 0.1, 1)] {
            let note = visible_notes(&clip, from, to)[0];
            assert_eq!(note.play.repeats(), repeats, "{from}..{to}");
            assert_eq!(note.play.chance(), 80);
        }
    }
}
