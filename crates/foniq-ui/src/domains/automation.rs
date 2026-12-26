//! Automation domain: lane and point editing.
//!
//! Lanes live in Arrange Timeline Content and mirror to the
//! engine as whole-lane upserts: every edit clones the lane's points
//! into a [`EngineCommand::SetAutomationLane`], so the allocation
//! happens here on the UI thread and the audio thread only swaps
//! vectors.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};
use foniq_core::id::{LaneId, TrackId};
use foniq_engine::commands::EngineCommand;

use super::EngineHandle;
use crate::state::{ProjectTrack, ProjectTracksState, TimelineEditorState};

/// Messages the automation domain handles.
#[derive(Debug, Clone)]
pub enum AutomationMsg {
    /// Show/hide the lane strip under a track (view-only).
    ToggleTrackLanes(TrackId),
    AddLane {
        track_id: TrackId,
        target: AutomationTarget,
    },
    /// The Master's tempo lane, starting at the project tempo.
    AddTempoLane {
        bpm: f64,
    },
    RemoveLane {
        track_id: TrackId,
        lane_id: LaneId,
    },
    AddPoint {
        track_id: TrackId,
        lane_id: LaneId,
        beat: f64,
        value: f32,
    },
    /// Move an existing point (drag release). The point keeps beat
    /// order, so its index may change; selection follows it.
    MovePoint {
        track_id: TrackId,
        lane_id: LaneId,
        index: usize,
        beat: f64,
        value: f32,
    },
    RemovePoint {
        track_id: TrackId,
        lane_id: LaneId,
        index: usize,
    },
    SelectPoint {
        track_id: TrackId,
        lane_id: LaneId,
        index: Option<usize>,
    },
    /// Delete-key routing (higher priority than clip deletion when a
    /// point is selected).
    DeleteSelectedPoint,
    /// Set the curve of the segment leaving point `index` (drag
    /// release of an alt-drag; -1..1, 0 = linear).
    SetCurve {
        track_id: TrackId,
        lane_id: LaneId,
        index: usize,
        curve: f32,
    },
    /// Remove every point in a beat range (ctrl-drag erase).
    RemovePointsInRange {
        track_id: TrackId,
        lane_id: LaneId,
        start_beat: f64,
        end_beat: f64,
    },
    OpenLanePicker(TrackId),
    LanePickerQuery(String),
    CloseLanePicker,
    /// Return an overridden parameter to lane control (view/runtime only).
    ReenableAutomation {
        track_id: TrackId,
        target: AutomationTarget,
    },
    /// Return every overridden parameter to its lane (view/runtime only).
    ReenableAll,
    /// Live preview while the lane's bottom edge is dragged (view-only).
    PreviewLaneHeight {
        lane_id: LaneId,
        height: f32,
    },
    /// Commit a lane-height drag; persisted in ui.json, not the project.
    SetLaneHeight {
        lane_id: LaneId,
        height: f32,
    },
    /// The Clip last pressed on a lane's bar: what Command+D duplicates.
    PickClip {
        track_id: TrackId,
        lane_id: LaneId,
        index: usize,
    },
    /// Duplicates the Clip last pressed (Command+D).
    DuplicatePickedClip,
    /// Removes the Clip last pressed on its bar.
    DeletePickedClip,
    /// A copy of a lane's Clip, at the same place on the lane of the same
    /// target of another track (made when it has none).
    CopyClipToTrack {
        track_id: TrackId,
        lane_id: LaneId,
        index: usize,
        to_track: TrackId,
    },
    /// An edit of a lane's automation Clips.
    Clip {
        track_id: TrackId,
        lane_id: LaneId,
        edit: ClipEdit,
    },
    /// Pressed on the bottom edge of a lane's header, the pointer `y` down
    /// the window.
    BeginLaneResize {
        lane_id: LaneId,
        y: f32,
    },
    /// Toggle pencil (freehand multi-point draw) mode on a lane.
    TogglePencil {
        lane_id: LaneId,
    },
    /// One pencil stroke: insert every point in beat order, one engine sync.
    PencilDraw {
        track_id: TrackId,
        lane_id: LaneId,
        points: Vec<(f64, f32)>,
    },
    /// What the pencil draws, chosen on the lane, whose pencil comes on.
    SetDrawShape {
        lane_id: LaneId,
        shape: DrawShape,
    },
    /// One line or wave: it takes the place of the points it covers.
    ShapeDraw {
        track_id: TrackId,
        lane_id: LaneId,
        points: Vec<(f64, f32)>,
    },
}

/// What can be done to a lane's automation Clips.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ClipEdit {
    Make {
        start_beat: f64,
        end_beat: f64,
    },
    Move {
        index: usize,
        start_beat: f64,
        copy: bool,
    },
    Resize {
        index: usize,
        length_beats: f64,
    },
    Delete {
        index: usize,
    },
    /// A copy right after the Clip.
    Duplicate {
        index: usize,
    },
}

impl AutomationMsg {
    /// Whether this message edits the project (drives the dirty flag).
    pub fn marks_dirty(&self) -> bool {
        !matches!(
            self,
            AutomationMsg::ToggleTrackLanes(_)
                | AutomationMsg::SelectPoint { .. }
                | AutomationMsg::PickClip { .. }
                | AutomationMsg::OpenLanePicker(_)
                | AutomationMsg::LanePickerQuery(_)
                | AutomationMsg::CloseLanePicker
                | AutomationMsg::ReenableAutomation { .. }
                | AutomationMsg::ReenableAll
                | AutomationMsg::PreviewLaneHeight { .. }
                | AutomationMsg::SetLaneHeight { .. }
                | AutomationMsg::BeginLaneResize { .. }
                | AutomationMsg::TogglePencil { .. }
                | AutomationMsg::SetDrawShape { .. }
        )
    }
}

/// Cross-domain effects requested by an automation update.
#[derive(Debug, Default, PartialEq)]
pub struct AutomationAction {
    /// Status bar text.
    pub status: Option<String>,
    /// UI settings changed (lane heights), saved to ui.json.
    pub persist_settings: bool,
}

/// Lane strip height range in px: tall enough to read a curve, short
/// enough to stack several lanes under a track.
pub const LANE_HEIGHT_MIN: f32 = 28.0;
pub const LANE_HEIGHT_MAX: f32 = 240.0;

/// The lane strip's height when never resized.
pub fn lane_height_default() -> f32 {
    crate::widgets::automation_lane::LANE_HEIGHT
}

/// Automation domain slice.
#[derive(Debug, Default)]
pub struct AutomationState {
    /// Tracks whose lane strip is expanded.
    pub expanded: HashSet<TrackId>,
    /// The selected point: (track, lane, point index).
    pub selected: Option<(TrackId, LaneId, usize)>,
    /// The Clip last pressed on a bar: (track, lane, Clip index).
    pub picked_clip: Option<(TrackId, LaneId, usize)>,
    /// The open add-lane picker, with its search query.
    pub picker: Option<(TrackId, String)>,
    /// Runtime parameters whose manual control currently wins over a lane.
    pub overridden: HashSet<(TrackId, AutomationTarget)>,
    /// Per-lane strip heights in px; lanes never resized are absent.
    pub lane_heights: HashMap<LaneId, f32>,
    /// Lanes whose pencil (freehand draw) mode is on.
    pub pencil: HashSet<LaneId>,
    /// What the pencil draws on every lane.
    pub draw_shape: DrawShape,
    /// The lane being resized by its header, with where the pointer and the
    /// height were when it was taken.
    resize: Option<(LaneId, f32, f32)>,
}

fn sync_lane(engine: &mut impl EngineHandle, track_id: TrackId, lane: &AutomationLane) {
    engine.send(EngineCommand::SetAutomationLane {
        track_id,
        insertion: foniq_engine::clip_insertion::PreparedAutomationLaneInsertion::new(lane.clone()),
    });
}

impl AutomationState {
    /// The lane whose header edge is being dragged.
    pub fn resizing(&self) -> Option<LaneId> {
        self.resize.map(|(lane_id, _, _)| lane_id)
    }

    /// The height the dragged lane takes with the pointer `y` down the
    /// window.
    pub fn resize_to(&self, y: f32) -> Option<AutomationMsg> {
        self.resize
            .map(|(lane_id, from, height)| AutomationMsg::PreviewLaneHeight {
                lane_id,
                height: height + y - from,
            })
    }

    /// Lets the dragged lane go, keeping the height it has.
    pub fn end_resize(&mut self) -> Option<AutomationMsg> {
        let (lane_id, _, _) = self.resize.take()?;
        Some(AutomationMsg::SetLaneHeight {
            lane_id,
            height: self.lane_height(lane_id),
        })
    }

    /// The strip height a lane draws at: its resized height or the default.
    pub fn lane_height(&self, lane_id: LaneId) -> f32 {
        self.lane_heights
            .get(&lane_id)
            .copied()
            .unwrap_or_else(lane_height_default)
    }

    /// Whether the lane's pencil (freehand draw) mode is on.
    pub fn pencil_active(&self, lane_id: LaneId) -> bool {
        self.pencil.contains(&lane_id)
    }

    /// The lane heights ui.json keeps.
    pub fn saved_lane_heights(&self) -> Vec<(LaneId, f32)> {
        let mut saved: Vec<(LaneId, f32)> =
            self.lane_heights.iter().map(|(k, v)| (*k, *v)).collect();
        saved.sort_by_key(|(id, _)| id.raw());
        saved
    }

    /// Lane heights read back from ui.json.
    pub fn set_saved_lane_heights(&mut self, saved: Vec<(LaneId, f32)>) {
        self.lane_heights = saved
            .into_iter()
            .map(|(id, h)| (id, h.clamp(LANE_HEIGHT_MIN, LANE_HEIGHT_MAX)))
            .collect();
    }

    pub fn set_override(&mut self, track_id: TrackId, target: AutomationTarget, overridden: bool) {
        if overridden {
            self.overridden.insert((track_id, target));
        } else {
            self.overridden.remove(&(track_id, target));
        }
    }

    /// What the lane driving `target` says at `beat`, from 0 to 1; `None`
    /// without a lane, or when its control was taken back by hand.
    pub fn driven_value(
        &self,
        track_id: TrackId,
        target: AutomationTarget,
        lanes: &[AutomationLane],
        beat: f64,
    ) -> Option<f32> {
        lanes
            .iter()
            .find(|lane| lane.target == target)
            .filter(|_| !self.is_overridden(track_id, target))
            .and_then(|lane| lane.value_at(beat))
            .map(|value| value.clamp(0.0, 1.0))
    }

    /// The channel gain heard at `beat`: its lane's, or the fader's.
    pub fn heard_gain(&self, track: &ProjectTrack, lanes: &[AutomationLane], beat: f64) -> f32 {
        // A gain lane spans 0 to 2.
        self.driven_value(track.id, AutomationTarget::TrackGain, lanes, beat)
            .map_or(track.gain, |value| value * 2.0)
    }

    pub fn is_overridden(&self, track_id: TrackId, target: AutomationTarget) -> bool {
        self.overridden.contains(&(track_id, target))
    }
}

mod shapes;
pub use shapes::{shape_points, DrawShape};
mod targets;
mod update_msg;
pub use targets::*;

#[cfg(test)]
mod tests;
