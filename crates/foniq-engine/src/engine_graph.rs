//! Execute prepared stage buffers without callback graph searches or allocation.

use super::*;
use foniq_core::routing::NodeStage;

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
        if self.render_in_slices(
            output,
            block,
            capture.as_deref_mut(),
            idle,
            capture_audible_only,
        ) {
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
        self.advance_modulation(block, idle, continuous_sample, device_bpm, &tempo);
        self.record_channel_spans(block, idle, frames, positions, &tempo);
        let prepared = self.routing.as_mut();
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
        let arranging = !self.clip_performance && self.clock_domain == ClockDomain::Arrange;
        self.plan_chains(arranging);
        self.open_chains(block, idle);
        let jobs = self.routing.chain_jobs.len();
        self.render_chain_jobs(
            block,
            idle,
            len,
            continuous_sample,
            positions,
            device_bpm,
            tempo_ratio,
            &tempo,
            jobs,
        );
        self.close_chains(len, channels, capture.as_deref_mut(), capture_audible_only);
        for order_index in 0..self.routing.graph.order.len() {
            let index = self.routing.graph.order[order_index];
            let node = self.routing.graph.nodes[index];
            let channel_index = self.routing.nodes[index].channel;
            if self.routing.chain_eligible[channel_index] {
                continue;
            }
            let binding = self.routing.channels[channel_index].binding;
            let arrange_playback =
                !self.clip_performance && self.clock_domain == ClockDomain::Arrange;
            let pass = NodePass {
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
                tempo: &tempo,
                device_bpm,
                tempo_ratio,
                track_solo,
                bus_solo,
                continuous_sample,
                capture_audible_only,
                effect_id: match node.stage {
                    NodeStage::Effect(id) => Some(id),
                    _ => None,
                },
            };
            self.gather_incoming_edges(&pass);
            match node.stage {
                NodeStage::Source => self.render_source_node(&pass),
                NodeStage::Sum => self.render_sum_node(&pass),
                NodeStage::Effect(_) => self.render_effect_node(&pass),
                NodeStage::AfterEffects | NodeStage::AfterFader => {
                    self.render_after_effects_node(&pass, output, &mut capture)
                }
            }
        }
        self.record_presentation(block, idle, frames, positions);
        self.rendered_callback_frames += frames;
    }

    /// Splits a block longer than the routing was prepared for; true when it did.
    fn render_in_slices(
        &mut self,
        output: &mut [f32],
        block: render_paths::MultitrackRenderBlock<'_>,
        mut capture: Option<&mut TrackOutputCapture<'_>>,
        idle: bool,
        capture_audible_only: bool,
    ) -> bool {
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
            return true;
        }
        false
    }

    fn advance_modulation(
        &mut self,
        block: render_paths::MultitrackRenderBlock<'_>,
        idle: bool,
        continuous_sample: u64,
        device_bpm: f64,
        tempo: &TempoMap,
    ) {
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
    }

    fn record_channel_spans(
        &mut self,
        block: render_paths::MultitrackRenderBlock<'_>,
        idle: bool,
        frames: usize,
        positions: usize,
        tempo: &TempoMap,
    ) {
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
    }

    #[allow(clippy::too_many_arguments)]
    fn render_chain_jobs(
        &mut self,
        block: render_paths::MultitrackRenderBlock<'_>,
        idle: bool,
        len: usize,
        continuous_sample: u64,
        positions: usize,
        device_bpm: f64,
        tempo_ratio: f64,
        tempo: &TempoMap,
        jobs: usize,
    ) {
        if jobs > 0 {
            let prepared: *mut crate::routing::PreparedRouting = self.routing.as_mut();
            // SAFETY: the pointers are taken before the shared borrows below,
            // each job reaches only its own channel's nodes, edges and track
            // (`plan_chains`, proved by `check_chain_disjointness`), and nothing else touches the routing or the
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
                    tempo,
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
    }

    fn record_presentation(
        &mut self,
        block: render_paths::MultitrackRenderBlock<'_>,
        idle: bool,
        frames: usize,
        positions: usize,
    ) {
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
                generation: prepared.compensation.generation,
            };
            prepared.presentation_start.get_or_insert(first);
            // Stopped notes still advance Perform while Arrange stays fixed.
            let arrange = if !performing && !idle { positions } else { 0 };
            prepared
                .presentation
                .record_span(first, frames, arrange, positions);
        }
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
