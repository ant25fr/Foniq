use iced::Task;

use crate::domains::arrangement::ArrangementMsg;

use crate::message::Message;

use super::*;

impl App {
    pub(super) fn update_part_1(
        &mut self,
        message: Message,
        undo_gesture: Option<crate::state::UndoGestureId>,
        owns_project_transaction: bool,
    ) -> Task<Message> {
        match message {
            Message::CueMarker(message) => {
                let ctx = self.cue_marker_ctx();
                let jump = crate::domains::cue_markers::update(
                    message,
                    &mut self.state.project_tracks,
                    crate::domains::cue_markers::CueMarkerSelection {
                        selected: &mut self.state.cue_marker_selected,
                        typed: &mut self.state.cue_marker_name,
                    },
                    ctx,
                );
                if let Some(beat) = jump {
                    return self.update(Message::Transport(self.marker_jump_to(beat)));
                }
            }
            Message::SetProjectKey(key) => crate::domains::project_key::set_project_key(
                key,
                &mut self.state.project_tracks,
                &mut crate::domains::EngineTx(&mut self.cmd_tx),
            ),
            Message::Rack(message) => {
                let rebuilt = self.state.rack_ui.update(
                    message,
                    &mut crate::domains::EngineTx(&mut self.cmd_tx),
                    &mut self.state.project_tracks,
                    self.state.transport.sample_rate,
                );
                // The engine waits for a routing plan after a chain edit.
                if rebuilt {
                    self.state.devices.last_routing = None;
                }
                if rebuilt {
                    self.retarget_rack(message.track_id, message.effect_id, message.edit);
                }
            }
            Message::Grid(crate::domains::grid::GridMsg::PickSample(target, module)) => {
                return self.on_pick_grid_sample(target, module);
            }
            Message::GridSampleDecoded(target, module, result) => {
                return self.on_grid_sample_decoded(target, module, result);
            }
            Message::Grid(crate::domains::grid::GridMsg::SavePatch(target)) => {
                return self.save_grid_patch(target);
            }
            Message::Grid(crate::domains::grid::GridMsg::LoadPatch(target)) => {
                return self.load_grid_patch(target);
            }
            Message::GridPatchSaved(result) => self.grid_patch_saved(result),
            Message::GridPatchLoaded(target, result) => {
                return self.grid_patch_loaded(target, result);
            }
            Message::Grid(message) => {
                let rebuilt = self.state.grid.update(
                    message,
                    &mut crate::domains::EngineTx(&mut self.cmd_tx),
                    &mut self.state.project_tracks,
                    self.state.transport.sample_rate,
                );
                if rebuilt {
                    self.state.devices.last_routing = None;
                }
            }
            Message::Modulation(message) => self.state.modulation_ui.update(
                message,
                &mut crate::domains::EngineTx(&mut self.cmd_tx),
                &mut self.state.project_tracks,
            ),
            Message::MidiMap(message) => return self.update_midi_map(message),
            Message::MidiOut(message) => return self.update_midi_out(message),
            Message::GainControl(message) => return self.update_gain_control(message),
            Message::Eq(message) => return self.update_eq(message),
            Message::ToggleScope(effect_id) => return self.toggle_scope(effect_id),
            Message::ToggleSamplerScope(track_id) => self.toggle_sampler_scope(track_id),
            Message::Wavetables(message) => return self.update_wavetables(message),
            Message::Compressor(message) => return self.update_compressor(message),
            Message::Filter(message) => return self.update_filter(message),
            Message::Gate(message) => return self.update_gate(message),
            Message::Card(message) => return self.update_card(message),
            Message::InstrumentCard(message) => return self.update_instrument_card(message),
            Message::ParamEntry(message) => return self.update_param_entry(message),
            Message::DevicePreset(message) => return self.update_device_preset(message),
            Message::ApplyDevicePreset(track_id, slot, preset) => {
                return self.apply_device_preset(track_id, slot, preset);
            }
            Message::MenuItemSelected(overlay, action) => {
                let task = self.update(*action);
                menu_lifecycle::dismiss(&mut self.state, overlay);
                self.stop_preview_unless_welcome_open();
                return task;
            }
            Message::DismissMenu(overlay) => {
                menu_lifecycle::dismiss(&mut self.state, overlay);
                self.stop_preview_unless_welcome_open();
            }
            Message::UndoGesture { .. } => {
                // Undo gesture wrappers are removed before routing.
            }
            Message::CancelUndoGesture(gesture) => self.cancel_drag(gesture),
            Message::SaveRackPreset {
                track_id,
                effect_id,
            } => return self.save_rack_preset(track_id, effect_id),
            Message::RackPresetSaved(effect_id, result) => {
                self.rack_preset_saved(effect_id, result)
            }
            Message::InsertRackPreset { track_id, path } => {
                return self.insert_rack_preset(track_id, &path);
            }
            Message::OpenRackPreset {
                track_id,
                effect_id,
            } => return self.open_rack_preset(track_id, effect_id),
            Message::LoadRackPreset {
                track_id,
                effect_id,
                path,
            } => return self.load_rack_preset(track_id, effect_id, &path),
            Message::MissingFiles(message) => return self.route_missing_files(message),
            Message::StemModel(message) => return self.route_stem_model(message),
            Message::Batch(messages) => {
                let tasks: Vec<Task<Message>> = messages
                    .into_iter()
                    .map(|message| self.update(message))
                    .collect();
                return Task::batch(tasks);
            }
            Message::PlaceChannel {
                track_id,
                gain,
                pan,
                gesture,
            } => {
                // Each through its own message, so automation, capture and
                // linked channels hear it as they hear a fader or a knob.
                let fader =
                    self.update(Message::set_track_gain(track_id, gain).in_undo_gesture(gesture));
                let panner = self.update(
                    Message::Arrangement(crate::domains::arrangement::ArrangementMsg::SetTrackPan(
                        track_id, pan,
                    ))
                    .in_undo_gesture(gesture),
                );
                return Task::batch([fader, panner]);
            }
            Message::KeyboardInput { event, occurred_at } => {
                return self.handle_keyboard_input(event, occurred_at);
            }
            Message::GlobalWheelScrolled(delta) => {
                // Wheel turns only matter while a wheel action is being
                // rebound in Settings → Shortcuts; everywhere else the
                // widgets handle their own wheel through canvas events.
                if let Some(action) = self.state.view.shortcut_capture {
                    if action.is_wheel() {
                        let (dx, dy) = crate::timeline_geometry::wheel_delta_pixels(delta);
                        if dy.abs() > dx.abs() && dy != 0.0 {
                            let combo = crate::shortcuts::KeyCombo::wheel(
                                dy > 0.0,
                                self.state.view.held_modifiers,
                                cfg!(target_os = "macos"),
                            );
                            self.finish_shortcut_capture(action, combo);
                        }
                    }
                }
            }
            other => {
                return self.update_part_1_part_2(other, undo_gesture, owns_project_transaction)
            }
        }
        Task::none()
    }

    pub(super) fn update_part_1_part_2(
        &mut self,
        message: Message,
        undo_gesture: Option<crate::state::UndoGestureId>,
        owns_project_transaction: bool,
    ) -> Task<Message> {
        match message {
            Message::GlobalPointerPressed(button) => {
                if let Some(action) = self.state.view.shortcut_capture {
                    let combo = crate::shortcuts::KeyCombo::pointer(
                        button,
                        self.state.view.held_modifiers,
                        cfg!(target_os = "macos"),
                    );
                    if let Some(combo) = combo.filter(|_| action.is_pointer()) {
                        self.finish_shortcut_capture(action, combo);
                    }
                }
            }
            // The transport domain owns its logic entirely; app.rs
            // only computes the cross-domain context, routes the
            // message, and applies the returned action.
            Message::Transport(msg) => {
                if matches!(
                    msg,
                    crate::domains::transport::TransportMsg::SetMetronomeVolume(_)
                        | crate::domains::transport::TransportMsg::NudgeMetronomeVolume(_)
                ) {
                    // An app preference, not part of the project.
                    let ctx = self.transport_ctx();
                    self.state.transport.update(msg, &mut self.cmd_tx, ctx);
                    self.state.status_text = format!(
                        "Metronome volume {:.0} %",
                        self.state.transport.metronome_volume * 100.0
                    );
                    self.persist_ui_settings();
                    return Task::none();
                }
                if self.state.view.workspace == crate::state::Workspace::Perform
                    && !self.state.transport.will_play()
                    && matches!(
                        msg,
                        crate::domains::transport::TransportMsg::TogglePlayback
                            | crate::domains::transport::TransportMsg::ContinuePlayback
                            | crate::domains::transport::TransportMsg::Play
                    )
                {
                    if self.refuse_perform_during_take() {
                        return Task::none();
                    }
                    self.state.perform.clip_editor.running = true;
                    self.send_command(foniq_engine::commands::EngineCommand::BeginClipPerformance);
                    let resume = std::mem::take(&mut self.state.perform.clip_editor.resume);
                    for clip in resume.into_values() {
                        // A clip deleted while stopped has nothing to resume.
                        if self.state.perform.clips.by_id(clip).is_some() {
                            self.launch_clips(crate::domains::perform::ClipLaunchRequest::Clip(
                                clip,
                            ));
                        }
                    }
                    return Task::none();
                }
                if self.seek_belongs_to_the_clip_editor(&msg) {
                    return Task::none();
                }
                let stops_perform = matches!(&msg, crate::domains::transport::TransportMsg::Stop)
                    || matches!(
                        &msg,
                        crate::domains::transport::TransportMsg::TogglePlayback
                            | crate::domains::transport::TransportMsg::ContinuePlayback
                            if self.state.transport.will_play()
                    );
                if stops_perform {
                    self.end_capture_automation_gesture();
                }
                // A nudge or a tap changes the project only when the tempo
                // moves, so it is recorded once it has.
                let tempo_edit = matches!(
                    msg,
                    crate::domains::transport::TransportMsg::NudgeBpm(_)
                        | crate::domains::transport::TransportMsg::TapTempo(_)
                )
                .then(|| (self.take_snapshot(), self.state.transport.bpm));
                let ctx = self.transport_ctx();
                let action = {
                    let mut engine = crate::domains::EngineTx(&mut self.cmd_tx);
                    self.state.transport.update(msg, &mut engine, ctx)
                };
                if let Some((snapshot, before)) = tempo_edit {
                    if self.state.transport.bpm != before {
                        self.state.project.history.push_edit(snapshot, undo_gesture);
                        self.mark_project_dirty();
                    }
                }
                return self.apply_transport_action(action);
            }
            Message::Devices(msg) => self.route_devices(msg, undo_gesture),
            Message::SetDrumRackSliceMarkers(markers) => {
                if let Some(dialog) = self.state.view.drum_rack_slice_dialog.as_mut() {
                    dialog.markers = markers;
                }
            }
            Message::CancelDrumRackSlice => {
                self.state.view.drum_rack_slice_dialog = None;
            }
            Message::OpenTransientAnalysisDialog {
                location,
                track_id,
                clip_id,
            } => {
                let clip_exists = self
                    .timeline_content_at(location, track_id)
                    .is_some_and(|content| content.clips.iter().any(|clip| clip.id == clip_id));
                if clip_exists {
                    self.state.view.transient_analysis_dialog =
                        Some(crate::state::TransientAnalysisDialog {
                            location,
                            track_id,
                            clip_id,
                            sensitivity: foniq_core::onset::TransientSensitivity::DEFAULT,
                            sensitivity_input: foniq_core::onset::TransientSensitivity::DEFAULT
                                .percent()
                                .to_string(),
                        });
                } else {
                    self.state.status_text = "The Audio Clip is no longer available".into();
                }
            }
            Message::SetTransientAnalysisSensitivity(percent) => {
                if let Some(dialog) = self.state.view.transient_analysis_dialog.as_mut() {
                    dialog.set_sensitivity(percent);
                }
            }
            Message::TransientAnalysisSensitivityInputChanged(input) => {
                if let Some(dialog) = self.state.view.transient_analysis_dialog.as_mut() {
                    dialog.edit_sensitivity_input(input);
                }
            }
            Message::SubmitTransientAnalysisSensitivity => {
                if let Some(dialog) = self.state.view.transient_analysis_dialog.as_mut() {
                    dialog.normalize_sensitivity_input();
                }
            }
            Message::CancelTransientAnalysis => {
                self.state.view.transient_analysis_dialog = None;
            }
            Message::ConfirmTransientAnalysis => {
                let Some(dialog) = self.state.view.transient_analysis_dialog.as_mut() else {
                    return Task::none();
                };
                if !dialog.commit_sensitivity_input() {
                    self.state.status_text = "Enter a sensitivity from 0 to 100%".into();
                    return Task::none();
                }
                let Some(dialog) = self.state.view.transient_analysis_dialog.take() else {
                    return Task::none();
                };
                return self.dispatch_detect_clip_transients(
                    dialog.location,
                    dialog.track_id,
                    dialog.clip_id,
                    dialog.sensitivity,
                    true,
                );
            }
            other => {
                return self.update_part_1_part_3(other, undo_gesture, owns_project_transaction)
            }
        }
        Task::none()
    }

    pub(super) fn update_part_1_part_3(
        &mut self,
        message: Message,
        undo_gesture: Option<crate::state::UndoGestureId>,
        owns_project_transaction: bool,
    ) -> Task<Message> {
        match message {
            Message::ConfirmDrumRackSlice => {
                let Some(dialog) = self.state.view.drum_rack_slice_dialog.take() else {
                    return Task::none();
                };
                let Some(clip) = self
                    .timeline_content_at(dialog.location, dialog.track_id)
                    .and_then(|content| content.clips.iter().find(|clip| clip.id == dialog.clip_id))
                    .cloned()
                else {
                    self.state.status_text = "The Audio Clip is no longer available".into();
                    return Task::none();
                };
                let slice_count =
                    crate::domains::arrangement::slice_region_count(&clip, dialog.markers);
                if slice_count == 0 || slice_count > foniq_core::track::DRUM_RACK_PAD_COUNT {
                    self.state.view.drum_rack_slice_dialog = Some(dialog);
                    self.state.status_text = if slice_count == 0 {
                        "The selected marker type has no interior slices".into()
                    } else {
                        format!(
                            "{slice_count} slices exceed the {}-pad Drum Rack",
                            foniq_core::track::DRUM_RACK_PAD_COUNT,
                        )
                    };
                    return Task::none();
                }
                self.state.status_text = "Preparing Drum Rack slices…".into();
                let expected_clip = Box::new(clip.clone());
                return Task::perform(prepare_drum_rack_audio_async(clip), move |result| {
                    Message::AudioClipDrumRackPrepared {
                        location: dialog.location,
                        track_id: dialog.track_id,
                        clip_id: dialog.clip_id,
                        markers: dialog.markers,
                        expected_clip: expected_clip.clone(),
                        result,
                    }
                });
            }
            Message::Arrangement(msg) => {
                // A later choice of clips is what Delete means, not the
                // automation point chosen before it.
                if matches!(
                    msg,
                    ArrangementMsg::SelectArrangementClip { .. }
                        | ArrangementMsg::MarqueeSelect { .. }
                        | ArrangementMsg::SelectAllClips
                ) {
                    self.state.automation_ui.selected = None;
                }
                if matches!(msg, ArrangementMsg::DeleteSelectedClip) {
                    let location = self.active_timeline_location();
                    let deleted: std::collections::HashSet<_> = self
                        .state
                        .active_timeline_editor()
                        .selected_clips
                        .iter()
                        .filter_map(|selection| match selection {
                            crate::state::ArrangementSelection::AudioClip { track_id, clip_id } => {
                                Some((*track_id, *clip_id))
                            }
                            crate::state::ArrangementSelection::NoteClip { .. } => None,
                        })
                        .collect();
                    self.state.view.dismiss_clip_dialogs_for(location, &deleted);
                }
                if let ArrangementMsg::RequestSliceAudioClipToDrumRack { track_id, clip_id } = &msg
                {
                    let (track_id, clip_id) = (*track_id, *clip_id);
                    let location = self.active_timeline_location();
                    let Some(clip) = self
                        .timeline_content_at(location, track_id)
                        .and_then(|content| content.clips.iter().find(|clip| clip.id == clip_id))
                        .cloned()
                    else {
                        return Task::none();
                    };
                    let transient_count = crate::domains::arrangement::slice_region_count(
                        &clip,
                        crate::domains::arrangement::AudioSliceMarkers::Transients,
                    );
                    let warp_count = crate::domains::arrangement::slice_region_count(
                        &clip,
                        crate::domains::arrangement::AudioSliceMarkers::Warp,
                    );
                    if transient_count == 0 && warp_count == 0 {
                        self.state.status_text =
                            "Add an interior Transient or Warp marker before slicing".into();
                        return Task::none();
                    }
                    self.state.view.drum_rack_slice_dialog =
                        Some(crate::state::DrumRackSliceDialog {
                            location,
                            track_id,
                            clip_id,
                            markers: if transient_count > 0 {
                                crate::domains::arrangement::AudioSliceMarkers::Transients
                            } else {
                                crate::domains::arrangement::AudioSliceMarkers::Warp
                            },
                        });
                    return Task::none();
                }
                let deferred_snapshot = msg.defers_project_edit().then(|| self.take_snapshot());
                let playhead_beats = self.focused_editor_playhead_beats();
                let samples_per_beat = if self.state.transport.bpm > 0.0 {
                    60.0 * self.state.transport.sample_rate as f64 / self.state.transport.bpm
                } else {
                    0.0
                };
                let playhead_samples = if self.focused_editor_is_clip() {
                    (playhead_beats * samples_per_beat).round().max(0.0) as u64
                } else {
                    self.state.transport.position_samples
                };
                let ctx = crate::domains::arrangement::ArrangementCtx {
                    samples_per_beat,
                    playhead_samples,
                    playhead_beats,
                    meter: self.state.transport.meter,
                };
                let action = self.route_arrangement_editor_message(msg, ctx);
                if let Some(track_id) = action.added_track {
                    self.apply_new_track_volume(track_id);
                }
                self.deselect_frozen_clips();
                self.state
                    .active_timeline_editor_mut()
                    .discard_orphaned_audio_clip_inspector_edits();
                if let (true, Some(snapshot)) = (action.mark_dirty, deferred_snapshot) {
                    self.state.project.history.push_edit(snapshot, undo_gesture);
                    self.mark_project_dirty();
                }
                self.state
                    .perform
                    .sync_project_tracks(&self.state.project_tracks.tracks);
                return self
                    .apply_arrangement_action_in_transaction(action, owns_project_transaction);
            }
            Message::AudioJoinPrepared {
                location,
                request,
                result,
            } => match result {
                Ok(prepared) if self.active_timeline_location() == location => {
                    return self.update(Message::Arrangement(ArrangementMsg::ApplyAudioJoin {
                        request,
                        prepared,
                    }));
                }
                Ok(_) => {
                    self.state.status_text = "Join cancelled because the timeline changed".into();
                }
                Err(error) => {
                    self.state.status_text = format!("Join failed: {error}");
                }
            },
            other => {
                return self.update_part_1_part_4(other, undo_gesture, owns_project_transaction)
            }
        }
        Task::none()
    }

    pub(super) fn update_part_1_part_4(
        &mut self,
        message: Message,
        undo_gesture: Option<crate::state::UndoGestureId>,
        owns_project_transaction: bool,
    ) -> Task<Message> {
        match message {
            Message::AudioClipDrumRackPrepared {
                location,
                track_id,
                clip_id,
                markers,
                expected_clip,
                result,
            } => match result {
                Ok(prepared) => {
                    let current = self
                        .timeline_content_at(location, track_id)
                        .and_then(|content| content.clips.iter().find(|clip| clip.id == clip_id));
                    if self.active_timeline_location() != location
                        || !current
                            .is_some_and(|clip| clip.has_same_audible_geometry(&expected_clip))
                    {
                        self.state.status_text =
                            "Drum Rack slices cancelled because the Audio Clip changed".into();
                        return Task::none();
                    }
                    return self.update(Message::Arrangement(
                        ArrangementMsg::SliceAudioClipToDrumRack {
                            track_id,
                            clip_id,
                            markers,
                            source: prepared.source,
                            audio: prepared.audio,
                        },
                    ));
                }
                Err(error) => {
                    self.state.status_text = format!("Slice to Drum Rack failed: {error}");
                }
            },
            Message::PianoRoll(msg) => {
                let ctx = crate::domains::piano_roll::PianoRollCtx {
                    snap_grid: self.clip_editor_grid(),
                    project_key: self.state.project_tracks.key,
                    meter: self.state.transport.meter,
                };
                self.audition_step_key(&msg);
                let action = self.route_piano_roll_editor_message(msg, ctx);
                self.apply_piano_roll_action(action);
            }
            Message::Browser(msg) => {
                let action = self.state.browser.update(msg);
                return self.apply_browser_action(action);
            }
            Message::Automation(msg) => {
                // The bar pressed takes Command+D and Delete from the Clips.
                if matches!(
                    msg,
                    crate::domains::automation::AutomationMsg::PickClip { .. }
                ) {
                    self.state
                        .active_timeline_editor_mut()
                        .selected_clips
                        .clear();
                }
                let action = self.route_automation_editor_message(msg);
                if let Some(status) = action.status {
                    self.state.status_text = status;
                }
                if action.persist_settings {
                    self.persist_ui_settings();
                }
            }
            Message::TrackHeight(msg) => {
                self.route_track_height_message(msg, self.state.view.cursor_y)
            }
            Message::Perform(msg) => {
                if !msg.defers_project_edit() {
                    return self.route_perform_message(msg);
                }
                let (snapshot, clips) =
                    (self.take_snapshot(), Arc::clone(&self.state.perform.clips));
                let task = self.route_perform_message(msg);
                if !Arc::ptr_eq(&clips, &self.state.perform.clips) {
                    self.state.project.history.push_edit(snapshot, undo_gesture);
                    self.mark_project_dirty();
                }
                return task;
            }
            Message::View(msg) => {
                // Only Arrange shows which take is heard.
                if matches!(&msg, ViewMsg::SwitchWorkspace(to)
                    if *to != crate::state::Workspace::Arrange)
                {
                    self.stop_take_audition();
                }
                return self.route_view_message(msg);
            }
            Message::Project(msg) => {
                return self.route_project_message(msg);
            }
            other => return self.update_part_2(other, undo_gesture, owns_project_transaction),
        }
        Task::none()
    }
}
