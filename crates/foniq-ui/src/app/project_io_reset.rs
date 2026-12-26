//! Clearing and resetting the project the app holds, and restoring its devices.

use super::*;

impl App {
    pub(in crate::app) fn clear_project_runtime(&mut self) {
        self.reset_device_meters();
        // The engine's channels are rebuilt, so no lane is suspended any more.
        self.state.automation_ui.overridden.clear();
        // The next project is measured from nothing.
        self.state.loudness = Default::default();
        self.send_command(EngineCommand::ResetLoudness);
        self.reset_device_presets();
        self.plugin_load_requests.reset();
        self.sidechain_sync_inputs = None;
        self.track_meter_peaks.clear();
        self.track_clip_at.clear();
        self.state.devices.last_routing = None;
        self.state.devices.sidechain_meters.clear();
        self.state.devices.sidechain_choices.clear();
        // Invalidate any Browser import still preparing (e.g. in its
        // WARP stage) so it cannot add a clip to the reset project.
        self.browser_import_request.cancel();
        self.drop_gates.clear();
        self.state.view.midi_file_layout_choice = None;
        self.stop_browser_audition();
        self.input_bridge.end_recording();
        self.input_bridge.set_target(None, false);
        self.input_bridge.set_resample_source(None);
        self._input_stream = None;
        self.state.audio_recording = Default::default();
        self.state.midi_recording = Default::default();
        self.state.transport.reset_to_song_start();
        self.send_command(EngineCommand::Stop);
        self.send_command(EngineCommand::Seek(0));

        let existing_track_ids: Vec<TrackId> = self
            .state
            .project_tracks
            .tracks
            .iter()
            .map(|t| t.id)
            .collect();
        for track_id in existing_track_ids {
            self.send_command(EngineCommand::RemoveTrack(track_id));
        }

        Arc::make_mut(&mut self.state.project_tracks).tracks.clear();
        let bus_ids: Vec<TrackId> = self
            .state
            .project_tracks
            .buses
            .iter()
            .map(|b| b.id)
            .collect();
        for bus_id in bus_ids {
            self.send_command(EngineCommand::RemoveBus(bus_id));
        }
        Arc::make_mut(&mut self.state.project_tracks).buses.clear();
        self.state.track_heights = Default::default();
        self.stop_take_audition();
        self.drop_master_automation();
        self.state.arrangement.timeline = Arc::new(crate::state::ArrangementTimeline::default());
        self.state
            .arrangement
            .editor
            .discard_audio_clip_inspector_edits();
        self.state.perform.sections = Arc::new(crate::domains::perform::SectionStore::default());
        self.state.perform.clips = Default::default();
        self.state.perform.clip_editor.reset_project();
        self.state.perform.clip_record = Default::default();
        // A take still running is the old project's: its end, reported
        // after the Stop below, must find nothing to write.
        self.state.perform.capture.cancel();
        // A control touched for MIDI learn is on a channel that is leaving.
        self.midi_learn.pending = None;
        self.reset_master_channel();
        // The engine drops all plugin instances with their tracks;
        // their GUI windows and stale raw pointers must go with them
        // (pumping a closed plugin's run-loop timers segfaults).
        if let Some(ref mut mgr) = self.plugin_window_manager {
            mgr.close_all();
        }
        self.plugin_gui_raw_ptrs.clear();
        self.plugin_state_ptrs.clear();
        self.plugin_remote_handles.clear();
        self.remote_plugin_states.clear();
        self.state.arrangement.selected_track = None;
        Arc::make_mut(&mut self.state.project_tracks).next_track_number = 1;
        self.state.arrangement.selected_note_clip = None;
        self.state.arrangement.selected_clips.clear();
        // Reopening a project brings the same ids back: nothing stays chosen.
        self.state.arrangement.selected_channels.clear();
        self.state.automation_ui.selected = None;
        self.state.automation_ui.picked_clip = None;
        self.state.piano_roll.step = None;
        self.state.piano_roll.step_keys.clear();
        self.state.grid.open = None;
        self.state.transport.loop_enabled = false;
        self.send_command(EngineCommand::SetArrangementLoop(false));
        self.state.transport.loop_start_beats = 0.0;
        self.state.transport.loop_end_beats = 4.0;
        self.state.arrangement.time_selection_active = false;
        self.state.arrangement.selection_start_beats = 0.0;
        self.state.arrangement.selection_end_beats = 0.0;
        self.state.view.viewport.scroll_offset_beats = 0.0;
        self.state.view.zoom_before_selection = None;
        self.state.view.context_menu = None;
        self.state.devices.context_menu = None;
        self.state.project.file_menu_open = false;
        self.state.project.recent_projects_open = false;
        self.state.project.unresolved_clips.clear();
        self.state.project.unresolved_zones.clear();
        self.state.view.editing_track_name = None;
        self.state.view.editing_clip_name = None;
        self.state.view.editing_take_lane = None;
        self.state.view.editing_scene = None;
        self.send_command(EngineCommand::ResetPerformMeter);
        self.state.view.edit_name_text.clear();
    }

    /// Takes the master's automation out of the engine. Its channel outlives
    /// every rebuild, so unlike a track's lanes these go only when asked.
    pub(in crate::app) fn drop_master_automation(&mut self) {
        let lanes: Vec<_> = self
            .state
            .arrange_content(TrackId::MASTER)
            .map(|content| content.automation.iter().map(|lane| lane.id).collect())
            .unwrap_or_default();
        for lane_id in lanes {
            self.send_command(EngineCommand::RemoveAutomationLane {
                track_id: TrackId::MASTER,
                lane_id,
            });
        }
    }

    /// Tear the master bus back to a bare channel: engine chain
    /// cleared, gain at unity, fresh UI model. Callers re-attach the
    /// channel EQ (or load a saved chain) afterwards.
    pub(in crate::app) fn reset_master_channel(&mut self) {
        let effect_ids: Vec<EffectId> = self
            .state
            .project_tracks
            .master
            .effects
            .iter()
            .map(|e| e.id)
            .collect();
        for effect_id in effect_ids {
            self.send_command(EngineCommand::RemoveEffect(TrackId::MASTER, effect_id));
        }
        crate::domains::modulation::sync_modulators(
            &mut crate::domains::EngineTx(&mut self.cmd_tx),
            TrackId::MASTER,
            &self.state.project_tracks.master.modulators,
            &[],
        );
        Arc::make_mut(&mut self.state.project_tracks).master = crate::state::new_master_track();
        self.send_command(EngineCommand::SetTrackGain(TrackId::MASTER, 1.0));
    }

    /// The Master and returns that carry no channel EQ.
    pub(super) fn channels_without_eq(&self) -> Vec<TrackId> {
        let channels = &self.state.project_tracks;
        std::iter::once(&channels.master)
            .chain(&channels.buses)
            .chain(&channels.tracks)
            .filter(|channel| !channel.effects.iter().any(is_channel_eq))
            .map(|channel| channel.id)
            .collect()
    }

    /// Console model: the master bus always carries its channel EQ.
    /// Attaches a flat one when missing (fresh session, old project).
    pub(in crate::app) fn ensure_master_eq(&mut self) {
        self.ensure_channel_eq(TrackId::MASTER);
    }

    /// Backfill a flat channel EQ on any channel that lacks one
    /// (master, buses, tracks from old project files).
    pub(in crate::app) fn ensure_channel_eq(&mut self, chan_id: TrackId) {
        let Some(channel) = self.state.find_track_mut(chan_id) else {
            return;
        };
        let has_eq = channel.effects.iter().any(is_channel_eq);
        if !has_eq {
            // find_track_mut borrows state; re-resolve inside the
            // engine-handle scope.
            let mut engine = crate::domains::EngineTx(&mut self.cmd_tx);
            let project_tracks = Arc::make_mut(&mut self.state.project_tracks);
            if let Some(channel) = project_tracks.find_mut(chan_id) {
                crate::domains::arrangement::attach_channel_eq(&mut engine, channel);
            }
        }
    }

    /// Rebuild a channel's built-in effect chain from saved
    /// [`EffectInfo`]s, sending the engine commands as it goes.
    /// Plugin-backed slots are queued on `plugin_requests` for the
    /// async reload pipeline instead.
    pub(super) fn load_saved_effects(
        &mut self,
        effects: &[foniq_core::effect::EffectInfo],
        chan_id: TrackId,
        plugin_requests: &mut Vec<(
            TrackId,
            EffectId,
            usize,
            foniq_core::effect::PluginDeviceInfo,
        )>,
    ) -> Vec<UiEffect> {
        let mut out = Vec::new();
        for (chain_pos, effect_info) in effects.iter().enumerate() {
            if let Some(dev) = &effect_info.plugin {
                plugin_requests.push((chan_id, effect_info.id, chain_pos, dev.clone()));
                out.push(UiEffect::unavailable_plugin(effect_info));
                continue;
            }
            let fx = foniq_dsp::factory::create_effect_from_info(
                effect_info,
                self.state.transport.sample_rate as f32,
            );
            let ui_effect = UiEffect {
                grid: UiEffect::loaded_grid(effect_info),
                reconfiguration_failed: false,
                latency_samples: Some(fx.latency_samples()),
                inactive_sidechains: effect_info.inactive_sidechains.clone(),
                sidechains: effect_info.sidechains.clone(),
                external_inputs: fx.external_inputs().to_vec(),

                id: effect_info.id,
                effect_type: effect_info.effect_type,
                bypass: effect_info.bypass,
                params: restored_effect_params(&effect_info.params, fx.param_descriptors()),
                descriptors: fx.param_descriptors(),
                plugin_name: None,
                has_plugin_gui: false,
                plugin_ref: None,
                rack: crate::domains::rack::loaded_rack(effect_info),
            };
            let slot = ui_effect.clone();
            out.push(ui_effect);
            self.insert_ui_effect(chan_id, &slot);
            // The values as restored, so the engine plays what the card shows.
            let saved = slot.params.iter().take(effect_info.params.len());
            for (idx, value) in saved.copied().enumerate() {
                self.send_command(EngineCommand::SetEffectParam {
                    track_id: chan_id,
                    effect_id: effect_info.id,
                    param_index: idx,
                    value,
                });
            }
            self.send_command(EngineCommand::SetEffectBypass {
                track_id: chan_id,
                effect_id: effect_info.id,
                bypass: effect_info.bypass,
            });
        }
        out
    }

    /// Give each loaded channel its modulators, in the model and the engine.
    pub(super) fn load_saved_modulators(&mut self, project: &Project) {
        for saved in project
            .tracks
            .iter()
            .chain(project.master.as_ref())
            .chain(&project.buses)
        {
            let mut modulators = saved.modulators.clone();
            modulators.truncate(foniq_core::modulation::MAX_MODULATORS);
            for modulator in &mut modulators {
                modulator
                    .links
                    .truncate(foniq_core::modulation::MAX_MODULATION_LINKS);
            }
            let project_tracks = Arc::make_mut(&mut self.state.project_tracks);
            if let Some(track) = project_tracks.find_mut(saved.id) {
                crate::domains::modulation::sync_modulators(
                    &mut crate::domains::EngineTx(&mut self.cmd_tx),
                    saved.id,
                    &track.modulators,
                    &modulators,
                );
                track.modulators = modulators;
            }
        }
    }

    pub(in crate::app) fn reset_to_new_project(&mut self) {
        self.save_runtime.reset_document();
        self.clear_project_runtime();
        self.state
            .perform
            .sync_project_tracks(&self.state.project_tracks.tracks);
        self.ensure_master_eq();
        self.state.transport.bpm = foniq_core::constants::DEFAULT_BPM;
        self.state.transport.bpm_text =
            crate::domains::transport::tempo_text(self.state.transport.bpm);
        self.state.transport.meter = Default::default();
        self.state.transport.signature_text = None;
        self.send_command(EngineCommand::SetMeterMap(Default::default()));
        self.state
            .perform
            .set_project_swing(foniq_core::perform::SwingAmount::default());
        self.send_command(EngineCommand::SetBpm(self.state.transport.bpm));
        self.send_command(EngineCommand::SetProjectSwing(
            foniq_core::perform::SwingAmount::default(),
        ));
        self.state.project.current_path = None;
        self.state.project.dirty = false;
        self.state.project.history.clear();
        Arc::make_mut(&mut self.state.project_tracks).reduced_latency_monitoring = false;
        Arc::make_mut(&mut self.state.project_tracks)
            .midi_mappings
            .clear();
        self.state.folded_devices.clear();
        self.state.view.pitch.restore(&[]);
        Arc::make_mut(&mut self.state.project_tracks).cue_markers = Default::default();
        Arc::make_mut(&mut self.state.project_tracks).key = None;
        self.state.cue_marker_selected = None;
        self.state.status_text = "New project".to_string();
    }
}
