//! The handling of every [`AutomationMsg`].

use super::*;

/// How close to a drawn shape the points that fence it off are put.
const SHAPE_EDGE_BEATS: f64 = 0.001;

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
                    beat: lane.first_pass_beat(beat.max(0.0)),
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
                lane.repeat_clips();
                // Selected where it was put, in whichever pass that was.
                let index = lane
                    .points
                    .iter()
                    .position(|p| (p.beat - beat.max(0.0)).abs() < 1e-3)
                    .or_else(|| lane.points.iter().position(|p| p.beat == point.beat))
                    .unwrap_or(0);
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
                let source = lane.source_point(index).unwrap_or(index);
                // A point of a later pass moves its source by as much.
                let shift = lane.points[index].beat - lane.points[source].beat;
                let curve = if stepped {
                    0.0
                } else {
                    lane.points[source].curve
                };
                lane.points.remove(source);
                let point = AutomationPoint {
                    beat: (beat - shift).max(0.0),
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
                lane.repeat_clips();
                let new_index = lane
                    .points
                    .iter()
                    .position(|p| (p.beat - (point.beat + shift)).abs() < 1e-3)
                    .or_else(|| lane.points.iter().position(|p| p.beat == point.beat))
                    .unwrap_or(0);
                let lane = lane.clone();
                sync_lane(engine, track_id, &lane);
                self.selected = Some((track_id, lane_id, new_index));
            }
            other => self.update_part_2(other, engine, project_tracks, editor, &mut action),
        }
        action
    }

    fn update_part_2(
        &mut self,
        msg: AutomationMsg,
        engine: &mut impl EngineHandle,
        project_tracks: &mut ProjectTracksState,
        editor: &mut TimelineEditorState,
        action: &mut AutomationAction,
    ) {
        let timeline = Arc::make_mut(&mut editor.timeline);
        match msg {
            AutomationMsg::RemovePoint {
                track_id,
                lane_id,
                index,
            } => {
                let Some(lane) = timeline
                    .get_mut(track_id)
                    .and_then(|content| content.automation.iter_mut().find(|l| l.id == lane_id))
                else {
                    return;
                };
                if index >= lane.points.len() {
                    return;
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
                let source = lane.source_point(index).unwrap_or(index);
                lane.points.remove(source);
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
                    return;
                };
                if index >= lane.points.len() {
                    return;
                }
                if lane.target.is_stepped() {
                    return;
                }
                let source = lane.source_point(index).unwrap_or(index);
                lane.points[source].curve = curve.clamp(-1.0, 1.0);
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
                    return;
                };
                let removed = lane.erase(lo, hi);
                if removed > 0 {
                    lane.repeat_clips();
                    let lane = lane.clone();
                    sync_lane(engine, track_id, &lane);
                    if matches!(self.selected, Some((t, l, _)) if t == track_id && l == lane_id) {
                        self.selected = None;
                    }
                    action.status = Some(format!("Erased {removed} point(s)"));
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
                    *action = self.update(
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
                    *action = self.update(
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
                    return;
                }
                let Some(source) = timeline
                    .get(track_id)
                    .and_then(|content| content.automation.iter().find(|l| l.id == lane_id))
                    .cloned()
                else {
                    return;
                };
                let channel = |id| {
                    project_tracks
                        .find(id)
                        .or_else(|| Some(&project_tracks.master).filter(|master| master.id == id))
                };
                // A device's parameter needs the like device over there.
                let Some(target) = channel(track_id)
                    .zip(channel(to_track))
                    .and_then(|(from, to)| target_on_track(source.target, from, to))
                else {
                    action.status = Some("That track has no such device".into());
                    return;
                };
                let Some(clip) = source.clips.get(index).copied() else {
                    return;
                };
                // As for a new lane: the engine needs the send to move it.
                if let AutomationTarget::Send { bus_id } = target {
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
                    .position(|lane| lane.target == target)
                    .unwrap_or_else(|| {
                        content.automation.push(AutomationLane::new(target));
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
            other => self.update_part_3(other, engine, project_tracks, editor, action),
        }
    }

    fn update_part_3(
        &mut self,
        msg: AutomationMsg,
        engine: &mut impl EngineHandle,
        project_tracks: &mut ProjectTracksState,
        editor: &mut TimelineEditorState,
        action: &mut AutomationAction,
    ) {
        let timeline = Arc::make_mut(&mut editor.timeline);
        match msg {
            AutomationMsg::Clip {
                track_id,
                lane_id,
                edit,
            } => {
                let Some(lane) = timeline
                    .get_mut(track_id)
                    .and_then(|content| content.automation.iter_mut().find(|l| l.id == lane_id))
                else {
                    return;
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
            AutomationMsg::SetDrawShape { lane_id, shape } => {
                self.draw_shape = shape;
                self.pencil.insert(lane_id);
            }
            message @ (AutomationMsg::PencilDraw { .. } | AutomationMsg::ShapeDraw { .. }) => {
                let replaces = matches!(message, AutomationMsg::ShapeDraw { .. });
                let (AutomationMsg::PencilDraw {
                    track_id,
                    lane_id,
                    points,
                }
                | AutomationMsg::ShapeDraw {
                    track_id,
                    lane_id,
                    points,
                }) = message
                else {
                    return;
                };
                let Some(lane) = timeline
                    .get_mut(track_id)
                    .and_then(|content| content.automation.iter_mut().find(|l| l.id == lane_id))
                else {
                    return;
                };
                if points.is_empty() {
                    return;
                }
                if replaces {
                    let first = points.first().map_or(0.0, |point| point.0.max(0.0));
                    let last = points.last().map_or(0.0, |point| point.0);
                    // The curve outside the shape stays as it was: a point on
                    // each side holds what it read there.
                    let before = (first - SHAPE_EDGE_BEATS).max(0.0);
                    let anchors = [before, last + SHAPE_EDGE_BEATS]
                        .into_iter()
                        .filter(|&at| at < first || at > last)
                        .filter_map(|at| {
                            let value = lane.value_at(at)?;
                            Some(AutomationPoint {
                                beat: at,
                                value,
                                curve: 0.0,
                            })
                        })
                        .collect::<Vec<_>>();
                    lane.points
                        .retain(|point| point.beat < first || point.beat > last);
                    for anchor in anchors {
                        lane.insert_point(anchor);
                    }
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
                        return;
                    };
                    if index < lane.points.len() {
                        lane.points.remove(index);
                        lane.repeat_clips();
                        let lane = lane.clone();
                        sync_lane(engine, track_id, &lane);
                    }
                }
            }
            AutomationMsg::ToggleTrackLanes { .. }
            | AutomationMsg::AddLane { .. }
            | AutomationMsg::AddTempoLane { .. }
            | AutomationMsg::RemoveLane { .. }
            | AutomationMsg::AddPoint { .. }
            | AutomationMsg::MovePoint { .. }
            | AutomationMsg::RemovePoint { .. }
            | AutomationMsg::SelectPoint { .. }
            | AutomationMsg::SetCurve { .. }
            | AutomationMsg::RemovePointsInRange { .. }
            | AutomationMsg::PickClip { .. }
            | AutomationMsg::DuplicatePickedClip
            | AutomationMsg::DeletePickedClip
            | AutomationMsg::CopyClipToTrack { .. } => {}
        }
    }
}
