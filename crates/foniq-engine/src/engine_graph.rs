//! Execute prepared stage buffers without callback graph searches or allocation.

use super::*;
use crate::events::{TrackMeterEvent, TrackNoteActivityEvent};
use foniq_core::routing::{
    adapt_channels, EdgeKind, ExternalInputBlock, ExternalInputId, NodeStage,
};

#[cfg(test)]
thread_local! { static CONTROL_SCAN_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
#[cfg(test)]
pub(super) fn take_control_scan_visits() -> usize {
    CONTROL_SCAN_VISITS.with(|count| count.replace(0))
}

impl AudioEngine {
    pub(super) fn return_retired_routing(&mut self) {
        if let Some(retired) = self.retired_routing.take() {
            if let Err(rtrb::PushError::Full(EngineEvent::RoutingRetired(retired))) =
                self.event_tx.push(EngineEvent::RoutingRetired(retired))
            {
                self.retired_routing = Some(retired);
            }
        }
    }

    pub(super) fn render_routing_graph(
        &mut self,
        output: &mut [f32],
        block: render_paths::MultitrackRenderBlock<'_>,
        mut capture: Option<&mut TrackOutputCapture<'_>>,
        idle: bool,
        capture_audible_only: bool,
    ) {
        if self.project_processing_muted() {
            output.fill(0.0);
            if let Some(capture) = capture.as_deref_mut() {
                capture.samples.fill(0.0);
            }
            return;
        }
        let max_frames = self.routing.max_frames;
        if block.frames > max_frames {
            let mut offset = 0;
            while offset < block.frames {
                let frames = (block.frames - offset).min(max_frames);
                let start = offset * block.channels;
                let end = (offset + frames) * block.channels;
                let mut part_capture = capture.as_deref_mut().and_then(|capture| {
                    let source_track_raw = capture.source_track_raw;
                    capture
                        .samples
                        .get_mut(start..end)
                        .map(|samples| TrackOutputCapture {
                            source_track_raw,
                            samples,
                        })
                });
                self.render_routing_graph(
                    &mut output[start..end],
                    render_paths::MultitrackRenderBlock {
                        pos: if idle {
                            block.pos
                        } else {
                            block.pos + offset as u64
                        },
                        repeat_pos: block.repeat_pos + offset as u64,
                        frames,
                        channels: block.channels,
                        loop_region: block.loop_region,
                        live_input: block
                            .live_input
                            .map(|input| input.slice(offset, frames, block.channels)),
                    },
                    part_capture.as_mut(),
                    idle,
                    capture_audible_only,
                );
                offset += frames;
            }
            return;
        }
        if block.channels > 2 {
            self.render_hardware_routing(output, block, capture, idle, capture_audible_only);
            return;
        }
        let frames = block.frames;
        let channels = block.channels;
        if !matches!(channels, 1 | 2) {
            output.fill(0.0);
            return;
        }
        let len = frames * channels;
        let continuous_sample = self
            .output_position
            .saturating_add(self.rendered_callback_frames as u64);
        // Positions this block covers, and the tempo devices hear in it.
        let positions = self
            .tempo_slice
            .map_or(block.frames, |slice| slice.grid_frames);
        let device_bpm = self.effective_bpm();
        let tempo_ratio = if self.transport.bpm() > 0.0 {
            self.transport.bpm() / device_bpm
        } else {
            1.0
        };
        let tempo = TempoMap::new(self.transport.bpm(), self.sample_rate);
        let modulation_clock = {
            let seconds = |sample: u64| sample as f64 / f64::from(self.sample_rate.max(1));
            let (beat, seconds) = if idle {
                let seconds = seconds(continuous_sample);
                (seconds * device_bpm / 60.0, seconds)
            } else {
                // Clips each have their own position, so a block renders them
                // from 0: the clock they share is the Perform one.
                let position = if self.clip_performance {
                    block.repeat_pos
                } else {
                    block.pos
                };
                (
                    position as f64 / tempo.samples_per_beat(),
                    seconds(position),
                )
            };
            crate::mixer::ModulationClock {
                beat,
                seconds,
                frames: block.frames,
                sample_rate: self.sample_rate,
            }
        };
        for track in self
            .tracks
            .iter_mut()
            .chain(self.buses.iter_mut())
            .chain(std::iter::once(&mut self.master))
        {
            track.advance_modulation(modulation_clock);
        }
        let prepared = self.routing.as_mut();
        for channel in &mut prepared.channels {
            channel.bind(&self.tracks, &self.buses);
        }
        for channel_index in 0..prepared.channels.len() {
            let binding = prepared.channels[channel_index].binding;
            let clock = &mut prepared.channel_clocks[channel_index];
            if let Some(track) = binding.get(&self.tracks, &self.buses, &self.master) {
                let position = if self.clip_performance {
                    if matches!(binding, crate::routing::ChannelIndex::Track(_)) {
                        track
                            .active_clip
                            .map_or(0, |clip| clip.position.saturating_add(block.pos))
                    } else {
                        block.repeat_pos
                    }
                } else {
                    block.pos
                };
                let moved = if idle { 0 } else { positions };
                clock.record_span(position, frames, moved);
                for control in &mut prepared.automation_controls
                    [prepared.channels[channel_index].controls.clone()]
                {
                    #[cfg(test)]
                    CONTROL_SCAN_VISITS.with(|count| count.set(count.get() + 1));
                    control.render_span(
                        &track.playback_source.automation,
                        position,
                        frames,
                        tempo.samples_per_beat(),
                        moved,
                    );
                }
            }
        }
        let (group_solo, bus_solo) = prepared.soloed_buses(&self.buses);
        let track_solo = group_solo || any_solo(&self.tracks);
        prepared.select_audible_returns(
            &self.tracks,
            &self.buses,
            &self.master,
            track_solo,
            bus_solo,
        );
        // The chains that depend on no other channel render first, side by
        // side; the walk below skips their nodes.
        let arranging = !self.clip_performance
            && self.active_section.is_none()
            && self.clock_domain == ClockDomain::Arrange;
        self.plan_chains(arranging);
        self.open_chains(block, idle);
        let jobs = self.routing.chain_jobs.len();
        if jobs > 0 {
            let prepared: *mut crate::routing::PreparedRouting = self.routing.as_mut();
            // SAFETY: the pointers are taken before the shared borrows below,
            // each job reaches only its own channel's nodes, edges and track
            // (`plan_chains`), and nothing else touches the routing or the
            // tracks until the jobs are done.
            unsafe {
                let nodes = (*prepared).nodes.as_mut_ptr();
                let edge_samples = (*prepared).edge_samples.as_mut_ptr();
                let edge_delays = (*prepared).compensation.delays_ptr();
                let bypass_delays = (*prepared).bypass_delays.as_mut_ptr();
                let bypass_samples = (*prepared).bypass_samples.as_mut_ptr();
                let tracks = self.tracks.as_mut_ptr();
                let chain_block = chains::ChainBlock {
                    block,
                    idle,
                    len,
                    positions,
                    device_bpm,
                    tempo_ratio,
                    tempo: &tempo,
                    project_swing: self.project_swing,
                    loop_pass: self.arrange_loop_pass,
                    continuous_sample,
                    clip_performance: self.clip_performance,
                    sample_rate: self.sample_rate,
                    tempo_sliced: self.tempo_slice.is_some(),
                    transport_bpm: self.transport.bpm(),
                    master_automation: &self.master.playback_source.automation,
                    effect_meter: self.effect_meter,
                    graph: &(*prepared).graph,
                    chain_nodes: &(*prepared).chain_nodes,
                    channels: &(*prepared).channels,
                    channel_clocks: &(*prepared).channel_clocks,
                    automation_controls: &(*prepared).automation_controls,
                    node_input_latency: &(*prepared).compensation.node_input_latency,
                    device_latencies: &(*prepared).device_latencies,
                    nodes,
                    edge_samples,
                    edge_delays,
                    bypass_delays,
                    bypass_samples,
                    tracks,
                };
                let listed: &[usize] = &(*prepared).chain_jobs;
                let job =
                    |number: usize| chains::render_chain_guarded(&chain_block, listed[number]);
                // Stopped and silent, the chains cost less than waking the
                // pool's threads: they render here until one sounds again.
                let pooled = self.multicore && !(idle && self.chains_quiet);
                match self.render_pool.as_mut().filter(|_| pooled) {
                    Some(pool) => pool.run(jobs, &job),
                    None => (0..jobs).for_each(job),
                }
                // Its source and its output: a muted fader hides a sounding
                // instrument.
                let rendered: &crate::routing::PreparedRouting = &*prepared;
                self.chains_quiet = listed.iter().all(|&channel| {
                    let chain = &rendered.chain_nodes[channel];
                    [chain.first(), chain.last()]
                        .into_iter()
                        .flatten()
                        .all(|&node| {
                            crate::effect_sleep::is_quiet(&rendered.nodes[node].samples[..len])
                        })
                });
            }
        }
        self.close_chains(len, channels, capture.as_deref_mut(), capture_audible_only);
        for order_index in 0..self.routing.graph.order.len() {
            let index = self.routing.graph.order[order_index];
            let node = self.routing.graph.nodes[index];
            let channel_index = self.routing.nodes[index].channel;
            if self.routing.chain_eligible[channel_index] {
                continue;
            }
            let binding = self.routing.channels[channel_index].binding;
            {
                let prepared = self.routing.as_mut();
                prepared.nodes[index].samples[..len].fill(0.0);
                if let Some(pre_fader) = prepared.nodes[index].pre_fader.get_mut(..len) {
                    pre_fader.fill(0.0);
                }
                for incoming_index in 0..prepared.nodes[index].incoming.len() {
                    let edge_index = prepared.nodes[index].incoming[incoming_index];
                    let edge = prepared.graph.edges[edge_index];
                    prepared.edge_samples[edge_index][..len]
                        .copy_from_slice(&prepared.nodes[edge.from].samples[..len]);
                    if matches!(edge.kind, EdgeKind::Send) {
                        let source_channel = prepared.nodes[edge.from].channel;
                        let track = prepared.channels[source_channel].binding.get(
                            &self.tracks,
                            &self.buses,
                            &self.master,
                        );
                        let tap_target = if track
                            .is_some_and(|track| track.pre_fader_sends.contains(&node.channel))
                        {
                            1.0
                        } else {
                            0.0
                        };
                        let target = foniq_core::automation::AutomationTarget::Send {
                            bus_id: node.channel,
                        };
                        // A send taken back from its lane follows its knob.
                        let overridden =
                            track.is_some_and(|track| track.is_automation_overridden(target));
                        let control = prepared
                            .control_indices
                            .get(&(prepared.graph.nodes[edge.from].channel, target))
                            .filter(|_| !overridden)
                            .map(|&index| &prepared.automation_controls[index]);
                        let static_gain =
                            track.map_or(0.0, |track| track.static_send_amount(node.channel));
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
                        let mut glides = track
                            .map_or_else(Default::default, |track| track.send_glides(node.channel));
                        for frame in 0..frames {
                            let driven = if let Some(control) = control {
                                let value = control.values[frame];
                                (!value.is_nan()).then_some(value)
                            } else if let Some(lane) = lane {
                                let position = clock.position(
                                    prepared.compensation.node_input_latency[edge.from],
                                    frame,
                                );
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
                                if let Some(pre_fader) =
                                    prepared.nodes[edge.from].pre_fader.get(span.clone())
                                {
                                    for (sample, &before) in prepared.edge_samples[edge_index]
                                        [span.clone()]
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
                        if let Some(track) =
                            source.get_mut(&mut self.tracks, &mut self.buses, &mut self.master)
                        {
                            track.keep_send_glides(node.channel, glides);
                        }
                    }
                    prepared.compensation.delay_edge(
                        edge_index,
                        &mut prepared.edge_samples[edge_index][..len],
                        channels,
                    );
                }
            }
            let arrange_playback = !self.clip_performance
                && self.active_section.is_none()
                && self.clock_domain == ClockDomain::Arrange;
            match node.stage {
                NodeStage::Source => {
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
                        let prepared = self.routing.as_mut();
                        // The audio was rendered with the instrument's delay
                        // taken out, so it is read that much late again.
                        let latency = prepared.compensation.node_output_latency[index];
                        if let Some(track) =
                            binding.get_mut(&mut self.tracks, &mut self.buses, &mut self.master)
                        {
                            if !idle {
                                std::mem::swap(
                                    &mut track.mix_buffer,
                                    &mut prepared.nodes[index].samples,
                                );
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
                                std::mem::swap(
                                    &mut track.mix_buffer,
                                    &mut prepared.nodes[index].samples,
                                );
                            }
                        }
                        continue;
                    }
                    if self.is_device_recovering(node.channel, None) {
                        self.release_routed_notes(channel_index);
                        continue;
                    }
                    self.admit_routed_notes(channel_index, frames as u32);
                    self.admit_audition_notes(channel_index, frames as u32);
                    let prepared = self.routing.as_mut();
                    let Some(track) =
                        binding.get_mut(&mut self.tracks, &mut self.buses, &mut self.master)
                    else {
                        continue;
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
                        track.apply_node_automation(
                            pos as f64 / tempo.samples_per_beat(),
                            node.stage,
                        );
                    }
                    track.apply_modulation(node.stage);
                    if let Some(instrument) = track.instrument.as_mut() {
                        instrument.set_audio_context(
                            foniq_core::audio_context::DeviceAudioContext {
                                musical_sample: at_tempo(
                                    device_musical_sample(
                                        self.clip_performance,
                                        pos,
                                        block.repeat_pos,
                                        0,
                                    ),
                                    tempo_ratio,
                                ),
                                continuous_sample,
                                sample_rate: self.sample_rate,
                                bpm: device_bpm,
                                playing: !idle,
                            },
                        );
                    }

                    let id = track.id;
                    let section = self.active_section;
                    let path = prepared.channels[channel_index].direct_latency;
                    let omitted = prepared.compensation.output_latency.saturating_sub(path);
                    let events = &mut self.event_tx;
                    let scheduled = &mut self.scheduled_presentation;
                    let presentation = &prepared.presentation;
                    let performing = self.clock_domain == ClockDomain::Perform || idle;
                    let mut presentation_overflow = false;
                    let clock = super::live_note_clock::LiveNoteClock {
                        arrange: block.pos,
                        local: pos,
                        perform: block.repeat_pos,
                        section,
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
                            clock.heard(sample, sample),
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
                    let mut repeated = |trigger: crate::note_repeat::NoteRepeatTrigger| {
                        if presentation_overflow {
                            return;
                        }
                        let (effective, canonical) =
                            (trigger.effective_at_samples, trigger.canonical_at_samples);
                        let (source, event) = EngineEvent::repeated_pair(
                            id,
                            trigger,
                            clock.source(effective, canonical),
                            clock.heard(effective, canonical),
                        );
                        presentation_overflow = !presentation_queue::emit_pair(
                            source,
                            event,
                            events,
                            scheduled,
                            continuous_sample,
                            clock.due(effective),
                            self.output_position,
                        );
                    };
                    if track.instrument.is_some() {
                        if idle {
                            track.render_instrument_idle(
                                block.repeat_pos,
                                frames,
                                channels,
                                &tempo,
                                self.project_swing,
                                &mut repeated,
                            );
                        } else {
                            track.render_instrument(
                                InstrumentRenderContext {
                                    pos,
                                    repeat_pos: block.repeat_pos,
                                    frames,
                                    positions,
                                    channels,
                                    tempo_map: &tempo,
                                    project_swing: self.project_swing,
                                    loop_pass: self.arrange_loop_pass,
                                },
                                &mut repeated,
                            );
                        }
                    } else if idle {
                        track.clear_buffer(frames, channels);
                    } else {
                        track.render_repitched(pos, positions, frames, channels, block.loop_region);
                    }
                    if let Some(input) = block
                        .live_input
                        .filter(|input| input.target_track_raw == id.raw())
                    {
                        for (sample, live) in track.mix_buffer[..len].iter_mut().zip(input.samples)
                        {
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
                        let _ = self.event_tx.push(EngineEvent::TrackNoteActivity(
                            TrackNoteActivityEvent {
                                track_id: id,
                                triggered_notes: activity,
                            },
                        ));
                    }
                }
                NodeStage::Sum => {
                    let prepared = self.routing.as_mut();
                    if binding
                        .get(&self.tracks, &self.buses, &self.master)
                        .is_none()
                    {
                        continue;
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
                NodeStage::Effect(effect_id) => {
                    let frozen = arrange_playback
                        && binding
                            .get(&self.tracks, &self.buses, &self.master)
                            .is_some_and(|track| track.frozen.is_some());
                    let recovery_bypass = self.recovering_effect_bypass(node.channel, effect_id);
                    let meter_generation = self.effect_meter.generation_for(node.channel);
                    let prepared = self.routing.as_mut();
                    for incoming_index in 0..prepared.nodes[index].incoming.len() {
                        let edge_index = prepared.nodes[index].incoming[incoming_index];
                        if prepared.graph.edges[edge_index].kind != EdgeKind::Main {
                            continue;
                        }
                        for sample in 0..len {
                            prepared.nodes[index].samples[sample] +=
                                prepared.edge_samples[edge_index][sample];
                        }
                    }
                    // A frozen track's audio passes by the effect, delayed as
                    // the effect would have delayed it.
                    if frozen {
                        prepared.bypass_delays[index]
                            .process_layout(&mut prepared.nodes[index].samples[..len], channels);
                        continue;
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
                    let track =
                        binding.get_mut(&mut self.tracks, &mut self.buses, &mut self.master);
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
                        prepared.bypass_samples[index][..len]
                            .copy_from_slice(&destination.samples[..len]);
                        prepared.bypass_delays[index]
                            .process_layout(&mut prepared.bypass_samples[index][..len], channels);
                        if let Some(bypass) = recovery_bypass {
                            if bypass {
                                destination.samples[..len]
                                    .copy_from_slice(&prepared.bypass_samples[index][..len]);
                            } else {
                                destination.samples[..len].fill(0.0);
                            }
                            self.effect_spectrum.observe(
                                node.channel,
                                effect_id,
                                crate::effect_spectrum::EffectSpectrumPosition::Output,
                                &destination.samples[..len],
                                channels,
                            );
                            self.side_spectrum.observe(
                                node.channel,
                                effect_id,
                                crate::effect_spectrum::EffectSpectrumPosition::Output,
                                &destination.samples[..len],
                                channels,
                            );
                            self.mid_spectrum.observe(
                                node.channel,
                                effect_id,
                                crate::effect_spectrum::EffectSpectrumPosition::Output,
                                &destination.samples[..len],
                                channels,
                            );
                            track.observe_effect(
                                effect_id,
                                crate::mixer::MeterSide::Output,
                                &destination.samples[..len],
                                channels,
                                meter_generation,
                            );
                            continue;
                        }
                        // A stopped effect long silent rests while nothing
                        // reaches it, by its main input or a sidechain.
                        let input_quiet =
                            crate::effect_sleep::is_quiet(&destination.samples[..len])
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
                            continue;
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
                            let end = clock
                                .map_or(limit, |clock| clock.segment_end(delay, offset, limit));
                            if controlled {
                                track.apply_delayed_automation(controls, offset, node.stage);
                            } else {
                                track.apply_node_automation(
                                    target_pos as f64 / tempo.samples_per_beat(),
                                    node.stage,
                                );
                            }
                            track.apply_modulation(node.stage);
                            if let Some(slot) =
                                track.effects.iter_mut().find(|slot| slot.id == effect_id)
                            {
                                if destination
                                    .bypass_state
                                    .is_some_and(|previous| previous != slot.bypass)
                                    && !slot.bypass
                                {
                                    // Stopped wet DSP must not replay input from before bypass.
                                    slot.effect.reset();
                                    destination.wet_warmup = prepared.device_latencies[index];
                                    destination.wet_fade_in = 64;
                                }
                                destination.bypass_state = Some(slot.bypass);
                                slot.effect.set_audio_context(
                                    foniq_core::audio_context::DeviceAudioContext {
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
                                    },
                                );
                                for (entry, input) in blocks.iter_mut().zip(&destination.inputs) {
                                    *entry = ExternalInputBlock {
                                        id: input.descriptor.id,
                                        channels: input.descriptor.channels,
                                        samples: &input.samples[offset * input.descriptor.channels
                                            ..end * input.descriptor.channels],
                                        connected: input.connected,
                                    };
                                }
                                if !slot.bypass {
                                    slot.effect.process_with_inputs(
                                        &mut destination.samples[offset * channels..end * channels],
                                        channels,
                                        &blocks[..destination.inputs.len()],
                                    );
                                    for frame in offset..end {
                                        let blend = if destination.wet_warmup > 0 {
                                            destination.wet_warmup -= 1;
                                            0.0
                                        } else if destination.wet_fade_in > 0 {
                                            let blend = 1.0 - destination.wet_fade_in as f32 / 64.0;
                                            destination.wet_fade_in -= 1;
                                            blend
                                        } else {
                                            1.0
                                        };
                                        if blend < 1.0 {
                                            for channel in 0..channels {
                                                let sample = frame * channels + channel;
                                                destination.samples[sample] = prepared
                                                    .bypass_samples[index][sample]
                                                    * (1.0 - blend)
                                                    + destination.samples[sample] * blend;
                                            }
                                        }
                                    }
                                } else {
                                    destination.samples[offset * channels..end * channels]
                                        .copy_from_slice(
                                            &prepared.bypass_samples[index]
                                                [offset * channels..end * channels],
                                        );
                                }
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
                        self.effect_spectrum.observe(
                            node.channel,
                            effect_id,
                            crate::effect_spectrum::EffectSpectrumPosition::Output,
                            &destination.samples[..len],
                            channels,
                        );
                        self.side_spectrum.observe(
                            node.channel,
                            effect_id,
                            crate::effect_spectrum::EffectSpectrumPosition::Output,
                            &destination.samples[..len],
                            channels,
                        );
                        self.mid_spectrum.observe(
                            node.channel,
                            effect_id,
                            crate::effect_spectrum::EffectSpectrumPosition::Output,
                            &destination.samples[..len],
                            channels,
                        );
                        track.observe_effect(
                            effect_id,
                            crate::mixer::MeterSide::Output,
                            &destination.samples[..len],
                            channels,
                            meter_generation,
                        );
                    }
                }
                NodeStage::AfterEffects | NodeStage::AfterFader => {
                    let prepared = self.routing.as_mut();
                    if let Some(&edge_index) =
                        prepared.nodes[index].incoming.iter().find(|&&edge_index| {
                            prepared.graph.edges[edge_index].kind == EdgeKind::Main
                        })
                    {
                        for sample in 0..len {
                            prepared.nodes[index].samples[sample] =
                                prepared.edge_samples[edge_index][sample];
                        }
                    }
                    let bus_channel = !matches!(binding, crate::routing::ChannelIndex::Track(_));
                    let track =
                        binding.get_mut(&mut self.tracks, &mut self.buses, &mut self.master);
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
                            let controls = &prepared.automation_controls
                                [prepared.nodes[index].controls.clone()];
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
                            let law = |pan: f32| {
                                if bus_channel {
                                    crate::mixer::balance_pan(pan)
                                } else {
                                    equal_power_pan(pan)
                                }
                            };
                            let glide = crate::mixer::glide_frames(self.sample_rate);
                            std::mem::swap(
                                &mut track.mix_buffer,
                                &mut prepared.nodes[index].samples,
                            );
                            if let Some(control) = controls.iter().find(|control| {
                                control.target
                                    == foniq_core::automation::AutomationTarget::TrackMute
                            }) {
                                track.apply_delayed_mute_envelope(
                                    &control.values,
                                    frames,
                                    channels,
                                );
                            } else {
                                track.apply_mute_envelope(
                                    target_pos,
                                    frames,
                                    channels,
                                    tempo.samples_per_beat(),
                                );
                            }
                            if let Some(pre_fader) = prepared.nodes[index].pre_fader.get_mut(..len)
                            {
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
                                        * crate::mixer::post_fader_pan_gain(
                                            left, right, channels, channel,
                                        );
                                }
                            }
                            std::mem::swap(
                                &mut track.mix_buffer,
                                &mut prepared.nodes[index].samples,
                            );
                            let levels = metering::calculate_meters(
                                &prepared.nodes[index].samples[..len],
                                channels,
                            );
                            track.held_peaks = (
                                track.held_peaks.0.max(levels.peak_l),
                                track.held_peaks.1.max(levels.peak_r),
                            );
                            if !self.hold_meters {
                                let (peak_l, peak_r) = std::mem::take(&mut track.held_peaks);
                                let _ =
                                    self.event_tx.push(EngineEvent::TrackMeter(TrackMeterEvent {
                                        track_id: node.channel,
                                        peak_l,
                                        peak_r,
                                    }));
                            }
                            if let Some(capture) = capture.as_deref_mut().filter(|capture| {
                                capture.source_track_raw == node.channel.raw()
                                    && capture.samples.len() >= len
                            }) {
                                let audible =
                                    prepared.channels[prepared.nodes[index].channel].audible_return;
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
                                output[..len]
                                    .copy_from_slice(&prepared.nodes[index].samples[..len]);
                            }
                        }
                        if self.spectrum_track == Some(node.channel)
                            && node.stage == NodeStage::AfterEffects
                        {
                            push_spectrum(
                                &mut self.spectrum_tx,
                                &prepared.nodes[index].samples[..len],
                                channels,
                            );
                        }
                    }
                }
            }
        }
        {
            let prepared = self.routing.as_mut();
            let performing = self.clock_domain == ClockDomain::Perform;
            let first = crate::compensation_clock::PresentationPosition {
                arrange: if performing {
                    self.transport.position()
                } else {
                    block.pos
                },
                perform: block.repeat_pos,
                section: self.active_section.map(|_| block.pos),
                section_id: self.active_section.map(|section| section.section_id),
                section_length: self
                    .active_section
                    .map_or(0, |section| section.length_samples),
                generation: prepared.compensation.generation,
            };
            prepared.presentation_start.get_or_insert(first);
            // Stopped Note Repeat still advances Perform while Arrange stays fixed.
            let arrange = if !performing && !idle { positions } else { 0 };
            prepared
                .presentation
                .record_span(first, frames, arrange, positions);
        }
        self.rendered_callback_frames += frames;
    }
}

/// The tempo slices a delayed device may meet in one block: each begins at
/// an output frame and carries the tempo of the position its audio left at.
pub(super) const HEARD_SLICES: usize = 8;

pub(super) fn heard_tempi(
    clock: &crate::compensation_controls::ChannelClock,
    delay: u32,
    frames: usize,
    mut bpm_at: impl FnMut(u64) -> f64,
) -> [(usize, f64); HEARD_SLICES] {
    let mut slices = [(usize::MAX, 0.0); HEARD_SLICES];
    let mut start = 0;
    for slice in &mut slices {
        // The first is filled even for a block of no frames.
        *slice = (start, bpm_at(clock.position(delay, start)));
        start = clock.block_end(delay, start, frames);
        if start >= frames {
            break;
        }
    }
    slices
}

/// A timeline position as the sample a device at `bpm` would count to reach
/// the same beat; `ratio` is the project tempo over that tempo.
pub(super) fn at_tempo(position: u64, ratio: f64) -> u64 {
    if ratio == 1.0 {
        position
    } else {
        (position as f64 * ratio).round() as u64
    }
}

const MAX_AUTOMATION_INTERVAL: usize = 64;

pub(super) fn automation_interval(sample_rate: u32) -> usize {
    (u64::from(sample_rate) * MAX_AUTOMATION_INTERVAL as u64)
        .div_ceil(48_000)
        .clamp(1, MAX_AUTOMATION_INTERVAL as u64) as usize
}

/// The song position a device hears; ARCHITECTURE.md explains why clip
/// performance uses the Perform clock.
pub(super) fn device_musical_sample(
    clip_performance: bool,
    channel_position: u64,
    perform_position: u64,
    input_latency: u32,
) -> u64 {
    if clip_performance {
        perform_position.saturating_sub(u64::from(input_latency))
    } else {
        channel_position
    }
}
