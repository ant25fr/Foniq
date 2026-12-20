//! What a drag holds: the notes it grabbed and the action in progress.

use super::*;

/// Beat span and pitch range covered by a rubber-band rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct MarqueeRegion {
    pub(super) start_beat: f64,
    pub(super) end_beat: f64,
    pub(super) low_pitch: u8,
    pub(super) high_pitch: u8,
}

/// Up and Down move selected notes a semitone, or an octave with Shift.
pub(super) fn semitone_step(modifiers: iced::keyboard::Modifiers) -> i8 {
    if modifiers.shift() {
        12
    } else {
        1
    }
}

/// A note as it stood when a move or resize began.
#[derive(Debug, Clone, Copy)]
pub(super) struct MovedNote {
    pub(super) index: usize,
    pub(super) pitch: u8,
    pub(super) start_beat: f64,
    pub(super) duration_beats: f64,
}

/// The `selection` notes as they stand when a drag begins.
pub(super) fn grabbed_notes(notes: &[MidiNote], selection: &HashSet<usize>) -> Vec<MovedNote> {
    selection
        .iter()
        .filter_map(|&index| {
            notes.get(index).map(|note| MovedNote {
                index,
                pitch: note.pitch,
                start_beat: note.start_beat,
                duration_beats: note.duration_beats,
            })
        })
        .collect()
}

/// Every resized note's new length: the grabbed note takes `duration` and
/// the rest change by the same amount, none shorter than
/// [`SHORTEST_LENGTH_BEATS`].
pub(super) fn resized_notes(
    notes: &[MovedNote],
    grabbed: usize,
    duration: f64,
) -> Vec<(usize, f64)> {
    let delta = notes
        .iter()
        .find(|note| note.index == grabbed)
        .map_or(0.0, |note| duration - note.duration_beats);
    notes
        .iter()
        .map(|note| {
            let resized = if note.index == grabbed {
                duration
            } else {
                (note.duration_beats + delta).max(SHORTEST_LENGTH_BEATS)
            };
            (note.index, resized)
        })
        .collect()
}

/// Where every moved note lands for an offset of `beats` and `semitones`,
/// the offset first held back so the whole group stays inside the clip's
/// `total_beats` and the MIDI range and keeps its shape.
pub(super) fn moved_notes(
    notes: &[MovedNote],
    beats: f64,
    semitones: i16,
    total_beats: f64,
) -> Vec<(usize, f64, u8)> {
    let earliest = notes
        .iter()
        .map(|note| note.start_beat)
        .fold(f64::MAX, f64::min);
    let latest_end = notes
        .iter()
        .map(|note| note.start_beat + note.duration_beats)
        .fold(f64::MIN, f64::max);
    let lowest = notes.iter().map(|note| note.pitch).min().unwrap_or(0) as i16;
    let highest = notes.iter().map(|note| note.pitch).max().unwrap_or(0) as i16;
    let beats = beats.clamp(-earliest, (total_beats - latest_end).max(-earliest));
    let semitones = semitones.clamp(LOW_NOTE as i16 - lowest, HIGH_NOTE as i16 - 1 - highest);
    notes
        .iter()
        .map(|note| {
            (
                note.index,
                note.start_beat + beats,
                (note.pitch as i16 + semitones) as u8,
            )
        })
        .collect()
}

/// Drag action in progress. Each note drag remembers what it last sent, so
/// a pointer move that changes nothing sends no edit and leaves no undo step.
#[derive(Debug, Clone)]
#[allow(clippy::enum_variant_names)]
pub(super) enum DragAction {
    /// Moving the grabbed note and every note selected with it, together.
    MoveNote {
        original_start_beat: f64,
        original_notes: Vec<MovedNote>,
        start_x: f32,
        start_y: f32,
        undo_gesture: UndoGestureId,
        phase: DragPhase,
        sent_moves: Vec<(usize, f64, u8)>,
    },
    /// Resizing the grabbed note and every note selected with it, together.
    ResizeNote {
        note_index: usize,
        original_duration: f64,
        original_notes: Vec<MovedNote>,
        start_x: f32,
        undo_gesture: UndoGestureId,
        phase: DragPhase,
        sent_duration: f64,
    },
    DrawNote {
        clip_id: ClipId,
        pitch: u8,
        start_beat: f64,
        start_x: f32,
        undo_gesture: UndoGestureId,
        sent_duration: f64,
    },
    /// Rubber-band select dragged out from empty grid space.
    MarqueeNotes {
        anchor: Point,
        current: Point,
        additive: bool,
    },
    Loop {
        clip_id: ClipId,
        drag: LoopDrag,
    },
    Start {
        clip_id: ClipId,
        undo_gesture: UndoGestureId,
    },
    Ruler {
        clip_id: ClipId,
        zoom: RulerZoom,
    },
}

/// Max time between clicks to count as double-click (ms).
pub(super) const DOUBLE_CLICK_MS: u64 = 400;
/// Max distance between clicks to count as double-click (px).
pub(super) const DOUBLE_CLICK_DIST: f32 = 8.0;
