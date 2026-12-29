//! Piano roll domain: note clip CRUD, note editing/selection, clip
//! loop regions, and the edit-mode toggle.
//!
//! Same shape as the devices domain: `update` receives the piano
//! roll slice, an engine handle, the shared track list, and a small
//! read-only context; cross-domain effects come back as a
//! [`PianoRollAction`] for app.rs to route.

mod clip_markers;
mod step_input;
pub mod steps;
pub use step_input::StepInput;

#[path = "piano_roll_msg.rs"]
mod msg;
use msg::changed_play;
pub use msg::PianoRollMsg;

#[path = "piano_roll_update.rs"]
mod update_parts;

#[path = "piano_roll_helpers.rs"]
mod helpers;
use helpers::*;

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

/// Read-only cross-domain facts for piano roll updates.
#[derive(Debug, Clone, Copy)]
pub struct PianoRollCtx {
    /// Current snap grid (quantize target).
    pub snap_grid: SnapGrid,
    /// The key a Clip without a scale of its own follows.
    pub project_key: Option<Scale>,
    /// The Arrange's signatures, which give a generated part its bars.
    pub meter: foniq_core::meter::MeterMap,
}

impl Default for PianoRollCtx {
    fn default() -> Self {
        Self {
            snap_grid: SnapGrid::EIGHTH,
            project_key: None,
            meter: foniq_core::meter::MeterMap::FOUR_FOUR,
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
    /// A clip grew: it takes the place of what now lies under it.
    pub grown_clip: Option<(TrackId, ClipId)>,
    /// A resize moved a clip edge near the view boundary; auto-scroll.
    pub scroll_to_beat: Option<f64>,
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
        // A note at no beat or of no length would make a file that does not load.
        if !start_beat.is_finite() || !duration_beats.is_finite() {
            return;
        }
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
            PianoRollMsg::SetStepLoopEnd {
                track_id,
                clip_id,
                loop_end_beats,
            } => {
                let outside = find_note_clip_mut(tracks, track_id, clip_id)
                    .filter(|clip| {
                        clip.start_marker_beats >= loop_end_beats
                            && loop_end_beats > clip.loop_start_beats
                    })
                    .map(|clip| (clip.loop_start_beats, clip.loop_end_beats));
                if let Some((loop_start, _)) = outside {
                    clip_markers::set_start(tracks, engine, track_id, clip_id, loop_start);
                }
                if let Some(loop_start) =
                    find_note_clip_mut(tracks, track_id, clip_id).map(|clip| clip.loop_start_beats)
                {
                    clip_markers::set_loop_region(
                        tracks,
                        engine,
                        track_id,
                        clip_id,
                        loop_start,
                        loop_end_beats,
                    );
                }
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
                    controllers: Default::default(),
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
            other => self.update_part_2(other, tracks, engine, ctx, &mut action),
        }
        action
    }
}

#[cfg(test)]
#[path = "piano_roll_tests.rs"]
mod tests;
