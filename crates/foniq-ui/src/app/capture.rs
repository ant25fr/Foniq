//! Application boundary for Capture timing, project transaction, and engine sync.

use iced::Task;
use std::collections::HashSet;
use std::sync::Arc;

use foniq_core::automation::AutomationTarget;
use foniq_core::id::TrackId;
use foniq_core::perform::SwingOffset;
use foniq_engine::commands::EngineCommand;

use crate::domains::arrangement::{lane_overwrite, ArrangementMsg};
use crate::domains::devices::DevicesMsg;
use crate::domains::perform::capture::CompletedCapture;
use crate::domains::perform::{CaptureAction, MaterializedCapture, PerformMsg};
use crate::domains::view::ViewMsg;
use crate::message::Message;
use crate::state::{UndoGestureId, Workspace};

use super::*;

impl App {
    pub(super) fn apply_capture_action(&mut self, action: CaptureAction) -> Task<Message> {
        match action {
            CaptureAction::Start => {
                if !self.begin_project_transaction() {
                    self.state.perform.capture.cancel();
                    self.state.status_text =
                        "Finish the current project edit before Capture".into();
                    return Task::none();
                }
                self.state.perform.capture.prepare(
                    self.state.transport.position_samples,
                    self.state.transport.sample_rate,
                    self.state.transport.bpm,
                );
                self.state.perform.capture.prepare_controlled_tracks(
                    self.state
                        .project_tracks
                        .tracks
                        .iter()
                        .map(|track| (track.id, track.mute)),
                );
                self.state.perform.clip_editor.running = true;
                self.send_command(EngineCommand::BeginClipPerformance);
                self.send_command(EngineCommand::StartPerformanceCapture);
                self.state.status_text = "Starting Capture into Arrange…".into();
            }
            CaptureAction::Stop => {
                self.end_capture_automation_gesture();
                // Transport Stop publishes the Capture boundary first, then
                // stops Clip playback in the same audio callback.
                self.send_command(capture_stop_command());
                self.state.status_text = "Stopping Capture and playback…".into();
            }
        }
        Task::none()
    }

    pub(super) fn prepare_capture_message(
        &mut self,
        undo_gesture: Option<UndoGestureId>,
        message: &Message,
    ) -> bool {
        if matches!(message, Message::View(ViewMsg::MouseReleased)) {
            self.end_capture_automation_gesture();
        }
        let Some(gesture) = undo_gesture else {
            return false;
        };
        let values = self.capture_automation_values(message);
        if values.is_empty() {
            return false;
        }
        let ended = self
            .state
            .perform
            .capture
            .begin_ui_automation_gesture(gesture);
        for (track_id, target) in ended {
            self.send_command(EngineCommand::EndAutomationGesture { track_id, target });
        }
        for value in values {
            if !self
                .state
                .perform
                .capture
                .is_controlled_track(value.track_id)
            {
                continue;
            }
            let begin = self
                .state
                .perform
                .capture
                .register_ui_automation_target(value.track_id, value.target);
            self.send_command(EngineCommand::UpdateAutomationGesture {
                track_id: value.track_id,
                target: value.target,
                normalized_value: value.normalized,
                begin,
            });
        }
        false
    }

    pub(super) fn end_capture_automation_gesture(&mut self) {
        let targets = self.state.perform.capture.end_ui_automation_gesture();
        for (track_id, target) in targets {
            self.send_command(EngineCommand::EndAutomationGesture { track_id, target });
        }
    }

    fn capture_automation_values(&self, message: &Message) -> Vec<CaptureAutomationValue> {
        match message {
            // The other selected faders follow, as the Arrangement moves them.
            Message::Arrangement(ArrangementMsg::SetTrackGain(track_id, gain)) => {
                let gain = gain.clamp(0.0, 2.0);
                let floor = foniq_core::level::db_to_amplitude(-60.0);
                self.follower_values(*track_id, AutomationTarget::TrackGain, |moved, track| {
                    let ratio = gain.max(floor) / moved.gain.max(floor);
                    let value = if track.id == moved.id {
                        gain
                    } else {
                        track.gain * ratio
                    };
                    (value / 2.0).clamp(0.0, 1.0)
                })
            }
            Message::Arrangement(ArrangementMsg::SetTrackPan(track_id, pan)) => {
                let pan = pan.clamp(0.0, 1.0);
                self.follower_values(*track_id, AutomationTarget::TrackPan, |moved, track| {
                    let value = if track.id == moved.id {
                        pan
                    } else {
                        track.pan + pan - moved.pan
                    };
                    value.clamp(0.0, 1.0)
                })
            }
            Message::Devices(DevicesMsg::SetInstrumentParam(track_id, param_index, value)) => self
                .normalize_instrument_value(*track_id, *param_index, *value)
                .into_iter()
                .collect(),
            Message::Devices(DevicesMsg::SetInstrumentParams(track_id, updates)) => updates
                .iter()
                .filter_map(|(param_index, value)| {
                    self.normalize_instrument_value(*track_id, *param_index, *value)
                })
                .collect(),
            Message::Arrangement(ArrangementMsg::SetSend {
                track_id,
                bus_id,
                amount,
            }) => {
                vec![CaptureAutomationValue {
                    track_id: *track_id,
                    target: AutomationTarget::Send { bus_id: *bus_id },
                    normalized: (*amount).clamp(0.0, 1.0),
                }]
            }
            Message::Devices(DevicesMsg::SetEffectParam(
                track_id,
                effect_id,
                param_index,
                value,
            )) => self
                .normalize_effect_value(*track_id, *effect_id, *param_index, *value)
                .into_iter()
                .collect(),
            Message::Devices(DevicesMsg::SetEffectParams(track_id, effect_id, updates)) => updates
                .iter()
                .filter_map(|(param_index, value)| {
                    self.normalize_effect_value(*track_id, *effect_id, *param_index, *value)
                })
                .collect(),
            Message::Perform(PerformMsg::SetTrackSwingOffset { track_id, value }) => {
                vec![CaptureAutomationValue {
                    track_id: *track_id,
                    target: AutomationTarget::TrackSwingOffset,
                    normalized: value.map(SwingOffset::new).unwrap_or_default().normalized(),
                }]
            }
            _ => Vec::new(),
        }
    }

    /// `value` of every channel an edit on `track_id` moves.
    fn follower_values(
        &self,
        track_id: TrackId,
        target: AutomationTarget,
        value: impl Fn(&crate::state::ProjectTrack, &crate::state::ProjectTrack) -> f32,
    ) -> Vec<CaptureAutomationValue> {
        let tracks = &self.state.project_tracks;
        let Some(moved) = tracks.find(track_id) else {
            return Vec::new();
        };
        self.state
            .arrangement
            .channel_group(track_id)
            .into_iter()
            .filter_map(|id| tracks.find(id))
            .map(|track| CaptureAutomationValue {
                track_id: track.id,
                target,
                normalized: value(moved, track),
            })
            .collect()
    }

    /// A built-in instrument's knob; a plugin reports its own moves.
    fn normalize_instrument_value(
        &self,
        track_id: TrackId,
        param_index: usize,
        value: f32,
    ) -> Option<CaptureAutomationValue> {
        let track = self.state.project_tracks.find(track_id)?;
        let device = crate::domains::device_params::DeviceParams::instrument(track)?;
        let descriptor = device.descriptors.get(param_index)?;
        let span = descriptor.max - descriptor.min;
        Some(CaptureAutomationValue {
            track_id,
            target: AutomationTarget::InstrumentParam { param_index },
            normalized: if span.abs() > f32::EPSILON {
                ((value - descriptor.min) / span).clamp(0.0, 1.0)
            } else {
                0.0
            },
        })
    }

    fn normalize_effect_value(
        &self,
        track_id: TrackId,
        effect_id: foniq_core::id::EffectId,
        param_index: usize,
        value: f32,
    ) -> Option<CaptureAutomationValue> {
        let effect = self
            .state
            .project_tracks
            .tracks
            .iter()
            .find(|track| track.id == track_id)?
            .effects
            .iter()
            .find(|effect| effect.id == effect_id)?;
        let descriptor = effect.descriptors.get(param_index)?;
        let span = descriptor.max - descriptor.min;
        Some(CaptureAutomationValue {
            track_id,
            target: AutomationTarget::EffectParam {
                effect_id,
                param_index,
            },
            normalized: if span.abs() > f32::EPSILON {
                ((value - descriptor.min) / span).clamp(0.0, 1.0)
            } else {
                0.0
            },
        })
    }

    pub(super) fn finish_performance_capture(&mut self, completed: Option<CompletedCapture>) {
        let Some(completed) = completed else {
            self.discard_project_transaction();
            self.state.status_text = "Capture stopped · no performance content recorded".into();
            return;
        };
        let mut materialized = completed.materialize();
        // A frozen track keeps its audio: the take passes it by.
        for track in &self.state.project_tracks.tracks {
            if track.frozen_clip.is_some() {
                materialized.by_track.remove(&track.id);
                materialized
                    .controlled_track_ids
                    .retain(|id| *id != track.id);
            }
        }
        if materialized.is_empty()
            && !capture_replaces_existing_content(&self.state.arrangement.timeline, &materialized)
        {
            self.discard_project_transaction();
            self.state.status_text = "Capture stopped · no performance content recorded".into();
            return;
        }
        for (track_id, muted) in &materialized.pre_capture_mutes {
            let captured_mute = materialized.by_track.get(track_id).is_some_and(|content| {
                content
                    .automation
                    .iter()
                    .any(|lane| lane.target == foniq_core::automation::AutomationTarget::TrackMute)
            });
            if captured_mute {
                if let Some(track) =
                    Arc::make_mut(&mut self.state.project_tracks).find_mut(*track_id)
                {
                    track.mute = *muted;
                }
                self.state.automation_ui.set_override(
                    *track_id,
                    foniq_core::automation::AutomationTarget::TrackMute,
                    false,
                );
            }
        }
        let meter = meter_with_capture(
            self.state.transport.meter,
            &materialized
                .signature_changes
                .iter()
                .map(|&(at, signature)| (at as f64 / materialized.samples_per_beat, signature))
                .collect::<Vec<_>>(),
            materialized.end_beat(),
        );
        if meter != self.state.transport.meter {
            self.state.transport.meter = meter;
            self.send_command(EngineCommand::SetMeterMap(meter));
        }
        let clip_count = apply_capture_to_arrangement(
            &mut self.state.arrangement.timeline,
            materialized,
            &mut self.cmd_tx,
        );
        self.push_undo_snapshot(None);
        self.mark_project_dirty();
        self.commit_project_transaction();
        self.state.view.workspace = Workspace::Arrange;
        self.state.status_text = format!("Capture committed · {clip_count} clips · one undo step");
    }
}

#[derive(Debug, Clone, Copy)]
struct CaptureAutomationValue {
    track_id: TrackId,
    target: AutomationTarget,
    normalized: f32,
}

/// The Arrange signatures once a take that played in `changes` (each from
/// its beat, in order) is written: each starts on the bar line at or after
/// its beat, and the signature Arrange had where the take ends comes back on
/// the bar after it, so what follows keeps its bars.
pub(crate) fn meter_with_capture(
    meter: foniq_core::meter::MeterMap,
    changes: &[(f64, foniq_core::meter::TimeSignature)],
    end_beat: f64,
) -> foniq_core::meter::MeterMap {
    let Some(&(first, _)) = changes.first() else {
        return meter;
    };
    let original = meter;
    let bar_at = |meter: &foniq_core::meter::MeterMap, beat: f64| {
        let position = meter.position_at(beat);
        if (beat - position.start_beat).abs() < 1e-6 {
            position.bar
        } else {
            position.bar.saturating_add(1)
        }
    };
    let mut meter = meter;
    let mut last_bar = bar_at(&meter, first);
    for &(beat, signature) in changes {
        let bar = bar_at(&meter, beat);
        if meter.signature_at_bar(bar) != signature {
            meter.set_change(bar, signature);
        }
        last_bar = bar;
    }
    let restore = original.position_at(end_beat).signature;
    let end_bar = bar_at(&meter, end_beat);
    if end_bar > last_bar && meter.signature_at_bar(end_bar) != restore {
        meter.set_change(end_bar, restore);
    }
    meter
}

fn capture_stop_command() -> EngineCommand {
    EngineCommand::Stop
}

fn capture_replaces_existing_content(
    arrange: &crate::state::ArrangementTimeline,
    captured: &MaterializedCapture,
) -> bool {
    captured.controlled_track_ids.iter().any(|track_id| {
        arrange.get(*track_id).is_some_and(|existing| {
            let overwrite = lane_overwrite(
                existing,
                (captured.start_beat(), captured.end_beat()),
                &HashSet::new(),
                captured.samples_per_beat,
            );
            !overwrite.audio.is_empty()
                || !overwrite.notes.is_empty()
                || !existing.automation.is_empty()
        })
    })
}

fn apply_capture_to_arrangement(
    arrange: &mut Arc<crate::state::ArrangementTimeline>,
    captured: MaterializedCapture,
    engine: &mut impl crate::domains::EngineHandle,
) -> usize {
    let start_beat = captured.start_beat();
    let end_beat = captured.end_beat();
    let MaterializedCapture {
        mut by_track,
        mut controlled_track_ids,
        pre_capture_mutes,
        samples_per_beat,
        ..
    } = captured;
    let mut clip_count = 0;
    let timeline = Arc::make_mut(arrange);
    for track_id in by_track.keys().copied() {
        if !controlled_track_ids.contains(&track_id) {
            controlled_track_ids.push(track_id);
        }
    }

    engine.send(EngineCommand::BeginContentRebuild);
    for track_id in controlled_track_ids {
        let mut incoming = by_track.remove(&track_id).unwrap_or_default();
        let captured_mute = incoming
            .automation
            .iter()
            .any(|lane| lane.target == foniq_core::automation::AutomationTarget::TrackMute);
        clip_count += incoming.clips.len() + incoming.note_clips.len();

        let destination = timeline.ensure(track_id);
        let overwrite = lane_overwrite(
            destination,
            (start_beat, end_beat),
            &HashSet::new(),
            samples_per_beat,
        );
        let replaced_audio: HashSet<_> = overwrite.audio.iter().map(|(id, _)| *id).collect();
        let replaced_notes: HashSet<_> = overwrite.notes.iter().map(|(id, _)| *id).collect();
        destination
            .clips
            .retain(|clip| !replaced_audio.contains(&clip.id));
        destination
            .note_clips
            .retain(|clip| !replaced_notes.contains(&clip.id));
        let kept_audio = std::mem::take(&mut destination.clips);
        let kept_notes = std::mem::take(&mut destination.note_clips);
        for &clip_id in &replaced_audio {
            engine.send(EngineCommand::RemoveClip(track_id, clip_id));
        }
        for &clip_id in &replaced_notes {
            engine.send(EngineCommand::RemoveNoteClip(track_id, clip_id));
        }
        let mut added_audio: Vec<_> = overwrite
            .audio
            .into_iter()
            .flat_map(|(_, pieces)| pieces)
            .collect();
        added_audio.append(&mut incoming.clips);
        let mut added_notes: Vec<_> = overwrite
            .notes
            .into_iter()
            .flat_map(|(_, pieces)| pieces)
            .collect();
        added_notes.append(&mut incoming.note_clips);
        replace_automation_interval(
            &mut destination.automation,
            incoming.automation,
            start_beat,
            end_beat,
        );

        let audio_lane = kept_audio.len() + added_audio.len();
        for clip in &added_audio {
            engine.send(clip.add_command_beside(track_id, audio_lane));
        }
        let note_lane = kept_notes.len() + added_notes.len();
        for clip in &added_notes {
            engine.send(clip.add_command_beside(track_id, note_lane));
        }
        destination.clips = kept_audio;
        destination.clips.append(&mut added_audio);
        destination.clips.sort_by_key(|clip| clip.position);
        destination.note_clips = kept_notes;
        destination.note_clips.append(&mut added_notes);
        destination
            .note_clips
            .sort_by(|left, right| left.position_beats.total_cmp(&right.position_beats));
        for lane in &destination.automation {
            engine.send(EngineCommand::SetAutomationLane {
                track_id,
                insertion: foniq_engine::clip_insertion::PreparedAutomationLaneInsertion::new(
                    lane.clone(),
                ),
            });
        }
        if let Some(muted) = pre_capture_mutes.get(&track_id) {
            if captured_mute {
                engine.send(EngineCommand::SetTrackMute(track_id, *muted));
                engine.send(EngineCommand::SetAutomationOverride {
                    track_id,
                    target: foniq_core::automation::AutomationTarget::TrackMute,
                    overridden: false,
                });
            }
        }
    }
    engine.send(EngineCommand::EndContentRebuild);
    clip_count
}

fn replace_automation_interval(
    existing: &mut Vec<foniq_core::automation::AutomationLane>,
    incoming: Vec<foniq_core::automation::AutomationLane>,
    start_beat: f64,
    end_beat: f64,
) {
    for lane in existing.iter_mut() {
        lane.release_clips(start_beat, end_beat);
        let start_value = lane.value_at(start_beat);
        let end_value = lane.value_at(end_beat);
        lane.points
            .retain(|point| point.beat < start_beat || point.beat > end_beat);
        if let Some(value) = start_value {
            lane.insert_point(foniq_core::automation::AutomationPoint {
                beat: start_beat,
                value,
                curve: 0.0,
            });
        }
        if let Some(value) = end_value {
            lane.insert_point(foniq_core::automation::AutomationPoint {
                beat: end_beat,
                value,
                curve: 0.0,
            });
        }
    }
    for incoming_lane in incoming {
        match existing
            .iter_mut()
            .find(|lane| lane.target == incoming_lane.target)
        {
            Some(lane) => {
                for point in incoming_lane.points {
                    lane.insert_point(point);
                }
            }
            None => existing.push(incoming_lane),
        }
    }
}

#[cfg(test)]
#[path = "capture_tests.rs"]
mod tests;

#[cfg(test)]
mod value_tests {
    use super::*;
    use foniq_core::midi::{InstrumentKind, TrackKind};

    fn app_with_two_tracks() -> (App, TrackId, TrackId) {
        let mut app = super::super::test_support::app();
        let ids = [TrackId::new(), TrackId::new()];
        for id in ids {
            let mut track = crate::state::ProjectTrack::new(id, "Keys".into(), 2);
            track.kind = TrackKind::Midi;
            track.gain = 0.5;
            Arc::make_mut(&mut app.state.project_tracks)
                .tracks
                .push(track);
        }
        (app, ids[0], ids[1])
    }

    #[test]
    fn capture_reads_an_instrument_knob() {
        let (mut app, track, _) = app_with_two_tracks();
        let _ = app.update(Message::set_track_instrument(track, InstrumentKind::Grid));
        let values = app.capture_automation_values(&Message::set_instrument_param(track, 1, 36.0));
        assert!(matches!(
            values.as_slice(),
            [value] if value.target == AutomationTarget::InstrumentParam { param_index: 1 }
                && value.normalized == 1.0
        ));
    }

    #[test]
    fn capture_reads_the_faders_that_follow_the_one_moved() {
        let (mut app, first, second) = app_with_two_tracks();
        app.state.arrangement.selected_channels = vec![first, second];
        let moved = Message::Arrangement(ArrangementMsg::SetTrackGain(first, 1.0));
        let values = app.capture_automation_values(&moved);
        let read: Vec<_> = values.iter().map(|v| (v.track_id, v.normalized)).collect();
        assert_eq!(read, vec![(first, 0.5), (second, 0.5)]);
    }

    #[test]
    fn choosing_a_track_forgets_the_automation_clip_pressed() {
        let (mut app, first, _) = app_with_two_tracks();
        app.state.automation_ui.picked_clip = Some((first, foniq_core::id::LaneId::new(), 0));
        let _ = app.update(Message::Arrangement(ArrangementMsg::SelectTrack(first)));
        assert_eq!(app.state.automation_ui.picked_clip, None);
    }
}
