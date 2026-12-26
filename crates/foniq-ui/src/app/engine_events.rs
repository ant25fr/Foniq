//! UI-thread consumption of audio-engine events.

use foniq_engine::events::EngineEvent;
use foniq_engine::events::{
    AutomationGestureChangedEvent, AutomationOverrideChangedEvent, InstrumentNoteInputEvent,
    MeteringEvent, PerformanceCaptureStartedEvent, SourceNoteInputEvent, TrackMeterEvent,
    TrackMuteChangedEvent, TrackNoteActivityEvent,
};

use crate::domains::perform::CapturedTimelineSource;
use crate::state::AuditionMode;

use super::*;

fn apply_performed_note(perform: &mut crate::domains::perform::PerformState, event: EngineEvent) {
    match event {
        EngineEvent::SourceNoteInput(SourceNoteInputEvent {
            track_id,
            pitch,
            velocity,
            on,
            position,
        }) => {
            perform.clip_record.note_input(
                track_id,
                pitch,
                velocity,
                on,
                position.effective_at_samples,
            );
        }
        EngineEvent::InstrumentNoteInput(InstrumentNoteInputEvent {
            track_id,
            pitch,
            velocity,
            on,
            effective_at_samples,
            ..
        }) => {
            perform
                .capture
                .input_note(track_id, pitch, velocity, on, effective_at_samples);
        }
        _ => {}
    }
}

fn active_audition_status(status: &str) -> bool {
    matches!(
        status,
        RAW_AUDITION_PLAYING | WARP_AUDITION_PLAYING | WARP_AUDITION_PREPARING
    )
}

fn apply_drum_pad_flash(
    view: &mut crate::state::ViewState,
    event: &EngineEvent,
    now: std::time::Instant,
) {
    match event {
        EngineEvent::TrackNoteActivity(TrackNoteActivityEvent {
            track_id,
            triggered_notes,
        }) => {
            let mut notes = *triggered_notes;
            while notes != 0 {
                let pitch = notes.trailing_zeros() as u8;
                view.trigger_drum_pad_flash(*track_id, pitch, now);
                notes &= notes - 1;
            }
        }
        EngineEvent::InstrumentNoteInput(InstrumentNoteInputEvent {
            track_id,
            pitch,
            on: true,
            ..
        }) => view.trigger_drum_pad_flash(*track_id, *pitch, now),
        _ => {}
    }
}

fn apply_clip_resync(
    state: &mut crate::state::AppState,
    snapshot: foniq_engine::events::ClipTrackState,
) {
    state
        .perform
        .clip_editor
        .resync_track(snapshot, &state.perform.clips);
    state
        .perform
        .capture
        .signature_changed(snapshot.meter.signature, snapshot.meter.anchor);

    if state.perform.clip_editor.next_request <= snapshot.through_request {
        state.transport.follow_engine(snapshot.transport_playing);
    }
    let source = state
        .perform
        .clip_editor
        .playing
        .get(&snapshot.track_id)
        .map(|clip| CapturedTimelineSource::from_clip(clip, state.transport.samples_per_beat()));
    state.perform.capture.clip_transition(
        snapshot.track_id,
        source,
        snapshot.effective_at_samples,
        snapshot.playing.map_or(0, |active| active.position),
    );
}

/// How fast a level meter falls once its signal drops.
const METER_FALL_DB_PER_SECOND: f32 = 24.0;

impl App {
    pub(super) fn observe_track_meter(
        &mut self,
        track_id: foniq_core::id::TrackId,
        peak_l: f32,
        peak_r: f32,
    ) {
        let peaks = self.track_meter_peaks.entry(track_id).or_default();
        peaks.0 = peak_l.max(peaks.0);
        peaks.1 = peak_r.max(peaks.1);
        if peak_l >= 1.0 || peak_r >= 1.0 {
            self.track_clip_at
                .insert(track_id, std::time::Instant::now());
        }
    }

    /// Whether the channel's meter shows its clip witness. As in Live, it
    /// stays lit until clicked ([`Message::ClearClipWitness`]), however long
    /// ago the channel clipped.
    pub(super) fn track_clipped(
        &self,
        track_id: foniq_core::id::TrackId,
        _now: std::time::Instant,
    ) -> bool {
        self.track_clip_at.contains_key(&track_id)
    }

    /// Lets every meter fall by the time gone since it last did. The rate
    /// does not depend on how many readings arrive, so not on the audio
    /// buffer's size.
    pub(super) fn fall_meters(&mut self, now: std::time::Instant) {
        let Some(then) = self.meters_fell_at.replace(now) else {
            return;
        };
        let seconds = now.saturating_duration_since(then).as_secs_f32();
        let left = foniq_core::level::db_to_amplitude(-METER_FALL_DB_PER_SECOND * seconds);
        let fall = |peak: &mut f32| {
            *peak *= left;
            // Under the meters' floor there is nothing left to show.
            if *peak < 1e-5 {
                *peak = 0.0;
            }
        };
        for (left, right) in self.track_meter_peaks.values_mut() {
            fall(left);
            fall(right);
        }
        fall(&mut self.state.peak_l);
        fall(&mut self.state.peak_r);
    }

    pub(super) fn poll_engine_events(&mut self) {
        self.fall_meters(std::time::Instant::now());
        if let Some(command) = self
            .state
            .perform
            .clip_record
            .arm_audio_when_ready(self.input_bridge.record_start_position())
        {
            self.send_command(command);
        }
        let mut completed_captures = Vec::new();
        {
            while let Some(event) = self.event_rx.as_mut().and_then(|rx| rx.pop().ok()) {
                apply_drum_pad_flash(&mut self.state.view, &event, std::time::Instant::now());
                match event {
                    EngineEvent::EffectMeter {
                        track_id,
                        effect_id,
                        generation,
                        input,
                        output,
                    } => {
                        self.accept_device_meter(track_id, effect_id, generation, input, output);
                    }
                    EngineEvent::EffectAnalysis {
                        track_id,
                        effect_id,
                        generation,
                        meter,
                    } => self.accept_device_analysis(track_id, effect_id, generation, meter),
                    EngineEvent::MidiInputStamped { token, position } => {
                        self.place_recorded_key(token, position);
                    }
                    EngineEvent::EffectBandSpectra {
                        track_id,
                        effect_id,
                        generation,
                        meter,
                    } => self.accept_device_band_spectra(track_id, effect_id, generation, meter),
                    EngineEvent::EffectKey {
                        track_id,
                        effect_id,
                        generation,
                        meter,
                    } => self.accept_device_key(track_id, effect_id, generation, meter),
                    EngineEvent::SamplerPlayheads {
                        track_id,
                        generation,
                        heads,
                    } => {
                        if self.device_meters.channel == Some(track_id)
                            && self.device_meters.generation == generation
                        {
                            self.device_meters.playheads = heads;
                        }
                    }
                    EngineEvent::EffectScope {
                        track_id,
                        effect_id,
                        generation,
                        meter,
                    } => self.accept_device_scope(track_id, effect_id, generation, meter),
                    EngineEvent::EffectDynamics {
                        track_id,
                        effect_id,
                        generation,
                        meter,
                    } => self.accept_device_dynamics(track_id, effect_id, generation, meter),
                    EngineEvent::ClipInsertionStorageRequested(request) => request.fulfill(),
                    EngineEvent::ClipInsertionCompleted(completed) => {
                        if completed.outcome
                            == foniq_engine::clip_insertion::ClipInsertionOutcome::Abandoned
                        {
                            self.state.status_text = match completed.target {
                                foniq_engine::clip_insertion::ClipInsertionTarget::Clip(_) => "Clip or note insertion was abandoned",
                                foniq_engine::clip_insertion::ClipInsertionTarget::AutomationLane(_) => "Automation lane edit was abandoned",
                            }.into();
                        }
                        drop(completed);
                    }
                    EngineEvent::RetiredEffectStorage(storage) => drop(storage),
                    EngineEvent::DeviceReconfigurationRetired { device, reason } => {
                        drop((device, reason));
                    }
                    EngineEvent::DeviceReconfiguration(device) => {
                        self.reconfigure_device_timing(device)
                    }
                    EngineEvent::CompensationFailed { reason } => self.state.status_text = reason,
                    EngineEvent::CompensationInvalid {
                        track_id,
                        effect_id,
                        reason,
                    } => {
                        let name = self
                            .state
                            .find_track(track_id)
                            .map(|track| {
                                effect_id
                                    .and_then(|id| {
                                        track.effects.iter().find(|effect| effect.id == id)
                                    })
                                    .map(|effect| {
                                        effect
                                            .plugin_name
                                            .as_deref()
                                            .unwrap_or_else(|| effect.effect_type.name())
                                    })
                                    .unwrap_or(&track.name)
                            })
                            .unwrap_or("Unavailable channel");
                        self.state.status_text = format!("{name}: {reason}");
                    }
                    EngineEvent::RetiredAutomationLane(lane) => drop(lane),
                    EngineEvent::RetiredAudioBuffer(audio) => drop(audio),
                    EngineEvent::RetiredAudioClip(clip) => drop(clip),
                    EngineEvent::RetiredNoteClip(clip) => drop(clip),
                    EngineEvent::RetiredWarpMarkers(markers) => drop(markers),
                    EngineEvent::RetiredGainEnvelope(envelope) => drop(envelope),
                    EngineEvent::RetiredTrackOrder(order) => drop(order),
                    EngineEvent::RetiredInstrumentMedia(owners) => {
                        self.sample_retirement.retire(owners)
                    }
                    EngineEvent::RetiredChannel(channel) => {
                        drop(channel);
                    }
                    EngineEvent::RoutingRetired(plan) => drop(plan),
                    EngineEvent::SidechainInputMeter {
                        effect_id,
                        input_id,
                        peak_l,
                        peak_r,
                    } => {
                        self.state
                            .devices
                            .sidechain_meters
                            .insert((effect_id, input_id), (peak_l, peak_r));
                    }
                    event @ (EngineEvent::ClipRecordArmed { .. }
                    | EngineEvent::ClipRecordStarted { .. }
                    | EngineEvent::ClipRecordStopped { .. }) => self.clip_record_event(event),
                    EngineEvent::DeviceProcessingFailed {
                        track_id,
                        effect_id: _,
                        reason,
                    } => {
                        let track = self
                            .state
                            .find_track(track_id)
                            .map_or("a track", |track| track.name.as_str());
                        self.state.status_text =
                            format!("Device processing failed on '{track}': {reason}");
                    }
                    EngineEvent::DisposeEffect(cell) => {
                        // Plugin teardown remains on the UI thread.
                        drop(cell.take());
                    }
                    EngineEvent::DisposeInstrument(cell) => drop(cell.take()),
                    EngineEvent::PlaybackPosition(pos) => {
                        self.state.transport.position_samples = pos;
                    }
                    EngineEvent::PerformancePosition(pos) => {
                        self.state.perform.performance_position_samples = pos;
                        self.state.perform.performance_clock.observe(
                            pos,
                            self.state.transport.bpm,
                            self.state.transport.sample_rate,
                        );
                    }
                    EngineEvent::Loudness(loudness) => self.state.loudness = loudness,
                    EngineEvent::Metering(MeteringEvent { peak_l, peak_r, .. }) => {
                        self.state
                            .output_hold
                            .observe(peak_l.max(peak_r), std::time::Instant::now());
                        self.state.peak_l = peak_l.max(self.state.peak_l);
                        self.state.peak_r = peak_r.max(self.state.peak_r);
                        self.track_meter_peaks.insert(
                            foniq_core::id::TrackId::MASTER,
                            (self.state.peak_l, self.state.peak_r),
                        );
                        if self.state.peak_l >= 1.0 || self.state.peak_r >= 1.0 {
                            self.track_clip_at
                                .insert(foniq_core::id::TrackId::MASTER, std::time::Instant::now());
                        }
                    }
                    EngineEvent::ClipQueued {
                        request_id,
                        track_id,
                        clip_id,
                    } => {
                        self.state
                            .perform
                            .clip_editor
                            .queue_request(track_id, clip_id, request_id);
                    }
                    EngineEvent::ClipEventsDropped { total } => {
                        self.state.status_text = format!("Clip events lost ({total}); launcher state will resync. Capture may be incomplete");
                    }
                    EngineEvent::ClipStateResynced(snapshot) => {
                        apply_clip_resync(&mut self.state, snapshot)
                    }
                    EngineEvent::ClipBatchRetired(retired) => drop(retired),
                    EngineEvent::ClipRequestRetired(retired) => {
                        self.state
                            .perform
                            .clip_editor
                            .pending
                            .remove(&retired.request_id);
                    }
                    EngineEvent::ClipSourceRefreshed {
                        track_id,
                        request_id,
                        position,
                        effective_at_samples,
                    } => {
                        let spb = self.state.transport.samples_per_beat();
                        let perform = &mut self.state.perform;
                        let source = perform
                            .clip_editor
                            .source_refreshed(
                                track_id,
                                request_id,
                                position,
                                effective_at_samples,
                                &perform.clips,
                            )
                            .map(|clip| CapturedTimelineSource::from_clip(clip, spb));
                        if let Some(source) = source {
                            perform.capture.clip_transition(
                                track_id,
                                Some(source),
                                effective_at_samples,
                                position,
                            );
                        }
                    }
                    EngineEvent::ClipCaptureSource {
                        track_id,
                        position,
                        effective_at_samples,
                    } => {
                        self.state.perform.clip_editor.anchor(
                            track_id,
                            position,
                            effective_at_samples,
                        );
                        let spb = self.state.transport.samples_per_beat();
                        let source = self
                            .state
                            .perform
                            .clip_editor
                            .playing
                            .get(&track_id)
                            .map(|clip| CapturedTimelineSource::from_clip(clip, spb));
                        self.state.perform.capture.clip_transition(
                            track_id,
                            source,
                            effective_at_samples,
                            position,
                        );
                    }
                    EngineEvent::ClipTransitioned {
                        track_id,
                        request_id,
                        retired,
                        effective_at_samples,
                        start_position,
                        ..
                    } => {
                        let editor = &mut self.state.perform.clip_editor;
                        editor.acknowledge_transition(track_id, request_id);
                        if let Some(clip) = editor.pending.remove(&request_id) {
                            editor.playing.insert(track_id, clip);
                            editor.anchor(track_id, start_position, effective_at_samples);
                        } else {
                            editor.playing.remove(&track_id);
                        }
                        let spb = self.state.transport.samples_per_beat();
                        let source = editor
                            .playing
                            .get(&track_id)
                            .map(|clip| CapturedTimelineSource::from_clip(clip, spb));
                        self.state.perform.capture.clip_transition(
                            track_id,
                            source,
                            effective_at_samples,
                            start_position,
                        );
                        drop(retired);
                    }
                    EngineEvent::PlaybackStopped => {
                        // The engine's report, not a request, so none of the
                        // checks a user's Stop goes through apply.
                        let ctx = self.transport_ctx();
                        self.state.transport.update(
                            crate::domains::transport::TransportMsg::EngineStopped,
                            &mut crate::domains::EngineTx(&mut self.cmd_tx),
                            ctx,
                        );
                        let editor = &mut self.state.perform.clip_editor;
                        editor.resume = editor
                            .playing
                            .iter()
                            .map(|(track, clip)| (*track, clip.id))
                            .collect();
                        self.state.perform.clip_editor.running = false;
                        self.state.perform.clip_editor.awaited_tempo = None;
                        self.state.perform.clip_editor.awaited_signature = None;
                        // The next performance counts its bars from its start.
                        let meter = &mut self.state.perform.clip_editor.meter;
                        (meter.anchor, meter.bar) = (0, 0);
                        self.state.perform.clip_editor.playing.clear();
                        self.state.perform.clip_editor.started_at.clear();
                        self.state.perform.clip_editor.clear_queue();
                        self.state.perform.clip_editor.pending.clear();
                        // A relaunched Clip starts its follow actions over;
                        // keeping the fired periods would skip the first one.
                        self.state.perform.clip_editor.followed.clear();
                    }
                    EngineEvent::PlaybackStarted => self.state.transport.follow_engine(true),
                    EngineEvent::AuditionStopped => {
                        self.state.browser.stop_audition_state();
                        if active_audition_status(&self.state.status_text) {
                            self.state.status_text = "Audition finished".into();
                        }
                    }
                    EngineEvent::AuditionQueued => {
                        self.state.browser.audition_loading = false;
                        self.state.browser.audition_playing = false;
                        self.state.browser.audition_queued = true;
                    }
                    EngineEvent::AuditionStarted => {
                        self.state.browser.audition_position_frames = 0;
                        self.state.browser.audition_queued = false;
                        self.state.browser.audition_playing = true;
                        let playback_mode = self
                            .state
                            .browser
                            .audition_playback_mode
                            .unwrap_or(self.state.browser.audition_mode);
                        let preparing_warp = playback_mode == AuditionMode::Raw
                            && self.state.browser.audition_mode == AuditionMode::Warp;
                        if !preparing_warp {
                            self.state.browser.audition_loading = false;
                        }
                        self.state.status_text = match playback_mode {
                            AuditionMode::Raw if preparing_warp => WARP_AUDITION_PREPARING.into(),
                            AuditionMode::Raw => RAW_AUDITION_PLAYING.into(),
                            AuditionMode::Warp => WARP_AUDITION_PLAYING.into(),
                        };
                    }
                    EngineEvent::AuditionPosition(position_frames) => {
                        self.state.browser.audition_position_frames = position_frames;
                    }
                    EngineEvent::TrackMeter(TrackMeterEvent {
                        track_id,
                        peak_l,
                        peak_r,
                    }) => {
                        self.observe_track_meter(track_id, peak_l, peak_r);
                    }
                    EngineEvent::TrackNoteActivity(_) => {}
                    EngineEvent::TrackMuteChanged(TrackMuteChangedEvent {
                        track_id,
                        muted,
                        effective_at_samples,
                    }) => {
                        self.state.perform.capture.track_mute_changed(
                            track_id,
                            muted,
                            effective_at_samples,
                        );
                        if let Some(track) = self.state.find_track_mut(track_id) {
                            track.mute = muted;
                        }
                    }
                    EngineEvent::AutomationOverrideChanged(AutomationOverrideChangedEvent {
                        track_id,
                        target,
                        overridden,
                    }) => {
                        self.state
                            .automation_ui
                            .set_override(track_id, target, overridden);
                    }
                    EngineEvent::AutomationGestureChanged(AutomationGestureChangedEvent {
                        track_id,
                        target,
                        normalized_value,
                        phase,
                        effective_at_samples,
                    }) => {
                        self.state.perform.capture.automation_changed(
                            track_id,
                            target,
                            normalized_value,
                            phase,
                            effective_at_samples,
                        );
                    }
                    event @ (EngineEvent::SourceNoteInput(_)
                    | EngineEvent::InstrumentNoteInput(_)) => {
                        apply_performed_note(&mut self.state.perform, event)
                    }
                    EngineEvent::PerformanceCaptureStarted(PerformanceCaptureStartedEvent {
                        effective_at_samples,
                        ..
                    }) => {
                        self.state.perform.capture.start(effective_at_samples);
                        let signature = self.state.perform.clip_editor.meter.signature;
                        self.state
                            .perform
                            .capture
                            .signature_changed(signature, effective_at_samples);
                        self.state.status_text = "Capture recording into Arrange".into();
                    }
                    EngineEvent::PerformanceCaptureStopped {
                        effective_at_samples,
                    } => {
                        if self.state.perform.capture.is_active() {
                            completed_captures
                                .push(self.state.perform.capture.finish(effective_at_samples));
                        }
                    }
                    EngineEvent::CaptureTimingRetired(offsets) => drop(offsets),
                    EngineEvent::PresentationCancelled => {}
                }
            }
        }
        self.refresh_clip_record(self.state.perform.performance_position_samples);
        for completed in completed_captures {
            self.finish_performance_capture(completed);
        }
        self.sample_retirement.reap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use foniq_core::id::TrackId;

    #[test]
    fn blocked_engine_transition_returns_owner_and_recovers_the_actual_launcher_state() {
        use crate::domains::perform::clip_record::empty_midi_clip;
        use foniq_core::id::ClipId;
        use foniq_core::perform::MusicalBoundary;
        use foniq_engine::commands::EngineCommand;
        let (mut engine, mut commands, mut events) = foniq_engine::engine::AudioEngine::new();
        let track = TrackId::new();
        commands.push(EngineCommand::add_track(track)).unwrap();
        commands.push(EngineCommand::SetSampleRate(8)).unwrap();
        commands.push(EngineCommand::SetBpm(120.0)).unwrap();
        for _ in 0..foniq_core::constants::RING_BUFFER_CAPACITY {
            engine.process_block(foniq_engine::engine::AudioProcessBlock::new(&mut [], 1));
        }
        let clip = empty_midi_clip(ClipId::new(), track, 0, "Take".into(), 4.0);
        let mut state = AppState::default();
        Arc::make_mut(&mut state.perform.clips)
            .clips
            .push(clip.clone());
        state.perform.clip_editor.pending.insert(1, clip.clone());
        state.perform.clip_editor.next_request = 1;
        state
            .perform
            .clip_editor
            .queue_request(track, Some(clip.id), 1);
        state.perform.clip_editor.running = true;
        commands
            .push(EngineCommand::QueueClips {
                clips: vec![clip.prepare(1, 4.0)],
                quantization: MusicalBoundary::Immediate,
            })
            .unwrap();
        engine.process_block(foniq_engine::engine::AudioProcessBlock::new(
            &mut [0.0; 1],
            1,
        ));
        let mut observed_drop = false;
        let mut observed_transition = false;
        for _ in 0..4 {
            while let Ok(event) = events.pop() {
                match event {
                    EngineEvent::ClipEventsDropped { total } => observed_drop |= total > 0,
                    EngineEvent::ClipStateResynced(snapshot) => {
                        apply_clip_resync(&mut state, snapshot)
                    }
                    EngineEvent::ClipTransitioned { retired, .. } => {
                        assert!(retired.is_some());
                        observed_transition = true;
                    }
                    _ => {}
                }
            }
            engine.process_block(foniq_engine::engine::AudioProcessBlock::new(
                &mut [0.0; 1],
                1,
            ));
        }
        assert!(observed_drop);
        assert!(observed_transition);
        assert_eq!(state.perform.clip_editor.playing[&track].id, clip.id);
        assert!(state.perform.clip_editor.queued.is_empty());
        assert!(state.perform.clip_editor.pending.is_empty());
        assert!(state.perform.clip_editor.running);
        assert!(
            state.transport.is_playing(),
            "a lost PlaybackStarted must also recover"
        );
        assert!(state.perform.clip_editor.started_at.contains_key(&track));
    }

    #[test]
    fn resync_restarts_capture_from_the_recovered_local_position() {
        use foniq_core::id::ClipId;
        use foniq_engine::events::{ClipPlayingState, ClipTrackState};
        let track = TrackId::new();
        let mut clip = crate::domains::perform::clip_record::empty_midi_clip(
            ClipId::new(),
            track,
            0,
            "Take".into(),
            4.0,
        );
        Arc::make_mut(&mut clip.timeline).ensure(track).note_clips[0]
            .notes
            .push(foniq_core::midi::MidiNote {
                play: Default::default(),
                pitch: 42,
                velocity: 100,
                start_beat: 1.0,
                duration_beats: 0.5,
            });
        let mut state = AppState::default();
        state.transport.sample_rate = 8;
        state.transport.bpm = 120.0;
        state.perform.capture.phase = crate::domains::perform::CapturePhase::Starting;
        state.perform.capture.prepare(0, 8, 120.0);
        state.perform.capture.start(0);
        state.perform.clip_editor.pending.insert(1, clip.clone());
        state.perform.clip_editor.next_request = 1;
        apply_clip_resync(
            &mut state,
            ClipTrackState {
                track_id: track,
                playing: Some(ClipPlayingState {
                    clip_id: clip.id,
                    request_id: 1,
                    position: 4,
                }),
                queued: None,
                through_request: 1,
                effective_at_samples: 8,
                running: true,
                transport_playing: true,
                tempo_bits: 0,
                meter: Default::default(),
            },
        );
        let captured = state.perform.capture.finish(12).unwrap().materialize();
        let notes = &captured.by_track[&track].note_clips[0].notes;
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].pitch, 42);
        assert_eq!(captured.by_track[&track].note_clips[0].position_beats, 2.0);
    }

    #[test]
    fn arrange_stopping_on_its_own_shows_stopped_back_where_play_started() {
        let mut app = crate::app::test_support::app();
        let (mut events, received) = rtrb::RingBuffer::new(4);
        app.event_rx = Some(received);
        app.state.transport.playback = crate::state::PlaybackPhase::Playing;
        app.state.transport.play_start_beats = 1.0;
        app.state.transport.position_samples = 90_000;

        events.push(EngineEvent::PlaybackStopped).unwrap();
        app.poll_engine_events();

        assert!(!app.state.transport.is_playing());
        assert_eq!(app.state.transport.position_samples, 22_050);
    }

    #[test]
    fn audition_completion_recognizes_every_canonical_playing_status() {
        for status in [
            RAW_AUDITION_PLAYING,
            WARP_AUDITION_PLAYING,
            WARP_AUDITION_PREPARING,
        ] {
            assert!(active_audition_status(status));
        }
        assert!(!active_audition_status("Audition unavailable"));
    }

    #[test]
    fn every_drum_pad_feedback_event_path_drives_the_same_flash_state() {
        let track_id = TrackId::new();
        let now = std::time::Instant::now();
        let mut view = crate::state::ViewState::default();
        let clip_activity = EngineEvent::TrackNoteActivity(TrackNoteActivityEvent {
            track_id,
            triggered_notes: (1u128 << 41) | (1u128 << 44),
        });
        let input = EngineEvent::InstrumentNoteInput(InstrumentNoteInputEvent {
            track_id,
            pitch: 43,
            velocity: 100,
            on: true,
            effective_at_samples: 0,
        });
        let input_note_off = EngineEvent::InstrumentNoteInput(InstrumentNoteInputEvent {
            track_id,
            pitch: 45,
            velocity: 0,
            on: false,
            effective_at_samples: 0,
        });

        apply_drum_pad_flash(&mut view, &clip_activity, now);
        apply_drum_pad_flash(&mut view, &input, now);
        apply_drum_pad_flash(&mut view, &input_note_off, now);

        assert!(view.drum_pad_is_flashing(track_id, 41, now));
        assert!(view.drum_pad_is_flashing(track_id, 43, now));
        assert!(view.drum_pad_is_flashing(track_id, 44, now));
        assert!(!view.drum_pad_is_flashing(track_id, 45, now));
    }
}

#[cfg(test)]
#[path = "compensation_recording_tests.rs"]
mod compensation_recording_tests;

#[cfg(test)]
#[path = "recording_observation_tests.rs"]
mod recording_observation_tests;

#[cfg(test)]
#[path = "clip_length_change_tests.rs"]
mod clip_length_change_tests;

#[cfg(test)]
#[path = "meter_clip_witness_tests.rs"]
mod meter_clip_witness_tests;
