//! Building the engine and the ring ends the UI thread keeps.

use super::*;

impl AudioEngine {
    /// Create a new audio engine.
    ///
    /// Returns `(engine, command_producer, event_consumer)`.  The caller
    /// should move `engine` to the audio thread and keep the producer /
    /// consumer on the UI thread.
    #[allow(
        clippy::expect_used,
        reason = "built once at startup from a fixed one-channel graph, off the audio thread"
    )]
    pub fn new() -> (Self, Producer<EngineCommand>, Consumer<EngineEvent>) {
        let (cmd_tx, cmd_rx) = RingBuffer::<EngineCommand>::new(RING_BUFFER_CAPACITY);
        let (transport_tx, transport_rx) = crate::transport_ring::transport_ring();
        let (live_note_tx, live_note_rx) = crate::live_midi::live_note_ring();
        let (midi_out_tx, midi_out_rx) = crate::midi_out::midi_out_ring();
        let (event_tx, event_rx) = RingBuffer::<EngineEvent>::new(RING_BUFFER_CAPACITY);
        let (effect_spectrum, [effect_spectrum_rx, effect_spectrum_second_rx]) =
            crate::effect_spectrum::EffectSpectrumTap::new(SPECTRUM_RING_CAPACITY);
        let (side_spectrum, [side_spectrum_rx, _]) =
            crate::effect_spectrum::EffectSpectrumTap::new_side(SPECTRUM_RING_CAPACITY);
        let (mid_spectrum, [mid_spectrum_rx, _]) =
            crate::effect_spectrum::EffectSpectrumTap::new(SPECTRUM_RING_CAPACITY);

        let engine = Self {
            routing: crate::routing::PreparedRouting::prepare(
                &[foniq_core::routing::RoutingChannel {
                    id: TrackId::MASTER,
                    is_bus: true,
                    effects: vec![],
                    sends: vec![],
                    output: None,
                    midi_from: None,
                }],
                crate::routing::MAX_BLOCK_FRAMES,
            )
            .expect("static master routing is valid"),
            project_routing_published: false,
            bootstrap_routing: None,
            scheduled_presentation: Vec::with_capacity(
                presentation_queue::PRESENTATION_EVENT_CAPACITY,
            ),
            capture_replay: None,
            presentation_state: presentation_state::PresentationState::default(),
            capture_lifecycle: capture_lifecycle::CaptureLifecycle::default(),
            pending_source_cleanup: false,
            compensation_callback_heard_start: 0,
            capture_clip_positions: Vec::with_capacity(
                presentation_queue::PRESENTATION_EVENT_CAPACITY,
            ),
            device_handoff: device_handoff::DeviceHandoffState::default(),
            compensation_plan: compensation_plan::CompensationPlanState::default(),
            output_gate: output_gate::OutputGate::default(),
            retired_routing: None,
            pending_bus_cleanup: None,
            pending_retirements: RetirementQueue::new(),
            pending_clip_insertion: None,
            channel_retirement: crate::retirement::ChannelRetirementPool::new(),
            transport: Transport::new(),
            tracks: Vec::with_capacity(crate::mixer::CHANNEL_CAPACITY),
            master: Box::new(EngineTrack::new(TrackId::MASTER)),
            buses: Vec::with_capacity(crate::mixer::CHANNEL_CAPACITY),
            effect_spectrum,
            effect_spectrum_rx: Some(effect_spectrum_rx),
            effect_spectrum_second_rx: Some(effect_spectrum_second_rx),
            side_spectrum,
            side_spectrum_rx: Some(side_spectrum_rx),
            metronome: false,
            offline_stems: Vec::new(),
            #[cfg(test)]
            walk_only: false,
            metronome_volume: 1.0,
            loudness: foniq_dsp::loudness::LoudnessMeter::new(DEFAULT_SAMPLE_RATE),
            loudness_restarts: true,
            meter: Default::default(),
            tempo_slice: None,
            tempo_advance: None,
            tempo_carry: 0.0,
            hold_meters: false,
            render_pool: None,
            multicore: true,
            chains_quiet: false,
            mid_spectrum,
            mid_spectrum_rx: Some(mid_spectrum_rx),
            effect_meter: effect_meters::EffectMeterTarget::default(),
            effect_meter_frames: 0,
            audition: AuditionBus::new(),
            sample_rate: DEFAULT_SAMPLE_RATE,
            cmd_rx,
            transport_rx: crate::transport_ring::TransportReceiver::new(transport_rx),
            transport_tx: Some(transport_tx),
            live_note_rx,
            live_note_tx: Some(live_note_tx),
            live_clock: crate::live_midi::LiveClock::new(),
            midi_out: crate::midi_out::MidiOutWriter::new(midi_out_tx),
            midi_out_rx: Some(midi_out_rx),
            midi_sync: foniq_core::midi_sync::MidiSync::new(Default::default()),
            midi_sync_slots: 0,
            midi_sync_seconds: 0.0,
            midi_sync_beat: 0.0,
            block_started: std::time::Instant::now(),
            hardware_frame_base: 0,
            event_tx,
            clip_event_drops: 0,
            reported_clip_event_drops: 0,
            clip_resync_track: None,
            clip_through_request: 0,
            split_wrap_handled: false,
            arrange_loop_pass: 0,
            pending_jump: None,
            count_in: None,
            count_in_ended_at: None,
            clip_performance: false,
            scene_change: None,
            perform_meter: Default::default(),
            pending_clip_batch: None,
            arrangement_audio_length: None,
            content_rebuilds: 0,
            arrangement_recording: false,
            project_swing: SwingAmount::default(),
            performance_position: 0,
            output_position: 0,
            rendered_callback_frames: 0,
            clip_record: None,
            clock_domain: ClockDomain::Arrange,
            transport_was_playing: false,
        };

        (engine, cmd_tx, event_rx)
    }
}
