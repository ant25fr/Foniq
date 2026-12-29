//! Prepared graph buffers and indexed channel bindings for callback delivery.

use foniq_core::routing::{ExternalInputDescriptor, RoutingChannel, RoutingError, RoutingGraph};
use std::collections::HashMap;

pub const MAX_EXTERNAL_INPUTS: usize = 64;
pub const MAX_ROUTING_FRAMES: usize = 65_536;
pub const MAX_ROUTING_STORAGE_BYTES: usize = 256 * 1024 * 1024;

#[derive(Debug)]
pub struct PreparedInput {
    pub descriptor: ExternalInputDescriptor,
    pub connected: bool,
    pub source: Option<usize>,
    pub samples: Vec<f32>,
}

#[derive(Debug)]
pub struct PreparedNode {
    pub channel: usize,
    pub controls: std::ops::Range<usize>,
    pub bypass_state: Option<bool>,
    pub wet_warmup: u32,
    pub wet_fade_in: u32,
    pub wet_fade_out: u32,
    /// Frames an effect node has heard and made only silence while stopped
    /// (see `effect_sleep`).
    pub quiet_frames: u32,
    pub incoming: Vec<usize>,
    pub samples: Vec<f32>,
    /// On a fader node, the signal after mute and before fader and pan,
    /// which pre-fader sends read.
    pub pre_fader: Vec<f32>,
    pub inputs: Vec<PreparedInput>,
}

/// The largest block the graph renders at once; longer callbacks split.
pub const MAX_BLOCK_FRAMES: usize = 4096;

#[derive(Debug)]
pub struct PreparedRouting {
    pub(crate) node_indices: HashMap<foniq_core::routing::RoutingNode, usize>,
    pub(crate) channel_indices: HashMap<foniq_core::id::TrackId, usize>,
    pub(crate) control_indices: HashMap<
        (
            foniq_core::id::TrackId,
            foniq_core::automation::AutomationTarget,
        ),
        usize,
    >,
    pub channels: Vec<PreparedChannel>,
    pub layout_output: Vec<f32>,
    pub layout_input: Vec<f32>,
    pub layout_capture: Vec<f32>,
    pub graph: RoutingGraph,
    pub nodes: Vec<PreparedNode>,
    pub max_frames: usize,
    pub compensation: crate::compensation::CompensationPlan,
    pub capture_offsets: std::sync::Arc<[(foniq_core::id::TrackId, u32)]>,
    pub edge_samples: Vec<Vec<f32>>,
    /// How much of each edge into a sum is heard, as solo leaves it.
    pub(crate) edge_fades: Vec<crate::mixer::Glide>,
    pub bypass_delays: Vec<foniq_dsp::compensation_delay::CompensationDelay>,
    pub bypass_samples: Vec<Vec<f32>>,
    pub device_latencies: Vec<u32>,
    pub channel_clocks: Vec<crate::compensation_controls::ChannelClock>,
    pub automation_controls: Vec<crate::compensation_controls::PreparedAutomationControl>,
    pub presentation: crate::compensation_clock::PresentationHistory,
    pub presentation_start: Option<crate::compensation_clock::PresentationPosition>,
    pub detector_buses: Vec<foniq_core::id::TrackId>,
    /// Each channel's nodes in the graph's order: its chain.
    pub(crate) chain_nodes: Vec<Vec<usize>>,
    /// The channels whose chains render apart this block, and the same as
    /// a list; sized here so a block never allocates them.
    pub(crate) chain_eligible: Vec<bool>,
    pub(crate) chain_jobs: Vec<usize>,
}

impl PreparedRouting {
    pub fn prepare(channels: &[RoutingChannel], max_frames: usize) -> Result<Box<Self>, String> {
        Self::prepare_compensated(channels, max_frames, &[], &[], 0)
    }

    pub fn prepare_compensated(
        channels: &[RoutingChannel],
        max_frames: usize,
        reports: &[(foniq_core::routing::RoutingNode, u32)],
        reduced_tracks: &[foniq_core::id::TrackId],
        generation: u64,
    ) -> Result<Box<Self>, String> {
        if max_frames == 0 || max_frames > MAX_ROUTING_FRAMES {
            return Err(format!(
                "Routing block capacity must be in 1..={MAX_ROUTING_FRAMES}"
            ));
        }
        let graph = RoutingGraph::prepare(channels).map_err(|error| match error {
            RoutingError::FeedbackLoop => "Routing creates a feedback loop",
            RoutingError::DuplicateIdentity => "Routing contains duplicate identities",
            RoutingError::MasterSource => "Master cannot provide an external input",
        })?;
        let input_channels: usize = channels
            .iter()
            .flat_map(|channel| &channel.effects)
            .flat_map(|effect| &effect.inputs)
            .filter(|input| input.supported())
            .try_fold(0usize, |sum, input| sum.checked_add(input.channels))
            .ok_or("Routing input storage arithmetic overflow")?;
        let storage = graph
            .nodes
            .len()
            .checked_mul(2)
            .and_then(|count| count.checked_add(input_channels))
            .and_then(|count| count.checked_add(6))
            .and_then(|count| count.checked_mul(max_frames))
            .and_then(|count| count.checked_mul(std::mem::size_of::<f32>()))
            .ok_or("Routing storage arithmetic overflow")?;
        if storage > MAX_ROUTING_STORAGE_BYTES {
            return Err(format!(
                "Routing exceeds the {} MiB storage budget",
                MAX_ROUTING_STORAGE_BYTES / 1024 / 1024
            ));
        }
        if channels
            .iter()
            .flat_map(|channel| &channel.effects)
            .any(|effect| {
                effect
                    .inputs
                    .iter()
                    .filter(|input| input.supported())
                    .count()
                    > MAX_EXTERNAL_INPUTS
            })
        {
            return Err(format!(
                "An effect exceeds the supported {MAX_EXTERNAL_INPUTS} external inputs"
            ));
        }
        let device_latencies: Vec<_> = graph
            .nodes
            .iter()
            .map(|node| {
                reports
                    .iter()
                    .find(|(key, _)| key == node)
                    .map_or(0, |(_, value)| *value)
            })
            .collect();
        let timing = crate::compensation::CompensationTiming::prepare(
            &graph,
            &device_latencies,
            reduced_tracks,
            generation,
        )
        .map_err(|error| format!("Compensation preparation failed: {error:?}"))?;
        let storage_samples = storage::planned_samples(
            &graph,
            input_channels,
            channels.len(),
            max_frames,
            &timing,
            &device_latencies,
        )?;
        storage::check_budget(storage_samples)?;
        let compensation = timing
            .allocate(crate::compensation::MAX_STORAGE_SAMPLES)
            .map_err(|error| format!("Compensation preparation failed: {error:?}"))?;
        let capture_offsets = channels
            .iter()
            .filter(|channel| !channel.is_bus && !channel.id.is_master())
            .filter_map(|channel| {
                let omitted = compensation
                    .output_latency
                    .saturating_sub(compensation.direct_path_latency(&graph, channel.id));
                (omitted > 0).then_some((channel.id, omitted))
            })
            .collect::<Vec<_>>()
            .into();
        let channel_clocks = channels
            .iter()
            .map(|channel| {
                crate::compensation_controls::ChannelClock::prepare(
                    channel.id,
                    compensation.output_latency,
                    max_frames,
                )
            })
            .collect::<Result<_, _>>()?;
        let presentation =
            crate::compensation_clock::PresentationHistory::prepare(compensation.output_latency)
                .map_err(str::to_owned)?;
        let bypass_delays = graph
            .nodes
            .iter()
            .enumerate()
            .map(|(index, node)| {
                let frames = if matches!(node.stage, foniq_core::routing::NodeStage::Effect(_)) {
                    device_latencies[index]
                } else {
                    0
                };
                foniq_dsp::compensation_delay::CompensationDelay::prepare(
                    frames,
                    2,
                    crate::compensation::MAX_STORAGE_SAMPLES,
                )
                .map_err(|error| format!("Bypass delay preparation failed: {error:?}"))
            })
            .collect::<Result<_, _>>()?;
        let mut required = vec![false; graph.nodes.len()];
        for edge in &graph.edges {
            if matches!(edge.kind, foniq_core::routing::EdgeKind::External(_)) {
                required[edge.from] = true;
            }
        }
        for &node in graph.order.iter().rev() {
            if required[node] {
                for edge in graph.edges.iter().filter(|edge| edge.to == node) {
                    required[edge.from] = true;
                }
            }
        }
        let detector_buses = channels
            .iter()
            .filter(|channel| {
                channel.is_bus
                    && graph
                        .nodes
                        .iter()
                        .enumerate()
                        .any(|(index, node)| node.channel == channel.id && required[index])
            })
            .map(|channel| channel.id)
            .collect();
        let mut nodes = Vec::with_capacity(graph.nodes.len());
        for (index, node) in graph.nodes.iter().enumerate() {
            let mut inputs = Vec::new();
            if let foniq_core::routing::NodeStage::Effect(id) = node.stage {
                if let Some(effect) = channels
                    .iter()
                    .find(|channel| channel.id == node.channel)
                    .and_then(|channel| channel.effects.iter().find(|effect| effect.id == id))
                {
                    for descriptor in effect.inputs.iter().filter(|input| input.supported()) {
                        inputs.push(PreparedInput {
                            descriptor: descriptor.clone(),
                            connected: effect
                                .assignments
                                .iter()
                                .any(|route| route.matches(descriptor)),
                            source: graph
                                .edges
                                .iter()
                                .find(|edge| {
                                    edge.to == index
                                        && edge.kind
                                            == foniq_core::routing::EdgeKind::External(
                                                descriptor.id,
                                            )
                                })
                                .map(|edge| edge.from),
                            samples: vec![0.0; max_frames * descriptor.channels],
                        });
                    }
                }
            }
            nodes.push(PreparedNode {
                controls: 0..0,
                bypass_state: None,
                wet_warmup: 0,
                wet_fade_in: 0,
                wet_fade_out: 0,
                quiet_frames: 0,
                channel: channels
                    .iter()
                    .position(|channel| channel.id == node.channel)
                    .ok_or("Routing node without its channel")?,
                incoming: graph
                    .edges
                    .iter()
                    .enumerate()
                    .filter_map(|(edge_index, edge)| (edge.to == index).then_some(edge_index))
                    .collect(),
                samples: vec![0.0; max_frames * 2],
                pre_fader: if node.stage == foniq_core::routing::NodeStage::AfterFader {
                    vec![0.0; max_frames * 2]
                } else {
                    Vec::new()
                },
                inputs,
            });
        }
        let edge_fades = vec![crate::mixer::Glide::default(); graph.edges.len()];
        let edge_samples = graph
            .edges
            .iter()
            .map(|_| vec![0.0; max_frames * 2])
            .collect();
        let bypass_samples = graph
            .nodes
            .iter()
            .map(|_| vec![0.0; max_frames * 2])
            .collect();
        let mut routing = Box::new(Self {
            channels: {
                let mut track = 0;
                let mut bus = 0;
                channels
                    .iter()
                    .map(|channel| {
                        let binding = if channel.id.is_master() {
                            ChannelIndex::Master
                        } else if channel.is_bus {
                            let index = bus;
                            bus += 1;
                            ChannelIndex::Bus(index)
                        } else {
                            let index = track;
                            track += 1;
                            ChannelIndex::Track(index)
                        };
                        PreparedChannel {
                            id: channel.id,
                            note_source: channel.midi_from.and_then(|source| {
                                channels.iter().position(|candidate| {
                                    candidate.id == source
                                        && !candidate.is_bus
                                        && !candidate.id.is_master()
                                })
                            }),
                            direct_latency: compensation.direct_path_latency(&graph, channel.id),
                            source: !channel.is_bus && !channel.id.is_master(),
                            binding,
                            audible_return: false,
                            carries_solo: false,
                            controls: 0..0,
                        }
                    })
                    .collect()
            },
            layout_output: vec![0.0; max_frames * 2],
            layout_input: vec![0.0; max_frames * 2],
            layout_capture: vec![0.0; max_frames * 2],
            node_indices: graph
                .nodes
                .iter()
                .copied()
                .enumerate()
                .map(|(index, node)| (node, index))
                .collect(),
            channel_indices: channels
                .iter()
                .enumerate()
                .map(|(index, channel)| (channel.id, index))
                .collect(),
            control_indices: HashMap::new(),
            graph,
            nodes,
            max_frames,
            compensation,
            capture_offsets,
            edge_fades,
            edge_samples,
            bypass_delays,
            bypass_samples,
            device_latencies,
            channel_clocks,
            automation_controls: Vec::new(),
            presentation,
            presentation_start: None,
            detector_buses,
            chain_nodes: Vec::new(),
            chain_eligible: Vec::new(),
            chain_jobs: Vec::new(),
        });
        let mut chain_nodes = vec![Vec::new(); routing.channels.len()];
        for &node in &routing.graph.order {
            if let Some(chain) = chain_nodes.get_mut(routing.nodes[node].channel) {
                chain.push(node);
            }
        }
        routing.chain_eligible = vec![false; routing.channels.len()];
        routing.chain_jobs = Vec::with_capacity(routing.channels.len());
        routing.chain_nodes = chain_nodes;
        routing.check_chain_disjointness()?;
        debug_assert_eq!(routing.storage_samples()?, storage_samples);
        Ok(routing)
    }

    pub fn storage_samples(&self) -> Result<usize, String> {
        storage::allocated_samples(self)
    }

    pub fn configure_automation(
        &mut self,
        targets: &[(
            foniq_core::id::TrackId,
            foniq_core::automation::AutomationTarget,
        )],
    ) -> Result<(), String> {
        let mut used = self.storage_samples()?;
        let mut additions = Vec::new();
        for &(track, target) in targets {
            if !self.channel_indices.contains_key(&track) {
                continue;
            }
            if self
                .automation_controls
                .iter()
                .any(|control| control.track == track && control.target == target)
                || additions
                    .iter()
                    .any(|&(existing_track, existing_target, _)| {
                        existing_track == track && existing_target == target
                    })
            {
                continue;
            }
            let stage = crate::compensation_controls::automation_stage(target);
            if let Some(&node) = self.node_indices.get(&foniq_core::routing::RoutingNode {
                channel: track,
                stage,
            }) {
                let needed = storage::automation_samples(
                    self.compensation.node_input_latency[node],
                    self.max_frames,
                )?;
                used = used
                    .checked_add(needed)
                    .ok_or("Automation storage size overflow")?;
                storage::check_budget(used)?;
                additions.push((track, target, node));
            }
        }
        let mut controls = Vec::with_capacity(additions.len());
        for (track, target, node) in additions {
            controls.push(
                crate::compensation_controls::PreparedAutomationControl::prepare(
                    track,
                    target,
                    node,
                    self.compensation.node_input_latency[node],
                    self.max_frames,
                    crate::compensation::MAX_STORAGE_SAMPLES,
                )?,
            );
        }
        self.automation_controls.extend(controls);
        self.automation_controls.sort_by_key(|control| control.node);
        for (index, node) in self.nodes.iter_mut().enumerate() {
            node.controls = self
                .automation_controls
                .partition_point(|control| control.node < index)
                ..self
                    .automation_controls
                    .partition_point(|control| control.node <= index);
        }
        self.control_indices = self
            .automation_controls
            .iter()
            .enumerate()
            .map(|(index, control)| ((control.track, control.target), index))
            .collect();
        for channel in &mut self.channels {
            debug_assert!(self.channel_indices.contains_key(&channel.id));
            let first = self
                .graph
                .nodes
                .iter()
                .position(|node| node.channel == channel.id)
                .unwrap_or(self.graph.nodes.len());
            let end = self
                .graph
                .nodes
                .iter()
                .rposition(|node| node.channel == channel.id)
                .map_or(first, |last| last + 1);
            debug_assert!(
                self.graph.nodes[first..end]
                    .iter()
                    .all(|node| node.channel == channel.id),
                "RoutingGraph::prepare must keep each channel's nodes contiguous"
            );
            channel.controls = self
                .automation_controls
                .partition_point(|control| control.node < first)
                ..self
                    .automation_controls
                    .partition_point(|control| control.node < end);
        }
        Ok(())
    }

    /// Starts `effect` afresh on the side of its bypass it comes back on: no
    /// change to fade across.
    pub(crate) fn forget_bypass(
        &mut self,
        channel: foniq_core::id::TrackId,
        effect: foniq_core::id::EffectId,
    ) {
        let node = foniq_core::routing::RoutingNode {
            channel,
            stage: foniq_core::routing::NodeStage::Effect(effect),
        };
        if let Some(&index) = self.node_indices.get(&node) {
            let node = &mut self.nodes[index];
            node.bypass_state = None;
            node.wet_warmup = 0;
            node.wet_fade_in = 0;
            node.wet_fade_out = 0;
        }
    }

    pub fn clear_history(&mut self) {
        self.compensation.clear_history();
        self.presentation.clear();
        for clock in &mut self.channel_clocks {
            clock.clear();
        }
        for control in &mut self.automation_controls {
            control.clear();
        }
        self.presentation_start = None;
        for node in &mut self.nodes {
            node.bypass_state = None;
            node.wet_warmup = 0;
            node.wet_fade_in = 0;
            node.wet_fade_out = 0;
        }
        for delay in &mut self.bypass_delays {
            delay.clear();
        }
    }
}

#[path = "routing_storage.rs"]
mod storage;

#[path = "routing_disjoint.rs"]
mod disjoint;

#[derive(Debug, Clone, Copy)]
pub enum ChannelIndex {
    Track(usize),
    Bus(usize),
    Master,
    Missing,
}
#[derive(Debug)]
pub struct PreparedChannel {
    pub id: foniq_core::id::TrackId,
    pub binding: ChannelIndex,
    /// The prepared channel whose played notes this one's MIDI From takes.
    pub(crate) note_source: Option<usize>,
    pub direct_latency: u32,
    pub source: bool,
    pub(crate) audible_return: bool,
    pub(crate) carries_solo: bool,
    pub(crate) controls: std::ops::Range<usize>,
}

impl PreparedChannel {
    pub(crate) fn bind(
        &mut self,
        tracks: &[Box<crate::mixer::EngineTrack>],
        buses: &[Box<crate::mixer::EngineTrack>],
    ) {
        let valid = match self.binding {
            ChannelIndex::Track(index) => {
                tracks.get(index).is_some_and(|track| track.id == self.id)
            }
            ChannelIndex::Bus(index) => buses.get(index).is_some_and(|bus| bus.id == self.id),
            ChannelIndex::Master => true,
            ChannelIndex::Missing => false,
        };
        if !valid {
            self.binding = tracks
                .iter()
                .position(|track| track.id == self.id)
                .map(ChannelIndex::Track)
                .or_else(|| {
                    buses
                        .iter()
                        .position(|bus| bus.id == self.id)
                        .map(ChannelIndex::Bus)
                })
                .unwrap_or(ChannelIndex::Missing);
        }
    }
}
impl ChannelIndex {
    pub(crate) fn get<'a>(
        self,
        tracks: &'a [Box<crate::mixer::EngineTrack>],
        buses: &'a [Box<crate::mixer::EngineTrack>],
        master: &'a crate::mixer::EngineTrack,
    ) -> Option<&'a crate::mixer::EngineTrack> {
        match self {
            Self::Track(index) => tracks.get(index).map(|track| &**track),
            Self::Bus(index) => buses.get(index).map(|bus| &**bus),
            Self::Master => Some(master),
            Self::Missing => None,
        }
    }
    pub(crate) fn get_mut<'a>(
        self,
        tracks: &'a mut [Box<crate::mixer::EngineTrack>],
        buses: &'a mut [Box<crate::mixer::EngineTrack>],
        master: &'a mut crate::mixer::EngineTrack,
    ) -> Option<&'a mut crate::mixer::EngineTrack> {
        match self {
            Self::Track(index) => tracks.get_mut(index).map(|track| &mut **track),
            Self::Bus(index) => buses.get_mut(index).map(|bus| &mut **bus),
            Self::Master => Some(master),
            Self::Missing => None,
        }
    }
}

#[path = "routing_solo.rs"]
mod solo;
