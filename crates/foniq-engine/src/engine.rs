//! Real-time project playback, prepared ownership and callback clock coordination.

use crate::events::MeteringEvent;
use crate::retirement_queue::{RetirementAllowance, RetirementQueue};
use std::sync::Arc;

#[cfg(test)]
use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::constants::RING_BUFFER_CAPACITY;
use foniq_core::id::TrackId;
use foniq_core::perform::{GrooveProfile, SwingAmount};
use rtrb::{Consumer, Producer, RingBuffer};

use foniq_core::time::TempoMap;

use crate::commands::{AuditionStart, EngineCommand};
use crate::engine_audition::{audition_fade_frames, next_audition_boundary, AuditionBus};
use crate::events::EngineEvent;
use crate::metering;
use crate::mixer::{
    any_solo, equal_power_pan, EffectSlot, EngineClip, EngineTrack, InstrumentRenderContext,
};
use crate::playback_source::calculate_total_length;
use crate::transport::Transport;

use self::clock::ClockDomain;

/// Capacity of the UI spectrum-analyser sample ring: roughly a third
/// of a second of mono audio at 48 kHz, ample for a 60 fps drain.
const SPECTRUM_RING_CAPACITY: usize = 16_384;

/// The rate a new engine runs at until the first `SetSampleRate`.
pub const DEFAULT_SAMPLE_RATE: u32 = 44_100;

/// The real-time audio engine.
///
/// `AudioEngine` lives on the audio thread. Its
/// [`process_block()`](AudioEngine::process_block) method is called once per
/// audio callback to fill an output buffer with audio and communicate with the
/// UI thread via lock-free ring buffers.
///
/// # Construction
///
/// Use [`AudioEngine::new()`] which returns the engine together with the
/// "other ends" of the ring buffers that the UI thread should hold:
///
/// ```ignore
/// let (engine, cmd_tx, event_rx) = AudioEngine::new();
/// // Move `engine` to the audio thread.
/// // Keep `cmd_tx` and `event_rx` on the UI thread.
/// ```
pub struct AudioEngine {
    scheduled_presentation: Vec<presentation_queue::ScheduledPresentation>,
    capture_replay: Option<presentation::CaptureReplay>,
    presentation_state: presentation_state::PresentationState,
    capture_lifecycle: capture_lifecycle::CaptureLifecycle,
    pending_source_cleanup: bool,
    compensation_callback_heard_start: u64,
    capture_clip_positions: Vec<(TrackId, u64, u64)>,
    device_handoff: device_handoff::DeviceHandoffState,
    compensation_plan: compensation_plan::CompensationPlanState,
    output_gate: output_gate::OutputGate,
    routing: Box<crate::routing::PreparedRouting>,
    project_routing_published: bool,
    // The first publication has no public retirement event. Keep its bounded
    // bootstrap owner until the engine returns to the caller for teardown.
    bootstrap_routing: Option<Box<crate::routing::PreparedRouting>>,
    retired_routing: Option<Box<crate::routing::PreparedRouting>>,
    pub(super) pending_retirements: RetirementQueue,
    pending_clip_insertion: Option<Box<crate::clip_insertion::PreparedClipInsertion>>,
    pub(super) pending_bus_cleanup: Option<(TrackId, usize)>,
    pub(super) channel_retirement: Arc<crate::retirement::ChannelRetirementPool>,
    transport: Transport,
    /// Multi-track state.
    tracks: crate::mixer::ChannelList,
    /// The master bus: a track-shaped channel (gain + effect chain,
    /// no clips or instrument) applied to the summed mix. Addressed
    /// by commands via [`TrackId::MASTER`].
    master: Box<EngineTrack>,
    /// Return channels: track-shaped, fed by per-track post-fader
    /// sends, summed into the mix before the master chain.
    buses: crate::mixer::ChannelList,
    /// Which track streams samples to the UI spectrum analyser.
    effect_spectrum: crate::effect_spectrum::EffectSpectrumTap,
    effect_spectrum_rx: Option<Consumer<crate::effect_spectrum::EffectSpectrumSample>>,
    /// The second listener of the same tap: a Parametric EQ's own analyser.
    effect_spectrum_second_rx: Option<Consumer<crate::effect_spectrum::EffectSpectrumSample>>,
    /// The side signal of one effect's output (the Stereo Widener's scope).
    side_spectrum: crate::effect_spectrum::EffectSpectrumTap,
    side_spectrum_rx: Option<Consumer<crate::effect_spectrum::EffectSpectrumSample>>,
    /// Whether the metronome clicks while the transport plays.
    metronome: bool,
    /// Channels whose post-fader signal an offline stem render collects,
    /// interleaved stereo. Always empty on the audio thread.
    offline_stems: Vec<(TrackId, Vec<f32>)>,
    /// Tests: every channel renders in the walk, as before the chains.
    #[cfg(test)]
    walk_only: bool,
    metronome_volume: f32,
    /// Measures the master's loudness, before the audition bus and the click.
    loudness: foniq_dsp::loudness::LoudnessMeter,
    /// Whether playing from a stop starts the loudness measure again.
    loudness_restarts: bool,
    /// Arrange's time signatures, which the metronome counts.
    meter: foniq_core::meter::MeterMap,
    /// The render slice in progress, when the block is split.
    tempo_slice: Option<tempo::TempoSlice>,
    /// Timeline positions this callback covered, when not one per frame.
    tempo_advance: Option<u64>,
    /// Share of a timeline position carried between slices.
    tempo_carry: f64,
    /// Whether later slices will publish this callback's track meters.
    hold_meters: bool,
    /// Threads that render independent track chains beside this one.
    render_pool: Option<crate::render_pool::RenderPool>,
    /// Whether the chains go to the pool when there is one.
    multicore: bool,
    /// Whether every chain ended the last block in silence: stopped, the
    /// next block then renders them here rather than waking the pool's
    /// threads for nothing (`docs/BUGS.md`, stopped load).
    chains_quiet: bool,
    /// The mono sum of the same output, selected with the side tap.
    mid_spectrum: crate::effect_spectrum::EffectSpectrumTap,
    mid_spectrum_rx: Option<Consumer<crate::effect_spectrum::EffectSpectrumSample>>,
    effect_meter: effect_meters::EffectMeterTarget,
    effect_meter_frames: u64,
    /// Producer side of the spectrum ring (mono samples).
    /// Consumer side, parked here until the UI takes it before the
    /// engine moves to the audio thread.
    /// One-shot Browser audition after project master processing.
    audition: AuditionBus,
    sample_rate: u32,
    cmd_rx: Consumer<EngineCommand>,
    transport_rx: crate::transport_ring::TransportReceiver,
    /// UI end of the transport ring, parked here until the UI takes it.
    transport_tx: Option<crate::transport_ring::TransportSender>,
    live_note_rx: Consumer<crate::live_midi::LiveNote>,
    live_note_tx: Option<crate::live_midi::LiveNoteSender>,
    /// Where each block starts, for the driver's thread to place keys in it.
    live_clock: Arc<crate::live_midi::LiveClock>,
    /// What this block sends to MIDI hardware.
    midi_out: crate::midi_out::MidiOutWriter,
    /// The driver's end of the ring, parked here until it is taken.
    midi_out_rx: Option<crate::midi_out::MidiOutReceiver>,
    midi_sync: foniq_core::midi_sync::MidiSync,
    /// Bit n: slot n takes clock, transport messages and time code.
    midi_sync_slots: u8,
    /// Timeline seconds at the end of the last block, for time code.
    midi_sync_seconds: f64,
    /// Timeline beat at the end of the last block, to tell a jump.
    midi_sync_beat: f64,
    /// When the callback in progress began.
    block_started: std::time::Instant,
    /// Frames of the callback the piece being rendered starts after.
    hardware_frame_base: u32,
    pub(super) event_tx: Producer<EngineEvent>,
    clip_event_drops: u64,
    reported_clip_event_drops: u64,
    clip_resync_track: Option<usize>,
    clip_through_request: u64,
    /// Set when process_multitrack split the block at the arrangement
    /// loop boundary; suppresses the post-advance discontinuity flush
    /// for that block (segment-2 notes are legitimately sounding).
    split_wrap_handled: bool,
    /// How many times the Arrangement loop has wrapped since playback
    /// started, so each pass draws its notes' chances anew. The first pass
    /// draws as an export does.
    arrange_loop_pass: u32,
    /// A quantized jump waiting: where it leaves from and where it goes.
    pending_jump: Option<(u64, u64)>,
    /// The bars still being counted ahead of an Arrange take.
    count_in: Option<count_in::ArrangeCountIn>,
    /// Where in the last block that count ended, until it is asked for.
    count_in_ended_at: Option<usize>,
    clip_performance: bool,
    pending_clip_batch: Option<clip_batch::PendingClipBatch>,
    scene_change: Option<clip_tempo::SceneChange>,
    perform_meter: crate::events::PerformMeter,
    arrangement_audio_length: Option<u64>,
    /// Open [`EngineCommand::BeginContentRebuild`]s.
    content_rebuilds: u32,
    /// Audio Track Recording may extend Arrange beyond existing content.
    arrangement_recording: bool,
    /// Project Swing is engine state because generated-event consumers share
    /// it while existing playback remains untouched.
    project_swing: SwingAmount,
    /// Continues Note Repeat timing while transport is stopped. While playing,
    /// this follows the active clock domain.
    performance_position: u64,
    output_position: u64,
    rendered_callback_frames: usize,
    clip_record: Option<clip_record::ClipRecordRuntime>,
    /// The clock currently authorised to advance. Perform owns an independent
    /// zero-based engine timeline; its playback must never mutate the
    /// canonical Arrange cursor held by `transport.position()`.
    clock_domain: ClockDomain,
    /// Whether the transport was playing at the last callback, so any stop,
    /// commanded or not, releases routed notes once.
    transport_was_playing: bool,
}

#[derive(Clone, Copy)]
pub(super) struct LiveInputBlock<'a> {
    pub target_track_raw: u64,
    pub samples: &'a [f32],
}

/// One callback-lifetime buffer receiving a Project Track's direct audible
/// output. The caller preallocates the slice; the engine never retains it.
pub(super) struct TrackOutputCapture<'a> {
    pub source_track_raw: u64,
    pub samples: &'a mut [f32],
}

/// All transient sources and destinations for one audio callback.
///
/// The builder keeps callback-only borrows together so adding another optional
/// source does not multiply the public `AudioEngine` process API.
pub struct AudioProcessBlock<'a> {
    output: &'a mut [f32],
    channels: usize,
    live_input: Option<LiveInputBlock<'a>>,
    track_output_capture: Option<TrackOutputCapture<'a>>,
}

impl<'a> AudioProcessBlock<'a> {
    pub fn new(output: &'a mut [f32], channels: usize) -> Self {
        Self {
            output,
            channels,
            live_input: None,
            track_output_capture: None,
        }
    }

    pub fn with_live_input(mut self, target_track_raw: u64, samples: &'a [f32]) -> Self {
        self.live_input = Some(LiveInputBlock {
            target_track_raw,
            samples,
        });
        self
    }

    pub fn with_track_output_capture(
        mut self,
        source_track_raw: u64,
        samples: &'a mut [f32],
    ) -> Self {
        self.track_output_capture = Some(TrackOutputCapture {
            source_track_raw,
            samples,
        });
        self
    }
}

impl<'a> LiveInputBlock<'a> {
    pub(super) fn slice(self, frame_offset: usize, frames: usize, channels: usize) -> Self {
        let start = frame_offset.saturating_mul(channels);
        let end = start
            .saturating_add(frames.saturating_mul(channels))
            .min(self.samples.len());
        Self {
            target_track_raw: self.target_track_raw,
            samples: self.samples.get(start..end).unwrap_or(&[]),
        }
    }
}

impl AudioEngine {
    /// Timing profile compiled into V1 generated-event scheduling.
    pub const fn groove_profile() -> GrooveProfile {
        GrooveProfile::Mpc2000XlV1
    }

    /// Take the sender for Play, Stop, Seek and loop changes before the
    /// engine moves to the audio thread; returns `None` if already taken.
    pub fn take_transport_sender(&mut self) -> Option<crate::transport_ring::TransportSender> {
        self.transport_tx.take()
    }

    /// Take the sender of keyboard notes played straight into the engine, for
    /// the thread of the MIDI driver, before the engine moves to the audio
    /// thread; returns `None` if already taken.
    /// The clock the driver's thread reads to place a key inside a block.
    pub fn live_clock(&self) -> Arc<crate::live_midi::LiveClock> {
        Arc::clone(&self.live_clock)
    }

    pub fn take_live_note_sender(&mut self) -> Option<crate::live_midi::LiveNoteSender> {
        self.live_note_tx.take()
    }

    /// Take the end of the MIDI output ring the driver's thread reads, before
    /// the engine moves to the audio thread; `None` if already taken.
    pub fn take_midi_out_receiver(&mut self) -> Option<crate::midi_out::MidiOutReceiver> {
        self.midi_out_rx.take()
    }

    /// Messages the MIDI output ring had no room for.
    pub fn midi_out_dropped(&self) -> u64 {
        self.midi_out.dropped()
    }

    /// Take before moving the engine to its callback thread. This ring is
    /// independent of the existing whole-channel spectrum consumer.
    pub fn take_effect_spectrum_consumer(
        &mut self,
    ) -> Option<Consumer<crate::effect_spectrum::EffectSpectrumSample>> {
        self.effect_spectrum_rx.take()
    }

    /// Take before moving the engine to its callback thread: the ring of the
    /// second effect analyser, so two EQ cards on one track each see their own
    /// spectrum.
    pub fn take_second_effect_spectrum_consumer(
        &mut self,
    ) -> Option<Consumer<crate::effect_spectrum::EffectSpectrumSample>> {
        self.effect_spectrum_second_rx.take()
    }

    /// Take before moving the engine to its callback thread: the side
    /// signal of the selected effect's output.
    pub fn take_side_spectrum_consumer(
        &mut self,
    ) -> Option<Consumer<crate::effect_spectrum::EffectSpectrumSample>> {
        self.side_spectrum_rx.take()
    }

    /// Take before moving the engine to its callback thread: the mono sum
    /// of the output the side tap listens to.
    pub fn take_mid_spectrum_consumer(
        &mut self,
    ) -> Option<Consumer<crate::effect_spectrum::EffectSpectrumSample>> {
        self.mid_spectrum_rx.take()
    }

    /// Process one audio callback worth of data.
    ///
    /// `output` is an interleaved stereo buffer (`[L0, R0, L1, R1, ...]`)
    /// that must be filled with audio.  `channels` is the number of
    /// interleaved channels (typically 2).
    ///
    /// This method is **lock-free and allocation-free**.  It:
    /// 1. Drains all pending commands from the ring buffer.
    /// 2. Zeros the output buffer.
    /// 3. Renders project sources, effects and channels.
    /// 4. Sends metering and position events to the UI thread.
    #[cfg(test)]
    fn process(&mut self, output: &mut [f32], channels: usize) {
        self.process_block(AudioProcessBlock::new(output, channels));
    }

    /// The render threads worth giving an engine on this machine: one per
    /// core beside the audio thread, at most 15.
    pub fn suggested_render_threads() -> usize {
        std::thread::available_parallelism()
            .map_or(1, |cores| cores.get())
            .saturating_sub(1)
            .min(15)
    }

    /// Gives the engine `workers` threads to render independent track
    /// chains beside the audio thread. Call it before the engine moves to
    /// the audio thread: it starts threads. 0 renders on the audio thread
    /// alone.
    pub fn use_render_threads(&mut self, workers: usize) {
        self.render_pool = (workers > 0)
            .then(|| crate::render_pool::RenderPool::new(workers, self.sample_rate))
            .flatten();
    }

    /// The render threads beside the audio thread, if any.
    pub fn render_threads(&self) -> usize {
        self.render_pool.as_ref().map_or(0, |pool| pool.workers())
    }

    /// Whether the chains go to the render threads (on by default).
    pub fn set_multicore(&mut self, on: bool) {
        self.multicore = on;
    }

    /// Output frames advance even while stopped, so count-in audio can be trimmed exactly.
    pub fn output_position_samples(&self) -> u64 {
        self.output_position
    }

    /// Exact Arrange cursor at the next output-clock block boundary.
    pub fn arrangement_position_samples(&self) -> u64 {
        self.transport.position()
    }

    /// Read the current transport (for inspection / testing).
    pub fn transport(&self) -> &Transport {
        &self.transport
    }

    /// Read the tracks (for inspection / testing).
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub(super) fn tracks_mut_for_retirement(&mut self) -> &mut [Box<EngineTrack>] {
        &mut self.tracks
    }

    /// How many channels can send: the tracks, then the buses.
    pub(super) fn sender_count(&self) -> usize {
        self.tracks.len() + self.buses.len()
    }

    /// The sending channel at `index`, below [`Self::sender_count`].
    pub(super) fn sender_mut(&mut self, index: usize) -> &mut EngineTrack {
        match index.checked_sub(self.tracks.len()) {
            Some(bus) => &mut self.buses[bus],
            None => &mut self.tracks[index],
        }
    }

    pub fn tracks(&self) -> &[Box<EngineTrack>] {
        &self.tracks
    }

    // ------------------------------------------------------------------
    // Private helpers
    // ------------------------------------------------------------------

    /// Resolve a command's target channel: the master for
    /// [`TrackId::MASTER`], otherwise a track or a bus. Only used by
    /// commands that make sense on all of them (gain, pan, mute,
    /// effect chain).
    fn channel_mut(&mut self, id: TrackId) -> Option<&mut EngineTrack> {
        if id.is_master() {
            return Some(&mut self.master);
        }
        if let Some(track) = self.tracks.iter_mut().find(|t| t.id == id) {
            return Some(track);
        }
        self.buses
            .iter_mut()
            .find(|b| b.id == id)
            .map(|bus| &mut **bus)
    }
}

#[path = "engine_process_block.rs"]
mod process_block;

#[path = "engine_midi_out.rs"]
mod midi_out_blocks;

#[path = "engine_new.rs"]
mod new;

#[path = "engine_drain_commands.rs"]
mod drain_commands;

#[path = "engine_automation_commands.rs"]
mod automation_commands;

#[path = "engine_render.rs"]
mod render_paths;

#[path = "engine_presentation.rs"]
mod presentation;

#[path = "engine_clock.rs"]
mod clock;

#[path = "engine_count_in.rs"]
mod count_in;

#[path = "engine_metronome.rs"]
mod metronome;

#[path = "engine_tempo.rs"]
pub(crate) mod tempo;

#[path = "engine_clip_record.rs"]
mod clip_record;

#[cfg(test)]
#[path = "engine_graph_callback_tests.rs"]
mod graph_callback_tests;

#[cfg(test)]
#[path = "engine_default_routing_tests.rs"]
mod default_routing_tests;

#[cfg(test)]
#[path = "engine_compensation_state_test_support.rs"]
mod compensation_state_test_support;

#[cfg(test)]
#[path = "engine_compensation_gate_state_tests.rs"]
mod compensation_gate_state_tests;

#[cfg(test)]
#[path = "engine_presentation_state_tests.rs"]
mod presentation_state_tests;

#[cfg(test)]
#[path = "engine_compensation_state_tests.rs"]
mod compensation_state_tests;

#[cfg(test)]
#[path = "engine_device_handoff_state_tests.rs"]
mod device_handoff_state_tests;

#[cfg(test)]
#[path = "engine_device_handoff_full_tests.rs"]
mod device_handoff_full_tests;

#[cfg(test)]
#[path = "engine_device_handoff_stale_tests.rs"]
mod device_handoff_stale_tests;

#[cfg(test)]
#[path = "engine_device_handoff_parameter_tests.rs"]
mod device_handoff_parameter_tests;

#[cfg(test)]
#[path = "engine_graph_test_support.rs"]
mod graph_test_support;

#[cfg(test)]
#[path = "engine_graph_harness_tests.rs"]
mod graph_harness_tests;

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "engine_stuck_note_tests.rs"]
mod stuck_note_tests;

#[cfg(test)]
#[path = "engine_midi_out_tests.rs"]
mod midi_out_tests;

#[cfg(test)]
#[path = "engine_midi_from_tests.rs"]
mod midi_from_tests;

#[cfg(test)]
#[path = "engine_midi_audition_tests.rs"]
mod midi_audition_tests;

#[cfg(test)]
#[path = "engine_note_listener_test_support.rs"]
mod note_listener_test_support;

#[cfg(test)]
#[path = "engine_transport_ring_tests.rs"]
mod transport_ring_tests;

#[cfg(test)]
#[path = "engine_content_rebuild_tests.rs"]
mod content_rebuild_tests;

#[cfg(test)]
#[path = "engine_track_delay_tests.rs"]
mod track_delay_tests;

#[cfg(test)]
#[path = "engine_note_edit_allocation_tests.rs"]
mod note_edit_allocation_tests;

#[cfg(test)]
#[path = "engine_clip_groove_tests.rs"]
mod clip_groove_tests;
#[cfg(test)]
#[path = "engine_mute_automation_tests.rs"]
mod mute_automation_tests;
#[cfg(test)]
#[path = "engine_swing_tests.rs"]
mod swing_tests;

#[cfg(test)]
#[path = "engine_capture_tests.rs"]
mod capture_tests;

#[path = "engine_clip_launcher.rs"]
mod clip_launcher;

#[cfg(test)]
#[path = "engine_clip_launcher_tests.rs"]
mod clip_launcher_tests;

#[cfg(test)]
#[path = "engine_clip_device_clock_tests.rs"]
mod clip_device_clock_tests;

#[path = "engine_graph_layout.rs"]
mod graph_layout;

#[path = "engine_processing.rs"]
mod processing;

#[path = "engine_graph.rs"]
mod graph_render;

#[path = "engine_graph_nodes.rs"]
mod graph_nodes;
use graph_nodes::NodePass;

#[path = "engine_chains.rs"]
mod chains;

#[cfg(test)]
#[path = "engine_stop_load_tests.rs"]
mod stop_load_tests;

#[cfg(test)]
#[path = "engine_chains_tests.rs"]
mod chains_tests;

#[cfg(test)]
#[path = "engine_effect_sleep_tests.rs"]
mod effect_sleep_tests;

#[path = "engine_live_note_clock.rs"]
mod live_note_clock;

#[path = "engine_note_routing.rs"]
mod note_routing;

#[cfg(test)]
#[path = "engine_compensation_tests.rs"]
mod compensation_tests;

#[cfg(test)]
#[path = "engine_compensation_clip_tests.rs"]
mod compensation_clip_tests;
#[cfg(test)]
#[path = "engine_graph_tests.rs"]
mod graph_tests;

#[cfg(test)]
#[path = "engine_gain_meter_tests.rs"]
mod gain_meter_tests;

#[path = "engine_device_handoff.rs"]
mod device_handoff;

#[path = "engine_reconfiguration_edits.rs"]
mod reconfiguration_edits;

#[path = "engine_reconfiguration.rs"]
pub mod reconfiguration;

#[path = "engine_device_observation.rs"]
mod device_observation;

#[path = "engine_device_validation.rs"]
mod device_validation;

#[path = "engine_handoff_observation.rs"]
mod handoff_observation;

#[path = "engine_capture_lifecycle.rs"]
mod capture_lifecycle;

#[path = "engine_capture_commands.rs"]
mod capture_commands;

#[path = "engine_capture_admission.rs"]
mod capture_admission;

#[path = "engine_compensation_commands.rs"]
mod compensation_commands;

#[path = "engine_compensation_plan.rs"]
mod compensation_plan;

#[path = "engine_device_commands.rs"]
mod device_commands;
#[path = "engine_instrument_commands.rs"]
mod instrument_commands;

#[path = "engine_effect_commands.rs"]
mod effect_commands;

#[path = "engine_effect_meters.rs"]
mod effect_meters;

#[cfg(test)]
#[path = "engine_bus_solo_tests.rs"]
mod bus_solo_tests;

#[path = "engine_offline_routing.rs"]
mod offline_routing;
pub(crate) use offline_routing::OfflineRoutingSetup;

#[path = "engine_offline_observation.rs"]
mod offline_observation;

#[cfg(test)]
#[path = "engine_compensation_stop_tests.rs"]
mod compensation_stop_tests;

#[cfg(test)]
#[path = "engine_offline_configuration_tests.rs"]
mod offline_configuration_tests;

#[cfg(test)]
#[path = "engine_reconfiguration_owner_tests.rs"]
mod reconfiguration_owner_tests;

#[cfg(test)]
#[path = "engine_recovery_configuration_tests.rs"]
mod recovery_configuration_tests;

#[cfg(test)]
#[path = "engine_graph_runtime_tests.rs"]
mod graph_runtime_tests;

#[cfg(test)]
#[path = "engine_presentation_runtime_tests.rs"]
mod presentation_runtime_tests;

#[cfg(test)]
#[path = "engine_time_domain_tests.rs"]
mod time_domain_tests;

#[cfg(test)]
#[path = "engine_instrument_media_retirement_tests.rs"]
mod instrument_media_retirement_tests;

#[cfg(test)]
#[path = "engine_command_allocation_tests.rs"]
mod command_allocation_tests;

#[cfg(test)]
#[path = "engine_clip_removal_source_tests.rs"]
mod clip_removal_source_tests;

#[cfg(test)]
#[path = "engine_clip_removal_owner_tests.rs"]
mod clip_removal_owner_tests;

#[cfg(test)]
#[path = "engine_clip_removal_retirement_tests.rs"]
mod clip_removal_retirement_tests;

#[cfg(test)]
#[path = "engine_clip_audio_retirement_tests.rs"]
mod clip_audio_retirement_tests;

#[cfg(test)]
#[path = "engine_warp_marker_retirement_tests.rs"]
mod warp_marker_retirement_tests;

#[cfg(test)]
#[path = "engine_track_reorder_tests.rs"]
mod track_reorder_tests;

#[cfg(test)]
#[path = "engine_send_capacity_tests.rs"]
mod send_capacity_tests;

#[cfg(test)]
#[path = "engine_compensation_presentation_tests.rs"]
mod compensation_presentation_tests;

#[path = "engine_compensation_transition.rs"]
mod compensation_transition;
#[path = "engine_output_gate.rs"]
mod output_gate;

#[path = "engine_clip_insertion.rs"]
mod clip_insertion;

#[cfg(test)]
#[path = "engine_compensation_transition_tests.rs"]
mod compensation_transition_tests;

#[cfg(test)]
#[path = "engine_compensation_edge_tests.rs"]
mod compensation_edge_tests;

#[cfg(test)]
#[path = "engine_recovery_review_tests.rs"]
mod recovery_review_tests;

#[path = "engine_transport_commands.rs"]
mod transport_commands;

#[path = "engine_presentation_queue.rs"]
mod presentation_queue;

#[path = "engine_terminal_notifications.rs"]
mod terminal_notifications;

#[path = "engine_presentation_state.rs"]
mod presentation_state;

#[path = "engine_clip_batch.rs"]
mod clip_batch;

#[path = "engine_clip_tempo.rs"]
mod clip_tempo;

#[cfg(test)]
#[path = "engine_clip_tempo_tests.rs"]
mod clip_tempo_tests;

#[cfg(test)]
#[path = "engine_presentation_review_tests.rs"]
mod presentation_review_tests;

#[cfg(test)]
#[path = "engine_live_note_tests.rs"]
mod live_note_tests;
#[cfg(test)]
#[path = "engine_transport_timing_review_tests.rs"]
mod transport_timing_review_tests;

#[cfg(test)]
#[path = "engine_automation_review_tests.rs"]
mod automation_review_tests;

#[cfg(test)]
#[path = "engine_automation_retirement_tests.rs"]
mod automation_retirement_tests;

#[cfg(test)]
#[path = "engine_device_observation_tests.rs"]
mod device_observation_tests;

#[cfg(test)]
#[path = "engine_device_observation_scan_tests.rs"]
mod device_observation_scan_tests;

#[cfg(test)]
#[path = "engine_device_observation_validation_tests.rs"]
mod device_observation_validation_tests;

#[cfg(test)]
#[path = "engine_device_observation_capture_tests.rs"]
mod device_observation_capture_tests;

#[cfg(test)]
#[path = "engine_capture_lifecycle_admission_tests.rs"]
mod capture_lifecycle_admission_tests;

#[cfg(test)]
#[path = "engine_capture_lifecycle_episode_tests.rs"]
mod capture_lifecycle_episode_tests;

#[cfg(test)]
#[path = "engine_capture_start_rearm_tests.rs"]
mod capture_start_rearm_tests;

#[cfg(test)]
#[path = "engine_capture_start_rearm_control_tests.rs"]
mod capture_start_rearm_control_tests;

#[cfg(test)]
#[path = "engine_capture_start_rearm_pressure_tests.rs"]
mod capture_start_rearm_pressure_tests;

#[cfg(test)]
#[path = "engine_capture_lifecycle_recovery_tests.rs"]
mod capture_lifecycle_recovery_tests;

#[cfg(test)]
#[path = "engine_capture_lifecycle_pressure_tests.rs"]
mod capture_lifecycle_pressure_tests;

#[cfg(test)]
#[path = "engine_capture_lifecycle_transport_tests.rs"]
mod capture_lifecycle_transport_tests;

#[cfg(test)]
#[path = "engine_capture_lifecycle_rebase_tests.rs"]
mod capture_lifecycle_rebase_tests;

#[cfg(test)]
#[path = "engine_automation_lane_insertion_tests.rs"]
mod automation_lane_insertion_tests;

#[cfg(test)]
#[path = "engine_automation_lane_fifo_tests.rs"]
mod automation_lane_fifo_tests;

#[cfg(test)]
#[path = "engine_retirement_admission_tests.rs"]
mod retirement_admission_tests;

#[cfg(test)]
#[path = "engine_unload_routed_pressure_tests.rs"]
mod unload_routed_pressure_tests;

#[cfg(test)]
#[path = "engine_clip_record_hold_tests.rs"]
mod clip_record_hold_tests;
#[cfg(test)]
#[path = "engine_effect_spectrum_tests.rs"]
mod effect_spectrum_tests;
#[cfg(test)]
#[path = "engine_metronome_tests.rs"]
mod metronome_tests;

#[cfg(test)]
#[path = "engine_dynamics_meter_tests.rs"]
mod dynamics_meter_tests;
