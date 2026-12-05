use super::*;
use crate::domains::arrangement::ArrangementMsg;

impl App {
    pub(super) fn update_audio_edits(
        &mut self,
        message: Message,
        undo_gesture: Option<crate::state::UndoGestureId>,
    ) -> Task<Message> {
        match message {
            Message::QuantizeAudioClip { track_id, clip_id } => {
                let grid = self.clip_editor_grid();
                return self.dispatch_audio_quantize(
                    self.active_timeline_location(),
                    track_id,
                    clip_id,
                    grid,
                );
            }
            Message::QuantizeAudioClipAt {
                track_id,
                clip_id,
                grid,
            } => {
                return self.dispatch_audio_quantize(
                    self.active_timeline_location(),
                    track_id,
                    clip_id,
                    grid,
                );
            }
            Message::AudioQuantizeReady {
                location,
                track_id,
                old_clip_id,
                result,
            } => match result {
                Ok(success) => {
                    if !self.quantize_applies(location, track_id, old_clip_id, &success) {
                        self.state.status_text =
                            "Quantize dropped: the Clip changed while it was computed".into();
                        return Task::none();
                    }
                    let sample_rate = self.state.transport.sample_rate;
                    let action = self.apply_audio_quantize_success_at(
                        location,
                        track_id,
                        old_clip_id,
                        success,
                        sample_rate,
                    );
                    return self.apply_arrangement_action_at(action, location);
                }
                Err(err) => {
                    self.state.status_text = format!("Quantize failed: {err}");
                }
            },

            // -- Warping --
            Message::DetectClipBpm {
                location,
                track_id,
                clip_id,
            } => {
                return self.dispatch_detect_clip_bpm(location, track_id, clip_id);
            }
            Message::DetectClipTransients {
                location,
                track_id,
                clip_id,
                sensitivity,
            } => {
                return self.dispatch_detect_clip_transients(
                    location,
                    track_id,
                    clip_id,
                    sensitivity,
                    true,
                );
            }
            Message::ClipTransientsDetected(completion) => {
                return self.finish_detect_clip_transients(completion, undo_gesture);
            }
            Message::ClipBpmDetected {
                location,
                track_id,
                clip_id,
                bpm,
                confidence,
            } => {
                let action =
                    self.apply_clip_bpm_detected_at(location, track_id, clip_id, bpm, confidence);
                return self.apply_arrangement_action_at(action, location);
            }
            Message::WarpClipToProject {
                location,
                track_id,
                clip_id,
            } => {
                return self.dispatch_warp_clip_to_project(location, track_id, clip_id, true, None);
            }
            Message::ClipWarpReady {
                location,
                track_id,
                clip_id,
                record_undo,
                result,
            } => match result {
                Ok(success) => {
                    match self.warp_target(location, track_id, clip_id, &success) {
                        super::media_import::WarpTarget::Current => {}
                        // Render again from the clip as it is now.
                        super::media_import::WarpTarget::Changed => {
                            return self.dispatch_warp_clip_to_project(
                                location,
                                track_id,
                                clip_id,
                                record_undo,
                                undo_gesture,
                            );
                        }
                        super::media_import::WarpTarget::Gone => return Task::none(),
                    }
                    let action =
                        self.apply_clip_warp_success_at(location, track_id, clip_id, success);
                    // A stretch made for a tempo changed since plays on the
                    // beats of the new one until its own stretch is made.
                    if location == foniq_project::TimelineLocation::Arrange {
                        let spb = self.state.transport.samples_per_beat();
                        self.send_stale_stretch_rate(track_id, clip_id, spb);
                    }
                    return self.apply_arrangement_action_at(action, location);
                }
                Err(err) => {
                    self.state.status_text = format!("Warp failed: {err}");
                }
            },
            Message::ClipTransposeReady {
                location,
                track_id,
                clip_id,
                result,
            } => match result {
                Ok(success) => {
                    let spb = self.state.transport.samples_per_beat();
                    let action =
                        self.with_timeline_editor_at(location, |editor, _tracks, engine| {
                            editor.apply_clip_render(engine, track_id, clip_id, success, spb)
                        });
                    let follow = self.apply_arrangement_action_at(action, location);
                    return Task::batch([follow, self.save_held_for_stretch()]);
                }
                Err(error) => {
                    let _: crate::domains::arrangement::ArrangementAction = self
                        .with_timeline_editor_at(location, |editor, _tracks, _engine| {
                            editor.forget_clip_render(clip_id);
                            Default::default()
                        });
                    self.state.status_text = format!("Transpose failed: {error}");
                    return self.save_held_for_stretch();
                }
            },
            Message::CommitAudioClipTransposeAfterDelay {
                location,
                track_id,
                clip_id,
                expected_semitones,
                expected_revision,
            } => {
                if self.active_timeline_location() != location {
                    return Task::none();
                }
                let expected = expected_semitones.to_string();
                let still_current = self
                    .state
                    .active_timeline_editor()
                    .audio_clip_inspector_edits
                    .get(&(clip_id, crate::state::AudioClipInspectorField::Transpose))
                    == Some(&expected)
                    && self
                        .state
                        .active_timeline_editor()
                        .audio_clip_transpose_debounce
                        .get(&clip_id)
                        == Some(&expected_revision);
                if !still_current {
                    return Task::none();
                }
                return self.update(Message::Arrangement(
                    ArrangementMsg::SubmitAudioClipInspectorField {
                        track_id,
                        clip_id,
                        field: crate::state::AudioClipInspectorField::Transpose,
                    },
                ));
            }

            // -- Undo / redo --

            // -- Export --
            _ => unreachable!("audio edit messages are routed by App::update"),
        }
        Task::none()
    }
}
