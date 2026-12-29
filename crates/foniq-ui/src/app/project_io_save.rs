//! The settings and project the app saves, and the sources it re-points.

use super::*;

impl App {
    pub(in crate::app) fn persist_ui_settings(&mut self) {
        if let Err(err) = self.ui_settings().save() {
            self.state.status_text = format!("UI settings save error: {err}");
        }
    }

    /// The preferences as ui.json saves them.
    pub(in crate::app) fn ui_settings(&self) -> UiSettings {
        UiSettings {
            recent_project_paths: self.state.project.recent_project_paths.clone(),
            perform_input_mapping: self.state.perform.input_mapping.clone(),
            sample_library_roots: self
                .state
                .browser
                .roots
                .iter()
                .filter(|root| Some(*root) != self.state.browser.samples_root.as_ref())
                .cloned()
                .collect(),
            browser_pins: self
                .state
                .browser
                .pins
                .iter()
                .map(crate::state::browser_path_string)
                .collect(),
            browser_recent: self
                .state
                .browser
                .recent
                .iter()
                .map(crate::state::browser_path_string)
                .collect(),
            browser_tags: Some(self.state.browser.tags.clone()),
            browser_tag_tree: self.state.browser.tag_tree.clone(),
            browser_top_tag_ids: self.state.browser.top_tag_ids.clone(),
            browser_retired_tag_id: self.state.browser.retired_tag_id,
            browser_item_tags: self
                .state
                .browser
                .item_tags
                .iter()
                .map(|(path, tags)| crate::state::StoredItemTags {
                    path: path.clone(),
                    tags: tags.clone(),
                })
                .collect(),
            sample_browser_open: self.state.browser.open,
            sample_browser_width: self.state.browser.dock_width,
            detail_panel_height: self.state.view.detail_panel_height,
            automation_lane_heights: self.state.automation_ui.saved_lane_heights(),
            note_lane_height: Some(self.state.piano_roll.lane_height),
            shortcut_overrides: self.shortcuts.overrides().clone(),
            show_welcome_screen: self.state.welcome.show_at_startup,
            default_template: self.state.welcome.default_template.clone(),
            default_template_print: self.state.welcome.default_print,
            mix_detail_panel_height: self.state.view.mix_detail_panel_height,
            session_mixer_hidden: self.state.view.session_mixer_hidden,
            perform_rack_hidden: self.state.view.perform_rack_hidden,
            arrange_lower: self.state.view.arrange_lower,
            session_mixer_height: self.state.view.session_mixer_height,
            arrange_grid: self.state.view.arrange_grid,
            clip_grid: self.state.view.clip_grid,
            audition_enabled: self.state.browser.audition_enabled,
            audition_gain: self.state.browser.audition_gain,
            auto_warp_on_import: self.state.auto_warp_on_import,
            stem_model: self.state.stem_model.path.clone(),
            warp_confidence_threshold: self.state.warp_confidence_threshold,
            preferred_midi_input: None,
            midi_inputs: Some(self.midi_ports.wanted.clone()),
            mpe: self.midi_ports.mpe().get(),
            link: self.link.on,
            midi_out: self.midi_out_settings(),
            // Legacy read-only migration fields. New saves use the per-backend
            // map below and deliberately omit these values from JSON.
            preferred_audio_input: None,
            audio_backend: self.state.audio_settings.backend,
            preferred_audio_output: None,
            audio_device_preferences: self.state.audio_settings.backend_preferences.clone(),
            audio_sample_rate: Some(self.state.audio_settings.sample_rate),
            audio_buffer_size: self.state.audio_settings.buffer_size,
            audio_output_periods: self.state.audio_settings.output_periods,
            theme: Some(self.state.current_theme_name.clone()),
            confirm_project_track_deletion: self.state.confirm_project_track_deletion,
            marker_jump: self.state.marker_jump,
            auto_save_enabled: self.state.auto_save_enabled,
            follow_playhead: self.state.follow_playhead,
            metronome_volume: self.state.transport.metronome_volume,
            export_format: self.state.export_format,
            export_bit_depth: self.state.export_bit_depth,
            export_dither: self.state.export_dither,
            export_mp3_rate: self.state.export_mp3_rate,
            export_artist: self.state.export_artist.clone(),
            loudness_restarts: self.state.loudness_restarts,
            multicore: self.state.multicore,
            record_quantize: self.state.record_quantize,
            record_grid: self.state.record_grid,
            record_overdub: self.state.record_overdub,
            record_count_in: self.state.record_count_in,
            new_track_volume_db: self.state.new_track_volume_db,
            midi_timing_offset_ms: self.state.midi_timing_offset_ms,
            interface_scale: self.interface_scale,
            colour_strength: crate::theme::colour_strength(),
            language: self.state.language,
            check_for_updates: self.state.update_check.enabled,
            last_update_check_unix: self.state.update_check.last_check_unix,
        }
    }

    pub(in crate::app) fn remember_recent_project(&mut self, path: PathBuf) {
        let before = self.state.project.recent_project_paths.clone();
        crate::ui_settings::remember_recent_project(
            &mut self.state.project.recent_project_paths,
            path,
        );
        if self.state.project.recent_project_paths != before {
            self.persist_ui_settings();
        }
    }

    pub(in crate::app) fn forget_recent_project(&mut self, path: &Path) {
        if crate::ui_settings::forget_recent_project(
            &mut self.state.project.recent_project_paths,
            path,
        ) {
            self.persist_ui_settings();
        }
    }

    /// Asks every sandboxed plugin for its state, all at once and off the
    /// interface thread, so that the wait is the slowest one's and a hung
    /// plugin costs its own timeout, not the interface's. `None` when there
    /// is none.
    pub(in crate::app) fn capture_remote_states(
        &self,
    ) -> Option<impl std::future::Future<Output = Vec<(PluginGuiKey, Option<String>)>>> {
        if self.plugin_remote_handles.is_empty() {
            return None;
        }
        let handles: Vec<_> = self
            .plugin_remote_handles
            .iter()
            .map(|(key, handle)| (*key, handle.clone()))
            .collect();
        Some(async move {
            tokio::task::spawn_blocking(move || {
                use base64::Engine;
                std::thread::scope(|scope| {
                    let asked: Vec<_> = handles
                        .iter()
                        .map(|(key, handle)| {
                            scope.spawn(move || {
                                let state = handle
                                    .request(
                                        foniq_plugin_host::bridge::BridgeRequest::SaveState,
                                        std::time::Duration::from_secs(10),
                                    )
                                    .ok()
                                    .and_then(|response| match response {
                                        foniq_plugin_host::bridge::BridgeResponse::State(Some(
                                            data,
                                        )) => Some(
                                            base64::engine::general_purpose::STANDARD.encode(data),
                                        ),
                                        _ => None,
                                    });
                                (*key, state)
                            })
                        })
                        .collect();
                    asked
                        .into_iter()
                        .zip(&handles)
                        .map(|(asked, (key, _))| asked.join().unwrap_or((*key, None)))
                        .collect()
                })
            })
            .await
            .unwrap_or_default()
        })
    }

    /// Before a save builds its project: the sandboxed plugins' states are
    /// refreshed off the interface thread, then the save resumes as `then`.
    /// `None` when it can go on at once.
    pub(in crate::app) fn refresh_remote_states_first(
        &mut self,
        then: crate::message::AfterRemoteStates,
    ) -> Option<Task<Message>> {
        if self.remote_states_ready {
            return None;
        }
        let capture = self.capture_remote_states()?;
        // The tick asks again until the states are in: one wait is enough.
        if self.remote_states_pending {
            return Some(Task::none());
        }
        self.remote_states_pending = true;
        self.state.status_text = "Reading the plugins' states...".into();
        Some(Task::perform(capture, move |states| {
            Message::RemotePluginStatesCaptured(Box::new(crate::message::RemoteStatesCaptured {
                states,
                then: then.clone(),
            }))
        }))
    }

    /// How often the sandboxed plugins are asked for their states while
    /// the project is open, so that undo finds recent settings.
    const REMOTE_STATES_REFRESH: std::time::Duration = std::time::Duration::from_secs(15);

    /// The periodic read, started by the tick: off the interface thread, and
    /// not while one is out or a save is reading them.
    pub(in crate::app) fn refresh_remote_states_in_background(
        &mut self,
        now: std::time::Instant,
    ) -> Task<Message> {
        if self.remote_states_refreshing
            || self.remote_states_pending
            || self
                .remote_states_refreshed_at
                .is_some_and(|at| now.duration_since(at) < Self::REMOTE_STATES_REFRESH)
        {
            return Task::none();
        }
        let Some(capture) = self.capture_remote_states() else {
            return Task::none();
        };
        self.remote_states_refreshing = true;
        self.remote_states_refreshed_at = Some(now);
        Task::perform(capture, |states| {
            Message::RemotePluginStatesCaptured(Box::new(crate::message::RemoteStatesCaptured {
                states,
                then: crate::message::AfterRemoteStates::Nothing,
            }))
        })
    }

    pub(in crate::app) fn route_remote_states_captured(
        &mut self,
        captured: crate::message::RemoteStatesCaptured,
    ) -> Task<Message> {
        let periodic = matches!(captured.then, crate::message::AfterRemoteStates::Nothing);
        for (key, state) in captured.states {
            // A plugin that gave nothing keeps the last state known.
            // A device removed while the read was out is not brought back.
            if let (Some(state), true) = (state, self.plugin_remote_handles.contains_key(&key)) {
                self.remote_plugin_states.insert(key, state);
            }
        }
        if periodic {
            self.remote_states_refreshing = false;
            return Task::none();
        }
        self.remote_states_pending = false;
        self.remote_states_ready = true;
        let task = match captured.then {
            crate::message::AfterRemoteStates::Nothing => Task::none(),
            crate::message::AfterRemoteStates::Save => self.route_save_project(),
            crate::message::AfterRemoteStates::AutoSave => self.route_auto_save_project(),
            crate::message::AfterRemoteStates::SaveTo(path) => {
                self.route_project_save_path_selected(path)
            }
        };
        self.remote_states_ready = false;
        task
    }

    /// Base64-encoded live state of a plugin device, captured on the
    /// UI thread via the pointer stashed at load time.
    pub(in crate::app) fn capture_device_state(&self, key: PluginGuiKey) -> Option<String> {
        use base64::Engine;
        // Sandboxed plugins live in their own process: ask the bridge for
        // the state instead of dereferencing an in-process pointer.
        // The bridge is asked off this thread (`capture_remote_states`); a
        // hung plugin would otherwise freeze the interface for its timeout.
        if self.plugin_remote_handles.contains_key(&key) {
            return self.remote_plugin_states.get(&key).cloned();
        }
        let ptr = self.plugin_state_ptrs.get(&key)?;
        // SAFETY: `plugin_state_ptrs` only holds pointers of devices still in the project (they
        // are dropped with the device), and saving runs on the UI thread.
        let data = unsafe { foniq_plugin_host::capture_plugin_state(ptr) }?;
        Some(base64::engine::general_purpose::STANDARD.encode(data))
    }

    pub(in crate::app) fn project_from_state(&self) -> Project {
        let tracks = self
            .state
            .project_tracks
            .tracks
            .iter()
            .map(|track| self.track_info_from_ui(track))
            .collect();

        Project {
            demonstration: false,
            armed_midi_track: self.state.midi_recording.armed,
            pitch_view: self.state.view.pitch.to_save(),
            reduced_latency_monitoring: self.state.project_tracks.reduced_latency_monitoring,
            midi_mappings: self.state.project_tracks.midi_mappings.clone(),
            folded_devices: self.folded_devices_to_save(),
            removed_channel_eqs: self.channels_without_eq(),
            cue_markers: self.state.project_tracks.cue_markers.clone(),
            key: self.state.project_tracks.key,
            name: super::window_policy::project_display_name(
                self.state.project.current_path.as_deref(),
            ),
            bpm: self.state.transport.bpm,
            groove_profile: foniq_core::perform::GrooveProfile::default(),
            swing: self.state.perform.project_swing(),
            time_signatures: self.state.transport.meter,
            sample_rate: self.state.transport.sample_rate,
            tracks,
            perform_layout: foniq_project::PerformLayout::Clips,
            view: Some(match self.state.view.workspace {
                crate::state::Workspace::Arrange => foniq_project::ProjectView::Arrange,
                crate::state::Workspace::Perform => foniq_project::ProjectView::Perform,
                crate::state::Workspace::Mix => foniq_project::ProjectView::Mix,
            }),
            launcher_scenes: self.state.perform.clips.launcher_scenes(),
            launcher_tracks: self.state.perform.clips.launcher_tracks(
                self.state
                    .project_tracks
                    .tracks
                    .iter()
                    .chain(
                        self.state
                            .project_tracks
                            .buses
                            .iter()
                            .filter(|b| b.is_group),
                    )
                    .map(|track| track.id),
            ),
            track_heights: self.state.track_heights.saved(
                self.state
                    .project_tracks
                    .tracks
                    .iter()
                    .map(|track| track.id),
            ),
            launcher_clips: self
                .state
                .perform
                .clips
                .clips
                .iter()
                .map(|clip| foniq_project::LauncherClipInfo {
                    id: clip.id,
                    track_id: clip.track_id,
                    row: clip.row,
                    timeline: super::project_sections::timeline_info_from_ui(&clip.timeline),
                    launch: clip.launch,
                })
                .collect(),
            arrange: super::project_sections::timeline_info_from_ui(
                &self.state.arrangement.timeline,
            ),
            master: Some(self.track_info_from_ui(&self.state.project_tracks.master)),
            buses: self
                .state
                .project_tracks
                .buses
                .iter()
                .map(|bus| self.track_info_from_ui(bus))
                .collect(),
            sections: self
                .state
                .perform
                .sections
                .sections
                .iter()
                .map(super::project_sections::section_info_from_ui)
                .collect(),
        }
    }

    /// The full document a save must persist: the editable arrangement
    /// plus clips with missing or unavailable media at load time. Bounce and
    /// export use [`Self::project_from_state`] directly, since unresolved
    /// clips have no audio to render.
    pub(in crate::app) fn project_for_save(&self) -> Project {
        let mut project = self.project_from_state();
        for unresolved in &self.state.project.unresolved_clips {
            // A removed track takes its clips with it; the list keeps them
            // for an undo of the removal.
            let track = unresolved.info.track_id;
            if !project.tracks.iter().any(|saved| saved.id == track) {
                continue;
            }
            if let Some(timeline) = project.timeline_mut(unresolved.location) {
                timeline.clips.push(unresolved.info.clone());
            }
        }
        for track in &self.state.project_tracks.tracks {
            if track.missing_zones.is_empty() {
                continue;
            }
            let saved = project.tracks.iter_mut().find(|saved| saved.id == track.id);
            if let Some(foniq_core::track::InstrumentStateInfo::Sampler { zones, .. }) =
                saved.and_then(|saved| saved.native_instrument.as_mut())
            {
                zones.extend(track.missing_zones.iter().cloned());
            }
        }
        project
    }

    pub(in crate::app) fn apply_saved_project_sources(&mut self, project: &Project) {
        for (location, saved) in project.timelines() {
            if let Some(timeline) =
                super::project_sections::runtime_timeline_mut(&mut self.state, location)
            {
                super::project_sections::apply_timeline_sources(Arc::make_mut(timeline), saved);
            }
        }
        let channels = project
            .tracks
            .iter()
            .chain(&project.buses)
            .chain(&project.master);
        for saved_track in channels {
            let Some(track) = self.state.find_track_mut(saved_track.id) else {
                continue;
            };
            // Saving moves a Grid's samples into the project.
            let patches = track
                .grid
                .as_mut()
                .into_iter()
                .chain(track.effects.iter_mut().filter_map(|e| e.grid.as_mut()));
            for held in patches.flat_map(|patch| &mut patch.samples) {
                let saved = saved_track.grid_samples().find(|saved| {
                    saved.module == held.module
                        && saved.source.display_name() == held.source.display_name()
                });
                if let Some(saved) = saved {
                    held.source = saved.source.clone();
                }
            }
            match &saved_track.native_instrument {
                Some(InstrumentStateInfo::Sampler { source, zones, .. }) => {
                    track.sample_source = source.clone();
                    for (slot, saved) in track.sample_zones.iter_mut().zip(zones) {
                        slot.source = saved.source.clone();
                    }
                }
                Some(InstrumentStateInfo::HybridSynth { table, .. }) => {
                    track.sample_source = table.clone();
                }
                Some(InstrumentStateInfo::DrumRack { pads }) => {
                    for (slot, saved_pad) in track.drum_rack_pads.iter_mut().zip(pads) {
                        slot.source = saved_pad.source.clone();
                    }
                }
                _ => {}
            }
        }
    }
}
