//! Caller-thread construction and graph rendering for isolated offline projects.

use super::*;

pub(crate) struct OfflineRoutingSetup {
    pub sample_rate: u32,
    pub bpm: f64,
    pub swing: SwingAmount,
    pub tracks: crate::mixer::ChannelList,
    pub buses: crate::mixer::ChannelList,
    pub master: EngineTrack,
    pub routing: Box<crate::routing::PreparedRouting>,
}

impl AudioEngine {
    pub(crate) fn for_offline_routing(setup: OfflineRoutingSetup) -> Self {
        Self::for_live_routing(setup).0
    }

    /// An engine holding `setup`'s channels and routing, with the rings that
    /// command it and report from it: what a project becomes to play live.
    pub(crate) fn for_live_routing(
        setup: OfflineRoutingSetup,
    ) -> (
        Self,
        rtrb::Producer<crate::commands::EngineCommand>,
        rtrb::Consumer<crate::events::EngineEvent>,
    ) {
        let (mut engine, commands, events) = Self::new();
        engine.sample_rate = setup.sample_rate;
        engine.transport.set_bpm(setup.bpm);
        engine.project_swing = setup.swing;
        engine.tracks = setup.tracks;
        engine.buses = setup.buses;
        engine.master = Box::new(setup.master);
        for channel in engine
            .tracks
            .iter_mut()
            .chain(engine.buses.iter_mut())
            .chain(std::iter::once(&mut engine.master))
        {
            channel.set_manual_mute(channel.mute, true);
        }
        engine.routing = setup.routing;
        engine.project_routing_published = true;
        (engine, commands, events)
    }

    /// Render `output` from timeline `position`. `slice` gives the positions
    /// covered and the tempo when the tempo is automated.
    pub(crate) fn render_offline_routing_segment(
        &mut self,
        position: u64,
        output: &mut [f32],
        selected_output: Option<(TrackId, &mut [f32])>,
        slice: Option<(usize, f64)>,
    ) {
        output.fill(0.0);
        self.validate_compensation();
        let mut capture = selected_output.map(|(track, samples)| {
            samples.fill(0.0);
            TrackOutputCapture {
                source_track_raw: track.raw(),
                samples,
            }
        });
        if !self.compensation_plan.applied_plan_is_valid() {
            return;
        }
        self.tempo_slice =
            slice.map(|(grid_frames, bpm)| super::tempo::TempoSlice { grid_frames, bpm });
        self.render_routing_graph(
            output,
            render_paths::MultitrackRenderBlock {
                pos: position,
                repeat_pos: position,
                frames: output.len() / 2,
                channels: 2,
                loop_region: None,
                live_input: None,
            },
            capture.as_mut(),
            false,
            false,
        );
        self.tempo_slice = None;
    }

    /// Collect the post-fader signal of `channels` from the segments
    /// rendered next, with room for `frames` of stereo each.
    pub(crate) fn collect_offline_stems(&mut self, channels: &[TrackId], frames: usize) {
        self.offline_stems = channels
            .iter()
            .map(|id| (*id, Vec::with_capacity(frames * 2)))
            .collect();
    }

    /// Each collected stem with how late it runs behind the timeline.
    pub(crate) fn take_offline_stems(&mut self) -> Vec<(TrackId, u32, Vec<f32>)> {
        std::mem::take(&mut self.offline_stems)
            .into_iter()
            .map(|(id, samples)| {
                let latency = self
                    .routing
                    .graph
                    .index(id, foniq_core::routing::NodeStage::AfterFader)
                    .map_or(0, |node| {
                        self.routing.compensation.node_output_latency[node]
                    });
                (id, latency, samples)
            })
            .collect()
    }

    pub(crate) fn offline_compensation_failure(&self) -> Option<String> {
        self.observe_offline_configuration().failure()
    }

    pub(crate) fn take_offline_channels(
        &mut self,
    ) -> (
        crate::mixer::ChannelList,
        crate::mixer::ChannelList,
        EngineTrack,
    ) {
        (
            std::mem::take(&mut self.tracks),
            std::mem::take(&mut self.buses),
            *std::mem::replace(
                &mut self.master,
                Box::new(EngineTrack::new(TrackId::MASTER)),
            ),
        )
    }
}

impl AudioEngine {
    /// Stops at `position` as `command_stop` does (notes released, transport
    /// idle), then renders `frames` stopped in blocks of 512. Returns the time
    /// the blocks took, and the part of it the last quarter took: the load of
    /// a stopped project (`render::measure_stop_load`).
    pub(crate) fn render_offline_stopped(
        &mut self,
        position: u64,
        frames: usize,
    ) -> (std::time::Duration, std::time::Duration) {
        for track in &mut self.tracks {
            track.flush_notes();
            track.routed_notes.release();
        }
        let mut output = vec![0.0f32; 512 * 2];
        let mut spent = std::time::Duration::ZERO;
        let mut last = std::time::Duration::ZERO;
        let mut left = frames;
        while left > 0 {
            let block = left.min(512);
            let started = std::time::Instant::now();
            self.render_routing_graph(
                &mut output[..block * 2],
                render_paths::MultitrackRenderBlock {
                    pos: position,
                    repeat_pos: position,
                    frames: block,
                    channels: 2,
                    loop_region: None,
                    live_input: None,
                },
                None,
                true,
                false,
            );
            let took = started.elapsed();
            spent += took;
            if left <= frames / 4 {
                last += took;
            }
            self.output_position = self.output_position.saturating_add(block as u64);
            left -= block;
        }
        (spent, last)
    }
}
