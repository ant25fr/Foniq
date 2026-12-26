//! Rebuilding the app from a loaded project, one step per part of the file.

use super::*;

/// Plugin devices the file holds. They load asynchronously once the built-in
/// rebuild is done, so the steps collect them here and the last one spawns them.
#[derive(Default)]
pub(super) struct PluginRequests {
    pub(super) effects: Vec<(
        TrackId,
        EffectId,
        usize,
        foniq_core::effect::PluginDeviceInfo,
    )>,
    pub(super) instruments: Vec<(TrackId, foniq_core::effect::PluginDeviceInfo)>,
}

impl App {
    /// The document-wide state: layout, launcher, ids, tempo and meter.
    pub(super) fn restore_document(
        &mut self,
        project: &Project,
        unresolved_clips: Vec<crate::message::UnresolvedTimelineClip>,
    ) {
        self.state.project.unresolved_clips = unresolved_clips;
        self.state.track_heights =
            crate::domains::track_heights::TrackHeights::from_saved(&project.track_heights);
        self.state.view.workspace = opening_view(project);
        let mut clips = crate::domains::perform::ClipStore::default();
        clips.clips = project
            .launcher_clips
            .iter()
            .map(|clip| crate::domains::perform::LauncherClip {
                id: clip.id,
                track_id: clip.track_id,
                row: clip.row,
                timeline: Arc::new(super::project_sections::timeline_without_audio(
                    &clip.timeline,
                )),
                launch: clip.launch,
            })
            .collect();
        clips.restore_launcher_tracks(&project.launcher_tracks);
        clips.restore_launcher_scenes(&project.launcher_scenes);
        self.state.perform.clips = Arc::new(clips);
        self.state.perform.sections = Arc::new(
            super::project_sections::section_store_from_project(&project.sections),
        );

        // Seed the global id counter past every persisted id BEFORE
        // anything new is created: loaded ids come from a previous
        // session's counter, and a collision makes two objects
        // answer to the same id (double selection, engine commands
        // hitting both).
        let max_loaded_id = project.max_persisted_id();
        foniq_core::id::ensure_ids_above(max_loaded_id);
        self.state.project.history.clear();
        Arc::make_mut(&mut self.state.project_tracks).reduced_latency_monitoring =
            project.reduced_latency_monitoring;
        Arc::make_mut(&mut self.state.project_tracks).midi_mappings = project.midi_mappings.clone();
        self.state.folded_devices = project.folded_devices.iter().copied().collect();
        self.state.view.pitch.restore(&project.pitch_view);
        Arc::make_mut(&mut self.state.project_tracks).cue_markers = project.cue_markers.clone();
        Arc::make_mut(&mut self.state.project_tracks).key = project.key;
        self.state.cue_marker_selected = None;
        // A file may hold a tempo the engine would refuse: both count alike.
        let bpm = playable_bpm(project.bpm);
        self.state.transport.bpm = bpm;
        self.state.transport.bpm_text = crate::domains::transport::tempo_text(bpm);
        self.state.transport.meter = project.time_signatures;
        self.state.transport.signature_text = None;
        self.send_command(EngineCommand::SetMeterMap(project.time_signatures));
        self.state.perform.set_project_swing(project.swing);
        self.send_command(EngineCommand::SetBpm(bpm));
        self.send_command(EngineCommand::SetProjectSwing(project.swing));
    }

    /// One saved track: its channel, instrument, sends and devices.
    pub(super) fn restore_track(
        &mut self,
        project: &Project,
        track_info: &TrackInfo,
        requests: &mut PluginRequests,
    ) {
        let mut track = ProjectTrack::new_instrument(
            track_info.id,
            track_info.name.clone(),
            track_info.kind,
            track_info.color_index,
        );
        track.gain = track_info.gain;
        track.pan = track_info.pan;
        track.mute = track_info.mute;
        track.solo = track_info.solo;
        track.audio_input_route = track_info.audio_input_route;
        track.input_monitoring = track_info.input_monitoring;
        track.midi_from = track_info.midi_from;
        track.swing_offset = track_info.swing_offset;
        track.track_delay_ms = foniq_core::track::clamp_track_delay_ms(track_info.track_delay_ms);
        track.midi_output = track_info.midi_output;
        let automation =
            super::project_sections::legacy_automation_for_track(project, track_info.id);
        self.state.arrange_content_mut(track_info.id).automation = automation.clone();
        track.instrument_kind = track_info.instrument;
        track.has_instrument = track_info.instrument.is_some();
        if let Some(dev) = plugin_instrument_for_replay(track_info) {
            requests.instruments.push((track_info.id, dev));
        }

        match track.kind {
            TrackKind::Audio => {
                self.send_command(EngineCommand::add_track(track_info.id));
            }
            TrackKind::Midi | TrackKind::Instrument(_) => {
                self.send_command(EngineCommand::add_track(track_info.id));
            }
        }

        self.send_command(EngineCommand::SetTrackGain(track_info.id, track_info.gain));
        self.send_command(EngineCommand::SetTrackPan(track_info.id, track_info.pan));
        self.send_command(EngineCommand::SetTrackMute(track_info.id, track_info.mute));
        self.send_command(EngineCommand::SetTrackSolo(track_info.id, track_info.solo));
        self.send_command(EngineCommand::SetTrackSwingOffset(
            track_info.id,
            track_info.swing_offset,
        ));
        self.send_command(EngineCommand::SetTrackDelay(
            track_info.id,
            foniq_core::track::clamp_track_delay_ms(track_info.track_delay_ms),
        ));
        if track_info.midi_output.is_some() {
            self.send_command(EngineCommand::SetTrackMidiOutput(
                track_info.id,
                track_info.midi_output,
            ));
        }

        if let Some(kind) = track_info.instrument {
            self.set_built_in_instrument(track_info.id, kind);
        }

        self.restore_native_instrument(&mut track, track_info);

        for lane in &automation {
            self.send_command(EngineCommand::SetAutomationLane {
                track_id: track_info.id,
                insertion: foniq_engine::clip_insertion::PreparedAutomationLaneInsertion::new(
                    lane.clone(),
                ),
            });
        }

        track.sends = track_info.sends.clone();
        track.pre_fader_sends = track_info.pre_fader_sends.clone();
        track.output = track_info.output;
        track.frozen_clip = track_info.frozen_clip;
        track.midi_effects = track_info.midi_effects;
        if !track.midi_effects.is_neutral() {
            self.send_command(EngineCommand::SetMidiEffects(
                track.id,
                track.midi_effects.in_key(project.key),
            ));
        }
        if track.frozen_clip.is_some() {
            self.send_command(EngineCommand::SetTrackFrozen(track.id, track.frozen_clip));
        }
        for bus_id in &track_info.pre_fader_sends {
            self.send_command(EngineCommand::SetSendPreFader {
                track_id: track.id,
                bus_id: *bus_id,
                pre_fader: true,
            });
        }
        for (bus_id, amount) in &track_info.sends {
            self.send_command(EngineCommand::SetSend {
                track_id: track_info.id,
                bus_id: *bus_id,
                amount: *amount,
            });
        }

        self.restore_track_effects(&mut track, track_info, requests);

        self.backfill_channel_eq(&mut track, track_info, project);

        let project_tracks = Arc::make_mut(&mut self.state.project_tracks);
        project_tracks.next_track_number = project_tracks
            .next_track_number
            .max(project_tracks.tracks.len() as u32 + 2);
        project_tracks.tracks.push(track);
    }

    fn restore_native_instrument(&mut self, track: &mut ProjectTrack, track_info: &TrackInfo) {
        if let Some(native) = &track_info.native_instrument {
            match native {
                InstrumentStateInfo::SubtractiveSynth { params }
                | InstrumentStateInfo::WavetableSynth { params }
                | InstrumentStateInfo::FmSynth { params }
                | InstrumentStateInfo::PluckedString { params }
                | InstrumentStateInfo::AnalogDrums { params }
                | InstrumentStateInfo::Mallets { params }
                | InstrumentStateInfo::GranularSynth { params } => {
                    let params = restored_instrument_params(params, track_info.instrument);
                    track.instrument_params = params.clone();
                    for (idx, value) in params.iter().copied().enumerate() {
                        self.send_command(EngineCommand::SetInstrumentParam {
                            track_id: track_info.id,
                            param_index: idx,
                            value,
                        });
                    }
                }
                InstrumentStateInfo::Grid { params, patch } => {
                    let patch = patch.sanitized();
                    track.instrument_params = params.clone();
                    self.send_grid_instrument(track_info.id, &patch, params);
                    track.grid = Some(patch);
                }
                InstrumentStateInfo::HybridSynth { params, table } => {
                    let params = restored_instrument_params(params, track_info.instrument);
                    track.instrument_params = params.clone();
                    // Kept even if the file is missing, so saving keeps it.
                    track.sample_source = table.clone();
                    track.sample_name = table.as_ref().map(MediaSourceRef::display_name);
                    for (idx, value) in params.iter().copied().enumerate() {
                        self.send_command(EngineCommand::SetInstrumentParam {
                            track_id: track_info.id,
                            param_index: idx,
                            value,
                        });
                    }
                }
                InstrumentStateInfo::Sampler {
                    params,
                    source,
                    cuts,
                    ..
                } => {
                    let params = restored_instrument_params(params, track_info.instrument);
                    track.instrument_params = params.clone();
                    track.sample_source = source.clone();
                    track.sample_name = source.as_ref().map(MediaSourceRef::display_name);
                    // Sent once the sample is loaded, with its slices.
                    track.sample_cuts = cuts.clone();
                    for (idx, value) in params.iter().copied().enumerate() {
                        self.send_command(EngineCommand::SetInstrumentParam {
                            track_id: track_info.id,
                            param_index: idx,
                            value,
                        });
                    }
                }
                InstrumentStateInfo::DrumRack { pads } => {
                    track.drum_rack_pads = expand_drum_rack_pads(pads);
                    track.selected_drum_pad = 0;
                    for (pad_index, pad) in pads.iter().cloned().enumerate() {
                        self.send_command(EngineCommand::set_drum_rack_pad_state(
                            track_info.id,
                            pad_index,
                            pad,
                        ));
                    }
                }
            }
        }
    }

    fn restore_track_effects(
        &mut self,
        track: &mut ProjectTrack,
        track_info: &TrackInfo,
        requests: &mut PluginRequests,
    ) {
        for (chain_pos, effect_info) in track_info.effects.iter().enumerate() {
            if let Some(dev) = &effect_info.plugin {
                requests
                    .effects
                    .push((track_info.id, effect_info.id, chain_pos, dev.clone()));
                track
                    .effects
                    .push(UiEffect::unavailable_plugin(effect_info));
                continue;
            }
            let fx = foniq_dsp::factory::create_effect_from_info(
                effect_info,
                self.state.transport.sample_rate as f32,
            );
            let descriptors = fx.param_descriptors();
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
                params: restored_effect_params(&effect_info.params, descriptors),
                descriptors,
                plugin_name: None,
                has_plugin_gui: false,
                plugin_ref: None,
                rack: crate::domains::rack::loaded_rack(effect_info),
            };
            let slot = ui_effect.clone();
            track.effects.push(ui_effect);
            self.insert_ui_effect(track_info.id, &slot);
            // The values as restored: see the channel effects above.
            let saved = slot.params.iter().take(effect_info.params.len());
            for (idx, value) in saved.copied().enumerate() {
                self.send_command(EngineCommand::SetEffectParam {
                    track_id: track_info.id,
                    effect_id: effect_info.id,
                    param_index: idx,
                    value,
                });
            }
            self.send_command(EngineCommand::SetEffectBypass {
                track_id: track_info.id,
                effect_id: effect_info.id,
                bypass: effect_info.bypass,
            });
        }
    }

    /// Console model: every channel has its EQ.
    fn backfill_channel_eq(
        &mut self,
        track: &mut ProjectTrack,
        track_info: &TrackInfo,
        project: &Project,
    ) {
        // Console model: every channel has its EQ. Backfill for
        // projects saved before the channel EQ existed, but not where
        // the Producer removed it.
        if !project.removed_channel_eqs.contains(&track_info.id)
            && !track
                .effects
                .iter()
                .any(|e| e.effect_type == EffectType::Eq && e.plugin_ref.is_none())
        {
            let effect_id = EffectId::new();
            let fx = foniq_dsp::factory::create_effect(
                EffectType::Eq,
                self.state.transport.sample_rate as f32,
            );
            let descriptors = fx.param_descriptors();
            track.effects.push(UiEffect {
                grid: None,
                rack: None,
                reconfiguration_failed: false,
                latency_samples: Some(0),
                inactive_sidechains: Default::default(),
                sidechains: Default::default(),
                external_inputs: Default::default(),
                id: effect_id,
                effect_type: EffectType::Eq,
                bypass: false,
                params: descriptors.iter().map(|d| d.default).collect(),
                descriptors,
                plugin_name: None,
                has_plugin_gui: false,
                plugin_ref: None,
            });
            self.insert_built_in_effect(track_info.id, effect_id, EffectType::Eq);
        }
    }

    /// The master bus: gain, effect chain and the channel EQ.
    pub(super) fn restore_master(&mut self, project: &Project, requests: &mut PluginRequests) {
        // Master bus: gain + effect chain from the file, then the
        // channel-EQ backfill for projects saved before the master
        // was a real channel. clear_project_runtime left it bare.
        if let Some(master_info) = &project.master {
            Arc::make_mut(&mut self.state.project_tracks).master.gain = master_info.gain;
            Arc::make_mut(&mut self.state.project_tracks).master.pan = master_info.pan;
            Arc::make_mut(&mut self.state.project_tracks)
                .master
                .color_index = master_info.color_index;
            self.send_command(EngineCommand::SetTrackPan(
                foniq_core::id::TrackId::MASTER,
                master_info.pan,
            ));
            self.send_command(EngineCommand::SetTrackGain(
                TrackId::MASTER,
                master_info.gain,
            ));
            let effects = self.load_saved_effects(
                &master_info.effects,
                TrackId::MASTER,
                &mut requests.effects,
            );
            Arc::make_mut(&mut self.state.project_tracks).master.effects = effects;
            let automation =
                super::project_sections::legacy_automation_for_track(project, TrackId::MASTER);
            self.state.arrange_content_mut(TrackId::MASTER).automation = automation.clone();
            for lane in &automation {
                self.send_command(EngineCommand::SetAutomationLane {
                    track_id: TrackId::MASTER,
                    insertion: foniq_engine::clip_insertion::PreparedAutomationLaneInsertion::new(
                        lane.clone(),
                    ),
                });
            }
        }
        let removed_eqs = &project.removed_channel_eqs;
        if !removed_eqs.contains(&TrackId::MASTER) {
            self.ensure_master_eq();
        }
    }

    /// One return bus: its channel, then its chain.
    pub(super) fn restore_bus(
        &mut self,
        project: &Project,
        bus_info: &TrackInfo,
        requests: &mut PluginRequests,
    ) {
        let removed_eqs = &project.removed_channel_eqs;
        self.send_command(EngineCommand::add_bus(bus_info.id));
        let mut bus = ProjectTrack::new(bus_info.id, bus_info.name.clone(), bus_info.color_index);
        bus.gain = bus_info.gain;
        bus.pan = bus_info.pan;
        bus.mute = bus_info.mute;
        bus.solo = bus_info.solo;
        bus.sends = bus_info.sends.clone();
        bus.is_group = bus_info.is_group;
        bus.folded = bus_info.folded;
        bus.output = bus_info.output;
        bus.pre_fader_sends = bus_info.pre_fader_sends.clone();
        for bus_id in &bus_info.pre_fader_sends {
            self.send_command(EngineCommand::SetSendPreFader {
                track_id: bus_info.id,
                bus_id: *bus_id,
                pre_fader: true,
            });
        }
        for (bus_id, amount) in &bus_info.sends {
            self.send_command(EngineCommand::SetSend {
                track_id: bus_info.id,
                bus_id: *bus_id,
                amount: *amount,
            });
        }
        self.send_command(EngineCommand::SetTrackGain(bus_info.id, bus_info.gain));
        self.send_command(EngineCommand::SetTrackPan(bus_info.id, bus_info.pan));
        self.send_command(EngineCommand::SetTrackMute(bus_info.id, bus_info.mute));
        self.send_command(EngineCommand::SetTrackSolo(bus_info.id, bus_info.solo));
        bus.effects =
            self.load_saved_effects(&bus_info.effects, bus_info.id, &mut requests.effects);
        let automation = super::project_sections::legacy_automation_for_track(project, bus_info.id);
        self.state.arrange_content_mut(bus_info.id).automation = automation.clone();
        for lane in &automation {
            self.send_command(EngineCommand::SetAutomationLane {
                track_id: bus_info.id,
                insertion: foniq_engine::clip_insertion::PreparedAutomationLaneInsertion::new(
                    lane.clone(),
                ),
            });
        }
        Arc::make_mut(&mut self.state.project_tracks)
            .buses
            .push(bus);
        if !removed_eqs.contains(&bus_info.id) {
            self.ensure_channel_eq(bus_info.id);
        }
    }

    /// Audio clips the load hydrated: engine commands and timeline entries.
    pub(super) fn install_loaded_clips(&mut self, clips: Vec<crate::message::LoadedTimelineClip>) {
        for loaded_clip in clips {
            let location = loaded_clip.location;
            let clip = loaded_clip.clip;
            if location == TimelineLocation::Arrange && clip.info.take_lane.is_none() {
                let start_marker = clip
                    .info
                    .resolved_start_marker(clip.audio.num_frames() as u64);
                let source_offset = clip.info.source_offset;
                let mut warp_markers = clip.info.warp_markers.clone();
                let clip_end = if clip.info.loop_enabled {
                    0
                } else {
                    clip.info.duration
                };
                warp_markers.sanitize_for_clip(
                    source_offset,
                    clip.audio.num_frames() as u64,
                    clip_end,
                );
                self.send_command(EngineCommand::AddClip {
                    insertion: foniq_engine::clip_insertion::PreparedClipInsertion::new()
                        .with_muted(clip.info.muted),
                    track_id: clip.info.track_id,
                    clip_id: clip.info.id,
                    audio: Arc::clone(&clip.audio),
                    position: clip.info.position,
                    source_offset: clip.info.source_offset,
                    start_marker,
                    duration: clip.info.duration,
                    gain_envelope: clip.info.gain_envelope.clone(),
                    loop_enabled: clip.info.loop_enabled,
                    loop_start: clip.info.loop_start,
                    loop_end: clip.info.loop_end,
                    linear_gain: clip.info.gain_db.linear(),
                    fades: clip.info.fades,
                    playback_direction: clip.info.playback_direction,
                    warp_markers,
                });
            }
            if self.state.find_track(clip.info.track_id).is_some() {
                if let Some(timeline) =
                    super::project_sections::runtime_timeline_mut(&mut self.state, location)
                {
                    super::project_sections::install_loaded_clip(Arc::make_mut(timeline), clip);
                }
            }
        }
    }

    /// Take-lane names and the MIDI clips of the Arrangement.
    pub(super) fn restore_note_clips(&mut self, project: &Project) {
        super::project_sections::apply_take_lane_names(
            Arc::make_mut(&mut self.state.arrangement.timeline),
            &project.arrange,
        );

        for note_clip in &project.arrange.note_clips {
            let clip = UiNoteClip {
                controllers: note_clip.controllers.clone(),
                muted: note_clip.muted,
                id: note_clip.id,
                name: note_clip.name.clone(),
                position_beats: note_clip.position_beats,
                duration_beats: note_clip.duration_beats,
                notes: note_clip.notes.clone(),
                selected_notes: HashSet::new(),
                start_marker_beats: note_clip.resolved_start_marker_beats(),
                loop_enabled: note_clip.loop_enabled,
                loop_start_beats: note_clip.loop_start_beats,
                loop_end_beats: note_clip.loop_end_beats,
                groove_grid: note_clip.groove_grid,
                scale: note_clip.scale,
                color_index: note_clip.color_index,
            };
            self.send_command(clip.add_command(note_clip.track_id));
            if self.state.find_track(note_clip.track_id).is_some() {
                self.state
                    .arrange_content_mut(note_clip.track_id)
                    .note_clips
                    .push(clip);
            }
        }
    }

    /// The samples of samplers and drum rack pads.
    pub(super) fn restore_samples(
        &mut self,
        sampler_samples: Vec<crate::message::LoadedSamplerData>,
        sampler_zones: Vec<crate::message::LoadedSamplerZone>,
        drum_rack_pad_samples: Vec<crate::message::LoadedDrumRackPadData>,
    ) {
        for sampler in sampler_samples {
            if let Some(track) = self.state.find_track_mut(sampler.track_id) {
                track.sample_name = Some(sampler.name.clone());
                track.sample_source = Some(sampler.source.clone());
                track.sample_audio = Some(Arc::clone(&sampler.audio));
            }
            self.send_command(EngineCommand::LoadSamplerSample {
                track_id: sampler.track_id,
                sample: sampler.audio,
                sample_name: sampler.name,
            });
        }

        for zone in sampler_zones {
            if let Some(track) = self.state.find_track_mut(zone.track_id) {
                track.sample_zones.push(crate::state::UiSampleZone {
                    name: zone.name.clone(),
                    source: zone.source.clone(),
                    audio: Arc::clone(&zone.audio),
                    spec: zone.spec,
                });
            }
            self.send_command(EngineCommand::AddSamplerZone {
                track_id: zone.track_id,
                sample: zone.audio,
                sample_name: zone.name,
                spec: zone.spec,
            });
        }

        for pad in drum_rack_pad_samples {
            if let Some(track) = self.state.find_track_mut(pad.track_id) {
                if let Some(slot) = track.drum_rack_pads.get_mut(pad.pad_index) {
                    *slot = UiDrumPad::from_state(&pad.state);
                    slot.name = Some(pad.name.clone());
                    slot.audio = Some(Arc::clone(&pad.audio));
                }
            }
            self.send_command(EngineCommand::set_drum_rack_pad_state(
                pad.track_id,
                pad.pad_index,
                pad.state,
            ));
            self.send_command(EngineCommand::LoadDrumRackPadSample {
                track_id: pad.track_id,
                pad_index: pad.pad_index,
                sample: pad.audio,
                sample_name: pad.name,
            });
        }
    }

    /// Selection, title, status and the plugin loads that follow.
    pub(super) fn finish_load(
        &mut self,
        project: &Project,
        path: &Path,
        warnings: &[String],
        remote_provenance: Option<String>,
        saved_layout: foniq_project::PerformLayout,
        requests: PluginRequests,
    ) {
        self.load_saved_modulators(project);

        self.state.arrangement.selected_track = self
            .state
            .project_tracks
            .tracks
            .first()
            .map(|track| track.id);
        self.state.perform.clip_editor.selected =
            self.state.perform.clips.clips.first().map(|clip| clip.id);
        self.state.arrangement.selected_track = self
            .state
            .perform
            .clips
            .clips
            .first()
            .map(|clip| clip.track_id)
            .or(self.state.arrangement.selected_track);
        self.state.perform.sync_selected_timeline_editor();
        self.state
            .perform
            .sync_project_tracks(&self.state.project_tracks.tracks);
        // An imported DAWproject is a new unsaved FONIQ project, not a file
        // Save could write back to; so is a demonstration, which is to stay
        // as it was shipped.
        let imported = foniq_dawproject::is_dawproject(path)
            || foniq_als::is_als(path)
            || foniq_midi_project::is_midi(path)
            || foniq_flp::is_flp(path);
        let demonstration = project.demonstration;
        self.state.project.current_path = (!imported && !demonstration).then(|| path.to_path_buf());
        self.state.project.dirty = imported;
        self.save_runtime.reset_document();
        let provenance_suffix = remote_provenance
            .map(|label| format!(" · Remote source {label}"))
            .unwrap_or_default();
        self.state.status_text = if warnings.is_empty() {
            format!("Opened {}{provenance_suffix}", path.display())
        } else {
            format!(
                "Opened {} with {} warning(s){provenance_suffix}",
                path.display(),
                warnings.len()
            )
        };

        if demonstration {
            self.state.status_text = if crate::domains::welcome::is_template(path) {
                "New project from your template: Save keeps your own copy".into()
            } else {
                "Opened a demonstration as a new project: Save keeps your own copy".into()
            };
        }

        // A hand-edited or imported file may scatter a group's tracks.
        Arc::make_mut(&mut self.state.project_tracks).gather_groups();

        self.state.audio_recording.monitor_track = self.persisted_monitor_on_track();
        if let Err(error) = self.sync_audio_input_runtime() {
            self.state.status_text = format!(
                "{} · Input monitoring unavailable: {error}",
                self.state.status_text
            );
        }
        self.adopt_clip_layout(saved_layout);

        self.spawn_project_plugin_loads(requests.effects, requests.instruments);
    }
}
