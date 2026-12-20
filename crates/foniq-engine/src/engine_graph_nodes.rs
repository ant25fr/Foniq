//! One node of the routing graph: gathering its incoming edges and each stage.

use super::graph_render::{
    at_tempo, automation_interval, device_musical_sample, heard_tempi, HEARD_SLICES,
};
use super::*;
use crate::events::{TrackMeterEvent, TrackNoteActivityEvent};
use foniq_core::routing::{
    adapt_channels, EdgeKind, ExternalInputBlock, ExternalInputId, NodeStage, RoutingNode,
};

/// Shows an effect's output to the spectrum displays and its meters. A macro
/// rather than a method so the borrows of the routing and the track stay split.
macro_rules! observe_effect_output {
    ($engine:ident, $track:ident, $node:ident, $effect_id:ident, $destination:ident, $len:ident, $channels:ident, $generation:ident) => {
        $engine.effect_spectrum.observe(
            $node.channel,
            $effect_id,
            crate::effect_spectrum::EffectSpectrumPosition::Output,
            &$destination.samples[..$len],
            $channels,
        );
        $engine.side_spectrum.observe(
            $node.channel,
            $effect_id,
            crate::effect_spectrum::EffectSpectrumPosition::Output,
            &$destination.samples[..$len],
            $channels,
        );
        $engine.mid_spectrum.observe(
            $node.channel,
            $effect_id,
            crate::effect_spectrum::EffectSpectrumPosition::Output,
            &$destination.samples[..$len],
            $channels,
        );
        $track.observe_effect(
            $effect_id,
            crate::mixer::MeterSide::Output,
            &$destination.samples[..$len],
            $channels,
            $generation,
        );
    };
}

/// What every stage of one node needs to know about the block being rendered.
#[derive(Clone, Copy)]
pub(super) struct NodePass<'a> {
    pub(super) index: usize,
    pub(super) node: RoutingNode,
    pub(super) channel_index: usize,
    pub(super) binding: crate::routing::ChannelIndex,
    pub(super) len: usize,
    pub(super) channels: usize,
    pub(super) frames: usize,
    pub(super) positions: usize,
    pub(super) idle: bool,
    pub(super) arrange_playback: bool,
    pub(super) block: render_paths::MultitrackRenderBlock<'a>,
    pub(super) tempo: &'a TempoMap,
    pub(super) device_bpm: f64,
    pub(super) tempo_ratio: f64,
    pub(super) track_solo: bool,
    pub(super) bus_solo: bool,
    pub(super) continuous_sample: u64,
    pub(super) capture_audible_only: bool,
    pub(super) effect_id: Option<foniq_core::id::EffectId>,
}

impl AudioEngine {
    /// A send edge carries its source scaled by the send level, tapped before or after the fader.
    fn shape_send_edge(&mut self, pass: &NodePass<'_>, edge_index: usize) {
        let NodePass {
            node,
            channels,
            frames,
            tempo,
            ..
        } = *pass;
        let prepared = self.routing.as_mut();
        let edge = prepared.graph.edges[edge_index];
        let source_channel = prepared.nodes[edge.from].channel;
        let track =
            prepared.channels[source_channel]
                .binding
                .get(&self.tracks, &self.buses, &self.master);
        let tap_target = if track.is_some_and(|track| track.pre_fader_sends.contains(&node.channel))
        {
            1.0
        } else {
            0.0
        };
        let target = foniq_core::automation::AutomationTarget::Send {
            bus_id: node.channel,
        };
        // A send taken back from its lane follows its knob.
        let overridden = track.is_some_and(|track| track.is_automation_overridden(target));
        let control = prepared
            .control_indices
            .get(&(prepared.graph.nodes[edge.from].channel, target))
            .filter(|_| !overridden)
            .map(|&index| &prepared.automation_controls[index]);
        let static_gain = track.map_or(0.0, |track| track.static_send_amount(node.channel));
        let lane = if control.is_none() && !overridden {
            track.and_then(|track| {
                track
                    .playback_source
                    .automation
                    .iter()
                    .find(|lane| lane.target == target)
            })
        } else {
            None
        };
        let clock = &prepared.channel_clocks[source_channel];
        let glide_over = crate::mixer::glide_frames(self.sample_rate);
        let mut glides =
            track.map_or_else(Default::default, |track| track.send_glides(node.channel));
        for frame in 0..frames {
            let driven = if let Some(control) = control {
                let value = control.values[frame];
                (!value.is_nan()).then_some(value)
            } else if let Some(lane) = lane {
                let position =
                    clock.position(prepared.compensation.node_input_latency[edge.from], frame);
                lane.value_at(position as f64 / tempo.samples_per_beat())
            } else {
                None
            };
            let gain = match driven {
                Some(value) => glides.gain.snap(value),
                None => glides.gain.toward(static_gain, glide_over),
            };
            // Moving the tap crossfades between the signal
            // after the fader and the one before it.
            let tap = glides.tap.toward(tap_target, glide_over);
            let span = frame * channels..(frame + 1) * channels;
            if tap > 0.0 {
                if let Some(pre_fader) = prepared.nodes[edge.from].pre_fader.get(span.clone()) {
                    for (sample, &before) in prepared.edge_samples[edge_index][span.clone()]
                        .iter_mut()
                        .zip(pre_fader)
                    {
                        *sample += (before - *sample) * tap;
                    }
                }
            }
            for sample in &mut prepared.edge_samples[edge_index][span] {
                *sample *= gain;
            }
        }
        let source = prepared.channels[source_channel].binding;
        if let Some(track) = source.get_mut(&mut self.tracks, &mut self.buses, &mut self.master) {
            track.keep_send_glides(node.channel, glides);
        }
    }

    pub(super) fn gather_incoming_edges(&mut self, pass: &NodePass<'_>) {
        let NodePass {
            index,
            len,
            channels,
            ..
        } = *pass;
        {
            let prepared = self.routing.as_mut();
            prepared.nodes[index].samples[..len].fill(0.0);
            if let Some(pre_fader) = prepared.nodes[index].pre_fader.get_mut(..len) {
                pre_fader.fill(0.0);
            }
        }
        for incoming_index in 0..self.routing.nodes[index].incoming.len() {
            let edge_index = self.routing.nodes[index].incoming[incoming_index];
            let prepared = self.routing.as_mut();
            let edge = prepared.graph.edges[edge_index];
            prepared.edge_samples[edge_index][..len]
                .copy_from_slice(&prepared.nodes[edge.from].samples[..len]);
            if matches!(edge.kind, EdgeKind::Send) {
                self.shape_send_edge(pass, edge_index);
            }
            let prepared = self.routing.as_mut();
            prepared.compensation.delay_edge(
                edge_index,
                &mut prepared.edge_samples[edge_index][..len],
                channels,
            );
        }
    }

    /// A frozen track plays its rendered audio instead of running the instrument.
    fn render_frozen_source(&mut self, pass: &NodePass<'_>, clip: foniq_core::id::ClipId) {
        let NodePass {
            index,
            channel_index,
            binding,
            channels,
            frames,
            positions,
            idle,
            block,
            ..
        } = *pass;
        let prepared = self.routing.as_mut();
        // The audio was rendered with the instrument's delay
        // taken out, so it is read that much late again.
        let latency = prepared.compensation.node_output_latency[index];
        if let Some(track) = binding.get_mut(&mut self.tracks, &mut self.buses, &mut self.master) {
            if !idle {
                std::mem::swap(&mut track.mix_buffer, &mut prepared.nodes[index].samples);
                if latency == 0 {
                    track.render_frozen_repitched(
                        clip,
                        block.pos,
                        positions,
                        frames,
                        channels,
                        block.loop_region,
                    );
                } else {
                    track.render_frozen_delayed(
                        clip,
                        &prepared.channel_clocks[channel_index],
                        latency,
                        positions,
                        frames,
                        channels,
                    );
                }
                std::mem::swap(&mut track.mix_buffer, &mut prepared.nodes[index].samples);
            }
        }
    }

    pub(super) fn render_source_node(&mut self, pass: &NodePass<'_>) {
        let NodePass {
            index,
            node,
            channel_index,
            binding,
            len,
            channels,
            frames,
            positions,
            idle,
            arrange_playback,
            block,
            tempo,
            device_bpm,
            tempo_ratio,
            continuous_sample,
            ..
        } = *pass;
        self.forget_played_notes(channel_index);
        // Freezing renders Arrange: Perform still plays the
        // track's own clips and devices.
        let frozen = binding
            .get(&self.tracks, &self.buses, &self.master)
            .and_then(|track| track.frozen)
            .filter(|_| arrange_playback);
        // A MIDI From receiver needs the notes the instrument
        // plays, so such a source still runs it, unheard.
        let heard_for_notes = self
            .routing
            .channels
            .iter()
            .any(|channel| channel.note_source == Some(channel_index));
        if let Some(clip) = frozen.filter(|_| !heard_for_notes) {
            self.render_frozen_source(pass, clip);
            return;
        }
        if self.is_device_recovering(node.channel, None) {
            self.release_routed_notes(channel_index);
            return;
        }
        self.admit_routed_notes(channel_index, frames as u32);
        self.admit_audition_notes(channel_index, frames as u32);
        self.admit_live_notes(channel_index, frames as u32);
        let prepared = self.routing.as_mut();
        let Some(track) = binding.get_mut(&mut self.tracks, &mut self.buses, &mut self.master)
        else {
            return;
        };
        std::mem::swap(&mut track.mix_buffer, &mut prepared.nodes[index].samples);
        let pos = if self.clip_performance {
            track
                .active_clip
                .map_or(0, |clip| clip.position.saturating_add(block.pos))
        } else {
            block.pos
        };
        if !prepared.nodes[index].controls.is_empty() {
            track.apply_delayed_automation(
                &prepared.automation_controls[prepared.nodes[index].controls.clone()],
                0,
                node.stage,
            );
        } else {
            track.apply_node_automation(pos as f64 / tempo.samples_per_beat(), node.stage);
        }
        track.apply_modulation(node.stage);
        if let Some(instrument) = track.instrument.as_mut() {
            instrument.set_audio_context(foniq_core::audio_context::DeviceAudioContext {
                musical_sample: at_tempo(
                    device_musical_sample(self.clip_performance, pos, block.repeat_pos, 0),
                    tempo_ratio,
                ),
                continuous_sample,
                sample_rate: self.sample_rate,
                bpm: device_bpm,
                playing: !idle,
            });
        }

        let id = track.id;
        let path = prepared.channels[channel_index].direct_latency;
        let omitted = prepared.compensation.output_latency.saturating_sub(path);
        let events = &mut self.event_tx;
        let scheduled = &mut self.scheduled_presentation;
        let presentation = &prepared.presentation;
        let performing = self.clock_domain == ClockDomain::Perform || idle;
        let mut presentation_overflow = false;
        let clock = super::live_note_clock::LiveNoteClock {
            arrange: block.pos,
            perform: block.repeat_pos,
            presentation,
            omitted,
            path,
            performing,
            continuous_sample,
            positions,
            frames,
        };
        for &note in track.routed_notes.notes() {
            let sample = block.repeat_pos + u64::from(note.frame);
            let (source, event) = EngineEvent::input_pair(
                id,
                note,
                clock.source(sample, sample),
                clock.heard(sample),
            );
            presentation_overflow = presentation_overflow
                || !presentation_queue::emit_pair(
                    source,
                    event,
                    events,
                    scheduled,
                    continuous_sample,
                    clock.due(sample),
                    self.output_position,
                );
        }
        if track.instrument.is_some() {
            if idle {
                track.render_instrument_idle(frames, channels);
            } else {
                track.render_instrument(InstrumentRenderContext {
                    pos,
                    frames,
                    positions,
                    channels,
                    tempo_map: tempo,
                    project_swing: self.project_swing,
                    loop_pass: self.arrange_loop_pass,
                });
            }
        } else if idle {
            track.clear_buffer(frames, channels);
        } else {
            track.render_hardware_notes_only(InstrumentRenderContext {
                pos,
                frames,
                positions,
                channels,
                tempo_map: tempo,
                project_swing: self.project_swing,
                loop_pass: self.arrange_loop_pass,
            });
            track.render_repitched(pos, positions, frames, channels, block.loop_region);
        }
        if let Some(input) = block
            .live_input
            .filter(|input| input.target_track_raw == id.raw())
        {
            for (sample, live) in track.mix_buffer[..len].iter_mut().zip(input.samples) {
                *sample += live;
            }
        }
        if let Some(clip) = frozen.filter(|_| !idle) {
            // The audio was rendered with the instrument's delay
            // taken out, so it is read that much late again.
            let latency = prepared.compensation.node_output_latency[index];
            if latency == 0 {
                track.render_frozen_repitched(
                    clip,
                    block.pos,
                    positions,
                    frames,
                    channels,
                    block.loop_region,
                );
            } else {
                track.render_frozen_delayed(
                    clip,
                    &prepared.channel_clocks[channel_index],
                    latency,
                    positions,
                    frames,
                    channels,
                );
            }
        }
        std::mem::swap(&mut track.mix_buffer, &mut prepared.nodes[index].samples);
        track.keep_played_notes();
        let activity = track.take_note_activity();
        if presentation_overflow {
            self.fail_presentation();
        }
        if activity != 0 {
            let _ = self
                .event_tx
                .push(EngineEvent::TrackNoteActivity(TrackNoteActivityEvent {
                    track_id: id,
                    triggered_notes: activity,
                }));
        }
    }

    pub(super) fn render_sum_node(&mut self, pass: &NodePass<'_>) {
        let NodePass {
            index,
            node,
            binding,
            channels,
            frames,
            track_solo,
            bus_solo,
            ..
        } = *pass;
        let prepared = self.routing.as_mut();
        if binding
            .get(&self.tracks, &self.buses, &self.master)
            .is_none()
        {
            return;
        }
        for incoming_index in 0..prepared.nodes[index].incoming.len() {
            let edge_index = prepared.nodes[index].incoming[incoming_index];
            let edge = prepared.graph.edges[edge_index];
            let source_channel = &prepared.channels[prepared.nodes[edge.from].channel];
            let target_channel = &prepared.channels[prepared.nodes[index].channel];
            let audible = match edge.kind {
                EdgeKind::Mix => source_channel.audible_return,
                EdgeKind::Send => {
                    !track_solo
                        || bus_solo
                        || source_channel.audible_return
                        || (!target_channel.audible_return
                            && prepared.detector_buses.contains(&node.channel))
                }
                _ => true,
            };
            // A solo taken or given back fades its edges in or
            // out.
            let target = if audible { 1.0 } else { 0.0 };
            let glide_over = crate::mixer::glide_frames(self.sample_rate);
            let fade = &mut prepared.edge_fades[edge_index];
            for frame in 0..frames {
                let gain = fade.toward(target, glide_over);
                if gain == 0.0 {
                    continue;
                }
                for channel in 0..channels {
                    let sample = frame * channels + channel;
                    prepared.nodes[index].samples[sample] +=
                        prepared.edge_samples[edge_index][sample] * gain;
                }
            }
        }
    }

    /// The effect node starts from the sum of the Main edges that reach it.
    fn sum_main_inputs(&mut self, index: usize, len: usize) {
        let prepared = self.routing.as_mut();
        for incoming_index in 0..prepared.nodes[index].incoming.len() {
            let edge_index = prepared.nodes[index].incoming[incoming_index];
            if prepared.graph.edges[edge_index].kind != EdgeKind::Main {
                continue;
            }
            for sample in 0..len {
                prepared.nodes[index].samples[sample] += prepared.edge_samples[edge_index][sample];
            }
        }
    }

    pub(super) fn render_effect_node(&mut self, pass: &NodePass<'_>) {
        let NodePass {
            index,
            node,
            channel_index,
            binding,
            len,
            channels,
            frames,
            idle,
            arrange_playback,
            block,
            tempo,
            device_bpm,
            tempo_ratio,
            continuous_sample,
            ..
        } = *pass;
        let Some(effect_id) = pass.effect_id else {
            return;
        };
        let frozen = arrange_playback
            && binding
                .get(&self.tracks, &self.buses, &self.master)
                .is_some_and(|track| track.frozen.is_some());
        let recovery_bypass = self.recovering_effect_bypass(node.channel, effect_id);
        let meter_generation = self.effect_meter.generation_for(node.channel);
        self.sum_main_inputs(index, len);
        let prepared = self.routing.as_mut();
        // A frozen track's audio passes by the effect, delayed as
        // the effect would have delayed it.
        if frozen {
            prepared.bypass_delays[index]
                .process_layout(&mut prepared.nodes[index].samples[..len], channels);
            return;
        }
        let destination = &mut prepared.nodes[index];
        for input in &mut destination.inputs {
            if let Some((edge_index, _)) = destination
                .incoming
                .iter()
                .map(|&edge_index| (edge_index, &prepared.graph.edges[edge_index]))
                .find(|(_, edge)| edge.kind == EdgeKind::External(input.descriptor.id))
            {
                adapt_channels(
                    &prepared.edge_samples[edge_index][..len],
                    channels,
                    &mut input.samples[..frames * input.descriptor.channels],
                    input.descriptor.channels,
                );
            } else {
                input.samples[..frames * input.descriptor.channels].fill(0.0);
            }
        }
        let empty = ExternalInputBlock {
            id: ExternalInputId(0),
            channels: 2,
            samples: &[],
            connected: false,
        };
        let mut blocks = [empty; crate::routing::MAX_EXTERNAL_INPUTS];
        for (slot, input) in blocks.iter_mut().zip(&destination.inputs) {
            *slot = ExternalInputBlock {
                id: input.descriptor.id,
                channels: input.descriptor.channels,
                samples: &input.samples[..frames * input.descriptor.channels],
                connected: input.connected,
            };
            let levels = metering::calculate_meters(slot.samples, slot.channels);
            let _ = self.event_tx.push(EngineEvent::SidechainInputMeter {
                effect_id,
                input_id: slot.id,
                peak_l: levels.peak_l,
                peak_r: levels.peak_r,
            });
        }
        // A delayed device hears the tempo of the position its
        // audio left at, not the one being played now.
        let heard = if self.tempo_slice.is_some() {
            heard_tempi(
                &prepared.channel_clocks[channel_index],
                prepared.compensation.node_input_latency[index],
                frames,
                |position| {
                    foniq_core::tempo::bpm_at(
                        &self.master.playback_source.automation,
                        position as f64 / tempo.samples_per_beat(),
                        self.transport.bpm(),
                    )
                },
            )
        } else {
            let mut slices = [(usize::MAX, 0.0); HEARD_SLICES];
            slices[0] = (0, device_bpm);
            slices
        };
        let track = binding.get_mut(&mut self.tracks, &mut self.buses, &mut self.master);
        if let Some(track) = track {
            self.effect_spectrum.observe(
                node.channel,
                effect_id,
                crate::effect_spectrum::EffectSpectrumPosition::Input,
                &destination.samples[..len],
                channels,
            );
            track.observe_effect(
                effect_id,
                crate::mixer::MeterSide::Input,
                &destination.samples[..len],
                channels,
                meter_generation,
            );
            prepared.bypass_samples[index][..len].copy_from_slice(&destination.samples[..len]);
            prepared.bypass_delays[index]
                .process_layout(&mut prepared.bypass_samples[index][..len], channels);
            if let Some(bypass) = recovery_bypass {
                if bypass {
                    destination.samples[..len]
                        .copy_from_slice(&prepared.bypass_samples[index][..len]);
                } else {
                    destination.samples[..len].fill(0.0);
                }
                observe_effect_output!(
                    self,
                    track,
                    node,
                    effect_id,
                    destination,
                    len,
                    channels,
                    meter_generation
                );
                return;
            }
            // A stopped effect long silent rests while nothing
            // reaches it, by its main input or a sidechain.
            let input_quiet = crate::effect_sleep::is_quiet(&destination.samples[..len])
                && destination.inputs.iter().all(|input| {
                    crate::effect_sleep::is_quiet(
                        &input.samples[..frames * input.descriptor.channels],
                    )
                });
            let rest_after = track
                .effects
                .iter()
                .find(|slot| slot.id == effect_id)
                .filter(|slot| slot.effect.may_sleep())
                .map(|slot| slot.effect.rest_after_seconds());
            if input_quiet
                && rest_after.is_some_and(|rest_after| {
                    crate::effect_sleep::skips(
                        idle,
                        destination.quiet_frames,
                        self.sample_rate,
                        rest_after,
                        &destination.samples[..len],
                    )
                })
            {
                destination.samples[..len].fill(0.0);
                return;
            }
            let clock = Some(&prepared.channel_clocks[channel_index]);
            let delay = prepared.compensation.node_input_latency[index];
            let controls = &prepared.automation_controls[destination.controls.clone()];
            let controlled = !controls.is_empty();
            let mut offset = 0;
            while offset < frames {
                let target_pos = clock.map_or(block.pos + offset as u64, |clock| {
                    clock.position(delay, offset)
                });
                let limit = if controlled {
                    frames.min(offset + automation_interval(self.sample_rate))
                } else {
                    frames
                };
                // A device block ends where the tempo it hears
                // may change.
                let limit = heard
                    .iter()
                    .find(|slice| slice.0 > offset)
                    .map_or(limit, |slice| limit.min(slice.0));
                let heard_bpm = heard
                    .iter()
                    .rev()
                    .find(|slice| slice.0 <= offset)
                    .map_or(device_bpm, |slice| slice.1);
                let heard_ratio = if self.tempo_slice.is_some() {
                    self.transport.bpm() / heard_bpm
                } else {
                    tempo_ratio
                };
                let end = clock.map_or(limit, |clock| clock.segment_end(delay, offset, limit));
                if controlled {
                    track.apply_delayed_automation(controls, offset, node.stage);
                } else {
                    track.apply_node_automation(
                        target_pos as f64 / tempo.samples_per_beat(),
                        node.stage,
                    );
                }
                track.apply_modulation(node.stage);
                let context = foniq_core::audio_context::DeviceAudioContext {
                    musical_sample: at_tempo(
                        device_musical_sample(
                            self.clip_performance,
                            target_pos,
                            block.repeat_pos + offset as u64,
                            delay,
                        ),
                        heard_ratio,
                    ),
                    continuous_sample: continuous_sample + offset as u64,
                    sample_rate: self.sample_rate,
                    bpm: heard_bpm,
                    playing: !idle,
                };
                if let Some(slot) = track.effects.iter_mut().find(|slot| slot.id == effect_id) {
                    run_effect_slice(
                        slot,
                        SliceState {
                            bypass_state: &mut destination.bypass_state,
                            wet_warmup: &mut destination.wet_warmup,
                            wet_fade_in: &mut destination.wet_fade_in,
                            samples: &mut destination.samples,
                        },
                        &destination.inputs,
                        &mut blocks,
                        &prepared.bypass_samples[index],
                        prepared.device_latencies[index],
                        context,
                        offset,
                        end,
                        channels,
                    );
                }
                offset = end;
            }
            crate::effect_sleep::count(
                idle && rest_after.is_some(),
                &mut destination.quiet_frames,
                input_quiet,
                &destination.samples[..len],
                frames,
            );
            observe_effect_output!(
                self,
                track,
                node,
                effect_id,
                destination,
                len,
                channels,
                meter_generation
            );
        }
    }

    pub(super) fn render_after_effects_node(
        &mut self,
        pass: &NodePass<'_>,
        output: &mut [f32],
        capture: &mut Option<&mut TrackOutputCapture<'_>>,
    ) {
        let NodePass {
            index,
            node,
            channel_index,
            binding,
            len,
            channels,
            frames,
            tempo,
            capture_audible_only,
            ..
        } = *pass;
        let prepared = self.routing.as_mut();
        if let Some(&edge_index) = prepared.nodes[index]
            .incoming
            .iter()
            .find(|&&edge_index| prepared.graph.edges[edge_index].kind == EdgeKind::Main)
        {
            for sample in 0..len {
                prepared.nodes[index].samples[sample] = prepared.edge_samples[edge_index][sample];
            }
        }
        let bus_channel = !matches!(binding, crate::routing::ChannelIndex::Track(_));
        let track = binding.get_mut(&mut self.tracks, &mut self.buses, &mut self.master);
        if let Some(track) = track {
            if node.stage == NodeStage::AfterFader {
                if !bus_channel {
                    // Track Delay: the whole strip, sends included, sounds later.
                    track.track_delay.process(
                        &mut prepared.nodes[index].samples[..len],
                        channels,
                        self.sample_rate,
                    );
                }
                let target_pos = prepared.channel_clocks[channel_index]
                    .position(prepared.compensation.node_input_latency[index], 0);
                let controls =
                    &prepared.automation_controls[prepared.nodes[index].controls.clone()];
                let delayed = !controls.is_empty();
                let (gain, pan) = if delayed {
                    track.apply_delayed_automation(controls, 0, node.stage)
                } else {
                    track.apply_node_automation(
                        target_pos as f64 / tempo.samples_per_beat(),
                        node.stage,
                    )
                };
                // What a lane sets is taken as it is; a setting
                // changed by hand glides there.
                let (lane_gain, lane_pan) = (gain, pan);
                let glide = crate::mixer::glide_frames(self.sample_rate);
                std::mem::swap(&mut track.mix_buffer, &mut prepared.nodes[index].samples);
                if let Some(control) = controls.iter().find(|control| {
                    control.target == foniq_core::automation::AutomationTarget::TrackMute
                }) {
                    track.apply_delayed_mute_envelope(&control.values, frames, channels);
                } else {
                    track.apply_mute_envelope(
                        target_pos,
                        frames,
                        channels,
                        tempo.samples_per_beat(),
                    );
                }
                if let Some(pre_fader) = prepared.nodes[index].pre_fader.get_mut(..len) {
                    pre_fader.copy_from_slice(&track.mix_buffer[..len]);
                }
                apply_fader_and_pan(
                    track,
                    controls,
                    delayed,
                    (lane_gain, lane_pan),
                    bus_channel,
                    glide,
                    frames,
                    channels,
                );
                std::mem::swap(&mut track.mix_buffer, &mut prepared.nodes[index].samples);
                let levels =
                    metering::calculate_meters(&prepared.nodes[index].samples[..len], channels);
                track.held_peaks = (
                    track.held_peaks.0.max(levels.peak_l),
                    track.held_peaks.1.max(levels.peak_r),
                );
                if !self.hold_meters {
                    let (peak_l, peak_r) = std::mem::take(&mut track.held_peaks);
                    let _ = self.event_tx.push(EngineEvent::TrackMeter(TrackMeterEvent {
                        track_id: node.channel,
                        peak_l,
                        peak_r,
                    }));
                }
                if let Some(capture) = capture.as_deref_mut().filter(|capture| {
                    capture.source_track_raw == node.channel.raw() && capture.samples.len() >= len
                }) {
                    let audible = prepared.channels[prepared.nodes[index].channel].audible_return;
                    if !capture_audible_only || audible {
                        capture.samples[..len]
                            .copy_from_slice(&prepared.nodes[index].samples[..len]);
                    } else {
                        capture.samples[..len].fill(0.0);
                    }
                }
                // Offline only: live engines collect no stems.
                if let Some((_, stem)) = self
                    .offline_stems
                    .iter_mut()
                    .find(|(id, _)| *id == node.channel)
                {
                    stem.extend_from_slice(&prepared.nodes[index].samples[..len]);
                }
                if node.channel.is_master() {
                    output[..len].copy_from_slice(&prepared.nodes[index].samples[..len]);
                }
            }
        }
    }
}

/// Applies the fader and the pan to the strip's buffer, frame by frame.
#[allow(clippy::too_many_arguments)]
fn apply_fader_and_pan(
    track: &mut crate::mixer::EngineTrack,
    controls: &[crate::compensation_controls::PreparedAutomationControl],
    delayed: bool,
    (lane_gain, lane_pan): (Option<f32>, Option<f32>),
    bus_channel: bool,
    glide: u32,
    frames: usize,
    channels: usize,
) {
    let law = |pan: f32| {
        if bus_channel {
            crate::mixer::balance_pan(pan)
        } else {
            equal_power_pan(pan)
        }
    };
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
        // The pan law is worked out again only while
        // the pan moves.
        if sides.0 != pan {
            sides = (pan, law(pan));
        }
        let (left, right) = sides.1;
        for channel in 0..channels {
            let offset = frame * channels + channel;
            track.mix_buffer[offset] = track.mix_buffer[offset]
                * gain
                * crate::mixer::post_fader_pan_gain(left, right, channels, channel);
        }
    }
}

/// The state of a device node that one slice of a block changes.
struct SliceState<'a> {
    bypass_state: &'a mut Option<bool>,
    wet_warmup: &'a mut u32,
    wet_fade_in: &'a mut u32,
    samples: &'a mut [f32],
}

/// Runs one slice of a device block: the effect, the dry/wet blend and the bypass.
#[allow(clippy::too_many_arguments)]
fn run_effect_slice<'a>(
    slot: &mut crate::mixer::EffectSlot,
    state: SliceState<'_>,
    inputs: &'a [crate::routing::PreparedInput],
    blocks: &mut [ExternalInputBlock<'a>],
    bypass_samples: &[f32],
    device_latency: u32,
    context: foniq_core::audio_context::DeviceAudioContext,
    offset: usize,
    end: usize,
    channels: usize,
) {
    let SliceState {
        bypass_state,
        wet_warmup,
        wet_fade_in,
        samples,
    } = state;
    if (*bypass_state).is_some_and(|previous| previous != slot.bypass) && !slot.bypass {
        // Stopped wet DSP must not replay input from before bypass.
        slot.effect.reset();
        *wet_warmup = device_latency;
        *wet_fade_in = 64;
    }
    *bypass_state = Some(slot.bypass);
    slot.effect.set_audio_context(context);
    for (entry, input) in blocks.iter_mut().zip(inputs) {
        *entry = ExternalInputBlock {
            id: input.descriptor.id,
            channels: input.descriptor.channels,
            samples: &input.samples
                [offset * input.descriptor.channels..end * input.descriptor.channels],
            connected: input.connected,
        };
    }
    if !slot.bypass {
        slot.effect.process_with_inputs(
            &mut samples[offset * channels..end * channels],
            channels,
            &blocks[..inputs.len()],
        );
        for frame in offset..end {
            let blend = if *wet_warmup > 0 {
                *wet_warmup -= 1;
                0.0
            } else if *wet_fade_in > 0 {
                let blend = 1.0 - *wet_fade_in as f32 / 64.0;
                *wet_fade_in -= 1;
                blend
            } else {
                1.0
            };
            if blend < 1.0 {
                for channel in 0..channels {
                    let sample = frame * channels + channel;
                    samples[sample] =
                        bypass_samples[sample] * (1.0 - blend) + samples[sample] * blend;
                }
            }
        }
    } else {
        samples[offset * channels..end * channels]
            .copy_from_slice(&bypass_samples[offset * channels..end * channels]);
    }
}
