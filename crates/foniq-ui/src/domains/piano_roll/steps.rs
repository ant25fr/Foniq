//! The step sequencer of the detail panel: a grid over one note clip, a row
//! per pitch and a cell per step. It keeps no notes of its own: every edit is
//! a note of the clip, as the piano roll draws it.

use std::ops::Range;

use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::MidiNote;
use foniq_engine::commands::EngineCommand;

use super::find_note_clip_mut;
use crate::domains::EngineHandle;
use crate::state::{TimelineContent, UiNoteClip};

/// The velocity of a step switched on.
pub const STEP_VELOCITY: u8 = 100;
/// Steps shown at once.
pub const PAGE_STEPS: usize = 64;
/// The most steps a clip is given from the step sequencer.
pub const MOST_STEPS: usize = 128;
/// The farthest a step's note starts from its step, as a fraction of it: past
/// half a step it would belong to the next one.
pub const MOST_OFFSET: f64 = 0.49;

/// The time one step lasts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StepRate {
    Quarter,
    Eighth,
    EighthTriplet,
    #[default]
    Sixteenth,
    SixteenthTriplet,
    ThirtySecond,
}

impl StepRate {
    pub const ALL: [Self; 6] = [
        Self::Quarter,
        Self::Eighth,
        Self::EighthTriplet,
        Self::Sixteenth,
        Self::SixteenthTriplet,
        Self::ThirtySecond,
    ];

    pub const fn beats(self) -> f64 {
        match self {
            Self::Quarter => 1.0,
            Self::Eighth => 0.5,
            Self::EighthTriplet => 1.0 / 3.0,
            Self::Sixteenth => 0.25,
            Self::SixteenthTriplet => 1.0 / 6.0,
            Self::ThirtySecond => 0.125,
        }
    }
}

impl std::fmt::Display for StepRate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Quarter => "1/4",
            Self::Eighth => "1/8",
            Self::EighthTriplet => "1/8T",
            Self::Sixteenth => "1/16",
            Self::SixteenthTriplet => "1/16T",
            Self::ThirtySecond => "1/32",
        })
    }
}

/// The value of each step drawn under the grid.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StepLane {
    #[default]
    Velocity,
    Offset,
    Length,
    Repeat,
    Chance,
}

impl StepLane {
    pub const ALL: [Self; 5] = [
        Self::Velocity,
        Self::Offset,
        Self::Length,
        Self::Repeat,
        Self::Chance,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Velocity => "Velocity",
            Self::Offset => "Offset",
            Self::Length => "Length",
            Self::Repeat => "Repeat",
            Self::Chance => "Chance",
        }
    }
}

/// What the step sequencer shows; none of it is part of the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepSequencerState {
    pub rate: StepRate,
    pub lane: StepLane,
    /// The row whose steps the lane draws.
    pub row: Option<u8>,
    /// The first pitch of a melodic instrument's octave of rows.
    pub base_pitch: u8,
    pub page: usize,
    /// Rows scrolled off under the grid, when there are more than it shows.
    pub rows_below: usize,
}

impl Default for StepSequencerState {
    fn default() -> Self {
        Self {
            rate: StepRate::default(),
            lane: StepLane::default(),
            row: None,
            base_pitch: 48,
            page: 0,
            rows_below: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepMsg {
    SetRate(StepRate),
    ShowLane(StepLane),
    SelectRow(u8),
    OctaveUp,
    OctaveDown,
    ShowPage(usize),
    ScrollRows(usize),
}

impl StepSequencerState {
    pub fn apply(&mut self, msg: StepMsg) {
        match msg {
            StepMsg::SetRate(rate) => {
                self.rate = rate;
                self.page = 0;
            }
            StepMsg::ShowLane(lane) => self.lane = lane,
            StepMsg::SelectRow(pitch) => self.row = Some(pitch),
            StepMsg::OctaveUp => self.base_pitch = (self.base_pitch + 12).min(108),
            StepMsg::OctaveDown => self.base_pitch = self.base_pitch.saturating_sub(12),
            StepMsg::ShowPage(page) => self.page = page,
            StepMsg::ScrollRows(below) => self.rows_below = below,
        }
    }
}

/// The clip content the steps cover: the loop, or what plays of an unlooped
/// clip.
pub fn step_span(clip: &UiNoteClip) -> Range<f64> {
    if clip.loop_enabled {
        clip.loop_start_beats..clip.loop_end_beats
    } else {
        clip.start_marker_beats..clip.start_marker_beats + clip.duration_beats
    }
}

/// How many steps of `step` beats cover `span`.
pub fn step_count(span: &Range<f64>, step: f64) -> usize {
    let steps = ((span.end - span.start) / step - 1e-6).ceil();
    // A damaged file's length must not ask for millions of cells.
    steps.clamp(0.0, 1_000_000.0) as usize
}

/// Whether `note` belongs to the step starting at `start`: the step it starts
/// nearest to, so a note nudged off the grid keeps its cell.
pub fn in_step(note: &MidiNote, start: f64, step: f64) -> bool {
    let from = note.start_beat - start;
    from >= -step / 2.0 + 1e-9 && from < step / 2.0 + 1e-9
}

/// The indices of `pitch`'s notes in the step starting at `start`.
pub fn notes_in_step(notes: &[MidiNote], pitch: u8, start: f64, step: f64) -> Vec<usize> {
    notes
        .iter()
        .enumerate()
        .filter(|(_, note)| note.pitch == pitch && in_step(note, start, step))
        .map(|(index, _)| index)
        .collect()
}

/// Switches one step on or off. Saying the state rather than toggling it, a
/// drag crossing a cell twice leaves it as painted.
pub(super) fn set_step(
    tracks: &mut TimelineContent,
    engine: &mut impl EngineHandle,
    (track_id, clip_id): (TrackId, ClipId),
    pitch: u8,
    (start, step): (f64, f64),
    on: bool,
) {
    let Some(clip) = find_note_clip_mut(tracks, track_id, clip_id) else {
        return;
    };
    let there = notes_in_step(&clip.notes, pitch, start, step);
    if !on {
        for index in there.into_iter().rev() {
            clip.notes.remove(index);
            clip.selected_notes = clip
                .selected_notes
                .iter()
                .filter(|&&selected| selected != index)
                .map(|&selected| selected - usize::from(selected > index))
                .collect();
            engine.send(EngineCommand::RemoveNote {
                track_id,
                clip_id,
                note_index: index,
            });
        }
        return;
    }
    if !there.is_empty() {
        return;
    }
    // Notes of one pitch never play over each other: an earlier one stops
    // here, and the new one stops where the next begins.
    let mut duration = step;
    for (index, note) in clip.notes.iter_mut().enumerate() {
        if note.pitch != pitch {
            continue;
        }
        if note.start_beat > start {
            duration = duration.min(note.start_beat - start);
        } else if note.end_beat() > start + 1e-9 && note.start_beat < start {
            note.duration_beats = start - note.start_beat;
            engine.send(EngineCommand::EditNote {
                track_id,
                clip_id,
                note_index: index,
                note: *note,
            });
        }
    }
    let note = MidiNote {
        pitch,
        velocity: STEP_VELOCITY,
        start_beat: start.max(0.0),
        duration_beats: duration,
        play: Default::default(),
    };
    clip.notes.push(note);
    engine.send(EngineCommand::AddNote {
        track_id,
        clip_id,
        insertion: foniq_engine::clip_insertion::PreparedNoteInsertion::new(note),
    });
}

#[cfg(test)]
#[path = "steps_tests.rs"]
mod tests;
