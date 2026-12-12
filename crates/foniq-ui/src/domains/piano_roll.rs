//! Piano roll domain: note clip CRUD, note editing/selection, clip
//! loop regions, and the edit-mode toggle.
//!
//! Same shape as the devices domain: `update` receives the piano
//! roll slice, an engine handle, the shared track list, and a small
//! read-only context; cross-domain effects come back as a
//! [`PianoRollAction`] for app.rs to route.

mod clip_markers;
mod step_input;
pub use step_input::StepInput;

use std::collections::HashSet;
use std::sync::Arc;

use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::{MidiNote, NOTE_CONTENT_END_BEATS};
use foniq_core::note_play::NotePlay;
use foniq_core::perform::GrooveGrid;
use foniq_core::scale::Scale;
use foniq_engine::commands::EngineCommand;

use super::EngineHandle;
use crate::state::{
    PianoRollState, SnapGrid, TimelineContent, TimelineEditorState, TrackTimelineContent,
    UiNoteClip,
};

/// Messages the piano roll domain handles.
#[derive(Debug, Clone)]
pub enum PianoRollMsg {
    ToggleNoteClipLoop(TrackId, ClipId),
    SetNoteClipGrooveGrid(TrackId, ClipId, GrooveGrid),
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
    SelectNoteClip(TrackId, ClipId),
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
    ResizeNoteClipDuration {
        track_id: TrackId,
        clip_id: ClipId,
        new_duration_beats: f64,
    },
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
}

impl PianoRollMsg {
    /// Whether this message edits the project (drives the dirty flag).
    pub fn marks_dirty(&self) -> bool {
        !matches!(
            self,
            PianoRollMsg::SelectNoteClip(..)
                | PianoRollMsg::SelectNote(..)
                | PianoRollMsg::SelectAllNotes(..)
                | PianoRollMsg::SelectNotesInRegion { .. }
                | PianoRollMsg::ScrollY(_)
                | PianoRollMsg::ToggleEditMode
                | PianoRollMsg::ToggleScaleSnap
                | PianoRollMsg::ShowLane(_)
                | PianoRollMsg::BeginLaneResize { .. }
                | PianoRollMsg::SetChord(_)
                | PianoRollMsg::ToggleStepInput(..)
                | PianoRollMsg::StepNoteOff { .. }
                | PianoRollMsg::StepMove { .. }
        )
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
            _ => false,
        }
    }
}

fn changed_play(play: NotePlay, chance: Option<u8>, repeats: Option<u8>) -> NotePlay {
    let play = chance.map_or(play, |chance| play.with_chance(chance));
    repeats.map_or(play, |repeats| play.with_repeats(repeats))
}

/// Read-only cross-domain facts for piano roll updates.
#[derive(Debug, Clone, Copy)]
pub struct PianoRollCtx {
    /// Current snap grid (quantize target).
    pub snap_grid: SnapGrid,
    /// The key a Clip without a scale of its own follows.
    pub project_key: Option<Scale>,
}

impl Default for PianoRollCtx {
    fn default() -> Self {
        Self {
            snap_grid: SnapGrid::EIGHTH,
            project_key: None,
        }
    }
}

/// Cross-domain effects requested by a piano roll update.
#[derive(Debug, Default, PartialEq)]
pub struct PianoRollAction {
    /// Status bar text.
    pub status: Option<String>,
    /// Select this note clip for editing (arrangement owns selection).
    pub select_note_clip: Option<(TrackId, ClipId)>,
    /// Also select the owning track.
    pub select_track: Option<TrackId>,
    /// A resize moved a clip edge near the view boundary; auto-scroll.
    pub scroll_to_beat: Option<f64>,
    /// A resize drag is in flight (suppresses click-through selection).
    pub drag_resize_active: bool,
}

fn find_track(timeline: &TimelineContent, track_id: TrackId) -> Option<&TrackTimelineContent> {
    timeline.get(track_id)
}

fn find_track_mut(
    timeline: &mut TimelineContent,
    track_id: TrackId,
) -> Option<&mut TrackTimelineContent> {
    timeline.get_mut(track_id)
}

fn find_note_clip_mut(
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
fn edit_notes<T>(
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
const MOST_DOUBLED_NOTES: usize = 20_000;

/// Notes of one pitch never play over each other: of two starting together the
/// longer stays, and an earlier one stops where the next begins.
fn without_overlaps(notes: &mut Vec<MidiNote>) {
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

/// Snap every note start to the grid and sync changed notes to the
/// engine.
fn quantize_note_clip(
    tracks: &mut TimelineContent,
    track_id: TrackId,
    clip_id: ClipId,
    grid: SnapGrid,
    engine: &mut impl EngineHandle,
    action: &mut PianoRollAction,
) {
    let mut changes: Vec<(usize, MidiNote)> = Vec::new();
    let Some(track) = find_track_mut(tracks, track_id) else {
        return;
    };
    let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) else {
        return;
    };
    let end = if clip.loop_enabled {
        clip.loop_end_beats
    } else {
        clip.duration_beats
    };
    let chosen = clip.selected_notes.clone();
    for (idx, note) in clip.notes.iter_mut().enumerate() {
        // As Live: the selected notes, or all of them when none is.
        if !chosen.is_empty() && !chosen.contains(&idx) {
            continue;
        }
        let mut snapped = grid.snap_beat(note.start_beat).max(0.0);
        // A note that played must not be rounded past the end.
        if note.start_beat < end && snapped >= end - 1e-9 {
            snapped = (snapped - grid.beat_size()).max(0.0);
        }
        if (snapped - note.start_beat).abs() > f64::EPSILON {
            note.start_beat = snapped;
            changes.push((idx, *note));
        }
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

impl PianoRollState {
    /// A lane height kept between its least and its most.
    pub fn clamped_lane_height(height: f32) -> f32 {
        use crate::widgets::piano_roll::VelocityLaneWidget as Lane;
        if height.is_finite() {
            height.clamp(Lane::MIN_HEIGHT, Lane::MAX_HEIGHT)
        } else {
            Lane::HEIGHT
        }
    }

    /// Follows the pointer while the lane's top edge is held: dragging up
    /// makes the lane taller.
    pub fn resize_lane_to(&mut self, y: f32) {
        if let Some((from, height)) = self.lane_resize {
            self.lane_height = Self::clamped_lane_height(height + (from - y));
        }
    }

    /// Lets go of the lane's edge; true when it was held.
    pub fn end_lane_resize(&mut self) -> bool {
        self.lane_resize.take().is_some()
    }

    /// Adds the note, or the chord it stands for, kept to the scale.
    fn add_notes(
        &self,
        tracks: &mut TimelineContent,
        engine: &mut impl EngineHandle,
        (track_id, clip_id): (TrackId, ClipId),
        (pitch, velocity): (u8, u8),
        (start_beat, duration_beats): (f64, f64),
        project_key: Option<Scale>,
    ) {
        let scale = find_track(tracks, track_id)
            .and_then(|track| track.note_clips.iter().find(|c| c.id == clip_id))
            .and_then(|clip| clip.scale)
            .or(project_key);
        let pitch = match scale {
            Some(scale) if self.snap_to_scale => scale.snap(pitch),
            _ => pitch,
        };
        // The drawn note comes first: the draw gesture goes on to size the
        // first note added.
        let (pitches, count) = self.chord.notes(pitch, scale);
        for &pitch in &pitches[..count] {
            let note = MidiNote {
                pitch,
                velocity,
                start_beat,
                duration_beats,
                play: Default::default(),
            };
            if let Some(clip) = find_note_clip_mut(tracks, track_id, clip_id) {
                // A chord note already there is not doubled.
                let there = clip
                    .notes
                    .iter()
                    .any(|n| n.pitch == pitch && n.start_beat == start_beat);
                if there {
                    continue;
                }
                clip.notes.push(note);
            }
            engine.send(EngineCommand::AddNote {
                track_id,
                clip_id,
                insertion: foniq_engine::clip_insertion::PreparedNoteInsertion::new(note),
            });
        }
    }

    pub fn update(
        &mut self,
        msg: PianoRollMsg,
        engine: &mut impl EngineHandle,
        editor: &mut TimelineEditorState,
        ctx: PianoRollCtx,
    ) -> PianoRollAction {
        let tracks = Arc::make_mut(&mut editor.timeline);
        let mut action = PianoRollAction::default();
        match msg {
            PianoRollMsg::ToggleNoteClipLoop(track_id, clip_id) => {
                clip_markers::toggle_loop(tracks, engine, track_id, clip_id);
            }
            PianoRollMsg::SetNoteClipGrooveGrid(track_id, clip_id, groove_grid) => {
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|clip| clip.id == clip_id)
                    {
                        clip.groove_grid = groove_grid;
                    }
                }
                engine.send(EngineCommand::SetNoteClipGrooveGrid {
                    track_id,
                    clip_id,
                    groove_grid,
                });
                action.status = Some(match groove_grid {
                    GrooveGrid::Off => "Clip Swing disabled".to_string(),
                    _ => format!("Clip Swing follows Track on {}", groove_grid.label()),
                });
            }
            PianoRollMsg::SetNoteClipLoopRegion {
                track_id,
                clip_id,
                loop_start_beats,
                loop_end_beats,
            } => {
                clip_markers::set_loop_region(
                    tracks,
                    engine,
                    track_id,
                    clip_id,
                    loop_start_beats,
                    loop_end_beats,
                );
            }
            PianoRollMsg::SetNoteClipStartMarker {
                track_id,
                clip_id,
                start_marker_beats,
            } => {
                clip_markers::set_start(tracks, engine, track_id, clip_id, start_marker_beats);
            }
            PianoRollMsg::AddNoteClipToTrack(track_id) => {
                let clip_id = ClipId::new();
                let duration_beats = 16.0;
                let track = tracks.ensure(track_id);
                // After the lane's last Clip, never on top of one.
                let position_beats = track.note_clips.iter().fold(0.0_f64, |end, clip| {
                    end.max(clip.position_beats + clip.duration_beats)
                });
                track.note_clips.push(UiNoteClip {
                    muted: false,
                    id: clip_id,
                    name: format!("Pattern {}", track.note_clips.len() + 1),
                    position_beats,
                    duration_beats,
                    notes: Vec::new(),
                    selected_notes: HashSet::new(),
                    start_marker_beats: 0.0,
                    loop_enabled: true,
                    loop_start_beats: 0.0,
                    loop_end_beats: duration_beats,
                    groove_grid: foniq_core::perform::GrooveGrid::Off,
                    scale: None,
                    color_index: None,
                });
                engine.send(EngineCommand::AddNoteClip {
                    track_id,
                    insertion: foniq_engine::clip_insertion::PreparedNoteClipInsertion::new(
                        clip_id,
                        position_beats,
                        duration_beats,
                        0.0,
                        true,
                        0.0,
                        duration_beats,
                        foniq_core::perform::GrooveGrid::Off,
                    ),
                });
                // Auto-select the new note clip for piano roll editing
                action.select_note_clip = Some((track_id, clip_id));
                action.status = Some("Added note clip".to_string());
            }
            PianoRollMsg::SelectNoteClip(track_id, clip_id) => {
                action.select_note_clip = Some((track_id, clip_id));
                action.select_track = Some(track_id);
            }
            PianoRollMsg::AddNote {
                track_id,
                clip_id,
                pitch,
                start_beat,
                duration_beats,
            } => self.add_notes(
                tracks,
                engine,
                (track_id, clip_id),
                (pitch, 100),
                (start_beat, duration_beats),
                ctx.project_key,
            ),
            PianoRollMsg::SetSelectedNotePlay {
                track_id,
                clip_id,
                chance,
                repeats,
            } => {
                let selected: Vec<(usize, ())> = find_note_clip_mut(tracks, track_id, clip_id)
                    .map(|clip| clip.selected_notes.iter().map(|&i| (i, ())).collect())
                    .unwrap_or_default();
                edit_notes(tracks, engine, track_id, clip_id, selected, |note, ()| {
                    note.play = changed_play(note.play, chance, repeats);
                });
            }
            PianoRollMsg::ToggleStepInput(track_id, clip_id) => {
                self.toggle_step_input(track_id, clip_id);
                action.status = Some(if self.step.is_some() {
                    "Step input: play notes, arrows move, Backspace deletes".to_string()
                } else {
                    "Step input off".to_string()
                });
            }
            PianoRollMsg::StepNoteOn {
                pitch, velocity, ..
            } => self.step_note_on(tracks, engine, pitch, velocity, ctx),
            PianoRollMsg::StepNoteOff { pitch, .. } => self.step_note_off(tracks, pitch, ctx),
            PianoRollMsg::StepMove { forward } => self.step_move(tracks, forward, ctx),
            PianoRollMsg::StepDelete => self.step_delete(tracks, engine, ctx),
            PianoRollMsg::SetScale(track_id, clip_id, scale) => {
                if let Some(clip) = find_track_mut(tracks, track_id)
                    .and_then(|track| track.note_clips.iter_mut().find(|c| c.id == clip_id))
                {
                    clip.scale = scale;
                }
            }
            PianoRollMsg::ToggleScaleSnap => self.snap_to_scale = !self.snap_to_scale,
            PianoRollMsg::SetChord(chord) => self.chord = chord,
            PianoRollMsg::RemoveNote(track_id, clip_id, note_index) => {
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        if note_index < clip.notes.len() {
                            clip.notes.remove(note_index);
                            // Re-index: remove deleted index, shift down any higher indices
                            clip.selected_notes.remove(&note_index);
                            clip.selected_notes = clip
                                .selected_notes
                                .iter()
                                .map(|&i| if i > note_index { i - 1 } else { i })
                                .collect();
                        }
                    }
                }
                engine.send(EngineCommand::RemoveNote {
                    track_id,
                    clip_id,
                    note_index,
                });
            }
            PianoRollMsg::EditNote(track_id, clip_id, note_index, mut new_note) => {
                // A note moved to another pitch lands on the scale.
                if let Some(clip) = find_track(tracks, track_id)
                    .and_then(|track| track.note_clips.iter().find(|c| c.id == clip_id))
                {
                    let moved = clip
                        .notes
                        .get(note_index)
                        .is_some_and(|note| note.pitch != new_note.pitch);
                    let scale = clip.scale.or(ctx.project_key);
                    if let Some(scale) = scale.filter(|_| self.snap_to_scale && moved) {
                        new_note.pitch = scale.snap(new_note.pitch);
                    }
                }
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        if note_index < clip.notes.len() {
                            clip.notes[note_index] = new_note;
                        }
                    }
                }
                engine.send(EngineCommand::EditNote {
                    track_id,
                    clip_id,
                    note_index,
                    note: new_note,
                });
            }
            PianoRollMsg::ShowLane(lane) => self.lane = lane,
            // From the height on screen: a short panel shows less than the
            // one kept, and the edge must follow the pointer at once.
            PianoRollMsg::BeginLaneResize { y, height } => self.lane_resize = Some((y, height)),
            PianoRollMsg::SetNoteLaneValues {
                track_id,
                clip_id,
                lane,
                values,
            } => edit_notes(tracks, engine, track_id, clip_id, values, |note, value| {
                note.play = lane.with_value(note.play, value)
            }),
            PianoRollMsg::SetNoteVelocities {
                track_id,
                clip_id,
                velocities,
            } => edit_notes(
                tracks,
                engine,
                track_id,
                clip_id,
                velocities,
                |note, velocity| {
                    note.velocity = velocity.clamp(1, 127);
                },
            ),
            PianoRollMsg::SetNoteDurations {
                track_id,
                clip_id,
                durations,
            } => edit_notes(
                tracks,
                engine,
                track_id,
                clip_id,
                durations,
                |note, duration| {
                    note.duration_beats = duration;
                },
            ),
            PianoRollMsg::SelectNote(track_id, clip_id, note_index, shift_held) => {
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        match note_index {
                            Some(idx) => {
                                if shift_held {
                                    // Toggle note in/out of selection
                                    if !clip.selected_notes.remove(&idx) {
                                        clip.selected_notes.insert(idx);
                                    }
                                } else {
                                    // Clear all, select only this note
                                    clip.selected_notes.clear();
                                    clip.selected_notes.insert(idx);
                                }
                            }
                            None => {
                                clip.selected_notes.clear();
                            }
                        }
                    }
                }
            }
            PianoRollMsg::SelectAllNotes(track_id, clip_id) => {
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        clip.selected_notes = (0..clip.notes.len()).collect();
                    }
                }
            }
            PianoRollMsg::SelectNotesInRegion {
                track_id,
                clip_id,
                start_beat,
                end_beat,
                low_pitch,
                high_pitch,
                additive,
            } => {
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        if !additive {
                            clip.selected_notes.clear();
                        }
                        for (index, note) in clip.notes.iter().enumerate() {
                            // Overlap, not containment: a note only clipped
                            // by the edge of the box still reads as caught.
                            let overlaps_time = note.start_beat < end_beat
                                && note.start_beat + note.duration_beats > start_beat;
                            if overlaps_time && (low_pitch..=high_pitch).contains(&note.pitch) {
                                clip.selected_notes.insert(index);
                            }
                        }
                    }
                }
            }
            PianoRollMsg::RemoveSelectedNotes(track_id, clip_id) => {
                // Collect indices to remove in reverse order
                let indices_to_remove: Vec<usize> =
                    if let Some(track) = find_track(tracks, track_id) {
                        if let Some(clip) = track.note_clips.iter().find(|c| c.id == clip_id) {
                            let mut indices: Vec<usize> = clip
                                .selected_notes
                                .iter()
                                .copied()
                                .filter(|&i| i < clip.notes.len())
                                .collect();
                            indices.sort_unstable_by(|a, b| b.cmp(a));
                            indices
                        } else {
                            Vec::new()
                        }
                    } else {
                        Vec::new()
                    };

                // Remove from engine in reverse order (indices stay valid)
                for &idx in &indices_to_remove {
                    engine.send(EngineCommand::RemoveNote {
                        track_id,
                        clip_id,
                        note_index: idx,
                    });
                }

                // Remove from UI state
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        for &idx in &indices_to_remove {
                            if idx < clip.notes.len() {
                                clip.notes.remove(idx);
                            }
                        }
                        clip.selected_notes.clear();
                    }
                }
            }
            PianoRollMsg::NudgeSelectedNotes {
                track_id,
                clip_id,
                delta_beats,
                delta_semitones,
            } => {
                let mut updates: Vec<(usize, MidiNote)> = Vec::new();
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        let indices: Vec<usize> = clip
                            .selected_notes
                            .iter()
                            .copied()
                            .filter(|&i| i < clip.notes.len())
                            .collect();
                        // In scale mode the arrows step through the scale's
                        // degrees; octaves stay octaves.
                        let scale = clip.scale.or(ctx.project_key).filter(|_| {
                            self.snap_to_scale && delta_semitones.unsigned_abs() % 12 != 0
                        });
                        // The selection moves as one block: it stops at the
                        // clip's start and at the ends of the keyboard
                        // instead of folding onto itself.
                        let earliest = indices
                            .iter()
                            .map(|&i| clip.notes[i].start_beat)
                            .fold(f64::INFINITY, f64::min);
                        let delta_beats = delta_beats.max(-earliest.max(0.0));
                        let fits = indices.iter().all(|&i| {
                            let moved = clip.notes[i].pitch as i16 + delta_semitones as i16;
                            (0..=127).contains(&moved)
                        });
                        for &idx in &indices {
                            let note = &mut clip.notes[idx];
                            note.start_beat = (note.start_beat + delta_beats).max(0.0);
                            note.pitch = match scale {
                                Some(scale) => scale.shift(note.pitch, delta_semitones.into()),
                                None if fits => (note.pitch as i16 + delta_semitones as i16) as u8,
                                None => note.pitch,
                            };
                            updates.push((idx, *note));
                        }
                    }
                }
                for (idx, note) in updates {
                    engine.send(EngineCommand::EditNote {
                        track_id,
                        clip_id,
                        note_index: idx,
                        note,
                    });
                }
            }
            PianoRollMsg::MoveNotesAbsolute {
                track_id,
                clip_id,
                moves,
            } => {
                let mut updates: Vec<(usize, MidiNote)> = Vec::new();
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        let scale = clip
                            .scale
                            .or(ctx.project_key)
                            .filter(|_| self.snap_to_scale);
                        for &(idx, new_beat, new_pitch) in &moves {
                            if idx < clip.notes.len() {
                                let new_pitch = match scale {
                                    Some(scale) if clip.notes[idx].pitch != new_pitch => {
                                        scale.snap(new_pitch)
                                    }
                                    _ => new_pitch,
                                };
                                clip.notes[idx].start_beat = new_beat;
                                clip.notes[idx].pitch = new_pitch;
                                updates.push((idx, clip.notes[idx]));
                            }
                        }
                    }
                }
                for (idx, note) in updates {
                    engine.send(EngineCommand::EditNote {
                        track_id,
                        clip_id,
                        note_index: idx,
                        note,
                    });
                }
            }
            PianoRollMsg::DuplicateNotes {
                track_id,
                clip_id,
                source_indices,
            } => {
                let mut added: Vec<MidiNote> = Vec::new();
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        let mut copies = Vec::new();
                        for &idx in &source_indices {
                            if let Some(note) = clip.notes.get(idx) {
                                copies.push(*note);
                            }
                        }
                        let first_new = clip.notes.len();
                        clip.notes.extend_from_slice(&copies);
                        clip.selected_notes = (first_new..clip.notes.len()).collect();
                        added = copies;
                    }
                }
                for note in added {
                    engine.send(EngineCommand::AddNote {
                        track_id,
                        clip_id,
                        insertion: foniq_engine::clip_insertion::PreparedNoteInsertion::new(note),
                    });
                }
                action.status = Some("Duplicated notes".to_string());
            }
            PianoRollMsg::DuplicateSelectedNotes { track_id, clip_id } => {
                let source_indices: Vec<usize> = if let Some(track) = find_track(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter().find(|c| c.id == clip_id) {
                        let mut indices: Vec<usize> = clip
                            .selected_notes
                            .iter()
                            .copied()
                            .filter(|&i| i < clip.notes.len())
                            .collect();
                        indices.sort_unstable();
                        indices
                    } else {
                        Vec::new()
                    }
                } else {
                    Vec::new()
                };
                if source_indices.is_empty() {
                    action.status = Some("No notes selected".to_string());
                    return action;
                }
                return self.update(
                    PianoRollMsg::DuplicateNotes {
                        track_id,
                        clip_id,
                        source_indices,
                    },
                    engine,
                    editor,
                    ctx,
                );
            }
            PianoRollMsg::DoubleNoteClip(track_id, clip_id) => {
                let mut sync_data = None;
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        let orig_dur = clip.duration_beats;
                        if clip.notes.len() > MOST_DOUBLED_NOTES / 2
                            || orig_dur * 2.0 > NOTE_CONTENT_END_BEATS
                        {
                            action.status = Some("The clip is too long to double".to_string());
                            return action;
                        }
                        // Notes hidden past the end, as a halved Clip keeps
                        // them, would play on top of the copies: the copies
                        // take their place.
                        let from_its_start = clip.start_marker_beats == 0.0
                            && (!clip.loop_enabled
                                || (clip.loop_start_beats == 0.0
                                    && clip.loop_end_beats >= orig_dur - 1e-9));
                        if from_its_start {
                            let before = clip.notes.len();
                            clip.notes
                                .retain(|n| !(orig_dur..orig_dur * 2.0).contains(&n.start_beat));
                            if clip.notes.len() != before {
                                clip.selected_notes.clear();
                            }
                        }
                        let cloned_notes: Vec<MidiNote> = clip
                            .notes
                            .iter()
                            .filter(|n| !from_its_start || n.start_beat < orig_dur)
                            .map(|n| MidiNote {
                                start_beat: n.start_beat + orig_dur,
                                ..*n
                            })
                            .collect();
                        // A note held past the end stops where its copy
                        // begins.
                        for note in &mut clip.notes {
                            for copy in &cloned_notes {
                                if copy.pitch == note.pitch
                                    && copy.start_beat > note.start_beat
                                    && copy.start_beat < note.start_beat + note.duration_beats
                                {
                                    note.duration_beats = copy.start_beat - note.start_beat;
                                }
                            }
                        }
                        clip.notes.extend_from_slice(&cloned_notes);
                        let was_full_clip_loop = clip.loop_enabled
                            && clip.loop_start_beats == clip.start_marker_beats
                            && (clip.loop_end_beats - clip.duration_beats).abs() < 1e-9;
                        clip.duration_beats *= 2.0;
                        if was_full_clip_loop {
                            clip.loop_end_beats = clip.duration_beats;
                        }
                        sync_data = Some(clip.clone());
                    }
                }
                if let Some(clip) = sync_data {
                    engine.send(EngineCommand::RemoveNoteClip(track_id, clip_id));
                    engine.send(clip.add_command(track_id));
                    action.status = Some("Doubled clip length".to_string());
                }
            }
            PianoRollMsg::CropNoteClip(track_id, clip_id) => {
                let mut sync_data = None;
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        // What the clip plays: the loop written out, nothing
                        // hidden before its start or past its end.
                        let played = crate::domains::arrangement::visible_notes(
                            clip,
                            0.0,
                            clip.duration_beats,
                        );
                        if !played.is_empty() {
                            let min_beat = played
                                .iter()
                                .map(|n| n.start_beat)
                                .fold(f64::INFINITY, f64::min);
                            let max_beat = played
                                .iter()
                                .map(|n| n.start_beat + n.duration_beats)
                                .fold(f64::NEG_INFINITY, f64::max);

                            // Shift notes so first note starts at 0
                            clip.notes = played;
                            for note in &mut clip.notes {
                                note.start_beat -= min_beat;
                            }
                            clip.selected_notes.clear();
                            clip.position_beats += min_beat;
                            clip.duration_beats = max_beat - min_beat;
                            clip.start_marker_beats = 0.0;
                            clip.loop_enabled = false;
                            clip.loop_start_beats = 0.0;
                            clip.loop_end_beats = 0.0;

                            sync_data = Some(clip.clone());
                        }
                    }
                }
                // Sync to engine outside the mutable borrow
                if let Some(clip) = sync_data {
                    engine.send(EngineCommand::RemoveNoteClip(track_id, clip_id));
                    engine.send(clip.add_command(track_id));
                }
                action.status = Some("Cropped clip to content".to_string());
            }
            PianoRollMsg::ScrollY(y) => {
                self.scroll_y = y;
            }
            PianoRollMsg::ResizeNoteClipDuration {
                track_id,
                clip_id,
                new_duration_beats,
            } => {
                let mut clip_end_beat = None;
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        clip.resize(new_duration_beats);
                        clip_end_beat = Some(clip.position_beats + clip.duration_beats);
                        engine.send(clip.bounds_command(track_id));
                    }
                }
                if let Some(end_beat) = clip_end_beat {
                    action.scroll_to_beat = Some(end_beat);
                }
                action.drag_resize_active = true;
            }
            PianoRollMsg::HalveNoteClip(track_id, clip_id) => {
                if let Some(clip) = find_track_mut(tracks, track_id)
                    .and_then(|track| track.note_clips.iter_mut().find(|c| c.id == clip_id))
                {
                    // Never longer than it was, however short.
                    let shortest = clip.duration_beats.min(0.25);
                    clip.resize((clip.duration_beats / 2.0).max(shortest));
                    engine.send(clip.bounds_command(track_id));
                }
                action.status = Some("Halved clip duration".to_string());
            }
            PianoRollMsg::ToggleEditMode => {
                use crate::state::PianoRollEditMode;
                self.edit_mode = match self.edit_mode {
                    PianoRollEditMode::Select => PianoRollEditMode::Draw,
                    PianoRollEditMode::Draw => PianoRollEditMode::Select,
                };
                let mode_name = match self.edit_mode {
                    PianoRollEditMode::Select => "Select",
                    PianoRollEditMode::Draw => "Draw",
                };
                action.status = Some(format!("Piano roll: {mode_name} mode"));
            }
            PianoRollMsg::QuantizeNoteClip { track_id, clip_id } => {
                quantize_note_clip(
                    tracks,
                    track_id,
                    clip_id,
                    ctx.snap_grid,
                    engine,
                    &mut action,
                );
            }
        }
        action
    }
}

#[cfg(test)]
#[path = "piano_roll_tests.rs"]
mod tests;
