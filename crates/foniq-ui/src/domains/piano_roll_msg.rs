//! The messages the piano roll handles, and how they edit what they touch.

use super::*;
/// Messages the piano roll domain handles.
#[derive(Debug, Clone)]
pub enum PianoRollMsg {
    ToggleNoteClipLoop(TrackId, ClipId),
    SetNoteClipGrooveGrid(TrackId, ClipId, GrooveGrid),
    /// The step sequencer's number of steps: the loop ends there, the start
    /// marker coming back to the loop start if it would be left outside.
    SetStepLoopEnd {
        track_id: TrackId,
        clip_id: ClipId,
        loop_end_beats: f64,
    },
    SetNoteClipLoopRegion {
        track_id: TrackId,
        clip_id: ClipId,
        loop_start_beats: f64,
        loop_end_beats: f64,
    },
    SetNoteClipStartMarker {
        track_id: TrackId,
        clip_id: ClipId,
        start_marker_beats: f64,
    },
    AddNoteClipToTrack(TrackId),
    SetScale(TrackId, ClipId, Option<foniq_core::scale::Scale>),
    ToggleScaleSnap,
    SetChord(foniq_core::scale::ChordKind),
    /// Set the chance or the repeats of the selected notes.
    SetSelectedNotePlay {
        track_id: TrackId,
        clip_id: ClipId,
        chance: Option<u8>,
        repeats: Option<u8>,
    },
    /// Choose what the lane under the piano roll draws.
    ShowLane(crate::state::NoteLane),
    /// The chance or repeats drawn in the lane, note by note.
    SetNoteLaneValues {
        track_id: TrackId,
        clip_id: ClipId,
        lane: crate::state::NoteLane,
        values: Vec<(usize, u8)>,
    },
    ToggleStepInput(TrackId, ClipId),
    /// What the step sequencer shows.
    Steps(steps::StepMsg),
    /// One cell of the step sequencer switched on or off.
    SetStep {
        track_id: TrackId,
        clip_id: ClipId,
        pitch: u8,
        start_beat: f64,
        step_beats: f64,
        on: bool,
    },
    /// A key pressed in step input. `audition` plays it, for keys that do
    /// not reach the instrument otherwise.
    StepNoteOn {
        pitch: u8,
        velocity: u8,
        audition: bool,
    },
    StepNoteOff {
        pitch: u8,
        audition: bool,
    },
    /// Move the step cursor, leaving a rest when going forward.
    StepMove {
        forward: bool,
    },
    StepDelete,
    AddNote {
        track_id: TrackId,
        clip_id: ClipId,
        pitch: u8,
        start_beat: f64,
        duration_beats: f64,
    },
    RemoveNote(TrackId, ClipId, usize),
    EditNote(TrackId, ClipId, usize, MidiNote),
    /// Set attack Velocity for one or more MIDI Notes as one project edit.
    /// Invalid note indices are ignored and values are clamped to `1..127`.
    SetNoteVelocities {
        track_id: TrackId,
        clip_id: ClipId,
        velocities: Vec<(usize, u8)>,
    },
    /// Set the length of one or more MIDI Notes as one project edit.
    /// Invalid note indices are ignored.
    SetNoteDurations {
        track_id: TrackId,
        clip_id: ClipId,
        durations: Vec<(usize, f64)>,
    },
    SelectNote(TrackId, ClipId, Option<usize>, bool),
    SelectAllNotes(TrackId, ClipId),
    /// Rubber-band selection: catch every note overlapping the beat span
    /// and the inclusive pitch range the box covers.
    SelectNotesInRegion {
        track_id: TrackId,
        clip_id: ClipId,
        start_beat: f64,
        end_beat: f64,
        low_pitch: u8,
        high_pitch: u8,
        additive: bool,
    },
    RemoveSelectedNotes(TrackId, ClipId),
    NudgeSelectedNotes {
        track_id: TrackId,
        clip_id: ClipId,
        delta_beats: f64,
        delta_semitones: i8,
    },
    /// Batch-move notes to absolute positions (multi-note drag release).
    MoveNotesAbsolute {
        track_id: TrackId,
        clip_id: ClipId,
        /// (note_index, new_start_beat, new_pitch)
        moves: Vec<(usize, f64, u8)>,
    },
    /// Append copies of the given notes at their current positions and
    /// select only the copies. Used by Ctrl+drag in the piano roll: the
    /// drag then moves the copies, leaving the originals in place.
    DuplicateNotes {
        track_id: TrackId,
        clip_id: ClipId,
        /// Source note indices; copies are appended in this order, so the
        /// copy of `source_indices[i]` lands at `notes.len() + i`.
        source_indices: Vec<usize>,
    },
    /// Duplicate every selected note (Ctrl+D in the piano roll).
    DuplicateSelectedNotes {
        track_id: TrackId,
        clip_id: ClipId,
    },
    DoubleNoteClip(TrackId, ClipId),
    CropNoteClip(TrackId, ClipId),
    ScrollY(f32),
    HalveNoteClip(TrackId, ClipId),
    ToggleEditMode,
    /// Takes the top edge of the lane under the notes, the pointer at `y`
    /// and the lane `height` tall on screen.
    BeginLaneResize {
        y: f32,
        height: f32,
    },
    QuantizeNoteClip {
        track_id: TrackId,
        clip_id: ClipId,
    },
    /// Replace the Clip's notes with a made-up melody or bass line in its
    /// scale (else the project's key). `seed` is the take: `None` draws a new
    /// one each time, so asking again gives another.
    GenerateNoteClip {
        track_id: TrackId,
        clip_id: ClipId,
        kind: foniq_core::melody_generator::GeneratorKind,
        seed: Option<u64>,
    },
}

impl PianoRollMsg {
    /// Whether this message edits the project (drives the dirty flag).
    pub fn marks_dirty(&self) -> bool {
        !matches!(
            self,
            PianoRollMsg::SelectNote(..)
                | PianoRollMsg::SelectAllNotes(..)
                | PianoRollMsg::SelectNotesInRegion { .. }
                | PianoRollMsg::ScrollY(_)
                | PianoRollMsg::ToggleEditMode
                | PianoRollMsg::ToggleScaleSnap
                | PianoRollMsg::ShowLane(_)
                | PianoRollMsg::BeginLaneResize { .. }
                | PianoRollMsg::SetChord(_)
                | PianoRollMsg::ToggleStepInput(..)
                | PianoRollMsg::Steps(_)
                | PianoRollMsg::StepNoteOff { .. }
                | PianoRollMsg::StepMove { .. }
        )
    }

    /// The track whose note clips this message would change, which a frozen
    /// track refuses.
    pub fn edited_track(&self, state: &PianoRollState) -> Option<TrackId> {
        use PianoRollMsg as M;
        match self {
            M::ToggleNoteClipLoop(track_id, _)
            | M::SetNoteClipGrooveGrid(track_id, ..)
            | M::SetScale(track_id, ..)
            | M::RemoveNote(track_id, ..)
            | M::EditNote(track_id, ..)
            | M::RemoveSelectedNotes(track_id, _)
            | M::DoubleNoteClip(track_id, _)
            | M::CropNoteClip(track_id, _)
            | M::HalveNoteClip(track_id, _)
            | M::AddNoteClipToTrack(track_id)
            | M::SetNoteClipLoopRegion { track_id, .. }
            | M::SetStepLoopEnd { track_id, .. }
            | M::SetNoteClipStartMarker { track_id, .. }
            | M::SetSelectedNotePlay { track_id, .. }
            | M::SetNoteLaneValues { track_id, .. }
            | M::AddNote { track_id, .. }
            | M::SetStep { track_id, .. }
            | M::SetNoteVelocities { track_id, .. }
            | M::SetNoteDurations { track_id, .. }
            | M::NudgeSelectedNotes { track_id, .. }
            | M::MoveNotesAbsolute { track_id, .. }
            | M::DuplicateNotes { track_id, .. }
            | M::DuplicateSelectedNotes { track_id, .. }
            | M::QuantizeNoteClip { track_id, .. }
            | M::GenerateNoteClip { track_id, .. } => Some(*track_id),
            M::StepNoteOn { .. } | M::StepDelete => state.step.as_ref().map(|step| step.track_id),
            M::ToggleScaleSnap
            | M::SetChord(_)
            | M::ShowLane(_)
            | M::ToggleStepInput(..)
            | M::Steps(_)
            | M::StepNoteOff { .. }
            | M::StepMove { .. }
            | M::SelectNote(..)
            | M::SelectAllNotes(..)
            | M::SelectNotesInRegion { .. }
            | M::ScrollY(_)
            | M::ToggleEditMode
            | M::BeginLaneResize { .. } => None,
        }
    }

    /// Whether a message that could edit the project leaves it as it is.
    pub fn changes_nothing(
        &self,
        state: &PianoRollState,
        timeline: &TimelineContent,
        grid: SnapGrid,
    ) -> bool {
        let clip = |track_id: TrackId, clip_id: ClipId| {
            timeline
                .get(track_id)
                .and_then(|track| track.note_clips.iter().find(|c| c.id == clip_id))
        };
        match self {
            PianoRollMsg::SetSelectedNotePlay {
                track_id,
                clip_id,
                chance,
                repeats,
            } => clip(*track_id, *clip_id).is_none_or(|clip| {
                clip.selected_notes
                    .iter()
                    .filter_map(|&index| clip.notes.get(index))
                    .all(|note| changed_play(note.play, *chance, *repeats) == note.play)
            }),
            PianoRollMsg::StepNoteOn { .. } => state
                .step
                .as_ref()
                .is_none_or(|step| clip(step.track_id, step.clip_id).is_none()),
            PianoRollMsg::StepDelete => state.step.as_ref().is_none_or(|step| {
                step_input::notes_behind(timeline, step, grid.beat_size()).is_empty()
            }),
            PianoRollMsg::SetStep {
                track_id,
                clip_id,
                pitch,
                start_beat,
                step_beats,
                on,
            } => clip(*track_id, *clip_id).is_none_or(|clip| {
                steps::notes_in_step(&clip.notes, *pitch, *start_beat, *step_beats).is_empty()
                    != *on
            }),
            PianoRollMsg::QuantizeNoteClip { track_id, clip_id } => {
                clip(*track_id, *clip_id).is_none_or(|clip| quantized_starts(clip, grid).is_empty())
            }
            PianoRollMsg::SetScale(track_id, clip_id, scale) => {
                clip(*track_id, *clip_id).is_none_or(|clip| clip.scale == *scale)
            }
            PianoRollMsg::SetNoteClipGrooveGrid(track_id, clip_id, groove_grid) => {
                clip(*track_id, *clip_id).is_none_or(|clip| clip.groove_grid == *groove_grid)
            }
            PianoRollMsg::SetNoteClipLoopRegion {
                track_id,
                clip_id,
                loop_start_beats,
                loop_end_beats,
            } => clip(*track_id, *clip_id).is_none_or(|clip| {
                clip.loop_start_beats == *loop_start_beats && clip.loop_end_beats == *loop_end_beats
            }),
            PianoRollMsg::SetStepLoopEnd {
                track_id,
                clip_id,
                loop_end_beats,
            } => {
                clip(*track_id, *clip_id).is_none_or(|clip| clip.loop_end_beats == *loop_end_beats)
            }
            PianoRollMsg::CropNoteClip(track_id, clip_id) => {
                clip(*track_id, *clip_id).is_none_or(|clip| {
                    crate::domains::arrangement::visible_notes(clip, 0.0, clip.duration_beats)
                        .is_empty()
                })
            }
            PianoRollMsg::HalveNoteClip(track_id, clip_id) => clip(*track_id, *clip_id)
                .is_none_or(|clip| clip.duration_beats <= SHORTEST_HALVED_BEATS),
            _ => false,
        }
    }
}

pub(super) fn changed_play(play: NotePlay, chance: Option<u8>, repeats: Option<u8>) -> NotePlay {
    let play = chance.map_or(play, |chance| play.with_chance(chance));
    repeats.map_or(play, |repeats| play.with_repeats(repeats))
}
