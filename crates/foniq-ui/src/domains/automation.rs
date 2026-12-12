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

/// The automation target a device control (instrument or effect slot)
/// automates, resolving plugin devices to `PluginParam`. `None` when the
/// slot cannot be automated (drum pads).
pub fn automation_target_for(
    slot: &crate::domains::device_params::DeviceSlot,
    param_index: usize,
    track: &ProjectTrack,
) -> Option<AutomationTarget> {
    use crate::domains::device_params::DeviceSlot;
    match slot {
        DeviceSlot::Effect(effect_id) => {
            let effect = track.effects.iter().find(|e| e.id == *effect_id)?;
            if effect.plugin_ref.is_some() || effect.plugin_name.is_some() {
                Some(AutomationTarget::PluginParam {
                    effect_id: Some(*effect_id),
                    param_id: param_index as u32,
                })
            } else {
                Some(AutomationTarget::EffectParam {
                    effect_id: *effect_id,
                    param_index,
                })
            }
        }
        DeviceSlot::Instrument => {
            if track.plugin_instrument_ref.is_some() || track.plugin_instrument_name.is_some() {
                Some(AutomationTarget::PluginParam {
                    effect_id: None,
                    param_id: param_index as u32,
                })
            } else {
                Some(AutomationTarget::InstrumentParam { param_index })
            }
        }
        DeviceSlot::DrumPad(_) => None,
    }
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
    /// The lane being resized by its header, with where the pointer and the
    /// height were when it was taken.
    resize: Option<(LaneId, f32, f32)>,
}

/// Whether a lane of this target does the same on any track.
pub fn copies_between_tracks(target: AutomationTarget) -> bool {
    matches!(
        target,
        AutomationTarget::TrackGain
            | AutomationTarget::TrackPan
            | AutomationTarget::TrackMute
            | AutomationTarget::TrackSwingOffset
            | AutomationTarget::Send { .. }
    )
}

fn sync_lane(engine: &mut impl EngineHandle, track_id: TrackId, lane: &AutomationLane) {
    engine.send(EngineCommand::SetAutomationLane {
        track_id,
        insertion: foniq_engine::clip_insertion::PreparedAutomationLaneInsertion::new(lane.clone()),
    });
}

/// The target's CURRENT (un-automated) value, normalized 0..1.
/// This seeds new lanes and draws the reference line. Track gain's
/// native range is 0..2 (see the arrangement domain clamp).
pub fn normalized_target_value(target: &AutomationTarget, track: &ProjectTrack) -> Option<f32> {
    match target {
        AutomationTarget::TrackGain => Some((track.gain / 2.0).clamp(0.0, 1.0)),
        AutomationTarget::TrackPan => Some(track.pan.clamp(0.0, 1.0)),
        AutomationTarget::TrackMute => Some(if track.mute { 1.0 } else { 0.0 }),
        AutomationTarget::TrackSwingOffset => Some(
            track
                .swing_offset
                .unwrap_or_default()
                .normalized()
                .clamp(0.0, 1.0),
        ),
        AutomationTarget::EffectParam {
            effect_id,
            param_index,
        } => {
            let effect = track.effects.iter().find(|e| e.id == *effect_id)?;
            let d = effect.descriptors.get(*param_index)?;
            let v = effect
                .params
                .get(*param_index)
                .copied()
                .unwrap_or(d.default);
            Some(((v - d.min) / (d.max - d.min).max(f32::EPSILON)).clamp(0.0, 1.0))
        }
        AutomationTarget::InstrumentParam { param_index } => {
            if !track.plugin_instrument_descriptors.is_empty() {
                let d = track.plugin_instrument_descriptors.get(*param_index)?;
                // Plugin values are not mirrored UI-side; use the default.
                Some(((d.default - d.min) / (d.max - d.min).max(f32::EPSILON)).clamp(0.0, 1.0))
            } else {
                let kind = track.instrument_kind?;
                let d = foniq_instruments::descriptors_for(kind).get(*param_index)?;
                let v = track
                    .instrument_params
                    .get(*param_index)
                    .copied()
                    .unwrap_or(d.default);
                Some(((v - d.min) / (d.max - d.min).max(f32::EPSILON)).clamp(0.0, 1.0))
            }
        }
        // The project tempo belongs to the transport: see `AddTempoLane`.
        AutomationTarget::PluginParam { .. } | AutomationTarget::Tempo => None,
        AutomationTarget::Send { bus_id } => Some(
            track
                .sends
                .iter()
                .find(|(b, _)| b == bus_id)
                .map(|(_, amount)| *amount)
                .unwrap_or(0.0)
                .clamp(0.0, 1.0),
        ),
    }
}

/// Descriptor for send lanes: native 0..1, off by default.
pub static SEND_DESCRIPTOR: foniq_core::effect::ParamDescriptor =
    foniq_core::effect::ParamDescriptor {
        name: "Send",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        unit: "",
    };

pub static TRACK_SWING_OFFSET_DESCRIPTOR: foniq_core::effect::ParamDescriptor =
    foniq_core::effect::ParamDescriptor {
        name: "Track Swing",
        min: -25.0,
        max: 25.0,
        default: 0.0,
        unit: "%",
    };

pub static TEMPO_DESCRIPTOR: foniq_core::effect::ParamDescriptor =
    foniq_core::effect::ParamDescriptor {
        name: "Tempo",
        min: foniq_core::tempo::MIN_AUTOMATED_BPM as f32,
        max: foniq_core::tempo::MAX_AUTOMATED_BPM as f32,
        default: foniq_core::constants::DEFAULT_BPM as f32,
        unit: "BPM",
    };

/// The static descriptor behind a target, when one exists (effect
/// and instrument params). Gain/pan have implicit ranges.
pub fn target_descriptor(
    target: &AutomationTarget,
    track: &ProjectTrack,
) -> Option<&'static foniq_core::effect::ParamDescriptor> {
    match target {
        AutomationTarget::EffectParam {
            effect_id,
            param_index,
        } => track
            .effects
            .iter()
            .find(|e| e.id == *effect_id)?
            .descriptors
            .get(*param_index),
        AutomationTarget::InstrumentParam { param_index } => {
            if !track.plugin_instrument_descriptors.is_empty() {
                track.plugin_instrument_descriptors.get(*param_index)
            } else {
                foniq_instruments::descriptors_for(track.instrument_kind?).get(*param_index)
            }
        }
        AutomationTarget::Send { .. } => Some(&SEND_DESCRIPTOR),
        AutomationTarget::TrackSwingOffset => Some(&TRACK_SWING_OFFSET_DESCRIPTOR),
        AutomationTarget::Tempo => Some(&TEMPO_DESCRIPTOR),
        _ => None,
    }
}

/// Human-readable name for a lane target, for lane headers and the
/// add-lane picker.
pub fn target_label(target: &AutomationTarget, track: &ProjectTrack) -> String {
    match target {
        AutomationTarget::TrackGain => "Volume".to_string(),
        AutomationTarget::TrackPan => "Pan".to_string(),
        AutomationTarget::TrackMute => "Track Mute".to_string(),
        AutomationTarget::TrackSwingOffset => "Track Swing".to_string(),
        AutomationTarget::EffectParam {
            effect_id,
            param_index,
        } => {
            let Some(effect) = track.effects.iter().find(|e| e.id == *effect_id) else {
                return "Missing effect".to_string();
            };
            let effect_name = effect
                .plugin_name
                .clone()
                .unwrap_or_else(|| format!("{:?}", effect.effect_type));
            match effect.descriptors.get(*param_index) {
                Some(d) => format!("{effect_name}: {}", d.name),
                None => format!("{effect_name}: P{param_index}"),
            }
        }
        AutomationTarget::InstrumentParam { param_index } => {
            let (name, descriptors) = if !track.plugin_instrument_descriptors.is_empty() {
                (
                    track.plugin_instrument_name.as_deref().unwrap_or("Plugin"),
                    track.plugin_instrument_descriptors,
                )
            } else {
                (
                    "Instrument",
                    track
                        .instrument_kind
                        .map(foniq_instruments::descriptors_for)
                        .unwrap_or(&[]),
                )
            };
            match descriptors.get(*param_index) {
                Some(d) => format!("{name}: {}", d.name),
                None => format!("{name} P{param_index}"),
            }
        }
        AutomationTarget::PluginParam { .. } => "Plugin param".to_string(),
        // The bus name isn't reachable from the owning track; the
        // caller-facing label fn below adds it when buses are known.
        AutomationTarget::Send { .. } => "Send".to_string(),
        AutomationTarget::Tempo => "Tempo".to_string(),
    }
}

/// [`target_label`], with bus names resolved for send lanes.
pub fn target_label_with_buses(
    target: &AutomationTarget,
    track: &ProjectTrack,
    buses: &[ProjectTrack],
) -> String {
    if let AutomationTarget::Send { bus_id } = target {
        if let Some(bus) = buses.iter().find(|b| b.id == *bus_id) {
            return format!("Send: {}", bus.name);
        }
        return "Send: (removed bus)".to_string();
    }
    target_label(target, track)
}

impl AutomationState {
    pub fn update(
        &mut self,
        msg: AutomationMsg,
        engine: &mut impl EngineHandle,
        project_tracks: &mut ProjectTracksState,
        editor: &mut TimelineEditorState,
    ) -> AutomationAction {
        let timeline = Arc::make_mut(&mut editor.timeline);
        let mut action = AutomationAction::default();
        match msg {
            AutomationMsg::ToggleTrackLanes(track_id) => {
                if !self.expanded.remove(&track_id) {
                    self.expanded.insert(track_id);
                } else if self.selected.is_some_and(|(track, ..)| track == track_id) {
                    // Delete must not reach a point out of sight.
                    self.selected = None;
                }
            }
            AutomationMsg::AddLane { track_id, target } => {
                let Some(track) = project_tracks.find(track_id) else {
                    return action;
                };
                // A send lane needs its engine-side send entry to
                // exist before evaluation (the render path must not
                // allocate); mirror the current amount down.
                if let AutomationTarget::Send { bus_id } = target {
                    let amount = track
                        .sends
                        .iter()
                        .find(|(b, _)| *b == bus_id)
                        .map(|(_, a)| *a)
                        .unwrap_or(0.0);
                    engine.send(EngineCommand::SetSend {
                        track_id,
                        bus_id,
                        amount,
                    });
                }
                let content = timeline.ensure(track_id);
                if content.automation.iter().any(|l| l.target == target) {
                    action.status = Some("That parameter already has a lane".to_string());
                    return action;
                }
                let mut lane = AutomationLane::new(target);
                // Start where the knob already is.
                if let Some(value) = normalized_target_value(&target, track) {
                    lane.insert_point(AutomationPoint {
                        beat: 0.0,
                        value,
                        curve: 0.0,
                    });
                }
                sync_lane(engine, track_id, &lane);
                let label = target_label(&target, track);
                content.automation.push(lane);
                self.expanded.insert(track_id);
                self.picker = None;
                action.status = Some(format!("Added automation lane: {label}"));
            }
            AutomationMsg::AddTempoLane { bpm } => {
                let track_id = TrackId::MASTER;
                let content = timeline.ensure(track_id);
                if content
                    .automation
                    .iter()
                    .any(|lane| lane.target == AutomationTarget::Tempo)
                {
                    action.status = Some("That parameter already has a lane".to_string());
                    return action;
                }
                let mut lane = AutomationLane::new(AutomationTarget::Tempo);
                lane.insert_point(AutomationPoint {
                    beat: 0.0,
                    value: foniq_core::tempo::normalized_from_bpm(bpm),
                    curve: 0.0,
                });
                sync_lane(engine, track_id, &lane);
                content.automation.push(lane);
                self.expanded.insert(track_id);
                self.picker = None;
                action.status = Some("Added automation lane: Tempo".to_string());
            }
            AutomationMsg::RemoveLane { track_id, lane_id } => {
                let removed_target = timeline.get(track_id).and_then(|content| {
                    content
                        .automation
                        .iter()
                        .find(|lane| lane.id == lane_id)
                        .map(|lane| lane.target)
                });
                if let Some(content) = timeline.get_mut(track_id) {
                    content.automation.retain(|l| l.id != lane_id);
                }
                engine.send(EngineCommand::RemoveAutomationLane { track_id, lane_id });
                if let Some(target) = removed_target {
                    if self.overridden.remove(&(track_id, target)) {
                        engine.send(EngineCommand::SetAutomationOverride {
                            track_id,
                            target,
                            overridden: false,
                        });
                    }
                }
                if matches!(self.selected, Some((t, l, _)) if t == track_id && l == lane_id) {
                    self.selected = None;
                }
                action.status = Some("Removed automation lane".to_string());
            }
            AutomationMsg::AddPoint {
                track_id,
                lane_id,
                beat,
                value,
            } => {
                let Some(lane) = timeline
                    .get_mut(track_id)
                    .and_then(|content| content.automation.iter_mut().find(|l| l.id == lane_id))
                else {
                    return action;
                };
                let point = AutomationPoint {
                    beat: beat.max(0.0),
                    value: if lane.target.is_stepped() {
                        if value >= 0.5 {
                            1.0
                        } else {
                            0.0
                        }
                    } else {
                        value.clamp(0.0, 1.0)
                    },
                    curve: 0.0,
                };
                lane.insert_point(point);
                let index = lane
                    .points
                    .iter()
                    .position(|p| p.beat == point.beat)
                    .unwrap_or(0);
                lane.repeat_clips();
                let lane = lane.clone();
                sync_lane(engine, track_id, &lane);
                self.selected = Some((track_id, lane_id, index));
            }
            AutomationMsg::MovePoint {
                track_id,
                lane_id,
                index,
                beat,
                value,
            } => {
                let Some(lane) = timeline
                    .get_mut(track_id)
                    .and_then(|content| content.automation.iter_mut().find(|l| l.id == lane_id))
                else {
                    return action;
                };
                if index >= lane.points.len() {
                    return action;
                }
                let stepped = lane.target.is_stepped();
                let curve = if stepped {
                    0.0
                } else {
                    lane.points[index].curve
                };
                lane.points.remove(index);
                let point = AutomationPoint {
                    beat: beat.max(0.0),
                    value: if stepped {
                        if value >= 0.5 {
                            1.0
                        } else {
                            0.0
                        }
                    } else {
                        value.clamp(0.0, 1.0)
                    },
                    curve,
                };
                lane.insert_point(point);
                let new_index = lane
                    .points
                    .iter()
                    .position(|p| p.beat == point.beat)
                    .unwrap_or(0);
                lane.repeat_clips();
                let lane = lane.clone();
                sync_lane(engine, track_id, &lane);
                self.selected = Some((track_id, lane_id, new_index));
            }
            AutomationMsg::RemovePoint {
                track_id,
                lane_id,
                index,
            } => {
                let Some(lane) = timeline
                    .get_mut(track_id)
                    .and_then(|content| content.automation.iter_mut().find(|l| l.id == lane_id))
                else {
                    return action;
                };
                if index >= lane.points.len() {
                    return action;
                }
                // The selected point is found again by its beat: the ones
                // after the removed one move down.
                let selected = self
                    .selected
                    .filter(|&(t, l, _)| t == track_id && l == lane_id);
                let kept = selected
                    .filter(|&(_, _, i)| i != index)
                    .and_then(|(_, _, i)| lane.points.get(i))
                    .map(|point| point.beat);
                lane.points.remove(index);
                lane.repeat_clips();
                let lane = lane.clone();
                sync_lane(engine, track_id, &lane);
                if selected.is_some() {
                    self.selected = kept
                        .and_then(|beat| lane.points.iter().position(|point| point.beat == beat))
                        .map(|i| (track_id, lane_id, i));
                }
            }
            AutomationMsg::SelectPoint {
                track_id,
                lane_id,
                index,
            } => {
                self.selected = index.map(|i| (track_id, lane_id, i));
            }
            AutomationMsg::SetCurve {
                track_id,
                lane_id,
                index,
                curve,
            } => {
                let Some(lane) = timeline
                    .get_mut(track_id)
                    .and_then(|content| content.automation.iter_mut().find(|l| l.id == lane_id))
                else {
                    return action;
                };
                if index >= lane.points.len() {
                    return action;
                }
                if lane.target.is_stepped() {
                    return action;
                }
                lane.points[index].curve = curve.clamp(-1.0, 1.0);
                lane.repeat_clips();
                let lane = lane.clone();
                sync_lane(engine, track_id, &lane);
            }
            AutomationMsg::RemovePointsInRange {
                track_id,
                lane_id,
                start_beat,
                end_beat,
            } => {
                let (lo, hi) = if start_beat <= end_beat {
                    (start_beat, end_beat)
                } else {
                    (end_beat, start_beat)
                };
                let Some(lane) = timeline
                    .get_mut(track_id)
                    .and_then(|content| content.automation.iter_mut().find(|l| l.id == lane_id))
                else {
                    return action;
                };
                let before = lane.points.len();
                lane.points.retain(|p| p.beat < lo || p.beat > hi);
                if lane.points.len() != before {
                    lane.repeat_clips();
                    let lane = lane.clone();
                    sync_lane(engine, track_id, &lane);
                    if matches!(self.selected, Some((t, l, _)) if t == track_id && l == lane_id) {
                        self.selected = None;
                    }
                    action.status = Some(format!("Erased {} point(s)", before - lane.points.len()));
                }
            }
            AutomationMsg::PickClip {
                track_id,
                lane_id,
                index,
            } => {
                self.picked_clip = Some((track_id, lane_id, index));
                // Delete now means this Clip, not a point selected before.
                self.selected = None;
            }
            AutomationMsg::DuplicatePickedClip => {
                if let Some((track_id, lane_id, index)) = self.picked_clip {
                    return self.update(
                        AutomationMsg::Clip {
                            track_id,
                            lane_id,
                            edit: ClipEdit::Duplicate { index },
                        },
                        engine,
                        project_tracks,
                        editor,
                    );
                }
            }
            AutomationMsg::DeletePickedClip => {
                if let Some((track_id, lane_id, index)) = self.picked_clip {
                    return self.update(
                        AutomationMsg::Clip {
                            track_id,
                            lane_id,
                            edit: ClipEdit::Delete { index },
                        },
                        engine,
                        project_tracks,
                        editor,
                    );
                }
            }
            AutomationMsg::CopyClipToTrack {
                track_id,
                lane_id,
                index,
                to_track,
            } => {
                if track_id == to_track
                    || !project_tracks
                        .tracks
                        .iter()
                        .any(|track| track.id == to_track)
                {
                    return action;
                }
                let Some(source) = timeline
                    .get(track_id)
                    .and_then(|content| content.automation.iter().find(|l| l.id == lane_id))
                    .cloned()
                else {
                    return action;
                };
                // A parameter of one track's own device means nothing on another.
                if !copies_between_tracks(source.target) {
                    action.status = Some(
                        "Only a track's volume, pan, mute, swing or sends copy to another track"
                            .into(),
                    );
                    return action;
                }
                let Some(clip) = source.clips.get(index).copied() else {
                    return action;
                };
                // As for a new lane: the engine needs the send to move it.
                if let AutomationTarget::Send { bus_id } = source.target {
                    let amount = project_tracks
                        .find(to_track)
                        .and_then(|track| track.sends.iter().find(|(bus, _)| *bus == bus_id))
                        .map_or(0.0, |(_, amount)| *amount);
                    engine.send(EngineCommand::SetSend {
                        track_id: to_track,
                        bus_id,
                        amount,
                    });
                }
                let content = timeline.ensure(to_track);
                let position = content
                    .automation
                    .iter()
                    .position(|lane| lane.target == source.target)
                    .unwrap_or_else(|| {
                        content.automation.push(AutomationLane::new(source.target));
                        content.automation.len() - 1
                    });
                let lane = &mut content.automation[position];
                if source.copy_clip_into(index, lane, clip.start_beat) {
                    let lane = lane.clone();
                    sync_lane(engine, to_track, &lane);
                    if self.selected.is_some_and(|(t, _, _)| t == to_track) {
                        self.selected = None;
                    }
                    action.status = Some("Automation Clip copied to the track".to_string());
                }
            }
            AutomationMsg::Clip {
                track_id,
                lane_id,
                edit,
            } => {
                let Some(lane) = timeline
                    .get_mut(track_id)
                    .and_then(|content| content.automation.iter_mut().find(|l| l.id == lane_id))
                else {
                    return action;
                };
                let (changed, status) = match edit {
                    ClipEdit::Make {
                        start_beat,
                        end_beat,
                    } => (
                        lane.make_clip(start_beat, end_beat),
                        "Automation Clip made · drag its bar to move it, its end to repeat it",
                    ),
                    ClipEdit::Move {
                        index,
                        start_beat,
                        copy,
                    } => (
                        lane.move_clip(index, start_beat, copy),
                        if copy {
                            "Automation Clip copied"
                        } else {
                            "Automation Clip moved"
                        },
                    ),
                    ClipEdit::Resize {
                        index,
                        length_beats,
                    } => (
                        lane.resize_clip(index, length_beats),
                        "Automation Clip length changed",
                    ),
                    ClipEdit::Delete { index } => {
                        (lane.delete_clip(index), "Automation Clip deleted")
                    }
                    ClipEdit::Duplicate { index } => {
                        (lane.duplicate_clip(index), "Automation Clip duplicated")
                    }
                };
                if changed {
                    let lane = lane.clone();
                    sync_lane(engine, track_id, &lane);
                    // The Clips were laid out anew: an index held is stale.
                    self.picked_clip = None;
                    // The points were laid out anew.
                    if matches!(self.selected, Some((t, l, _)) if t == track_id && l == lane_id) {
                        self.selected = None;
                    }
                    action.status = Some(status.to_string());
                } else if matches!(edit, ClipEdit::Make { .. }) {
                    action.status =
                        Some("Draw some automation before making a Clip of it".to_string());
                }
            }
            AutomationMsg::OpenLanePicker(track_id) => {
                self.picker = Some((track_id, String::new()));
            }
            AutomationMsg::LanePickerQuery(query) => {
                if let Some((_, q)) = &mut self.picker {
                    *q = query;
                }
            }
            AutomationMsg::CloseLanePicker => {
                self.picker = None;
            }
            AutomationMsg::ReenableAutomation { track_id, target } => {
                self.overridden.remove(&(track_id, target));
                engine.send(EngineCommand::SetAutomationOverride {
                    track_id,
                    target,
                    overridden: false,
                });
                action.status = Some(format!(
                    "{} automation re-enabled",
                    project_tracks
                        .find(track_id)
                        .map(|track| target_label(&target, track))
                        .unwrap_or_else(|| "Parameter".to_string())
                ));
            }
            AutomationMsg::ReenableAll => {
                for (track_id, target) in self.overridden.drain() {
                    engine.send(EngineCommand::SetAutomationOverride {
                        track_id,
                        target,
                        overridden: false,
                    });
                }
                action.status = Some("All automation re-enabled".into());
            }
            AutomationMsg::PreviewLaneHeight { lane_id, height } => {
                self.lane_heights
                    .insert(lane_id, height.clamp(LANE_HEIGHT_MIN, LANE_HEIGHT_MAX));
            }
            AutomationMsg::SetLaneHeight { lane_id, height } => {
                self.lane_heights
                    .insert(lane_id, height.clamp(LANE_HEIGHT_MIN, LANE_HEIGHT_MAX));
                action.persist_settings = true;
            }
            AutomationMsg::BeginLaneResize { lane_id, y } => {
                self.resize = Some((lane_id, y, self.lane_height(lane_id)));
            }
            AutomationMsg::TogglePencil { lane_id } => {
                if !self.pencil.remove(&lane_id) {
                    self.pencil.insert(lane_id);
                }
            }
            AutomationMsg::PencilDraw {
                track_id,
                lane_id,
                points,
            } => {
                let Some(lane) = timeline
                    .get_mut(track_id)
                    .and_then(|content| content.automation.iter_mut().find(|l| l.id == lane_id))
                else {
                    return action;
                };
                if points.is_empty() {
                    return action;
                }
                let stepped = lane.target.is_stepped();
                let mut last_beat = None;
                let mut drawn = std::collections::HashSet::new();
                for (beat, value) in points {
                    // A stroke may revisit a beat; the last visit wins.
                    if last_beat == Some(beat) {
                        continue;
                    }
                    last_beat = Some(beat);
                    drawn.insert(beat.max(0.0).to_bits());
                    lane.insert_point(AutomationPoint {
                        beat: beat.max(0.0),
                        value: if stepped {
                            if value >= 0.5 {
                                1.0
                            } else {
                                0.0
                            }
                        } else {
                            value.clamp(0.0, 1.0)
                        },
                        curve: 0.0,
                    });
                }
                // What the stroke drew, not what the lane holds.
                let count = drawn.len();
                lane.repeat_clips();
                let lane = lane.clone();
                sync_lane(engine, track_id, &lane);
                if let Some(last) = lane.points.last() {
                    let index = lane
                        .points
                        .iter()
                        .position(|p| p.beat == last.beat)
                        .unwrap_or(0);
                    self.selected = Some((track_id, lane_id, index));
                }
                action.status = Some(format!(
                    "Drew {} point{}",
                    count,
                    if count == 1 { "" } else { "s" }
                ));
            }
            AutomationMsg::DeleteSelectedPoint => {
                if let Some((track_id, lane_id, index)) = self.selected.take() {
                    let Some(lane) = timeline.get_mut(track_id).and_then(|content| {
                        content
                            .automation
                            .iter_mut()
                            .find(|lane| lane.id == lane_id)
                    }) else {
                        return action;
                    };
                    if index < lane.points.len() {
                        lane.points.remove(index);
                        lane.repeat_clips();
                        let lane = lane.clone();
                        sync_lane(engine, track_id, &lane);
                    }
                }
            }
        }
        action
    }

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

#[cfg(test)]
mod tests {
    use super::super::test_support::RecordingEngine;
    use super::*;
    use foniq_core::id::EffectId;

    fn track() -> (ProjectTracksState, TimelineEditorState, TrackId) {
        let track = ProjectTrack::new(TrackId::new(), "T1".to_string(), 0);
        let track_id = track.id;
        let mut project_tracks = ProjectTracksState::default();
        project_tracks.tracks.push(track);
        let mut timeline = TimelineEditorState::default();
        timeline.ensure(track_id);
        (project_tracks, timeline, track_id)
    }

    #[test]
    fn add_lane_syncs_and_expands() {
        let mut a = AutomationState::default();
        let mut engine = RecordingEngine::default();
        let (mut tracks, mut timeline, tid) = track();
        a.update(
            AutomationMsg::AddLane {
                track_id: tid,
                target: AutomationTarget::TrackGain,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        assert_eq!(timeline.get(tid).unwrap().automation.len(), 1);
        assert!(a.expanded.contains(&tid));
        assert!(matches!(
            engine.0[0],
            EngineCommand::SetAutomationLane { .. }
        ));

        // Duplicate target refused.
        let action = a.update(
            AutomationMsg::AddLane {
                track_id: tid,
                target: AutomationTarget::TrackGain,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        assert_eq!(timeline.get(tid).unwrap().automation.len(), 1);
        assert!(action.status.unwrap().contains("already"));
    }

    #[test]
    fn removing_an_earlier_point_keeps_the_selected_one() {
        let mut a = AutomationState::default();
        let mut engine = RecordingEngine::default();
        let (mut tracks, mut timeline, tid) = track();
        a.update(
            AutomationMsg::AddLane {
                track_id: tid,
                target: AutomationTarget::TrackGain,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        let lane_id = timeline.get(tid).unwrap().automation[0].id;
        for beat in [1.0, 2.0, 3.0] {
            a.update(
                AutomationMsg::AddPoint {
                    track_id: tid,
                    lane_id,
                    beat,
                    value: 0.5,
                },
                &mut engine,
                &mut tracks,
                &mut timeline,
            );
        }
        a.update(
            AutomationMsg::SelectPoint {
                track_id: tid,
                lane_id,
                index: Some(2),
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );

        a.update(
            AutomationMsg::RemovePoint {
                track_id: tid,
                lane_id,
                index: 1,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        a.update(
            AutomationMsg::DeleteSelectedPoint,
            &mut engine,
            &mut tracks,
            &mut timeline,
        );

        let beats: Vec<f64> = timeline.get(tid).unwrap().automation[0]
            .points
            .iter()
            .map(|point| point.beat)
            .collect();
        assert_eq!(beats, [0.0, 3.0]);
    }

    #[test]
    fn point_lifecycle_add_move_delete() {
        let mut a = AutomationState::default();
        let mut engine = RecordingEngine::default();
        let (mut tracks, mut timeline, tid) = track();
        a.update(
            AutomationMsg::AddLane {
                track_id: tid,
                target: AutomationTarget::TrackGain,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        let lane_id = timeline.get(tid).unwrap().automation[0].id;

        a.update(
            AutomationMsg::AddPoint {
                track_id: tid,
                lane_id,
                beat: 8.0,
                value: 0.25,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        a.update(
            AutomationMsg::AddPoint {
                track_id: tid,
                lane_id,
                beat: 0.0,
                value: 1.0,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        let beats: Vec<f64> = timeline.get(tid).unwrap().automation[0]
            .points
            .iter()
            .map(|p| p.beat)
            .collect();
        assert_eq!(beats, vec![0.0, 8.0]);
        assert_eq!(a.selected, Some((tid, lane_id, 0)));

        // Drag point 0 past point 1: selection follows to the end.
        a.update(
            AutomationMsg::MovePoint {
                track_id: tid,
                lane_id,
                index: 0,
                beat: 16.0,
                value: 0.5,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        let beats: Vec<f64> = timeline.get(tid).unwrap().automation[0]
            .points
            .iter()
            .map(|p| p.beat)
            .collect();
        assert_eq!(beats, vec![8.0, 16.0]);
        assert_eq!(a.selected, Some((tid, lane_id, 1)));

        // Delete key removes the selected point.
        a.update(
            AutomationMsg::DeleteSelectedPoint,
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        assert_eq!(timeline.get(tid).unwrap().automation[0].points.len(), 1);
        assert_eq!(a.selected, None);
    }

    #[test]
    fn track_mute_points_are_binary_and_curve_edits_are_ignored() {
        let mut automation = AutomationState::default();
        let mut engine = RecordingEngine::default();
        let (mut tracks, mut timeline, track_id) = track();
        automation.update(
            AutomationMsg::AddLane {
                track_id,
                target: AutomationTarget::TrackMute,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        let lane_id = timeline.get(track_id).unwrap().automation[0].id;
        automation.update(
            AutomationMsg::AddPoint {
                track_id,
                lane_id,
                beat: 4.0,
                value: 0.7,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        automation.update(
            AutomationMsg::SetCurve {
                track_id,
                lane_id,
                index: 0,
                curve: 1.0,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );

        let lane = &timeline.get(track_id).unwrap().automation[0];
        assert_eq!(lane.value_at(4.0), Some(1.0));
        assert!(lane.points.iter().all(|point| point.curve == 0.0));
    }

    #[test]
    fn reenable_clears_visible_override_and_notifies_the_engine() {
        let mut automation = AutomationState::default();
        let mut engine = RecordingEngine::default();
        let (mut tracks, mut timeline, track_id) = track();
        automation.set_override(track_id, AutomationTarget::TrackMute, true);
        assert!(automation.is_overridden(track_id, AutomationTarget::TrackMute));

        automation.update(
            AutomationMsg::ReenableAutomation {
                track_id,
                target: AutomationTarget::TrackMute,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );

        assert!(!automation.is_overridden(track_id, AutomationTarget::TrackMute));
        assert!(matches!(
            engine.0.last(),
            Some(EngineCommand::SetAutomationOverride {
                track_id: event_track,
                target: AutomationTarget::TrackMute,
                overridden: false,
            }) if *event_track == track_id
        ));
    }

    #[test]
    fn remove_lane_clears_engine_and_selection() {
        let mut a = AutomationState::default();
        let mut engine = RecordingEngine::default();
        let (mut tracks, mut timeline, tid) = track();
        a.update(
            AutomationMsg::AddLane {
                track_id: tid,
                target: AutomationTarget::TrackPan,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        let lane_id = timeline.get(tid).unwrap().automation[0].id;
        a.selected = Some((tid, lane_id, 0));
        a.update(
            AutomationMsg::RemoveLane {
                track_id: tid,
                lane_id,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        assert!(timeline.get(tid).unwrap().automation.is_empty());
        assert_eq!(a.selected, None);
        assert!(matches!(
            engine.0.last(),
            Some(EngineCommand::RemoveAutomationLane { .. })
        ));
    }

    #[test]
    fn values_clamp_to_unit_range() {
        let mut a = AutomationState::default();
        let mut engine = RecordingEngine::default();
        let (mut tracks, mut timeline, tid) = track();
        a.update(
            AutomationMsg::AddLane {
                track_id: tid,
                target: AutomationTarget::TrackGain,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        let lane_id = timeline.get(tid).unwrap().automation[0].id;
        a.update(
            AutomationMsg::AddPoint {
                track_id: tid,
                lane_id,
                beat: -3.0,
                value: 7.0,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        let p = timeline.get(tid).unwrap().automation[0].points[0];
        assert_eq!(p.beat, 0.0);
        assert_eq!(p.value, 1.0);
    }

    #[test]
    fn a_repeated_clip_follows_edits_of_its_first_pass() {
        let mut a = AutomationState::default();
        let mut engine = RecordingEngine::default();
        let (mut tracks, mut timeline, tid) = track();
        let mut send = |msg, engine: &mut RecordingEngine, timeline: &mut _| {
            a.update(msg, engine, &mut tracks, timeline)
        };
        let add = AutomationMsg::AddLane {
            track_id: tid,
            target: AutomationTarget::TrackGain,
        };
        send(add, &mut engine, &mut timeline);
        let lane_id = timeline.get(tid).unwrap().automation[0].id;
        let clip = |edit| AutomationMsg::Clip {
            track_id: tid,
            lane_id,
            edit,
        };
        let make = clip(ClipEdit::Make {
            start_beat: 0.0,
            end_beat: 2.0,
        });
        send(make, &mut engine, &mut timeline);
        let longer = clip(ClipEdit::Resize {
            index: 0,
            length_beats: 6.0,
        });
        send(longer, &mut engine, &mut timeline);
        engine.0.clear();

        let point = AutomationMsg::AddPoint {
            track_id: tid,
            lane_id,
            beat: 1.0,
            value: 0.25,
        };
        send(point, &mut engine, &mut timeline);

        let lane = &timeline.get(tid).unwrap().automation[0];
        for beat in [1.0, 3.0, 5.0] {
            assert!((lane.value_at(beat).unwrap() - 0.25).abs() < 1e-3, "{beat}");
        }
        assert_eq!(engine.0.len(), 1, "one edit is one engine sync");
        assert!(clip(ClipEdit::Delete { index: 0 }).marks_dirty());
    }

    /// A lane of `target` on `tid` holding a ramp, made a Clip of 0..4.
    fn lane_with_a_clip(
        a: &mut AutomationState,
        engine: &mut RecordingEngine,
        tracks: &mut ProjectTracksState,
        timeline: &mut TimelineEditorState,
        tid: TrackId,
        target: AutomationTarget,
    ) -> LaneId {
        let mut send = |msg| a.update(msg, engine, tracks, timeline);
        send(AutomationMsg::AddLane {
            track_id: tid,
            target,
        });
        let lane_id = timeline.get(tid).unwrap().automation[0].id;
        for (beat, value) in [(0.0, 0.0), (4.0, 1.0)] {
            a.update(
                AutomationMsg::AddPoint {
                    track_id: tid,
                    lane_id,
                    beat,
                    value,
                },
                engine,
                tracks,
                timeline,
            );
        }
        a.update(
            AutomationMsg::Clip {
                track_id: tid,
                lane_id,
                edit: ClipEdit::Make {
                    start_beat: 0.0,
                    end_beat: 4.0,
                },
            },
            engine,
            tracks,
            timeline,
        );
        lane_id
    }

    #[test]
    fn the_clip_last_pressed_is_the_one_command_d_duplicates() {
        let mut a = AutomationState::default();
        let mut engine = RecordingEngine::default();
        let (mut tracks, mut timeline, tid) = track();
        let lane_id = lane_with_a_clip(
            &mut a,
            &mut engine,
            &mut tracks,
            &mut timeline,
            tid,
            AutomationTarget::TrackGain,
        );
        // Nothing pressed, nothing duplicated.
        a.update(
            AutomationMsg::DuplicatePickedClip,
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        assert_eq!(timeline.get(tid).unwrap().automation[0].clips.len(), 1);

        let pick = AutomationMsg::PickClip {
            track_id: tid,
            lane_id,
            index: 0,
        };
        assert!(!pick.marks_dirty());
        a.update(pick, &mut engine, &mut tracks, &mut timeline);
        a.update(
            AutomationMsg::DuplicatePickedClip,
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        let lane = &timeline.get(tid).unwrap().automation[0];
        assert_eq!(lane.clips.len(), 2);
        assert_eq!(lane.clips[1].start_beat, 4.0);
        // A stale index is not kept after the Clips changed.
        assert_eq!(a.picked_clip, None);
    }

    #[test]
    fn the_clip_last_pressed_is_the_one_delete_removes() {
        let mut a = AutomationState::default();
        let mut engine = RecordingEngine::default();
        let (mut tracks, mut timeline, tid) = track();
        let lane_id = lane_with_a_clip(
            &mut a,
            &mut engine,
            &mut tracks,
            &mut timeline,
            tid,
            AutomationTarget::TrackGain,
        );
        let pick = AutomationMsg::PickClip {
            track_id: tid,
            lane_id,
            index: 0,
        };
        a.update(pick, &mut engine, &mut tracks, &mut timeline);
        // Both edit the project, so both are saved and undone.
        assert!(AutomationMsg::DeletePickedClip.marks_dirty());
        assert!(AutomationMsg::DuplicatePickedClip.marks_dirty());
        a.update(
            AutomationMsg::DeletePickedClip,
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        assert!(timeline.get(tid).unwrap().automation[0].clips.is_empty());
        assert_eq!(a.picked_clip, None);
    }

    #[test]
    fn a_copied_send_clip_gives_the_other_track_its_send() {
        let mut a = AutomationState::default();
        let mut engine = RecordingEngine::default();
        let (mut tracks, mut timeline, tid) = track();
        let other = ProjectTrack::new(TrackId::new(), "T2".to_string(), 1);
        let other_id = other.id;
        tracks.tracks.push(other);
        let bus_id = TrackId::new();
        let lane_id = lane_with_a_clip(
            &mut a,
            &mut engine,
            &mut tracks,
            &mut timeline,
            tid,
            AutomationTarget::Send { bus_id },
        );
        engine.0.clear();

        a.update(
            AutomationMsg::CopyClipToTrack {
                track_id: tid,
                lane_id,
                index: 0,
                to_track: other_id,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );

        assert!(matches!(
            engine.0.first(),
            Some(EngineCommand::SetSend { track_id, .. }) if *track_id == other_id
        ));
    }

    #[test]
    fn a_clip_copies_to_the_same_lane_of_another_track_and_not_to_a_device() {
        let mut a = AutomationState::default();
        let mut engine = RecordingEngine::default();
        let (mut tracks, mut timeline, tid) = track();
        let other = ProjectTrack::new(TrackId::new(), "T2".to_string(), 1);
        let other_id = other.id;
        tracks.tracks.push(other);
        timeline.ensure(other_id);
        let lane_id = lane_with_a_clip(
            &mut a,
            &mut engine,
            &mut tracks,
            &mut timeline,
            tid,
            AutomationTarget::TrackPan,
        );
        engine.0.clear();
        let copy = |to_track| AutomationMsg::CopyClipToTrack {
            track_id: tid,
            lane_id,
            index: 0,
            to_track,
        };
        assert!(copy(other_id).marks_dirty());
        a.update(copy(other_id), &mut engine, &mut tracks, &mut timeline);

        let made = &timeline.get(other_id).unwrap().automation;
        assert_eq!(made.len(), 1, "the lane the target lacked was made");
        assert_eq!(made[0].target, AutomationTarget::TrackPan);
        assert_eq!(made[0].clips.len(), 1);
        assert!((made[0].value_at(2.0).unwrap() - 0.5).abs() < 1e-3);
        assert_eq!(engine.0.len(), 1, "one copy is one engine sync");
        // The source is as it was, and the same track or a stranger is refused.
        assert_eq!(timeline.get(tid).unwrap().automation[0].clips.len(), 1);
        engine.0.clear();
        a.update(copy(tid), &mut engine, &mut tracks, &mut timeline);
        a.update(
            copy(TrackId::new()),
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        assert!(engine.0.is_empty());

        // A parameter of a device means nothing on another track.
        let device = EffectId::new();
        let target = AutomationTarget::EffectParam {
            effect_id: device,
            param_index: 0,
        };
        assert!(!copies_between_tracks(target));
        assert!(copies_between_tracks(AutomationTarget::TrackGain));
        assert!(copies_between_tracks(AutomationTarget::Send {
            bus_id: TrackId::new()
        }));
    }

    #[test]
    fn pencil_draw_inserts_a_whole_stroke_in_beat_order_with_one_sync() {
        let mut a = AutomationState::default();
        let mut engine = RecordingEngine::default();
        let (mut tracks, mut timeline, tid) = track();
        a.update(
            AutomationMsg::AddLane {
                track_id: tid,
                target: AutomationTarget::TrackGain,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        let lane_id = timeline.get(tid).unwrap().automation[0].id;
        engine.0.clear();

        // A freehand stroke, out of order and with a revisited beat.
        let action = a.update(
            AutomationMsg::PencilDraw {
                track_id: tid,
                lane_id,
                points: vec![(8.0, 0.2), (2.0, 0.8), (4.0, 0.5), (2.0, 0.9)],
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        let lane = &timeline.get(tid).unwrap().automation[0];
        let beats: Vec<(f64, f32)> = lane.points.iter().map(|p| (p.beat, p.value)).collect();
        // The seed point at beat 0 stays first; the revisited beat keeps the
        // last value drawn.
        assert_eq!(beats, vec![(0.0, 0.5), (2.0, 0.9), (4.0, 0.5), (8.0, 0.2)]);
        assert_eq!(
            engine
                .0
                .iter()
                .filter(|c| matches!(c, EngineCommand::SetAutomationLane { .. }))
                .count(),
            1,
            "one stroke is one engine sync"
        );
        assert_eq!(a.selected, Some((tid, lane_id, 3)));
        // The stroke drew three beats (the revisited one counts once), on a
        // lane that already held its seed point.
        assert_eq!(action.status.as_deref(), Some("Drew 3 points"));
        assert!(AutomationMsg::PencilDraw {
            track_id: tid,
            lane_id,
            points: vec![]
        }
        .marks_dirty());
    }

    #[test]
    fn pencil_draw_clamps_stepped_lanes_to_zero_and_one() {
        let mut a = AutomationState::default();
        let mut engine = RecordingEngine::default();
        let (mut tracks, mut timeline, tid) = track();
        a.update(
            AutomationMsg::AddLane {
                track_id: tid,
                target: AutomationTarget::TrackMute,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        let lane_id = timeline.get(tid).unwrap().automation[0].id;
        a.update(
            AutomationMsg::PencilDraw {
                track_id: tid,
                lane_id,
                points: vec![(1.0, 0.7), (2.0, 0.2)],
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        let values: Vec<f32> = timeline.get(tid).unwrap().automation[0]
            .points
            .iter()
            .map(|p| p.value)
            .collect();
        // The unmuted seed point at beat 0, then the stroke's clamped steps.
        assert_eq!(values, vec![0.0, 1.0, 0.0]);
    }

    #[test]
    fn lane_height_drag_previews_then_commits_clamped_and_persisted() {
        let mut a = AutomationState::default();
        let mut engine = RecordingEngine::default();
        let (mut tracks, mut timeline, tid) = track();
        a.update(
            AutomationMsg::AddLane {
                track_id: tid,
                target: AutomationTarget::TrackGain,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        let lane_id = timeline.get(tid).unwrap().automation[0].id;

        assert_eq!(a.lane_height(lane_id), lane_height_default());
        let preview = a.update(
            AutomationMsg::PreviewLaneHeight {
                lane_id,
                height: 500.0,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        assert_eq!(a.lane_height(lane_id), LANE_HEIGHT_MAX);
        assert!(!preview.persist_settings, "a preview is not persisted");
        assert!(!AutomationMsg::PreviewLaneHeight {
            lane_id,
            height: 1.0
        }
        .marks_dirty());

        let commit = a.update(
            AutomationMsg::SetLaneHeight {
                lane_id,
                height: 4.0,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        assert_eq!(a.lane_height(lane_id), LANE_HEIGHT_MIN);
        assert!(commit.persist_settings);
        assert!(!AutomationMsg::SetLaneHeight {
            lane_id,
            height: 1.0
        }
        .marks_dirty());

        // Round-trips through the saved form.
        let saved = a.saved_lane_heights();
        assert_eq!(saved, vec![(lane_id, LANE_HEIGHT_MIN)]);
        let mut b = AutomationState::default();
        b.set_saved_lane_heights(saved);
        assert_eq!(b.lane_height(lane_id), LANE_HEIGHT_MIN);
    }

    #[test]
    fn pencil_mode_toggles_per_lane() {
        let mut a = AutomationState::default();
        let lane = LaneId::new();
        assert!(!a.pencil_active(lane));
        let mut engine = RecordingEngine::default();
        let (mut tracks, mut timeline, _tid) = track();
        a.update(
            AutomationMsg::TogglePencil { lane_id: lane },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        assert!(a.pencil_active(lane));
        a.update(
            AutomationMsg::TogglePencil { lane_id: lane },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
        assert!(!a.pencil_active(lane));
    }

    #[test]
    fn device_slots_resolve_to_their_automation_target() {
        use crate::domains::device_params::DeviceSlot;
        use crate::state::UiEffect;
        use foniq_core::effect::EffectType;

        let mut track = ProjectTrack::new(TrackId::new(), "T".into(), 0);
        let native_id = EffectId::new();
        track.effects.push(UiEffect {
            grid: None,
            rack: None,
            id: native_id,
            effect_type: EffectType::Gain,
            bypass: false,
            params: vec![],
            descriptors: &[],
            plugin_name: None,
            has_plugin_gui: false,
            plugin_ref: None,
            sidechains: vec![],
            inactive_sidechains: vec![],
            external_inputs: vec![],
            reconfiguration_failed: false,
            latency_samples: None,
        });
        let plugin_id = EffectId::new();
        track.effects.push(UiEffect {
            grid: None,
            rack: None,
            id: plugin_id,
            effect_type: EffectType::Gain,
            bypass: false,
            params: vec![],
            descriptors: &[],
            plugin_name: Some("Some Plug".into()),
            has_plugin_gui: false,
            plugin_ref: None,
            sidechains: vec![],
            inactive_sidechains: vec![],
            external_inputs: vec![],
            reconfiguration_failed: false,
            latency_samples: None,
        });
        track.instrument_kind = Some(foniq_core::midi::InstrumentKind::FmSynth);

        assert_eq!(
            automation_target_for(&DeviceSlot::Effect(native_id), 2, &track),
            Some(AutomationTarget::EffectParam {
                effect_id: native_id,
                param_index: 2,
            })
        );
        assert_eq!(
            automation_target_for(&DeviceSlot::Effect(plugin_id), 3, &track),
            Some(AutomationTarget::PluginParam {
                effect_id: Some(plugin_id),
                param_id: 3,
            })
        );
        assert_eq!(
            automation_target_for(&DeviceSlot::Instrument, 1, &track),
            Some(AutomationTarget::InstrumentParam { param_index: 1 })
        );
        track.plugin_instrument_name = Some("Plug Synth".into());
        assert_eq!(
            automation_target_for(&DeviceSlot::Instrument, 1, &track),
            Some(AutomationTarget::PluginParam {
                effect_id: None,
                param_id: 1,
            })
        );
        assert_eq!(
            automation_target_for(&DeviceSlot::DrumPad(0), 0, &track),
            None
        );
    }
}
