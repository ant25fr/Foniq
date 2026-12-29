//! The Effect Rack: parallel chains of built-in effects summed together, with
//! macros moving their parameters.

use foniq_core::audio_context::DeviceAudioContext;
use foniq_core::effect::{EffectType, ParamDescriptor};
use foniq_core::rack::{
    split_inner_param, split_range_param, MacroMapping, RackState, CHAIN_ON, CHAIN_VOLUME, MACROS,
    MAX_CHAINS, PARAM_COUNT, RACK_PARAMS,
};

use crate::compensation_delay::CompensationDelay;
use crate::effect::AudioEffect;
use crate::factory::create_effect_with_params;

/// Samples processed at once; longer blocks are split, so nothing grows on the
/// audio thread.
const BLOCK_SAMPLES: usize = 8_192;
const CHANNELS: usize = 2;
/// Channels past the first pair that wait as long as it, so a track of more
/// than two channels stays in time: up to 32 in all, as many as the plugin
/// bridge carries. They pass otherwise untouched; the rack works the first
/// pair.
const PASSED: usize = 30;

struct Chain {
    devices: Vec<(Box<dyn AudioEffect>, bool)>,
    /// Waits this chain for the slowest one, so they sum in time.
    delay: Option<CompensationDelay>,
    /// The gain reached at the end of the last block.
    gain: f32,
}

pub struct RackEffect {
    params: [f32; PARAM_COUNT],
    chains: Vec<Chain>,
    mappings: Vec<MacroMapping>,
    latency: u32,
    input: Vec<f32>,
    work: Vec<f32>,
    sum: Vec<f32>,
    /// The first pair of a wider buffer, worked on its own.
    pair: Vec<f32>,
    /// The channels past the pair, `latency` frames of them, frame by frame.
    passed: Vec<f32>,
    passed_at: usize,
}

impl RackEffect {
    /// Build the rack `state` describes, with the effect's saved `params`.
    pub fn new(state: &RackState, sample_rate: f32, params: &[f32]) -> Self {
        let state = state.clone().sanitized();
        let chains: Vec<Chain> = state
            .chains
            .iter()
            .map(|chain| Chain {
                devices: chain
                    .devices
                    .iter()
                    .map(|device| {
                        (
                            create_effect_with_params(
                                device.effect_type,
                                sample_rate,
                                &device.params,
                            ),
                            device.bypass,
                        )
                    })
                    .collect(),
                delay: None,
                gain: 1.0,
            })
            .collect();
        let mut rack = Self {
            params: std::array::from_fn(|index| RACK_PARAMS[index].default),
            chains,
            mappings: state.mappings,
            latency: 0,
            input: vec![0.0; BLOCK_SAMPLES],
            work: vec![0.0; BLOCK_SAMPLES],
            sum: vec![0.0; BLOCK_SAMPLES],
            pair: vec![0.0; BLOCK_SAMPLES],
            passed: Vec::new(),
            passed_at: 0,
        };
        for (index, value) in params.iter().copied().take(PARAM_COUNT).enumerate() {
            if value.is_finite() {
                rack.params[index] = value.clamp(RACK_PARAMS[index].min, RACK_PARAMS[index].max);
            }
        }
        // Mapped parameters belong to their macro, even one left at zero.
        for index in 0..MACROS {
            rack.apply_macro(index, false);
        }
        // The inner devices start at what the macros gave them.
        rack.settle();
        // We are on the main thread: a device that needs more to work as
        // set (a Spectral band) is given it before the first block.
        for (device, _) in rack.chains.iter_mut().flat_map(|chain| &mut chain.devices) {
            if device.reconfiguration_requested() {
                // A refusal leaves the device working as it was made.
                let _ = device.reconfigure_on_main_thread();
            }
        }
        rack.line_up();
        rack
    }

    /// The rack's latency, and the delays that bring every chain to it.
    fn line_up(&mut self) {
        let latency_of = |chain: &Chain| {
            chain
                .devices
                .iter()
                .filter(|(_, bypass)| !bypass)
                .map(|(device, _)| device.latency_samples())
                .sum::<u32>()
        };
        let latency = self.chains.iter().map(latency_of).max().unwrap_or(0);
        for chain in &mut self.chains {
            let wait = latency - latency_of(chain);
            chain.delay = (wait > 0)
                .then(|| {
                    let samples = wait as usize * CHANNELS;
                    CompensationDelay::prepare(wait, CHANNELS, samples * 2).ok()
                })
                .flatten();
        }
        self.latency = latency;
        self.passed = vec![0.0; latency as usize * PASSED];
        self.passed_at = 0;
    }

    fn apply_macro(&mut self, index: usize, automated: bool) {
        let amount = self.params[index];
        for mapping in &self.mappings {
            if usize::from(mapping.macro_index) != index {
                continue;
            }
            let Some((device, _)) = self
                .chains
                .get_mut(usize::from(mapping.chain))
                .and_then(|chain| chain.devices.get_mut(usize::from(mapping.device)))
            else {
                continue;
            };
            let value = mapping.value_at(amount);
            let param = usize::from(mapping.param);
            if automated {
                device.set_automated_param(param, value);
            } else {
                device.set_param(param, value);
            }
        }
    }

    fn edit(&mut self, index: usize, value: f32, automated: bool) -> bool {
        if !value.is_finite() {
            return false;
        }
        if let Some((chain, device, param, high)) = split_range_param(index) {
            let Some(mapping) = self
                .mappings
                .iter_mut()
                .find(|mapping| mapping.targets(chain, device, param))
            else {
                return false;
            };
            if high {
                mapping.max = value;
            } else {
                mapping.min = value;
            }
            let macro_index = usize::from(mapping.macro_index);
            self.apply_macro(macro_index, automated);
            return true;
        }
        if let Some((chain, device, param)) = split_inner_param(index) {
            return self
                .chains
                .get_mut(chain)
                .and_then(|chain| chain.devices.get_mut(device))
                .is_some_and(|(device, _)| {
                    if automated {
                        device.set_automated_param(param, value)
                    } else {
                        device.set_param(param, value)
                    }
                });
        }
        let Some(descriptor) = RACK_PARAMS.get(index) else {
            return false;
        };
        self.params[index] = value.clamp(descriptor.min, descriptor.max);
        if index < MACROS {
            self.apply_macro(index, automated);
        }
        true
    }

    /// Process one block no longer than [`BLOCK_SAMPLES`].
    fn process_block(&mut self, buffer: &mut [f32], channels: usize) {
        let length = buffer.len();
        self.input[..length].copy_from_slice(buffer);
        self.sum[..length].fill(0.0);
        let frames = length / channels;
        for (index, chain) in self.chains.iter_mut().enumerate() {
            let work = &mut self.work[..length];
            work.copy_from_slice(&self.input[..length]);
            for (device, bypass) in &mut chain.devices {
                if !*bypass {
                    device.process(work, channels);
                }
            }
            if let Some(delay) = &mut chain.delay {
                delay.process_layout(work, channels);
            }
            // Ramped, so switching or moving a chain does not click.
            let (from, to) = (chain.gain, target_gain(&self.params, index));
            for frame in 0..frames {
                let gain = from + (to - from) * (frame + 1) as f32 / frames as f32;
                for channel in 0..channels {
                    let sample = frame * channels + channel;
                    self.sum[sample] += work[sample] * gain;
                }
            }
            chain.gain = to;
        }
        buffer.copy_from_slice(&self.sum[..length]);
    }
}

impl RackEffect {
    /// Delays the channels of one frame past the pair by the rack's latency.
    fn pass_on(&mut self, rest: &mut [f32]) {
        if self.passed.is_empty() {
            return;
        }
        let at = self.passed_at * PASSED;
        for (sample, held) in rest.iter_mut().zip(&mut self.passed[at..at + PASSED]) {
            std::mem::swap(sample, held);
        }
        self.passed_at = (self.passed_at + 1) % (self.passed.len() / PASSED);
    }
}

fn target_gain(params: &[f32; PARAM_COUNT], chain: usize) -> f32 {
    if chain >= MAX_CHAINS || params[CHAIN_ON + chain] < 0.5 {
        0.0
    } else {
        params[CHAIN_VOLUME + chain]
    }
}

impl AudioEffect for RackEffect {
    fn effect_type(&self) -> EffectType {
        EffectType::Rack
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        RACK_PARAMS
    }

    fn latency_samples(&self) -> u32 {
        self.latency
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        self.edit(index, value, false)
    }

    fn set_automated_param(&mut self, index: usize, value: f32) -> bool {
        self.edit(index, value, true)
    }

    fn get_param(&self, index: usize) -> f32 {
        if let Some((chain, device, param)) = split_inner_param(index) {
            return self
                .chains
                .get(chain)
                .and_then(|chain| chain.devices.get(device))
                .map_or(0.0, |(device, _)| device.get_param(param));
        }
        self.params.get(index).copied().unwrap_or(0.0)
    }

    /// A device inside asks for what its new setting needs.
    fn reconfiguration_requested(&self) -> bool {
        self.chains
            .iter()
            .flat_map(|chain| &chain.devices)
            .any(|(device, _)| device.reconfiguration_requested())
    }

    fn reconfigure_on_main_thread(&mut self) -> Result<(), String> {
        let mut result = Ok(());
        for (device, _) in self.chains.iter_mut().flat_map(|chain| &mut chain.devices) {
            if device.reconfiguration_requested() {
                result = result.and(device.reconfigure_on_main_thread());
            }
        }
        self.line_up();
        result
    }

    fn set_audio_context(&mut self, context: DeviceAudioContext) {
        for chain in &mut self.chains {
            for (device, _) in &mut chain.devices {
                device.set_audio_context(context);
            }
        }
    }

    fn settle(&mut self) {
        for (index, chain) in self.chains.iter_mut().enumerate() {
            for (device, _) in &mut chain.devices {
                device.settle();
            }
            chain.gain = target_gain(&self.params, index);
        }
    }

    fn process(&mut self, buffer: &mut [f32], channels: usize) {
        // A rack without chains is empty hardware: the signal passes.
        if self.chains.is_empty() || channels == 0 {
            return;
        }
        if channels <= CHANNELS {
            for block in buffer.chunks_mut(BLOCK_SAMPLES) {
                self.process_block(block, channels);
            }
            return;
        }
        let mut pair = std::mem::take(&mut self.pair);
        for block in buffer.chunks_mut(BLOCK_SAMPLES / CHANNELS * channels) {
            let frames = block.len() / channels;
            let worked = &mut pair[..frames * CHANNELS];
            for (two, frame) in worked
                .as_chunks_mut::<CHANNELS>()
                .0
                .iter_mut()
                .zip(block.chunks_exact(channels))
            {
                two.copy_from_slice(&frame[..CHANNELS]);
            }
            self.process_block(worked, CHANNELS);
            for (two, frame) in worked
                .as_chunks::<CHANNELS>()
                .0
                .iter()
                .zip(block.chunks_exact_mut(channels))
            {
                frame[..CHANNELS].copy_from_slice(two);
                self.pass_on(&mut frame[CHANNELS..]);
            }
        }
        self.pair = pair;
    }

    fn reset(&mut self) {
        for (index, chain) in self.chains.iter_mut().enumerate() {
            for (device, _) in &mut chain.devices {
                device.reset();
            }
            if let Some(delay) = &mut chain.delay {
                delay.clear();
            }
            chain.gain = target_gain(&self.params, index);
        }
        self.passed.fill(0.0);
        self.passed_at = 0;
    }
}

#[cfg(test)]
#[path = "rack_tests.rs"]
mod tests;
