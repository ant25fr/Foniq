//! Track chains rendered side by side.
//!
//! A track whose chain (its clips or instrument, its effects, its fader)
//! takes nothing from any other channel and gives nothing back but its
//! output is rendered before the graph's own walk, all such tracks at once
//! on the render pool, then the walk skips their nodes and goes on with
//! groups, returns and the master, which read their outputs as before.
//!
//! A chain only touches its own track, its own nodes and its own incoming
//! edges. What it would hand to the rest of the engine (note and meter
//! events, presentation) is done before or after, on the audio thread, in
//! channel order. Without a pool the same chains run one after another, so
//! there is one way to render a chain, with or without threads.
//!
//! A track stays in the walk when anything ties it to another channel: a
//! sidechain input, MIDI From either way, a device being recovered, a frozen
//! render, Note Repeat. A track the interface watches (its spectrum, an
//! effect's analyser, a capture) or an offline stem renders apart too: what
//! those readers take is read again on the audio thread once the chains are
//! done, from the buffers each node keeps (`tap_chain`).

use super::*;
use crate::events::{TrackMeterEvent, TrackNoteActivityEvent};
use crate::routing::ChannelIndex;
use foniq_core::routing::{EdgeKind, NodeStage};

/// What every chain of a block reads; the pointers reach each chain's own
/// nodes, edges and track, never another's.
pub(super) struct ChainBlock<'a> {
    pub block: render_paths::MultitrackRenderBlock<'a>,
    pub idle: bool,
    pub len: usize,
    pub positions: usize,
    pub device_bpm: f64,
    pub tempo_ratio: f64,
    pub tempo: &'a TempoMap,
    pub project_swing: SwingAmount,
    pub loop_pass: u32,
    pub continuous_sample: u64,
    pub clip_performance: bool,
    pub sample_rate: u32,
    pub tempo_sliced: bool,
    pub transport_bpm: f64,
    pub master_automation: &'a [foniq_core::automation::AutomationLane],
    pub effect_meter: effect_meters::EffectMeterTarget,
    pub graph: &'a foniq_core::routing::RoutingGraph,
    pub chain_nodes: &'a [Vec<usize>],
    pub channels: &'a [crate::routing::PreparedChannel],
    pub channel_clocks: &'a [crate::compensation_controls::ChannelClock],
    pub automation_controls: &'a [crate::compensation_controls::PreparedAutomationControl],
    pub node_input_latency: &'a [u32],
    pub device_latencies: &'a [u32],
    pub nodes: *mut crate::routing::PreparedNode,
    pub edge_samples: *mut Vec<f32>,
    pub edge_delays: *mut foniq_dsp::compensation_delay::CompensationDelay,
    pub bypass_delays: *mut foniq_dsp::compensation_delay::CompensationDelay,
    pub bypass_samples: *mut Vec<f32>,
    pub tracks: *mut Box<crate::mixer::EngineTrack>,
}

// SAFETY: each job renders one channel, and a channel's nodes, incoming edges, per-node
// bypass buffers and track belong to it alone. `PreparedRouting::check_chain_disjointness`
// (routing_disjoint.rs) proves that when the routing is prepared and refuses a routing that
// breaks it; `plan_chains` lists each channel at most once and only when every edge into its
// chain starts in the chain. The rest is only read while the jobs run.
unsafe impl Sync for ChainBlock<'_> {}

impl AudioEngine {
    /// Marks the channels whose chains render apart this block, and lists
    /// them as jobs. Allocation-free: the lists were sized with the routing.
    pub(super) fn plan_chains(&mut self, arrange_playback: bool) {
        let pending = self
            .device_handoff
            .pending()
            .filter(|pending| pending.is_local_recovery())
            .map(|pending| pending.track_id);
        let prepared = self.routing.as_mut();
        prepared.chain_jobs.clear();
        for channel in 0..prepared.channels.len() {
            prepared.chain_eligible[channel] = false;
            #[cfg(test)]
            if self.walk_only {
                continue;
            }
            let PreparedChannelView {
                id,
                binding,
                note_source,
            } = PreparedChannelView::of(&prepared.channels[channel]);
            let ChannelIndex::Track(track_index) = binding else {
                continue;
            };
            let Some(track) = self.tracks.get(track_index) else {
                continue;
            };
            let heard_by_another = prepared
                .channels
                .iter()
                .any(|other| other.note_source == Some(channel));
            // An effect analyser reads an effect's input again from the one
            // edge that feeds it.
            let input_kept = !self.effect_spectrum.watches(id)
                || prepared.chain_nodes[channel].iter().all(|&node| {
                    !matches!(prepared.graph.nodes[node].stage, NodeStage::Effect(_))
                        || prepared.nodes[node].incoming.len() == 1
                });
            if note_source.is_some()
                || heard_by_another
                || !input_kept
                || pending == Some(id)
                || (arrange_playback && track.frozen.is_some())
                || prepared.chain_nodes[channel].is_empty()
            {
                continue;
            }
            // Every edge into the chain comes from the chain, and no device
            // listens to a sidechain.
            let closed = prepared.chain_nodes[channel].iter().all(|&node| {
                prepared.nodes[node].inputs.is_empty()
                    && prepared.nodes[node].incoming.iter().all(|&edge| {
                        let edge = prepared.graph.edges[edge];
                        prepared.nodes[edge.from].channel == channel
                            && matches!(edge.kind, EdgeKind::Main)
                    })
            });
            if closed && prepared.chain_jobs.len() < prepared.chain_jobs.capacity() {
                prepared.chain_eligible[channel] = true;
                prepared.chain_jobs.push(channel);
            }
        }
    }

    /// Before the chains: what they would take from the engine's shared
    /// state, done here in channel order (the original Source stage's
    /// opening).
    pub(super) fn open_chains(
        &mut self,
        block: render_paths::MultitrackRenderBlock<'_>,
        idle: bool,
    ) {
        let frames = block.frames;
        let positions = self
            .tempo_slice
            .map_or(block.frames, |slice| slice.grid_frames);
        let continuous_sample = self
            .output_position
            .saturating_add(self.rendered_callback_frames as u64);
        for job in 0..self.routing.chain_jobs.len() {
            let channel_index = self.routing.chain_jobs[job];
            self.forget_played_notes(channel_index);
            self.admit_routed_notes(channel_index, frames as u32);
            self.admit_audition_notes(channel_index, frames as u32);
            self.admit_live_notes(channel_index, frames as u32);
            let binding = self.routing.channels[channel_index].binding;
            let prepared = self.routing.as_mut();
            let Some(track) = binding.get_mut(&mut self.tracks, &mut self.buses, &mut self.master)
            else {
                continue;
            };
            if track.routed_notes.notes().is_empty() {
                continue;
            }
            let id = track.id;
            let path = prepared.channels[channel_index].direct_latency;
            let omitted = prepared.compensation.output_latency.saturating_sub(path);
            let clock = super::live_note_clock::LiveNoteClock {
                arrange: block.pos,
                perform: block.repeat_pos,
                presentation: &prepared.presentation,
                omitted,
                path,
                performing: self.clock_domain == ClockDomain::Perform || idle,
                continuous_sample,
                positions,
                frames,
            };
            let mut overflow = false;
            for &note in track.routed_notes.notes() {
                let sample = block.repeat_pos + u64::from(note.frame);
                let (source, event) = EngineEvent::input_pair(
                    id,
                    note,
                    clock.source(sample, sample),
                    clock.heard(sample),
                );
                overflow = overflow
                    || !presentation_queue::emit_pair(
                        source,
                        event,
                        &mut self.event_tx,
                        &mut self.scheduled_presentation,
                        continuous_sample,
                        clock.due(sample),
                        self.output_position,
                    );
            }
            if overflow {
                self.fail_presentation();
            }
        }
    }

    /// After the chains: what the watching readers take, then their note
    /// activity and meters, in channel order.
    pub(super) fn close_chains(
        &mut self,
        len: usize,
        channels: usize,
        mut capture: Option<&mut TrackOutputCapture<'_>>,
        capture_audible_only: bool,
    ) {
        for job in 0..self.routing.chain_jobs.len() {
            let channel_index = self.routing.chain_jobs[job];
            self.tap_chain(
                channel_index,
                len,
                channels,
                capture.as_deref_mut(),
                capture_audible_only,
            );
            let binding = self.routing.channels[channel_index].binding;
            let hold = self.hold_meters;
            let Some(track) = binding.get_mut(&mut self.tracks, &mut self.buses, &mut self.master)
            else {
                continue;
            };
            let id = track.id;
            let activity = track.take_note_activity();
            let peaks = (!hold).then(|| std::mem::take(&mut track.held_peaks));
            if activity != 0 {
                let _ =
                    self.event_tx
                        .push(EngineEvent::TrackNoteActivity(TrackNoteActivityEvent {
                            track_id: id,
                            triggered_notes: activity,
                        }));
            }
            if let Some((peak_l, peak_r)) = peaks {
                let _ = self.event_tx.push(EngineEvent::TrackMeter(TrackMeterEvent {
                    track_id: id,
                    peak_l,
                    peak_r,
                }));
            }
        }
    }
}

impl AudioEngine {
    /// What the walk hands its readers while it renders a channel, taken
    /// from the nodes the chain left behind, in the walk's order: an
    /// effect's input (its one incoming edge) and output, the track's
    /// spectrum after its effects, the capture and the offline stem after
    /// its fader.
    fn tap_chain(
        &mut self,
        channel_index: usize,
        len: usize,
        channels: usize,
        capture: Option<&mut TrackOutputCapture<'_>>,
        capture_audible_only: bool,
    ) {
        let id = self.routing.channels[channel_index].id;
        let effects_watched = self.effect_spectrum.watches(id)
            || self.side_spectrum.watches(id)
            || self.mid_spectrum.watches(id);
        let captured = capture
            .as_ref()
            .is_some_and(|capture| capture.source_track_raw == id.raw());
        let stem = self.offline_stems.iter().any(|(stem, _)| *stem == id);
        if !(effects_watched || captured || stem) {
            return;
        }
        let prepared = self.routing.as_mut();
        let mut capture = capture;
        for &index in &prepared.chain_nodes[channel_index] {
            let samples = &prepared.nodes[index].samples[..len];
            match prepared.graph.nodes[index].stage {
                NodeStage::Effect(effect_id) if effects_watched => {
                    if let Some(&edge) = prepared.nodes[index].incoming.first() {
                        self.effect_spectrum.observe(
                            id,
                            effect_id,
                            crate::effect_spectrum::EffectSpectrumPosition::Input,
                            &prepared.edge_samples[edge][..len],
                            channels,
                        );
                    }
                    for tap in [
                        &mut self.effect_spectrum,
                        &mut self.side_spectrum,
                        &mut self.mid_spectrum,
                    ] {
                        tap.observe(
                            id,
                            effect_id,
                            crate::effect_spectrum::EffectSpectrumPosition::Output,
                            samples,
                            channels,
                        );
                    }
                }
                NodeStage::AfterFader => {
                    if let Some(capture) = capture.as_deref_mut().filter(|capture| {
                        capture.source_track_raw == id.raw() && capture.samples.len() >= len
                    }) {
                        if !capture_audible_only || prepared.channels[channel_index].audible_return
                        {
                            capture.samples[..len].copy_from_slice(samples);
                        } else {
                            capture.samples[..len].fill(0.0);
                        }
                    }
                    if let Some((_, stem)) =
                        self.offline_stems.iter_mut().find(|(stem, _)| *stem == id)
                    {
                        stem.extend_from_slice(samples);
                    }
                }
                _ => {}
            }
        }
    }
}

/// The parts of a prepared channel planning needs, copied out.
struct PreparedChannelView {
    id: TrackId,
    binding: ChannelIndex,
    note_source: Option<usize>,
}

impl PreparedChannelView {
    fn of(channel: &crate::routing::PreparedChannel) -> Self {
        Self {
            id: channel.id,
            binding: channel.binding,
            note_source: channel.note_source,
        }
    }
}

/// Renders the chain of channel `channel_index`: each of its nodes in the
/// graph's order.
///
/// # Safety
/// No other thread may touch this channel's track, nodes or incoming edges
/// while it runs, and everything `block` borrows must stay unchanged.
/// Renders one chain, silencing it for good if it panics: a panic on a
/// worker would otherwise leave half a block in its buffers, and one on the
/// audio thread would stop the whole engine. Both paths, with or without
/// threads, end the same way.
pub(super) unsafe fn render_chain_guarded(block: &ChainBlock<'_>, channel_index: usize) {
    let ChannelIndex::Track(track_index) = block.channels[channel_index].binding else {
        return;
    };
    let track = block.tracks.add(track_index);
    if !(*track).chain_failed {
        let rendered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            render_chain(block, channel_index)
        }));
        if rendered.is_ok() {
            return;
        }
        (*track).chain_failed = true;
        (*track).chain_failure_unreported = true;
    }
    for &index in &block.chain_nodes[channel_index] {
        let this: &mut crate::routing::PreparedNode = &mut *block.nodes.add(index);
        // A panic between the two swaps of a source or effect stage leaves
        // the node's buffer with the track: hand it back, or every later
        // reader of the node (sums, meters, the quiet check) would slice an
        // empty buffer and panic outside this guard.
        if this.samples.len() < block.len && (*track).mix_buffer.len() >= block.len {
            std::mem::swap(&mut (*track).mix_buffer, &mut this.samples);
        }
        if let Some(samples) = this.samples.get_mut(..block.len) {
            samples.fill(0.0);
        }
        if let Some(pre_fader) = this.pre_fader.get_mut(..block.len) {
            pre_fader.fill(0.0);
        }
    }
}

pub(super) unsafe fn render_chain(block: &ChainBlock<'_>, channel_index: usize) {
    let ChannelIndex::Track(track_index) = block.channels[channel_index].binding else {
        return;
    };
    let track: &mut crate::mixer::EngineTrack = &mut *block.tracks.add(track_index);
    let channels = block.block.channels;
    let frames = block.block.frames;
    let len = block.len;
    for &index in &block.chain_nodes[channel_index] {
        let node = block.graph.nodes[index];
        let this: &mut crate::routing::PreparedNode = &mut *block.nodes.add(index);
        this.samples[..len].fill(0.0);
        if let Some(pre_fader) = this.pre_fader.get_mut(..len) {
            pre_fader.fill(0.0);
        }
        for &edge_index in &this.incoming {
            let edge = block.graph.edges[edge_index];
            let from: &crate::routing::PreparedNode = &*block.nodes.add(edge.from);
            let samples: &mut Vec<f32> = &mut *block.edge_samples.add(edge_index);
            samples[..len].copy_from_slice(&from.samples[..len]);
            (*block.edge_delays.add(edge_index)).process_layout(&mut samples[..len], channels);
        }
        match node.stage {
            NodeStage::Source => render_source(block, track, this, index, channel_index),
            NodeStage::Effect(effect_id) => {
                for &edge_index in &this.incoming {
                    let samples: &Vec<f32> = &*block.edge_samples.add(edge_index);
                    for (into, from) in this.samples[..len].iter_mut().zip(&samples[..len]) {
                        *into += *from;
                    }
                }
                render_effect(block, track, this, index, channel_index, effect_id);
            }
            NodeStage::AfterEffects | NodeStage::AfterFader => {
                if let Some(&edge_index) = this.incoming.first() {
                    let samples: &Vec<f32> = &*block.edge_samples.add(edge_index);
                    this.samples[..len].copy_from_slice(&samples[..len]);
                }
                if node.stage == NodeStage::AfterFader {
                    render_fader(block, track, this, index, channel_index, frames);
                }
            }
            NodeStage::Sum => {}
        }
    }
}

unsafe fn render_source(
    block: &ChainBlock<'_>,
    track: &mut crate::mixer::EngineTrack,
    this: &mut crate::routing::PreparedNode,
    _index: usize,
    _channel_index: usize,
) {
    let b = block.block;
    let (frames, channels, len) = (b.frames, b.channels, block.len);
    std::mem::swap(&mut track.mix_buffer, &mut this.samples);
    let pos = if block.clip_performance {
        track
            .active_clip
            .map_or(0, |clip| clip.position.saturating_add(b.pos))
    } else {
        b.pos
    };
    if !this.controls.is_empty() {
        track.apply_delayed_automation(
            &block.automation_controls[this.controls.clone()],
            0,
            NodeStage::Source,
        );
    } else {
        track.apply_node_automation(
            pos as f64 / block.tempo.samples_per_beat(),
            NodeStage::Source,
        );
    }
    track.apply_modulation(NodeStage::Source);
    if let Some(instrument) = track.instrument.as_mut() {
        instrument.set_audio_context(foniq_core::audio_context::DeviceAudioContext {
            musical_sample: graph_render::at_tempo(
                graph_render::device_musical_sample(block.clip_performance, pos, b.repeat_pos, 0),
                block.tempo_ratio,
            ),
            continuous_sample: block.continuous_sample,
            sample_rate: block.sample_rate,
            bpm: block.device_bpm,
            playing: !block.idle,
        });
    }
    if track.instrument.is_some() {
        if block.idle {
            track.render_instrument_idle(frames, channels);
        } else {
            track.render_instrument(InstrumentRenderContext {
                pos,
                frames,
                positions: block.positions,
                channels,
                tempo_map: block.tempo,
                project_swing: block.project_swing,
                loop_pass: block.loop_pass,
            });
        }
    } else if block.idle {
        track.clear_buffer(frames, channels);
    } else {
        track.render_hardware_notes_only(InstrumentRenderContext {
            pos,
            frames,
            positions: block.positions,
            channels,
            tempo_map: block.tempo,
            project_swing: block.project_swing,
            loop_pass: block.loop_pass,
        });
        track.render_repitched(pos, block.positions, frames, channels, b.loop_region);
    }
    let id = track.id;
    if let Some(input) = b
        .live_input
        .filter(|input| input.target_track_raw == id.raw())
    {
        for (sample, live) in track.mix_buffer[..len].iter_mut().zip(input.samples) {
            *sample += live;
        }
    }
    std::mem::swap(&mut track.mix_buffer, &mut this.samples);
    track.keep_played_notes();
}

unsafe fn render_effect(
    block: &ChainBlock<'_>,
    track: &mut crate::mixer::EngineTrack,
    this: &mut crate::routing::PreparedNode,
    index: usize,
    channel_index: usize,
    effect_id: foniq_core::id::EffectId,
) {
    let b = block.block;
    let (frames, channels, len) = (b.frames, b.channels, block.len);
    // A stopped effect long silent rests while nothing reaches it.
    let input_quiet = crate::effect_sleep::is_quiet(&this.samples[..len]);
    let rest_after = track
        .effects
        .iter()
        .find(|slot| slot.id == effect_id)
        .filter(|slot| slot.effect.may_sleep())
        .map(|slot| slot.effect.rest_after_seconds());
    if rest_after.is_some_and(|rest_after| {
        crate::effect_sleep::skips(
            block.idle,
            this.quiet_frames,
            block.sample_rate,
            rest_after,
            &this.samples[..len],
        )
    }) {
        this.samples[..len].fill(0.0);
        return;
    }
    let clock = &block.channel_clocks[channel_index];
    let delay = block.node_input_latency[index];
    // A delayed device hears the tempo of the position its audio left at.
    let heard = if block.tempo_sliced {
        graph_render::heard_tempi(clock, delay, frames, |position| {
            foniq_core::tempo::bpm_at(
                block.master_automation,
                position as f64 / block.tempo.samples_per_beat(),
                block.transport_bpm,
            )
        })
    } else {
        let mut slices = [(usize::MAX, 0.0); graph_render::HEARD_SLICES];
        slices[0] = (0, block.device_bpm);
        slices
    };
    let meter_generation = block.effect_meter.generation_for(track.id);
    track.observe_effect(
        effect_id,
        crate::mixer::MeterSide::Input,
        &this.samples[..len],
        channels,
        meter_generation,
    );
    let bypass: &mut Vec<f32> = &mut *block.bypass_samples.add(index);
    bypass[..len].copy_from_slice(&this.samples[..len]);
    (*block.bypass_delays.add(index)).process_layout(&mut bypass[..len], channels);
    let controls = &block.automation_controls[this.controls.clone()];
    let controlled = !controls.is_empty();
    let mut offset = 0;
    while offset < frames {
        let target_pos = clock.position(delay, offset);
        let limit = if controlled {
            frames.min(offset + graph_render::automation_interval(block.sample_rate))
        } else {
            frames
        };
        // A device block ends where the tempo it hears may change.
        let limit = heard
            .iter()
            .find(|slice| slice.0 > offset)
            .map_or(limit, |slice| limit.min(slice.0));
        let heard_bpm = heard
            .iter()
            .rev()
            .find(|slice| slice.0 <= offset)
            .map_or(block.device_bpm, |slice| slice.1);
        let heard_ratio = if block.tempo_sliced {
            block.transport_bpm / heard_bpm
        } else {
            block.tempo_ratio
        };
        let end = clock.segment_end(delay, offset, limit);
        if controlled {
            track.apply_delayed_automation(controls, offset, NodeStage::Effect(effect_id));
        } else {
            track.apply_node_automation(
                target_pos as f64 / block.tempo.samples_per_beat(),
                NodeStage::Effect(effect_id),
            );
        }
        track.apply_modulation(NodeStage::Effect(effect_id));
        if let Some(slot) = track.effects.iter_mut().find(|slot| slot.id == effect_id) {
            if this
                .bypass_state
                .is_some_and(|previous| previous != slot.bypass)
                && !slot.bypass
            {
                // Stopped wet DSP must not replay input from before bypass.
                slot.effect.reset();
                this.wet_warmup = block.device_latencies[index];
                this.wet_fade_in = 64;
            }
            this.bypass_state = Some(slot.bypass);
            slot.effect
                .set_audio_context(foniq_core::audio_context::DeviceAudioContext {
                    musical_sample: graph_render::at_tempo(
                        graph_render::device_musical_sample(
                            block.clip_performance,
                            target_pos,
                            b.repeat_pos + offset as u64,
                            delay,
                        ),
                        heard_ratio,
                    ),
                    continuous_sample: block.continuous_sample + offset as u64,
                    sample_rate: block.sample_rate,
                    bpm: heard_bpm,
                    playing: !block.idle,
                });
            if !slot.bypass {
                slot.effect.process_with_inputs(
                    &mut this.samples[offset * channels..end * channels],
                    channels,
                    &[],
                );
                for frame in offset..end {
                    let blend = if this.wet_warmup > 0 {
                        this.wet_warmup -= 1;
                        0.0
                    } else if this.wet_fade_in > 0 {
                        let blend = 1.0 - this.wet_fade_in as f32 / 64.0;
                        this.wet_fade_in -= 1;
                        blend
                    } else {
                        1.0
                    };
                    if blend < 1.0 {
                        for channel in 0..channels {
                            let sample = frame * channels + channel;
                            this.samples[sample] =
                                bypass[sample] * (1.0 - blend) + this.samples[sample] * blend;
                        }
                    }
                }
            } else {
                this.samples[offset * channels..end * channels]
                    .copy_from_slice(&bypass[offset * channels..end * channels]);
            }
        }
        offset = end;
    }
    crate::effect_sleep::count(
        block.idle && rest_after.is_some(),
        &mut this.quiet_frames,
        input_quiet,
        &this.samples[..len],
        frames,
    );
    track.observe_effect(
        effect_id,
        crate::mixer::MeterSide::Output,
        &this.samples[..len],
        channels,
        meter_generation,
    );
}

unsafe fn render_fader(
    block: &ChainBlock<'_>,
    track: &mut crate::mixer::EngineTrack,
    this: &mut crate::routing::PreparedNode,
    index: usize,
    channel_index: usize,
    frames: usize,
) {
    let channels = block.block.channels;
    let len = block.len;
    // Track Delay: the whole strip, sends included, sounds later.
    track
        .track_delay
        .process(&mut this.samples[..len], channels, block.sample_rate);
    let target_pos =
        block.channel_clocks[channel_index].position(block.node_input_latency[index], 0);
    let controls = &block.automation_controls[this.controls.clone()];
    let delayed = !controls.is_empty();
    let (gain, pan) = if delayed {
        track.apply_delayed_automation(controls, 0, NodeStage::AfterFader)
    } else {
        track.apply_node_automation(
            target_pos as f64 / block.tempo.samples_per_beat(),
            NodeStage::AfterFader,
        )
    };
    // What a lane sets is taken as it is; a setting changed by hand glides
    // there.
    let (lane_gain, lane_pan) = (gain, pan);
    let glide = crate::mixer::glide_frames(block.sample_rate);
    std::mem::swap(&mut track.mix_buffer, &mut this.samples);
    if let Some(control) = controls
        .iter()
        .find(|control| control.target == foniq_core::automation::AutomationTarget::TrackMute)
    {
        track.apply_delayed_mute_envelope(&control.values, frames, channels);
    } else {
        track.apply_mute_envelope(target_pos, frames, channels, block.tempo.samples_per_beat());
    }
    if let Some(pre_fader) = this.pre_fader.get_mut(..len) {
        pre_fader.copy_from_slice(&track.mix_buffer[..len]);
    }
    let modulated = track.modulation.is_active();
    let mut sides = (f32::NAN, (0.0, 0.0));
    for frame in 0..frames {
        let (from_gain, from_pan) = if delayed {
            track.delayed_mix_values(controls, frame)
        } else {
            (lane_gain, lane_pan)
        };
        let gain = match from_gain {
            Some(value) => track.gain_glide.snap(value),
            None => track.gain_glide.toward(track.gain, glide),
        };
        let pan = match from_pan {
            Some(value) => track.pan_glide.snap(value),
            None => track.pan_glide.toward(track.pan, glide),
        };
        let (gain, pan) = if modulated {
            track.modulation.mixed(gain, pan, frame, frames)
        } else {
            (gain, pan)
        };
        // The pan law is worked out again only while the pan moves.
        if sides.0 != pan {
            sides = (pan, equal_power_pan(pan));
        }
        let (left, right) = sides.1;
        for channel in 0..channels {
            let offset = frame * channels + channel;
            track.mix_buffer[offset] = track.mix_buffer[offset]
                * gain
                * crate::mixer::post_fader_pan_gain(left, right, channels, channel);
        }
    }
    std::mem::swap(&mut track.mix_buffer, &mut this.samples);
    let levels = metering::calculate_meters(&this.samples[..len], channels);
    track.held_peaks = (
        track.held_peaks.0.max(levels.peak_l),
        track.held_peaks.1.max(levels.peak_r),
    );
}
