//! Step input: notes entered one grid step at a time at a cursor, as Live's
//! MIDI step recording and Bitwig's Step Input do.

use foniq_core::id::{ClipId, TrackId};
use foniq_engine::commands::EngineCommand;

use super::{find_note_clip_mut, PianoRollCtx};
use crate::domains::EngineHandle;
use crate::state::{PianoRollState, TimelineContent, UndoGestureId};

/// Beats closer than this are the same place.
const EPSILON: f64 = 1e-6;

/// Step input into one note Clip. Not saved with the project.
#[derive(Debug, Clone)]
pub struct StepInput {
    pub track_id: TrackId,
    pub clip_id: ClipId,
    pub cursor_beats: f64,
    /// Keys down: a chord stays on one step until the last is released.
    held: Vec<u8>,
    /// Whether the current step got a note, so releasing moves on.
    entered: bool,
    /// The notes of one step are one undo step.
    pub gesture: UndoGestureId,
}

impl StepInput {
    fn new(track_id: TrackId, clip_id: ClipId) -> Self {
        Self {
            track_id,
            clip_id,
            cursor_beats: 0.0,
            held: Vec::new(),
            entered: false,
            gesture: UndoGestureId::new(),
        }
    }

    fn go_to(&mut self, beats: f64) {
        self.cursor_beats = beats;
        self.entered = false;
        self.gesture = UndoGestureId::new();
    }
}

/// Where the cursor may go in the Clip, `None` when the Clip is gone.
fn content_end(timeline: &TimelineContent, step: &StepInput) -> Option<f64> {
    let clip = timeline
        .get(step.track_id)?
        .note_clips
        .iter()
        .find(|clip| clip.id == step.clip_id)?;
    Some(if clip.loop_enabled {
        clip.loop_end_beats
    } else {
        clip.start_marker_beats + clip.duration_beats
    })
}

/// The indices of the notes starting on the step before the cursor.
pub(super) fn notes_behind(
    timeline: &TimelineContent,
    step: &StepInput,
    length: f64,
) -> Vec<usize> {
    let from = (step.cursor_beats - length).max(0.0);
    timeline
        .get(step.track_id)
        .and_then(|track| track.note_clips.iter().find(|clip| clip.id == step.clip_id))
        .map_or_else(Vec::new, |clip| {
            clip.notes
                .iter()
                .enumerate()
                .filter(|(_, note)| {
                    note.start_beat >= from - EPSILON
                        && note.start_beat < step.cursor_beats - EPSILON
                })
                .map(|(index, _)| index)
                .collect()
        })
}

impl PianoRollState {
    /// Turns step input on for the Clip, or off when it is already on it.
    pub(super) fn toggle_step_input(&mut self, track_id: TrackId, clip_id: ClipId) {
        let on = self
            .step
            .as_ref()
            .is_some_and(|step| step.clip_id == clip_id && step.track_id == track_id);
        self.step = (!on).then(|| StepInput::new(track_id, clip_id));
    }

    pub(super) fn step_note_on(
        &mut self,
        timeline: &mut TimelineContent,
        engine: &mut impl EngineHandle,
        pitch: u8,
        velocity: u8,
        ctx: PianoRollCtx,
    ) {
        let Some(mut step) = self.step.take() else {
            return;
        };
        if let Some(end) = content_end(timeline, &step) {
            // The Clip may have been shortened under the cursor.
            if step.cursor_beats >= end - EPSILON {
                step.go_to(0.0);
            }
            if !step.held.contains(&pitch) {
                step.held.push(pitch);
            }
            step.entered = true;
            self.add_notes(
                timeline,
                engine,
                (step.track_id, step.clip_id),
                (pitch, velocity.clamp(1, 127)),
                (step.cursor_beats, ctx.snap_grid.beat_size()),
                ctx.project_key,
            );
        }
        self.step = Some(step);
    }

    pub(super) fn step_note_off(
        &mut self,
        timeline: &TimelineContent,
        pitch: u8,
        ctx: PianoRollCtx,
    ) {
        let Some(step) = self.step.as_mut() else {
            return;
        };
        let before = step.held.len();
        step.held.retain(|held| *held != pitch);
        if step.held.len() == before || !step.held.is_empty() || !step.entered {
            return;
        }
        let Some(end) = content_end(timeline, step) else {
            return;
        };
        // Past the end, entry goes round to the start.
        let next = step.cursor_beats + ctx.snap_grid.beat_size();
        step.go_to(if next < end - EPSILON { next } else { 0.0 });
    }

    pub(super) fn step_move(
        &mut self,
        timeline: &TimelineContent,
        forward: bool,
        ctx: PianoRollCtx,
    ) {
        let Some(step) = self.step.as_mut() else {
            return;
        };
        let Some(end) = content_end(timeline, step) else {
            return;
        };
        let length = ctx.snap_grid.beat_size();
        let next = if forward {
            step.cursor_beats + length
        } else {
            step.cursor_beats - length
        };
        if next >= -EPSILON && next < end - EPSILON {
            step.go_to(next.max(0.0));
        }
    }

    /// Steps back, removing what starts there.
    pub(super) fn step_delete(
        &mut self,
        timeline: &mut TimelineContent,
        engine: &mut impl EngineHandle,
        ctx: PianoRollCtx,
    ) {
        let length = ctx.snap_grid.beat_size();
        let Some(step) = self.step.as_mut() else {
            return;
        };
        let behind = notes_behind(timeline, step, length);
        if let Some(clip) = find_note_clip_mut(timeline, step.track_id, step.clip_id) {
            // From the end, so the earlier indices stay good.
            for &note_index in behind.iter().rev() {
                clip.notes.remove(note_index);
                engine.send(EngineCommand::RemoveNote {
                    track_id: step.track_id,
                    clip_id: step.clip_id,
                    note_index,
                });
            }
            if !behind.is_empty() {
                clip.selected_notes.clear();
            }
        }
        step.go_to((step.cursor_beats - length).max(0.0));
    }
}
