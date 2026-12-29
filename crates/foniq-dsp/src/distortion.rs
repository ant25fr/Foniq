//! Distortion: five hard curves, from an overdriven amp to a wave folder,
//! run at four times the host rate, between a low cut that keeps the bass
//! out of the curve and a high cut that tames what comes out of it.

use foniq_core::effect::{EffectType, ParamDescriptor};

use crate::effect::AudioEffect;
use crate::oversampled::{quality, rates, Delay, Fade, Path, LATENCY, LATENCY_SAMPLES};
use crate::quiet::Quiet;

pub mod param {
    pub const TYPE: usize = 0;
    pub const DRIVE: usize = 1;
    /// The high cut after the curve.
    pub const TONE: usize = 2;
    /// The low cut before it.
    pub const TIGHT: usize = 3;
    /// Where on the curve silence sits: off centre, both halves of a wave
    /// are bent unalike.
    pub const BIAS: usize = 4;
    pub const OUTPUT: usize = 5;
    pub const MIX: usize = 6;
    pub const COUNT: usize = 7;
}

pub const TYPE_NAMES: [&str; 5] = ["Overdrive", "Distortion", "Fuzz", "Fold", "Rectify"];
const TYPES: usize = TYPE_NAMES.len();

pub static DISTORTION_PARAMS: &[ParamDescriptor] = &[
    ParamDescriptor {
        name: "Type",
        min: 0.0,
        max: 4.0,
        default: 1.0,
        unit: "",
    },
    ParamDescriptor {
        name: "Drive",
        min: 0.0,
        max: 48.0,
        default: 18.0,
        unit: "dB",
    },
    ParamDescriptor {
        name: "Tone",
        min: 500.0,
        max: 18_000.0,
        default: 6_000.0,
        unit: "Hz",
    },
    ParamDescriptor {
        name: "Tight",
        min: 20.0,
        max: 1_000.0,
        default: 80.0,
        unit: "Hz",
    },
    ParamDescriptor {
        name: "Bias",
        min: -1.0,
        max: 1.0,
        default: 0.0,
        unit: "",
    },
    ParamDescriptor {
        name: "Output",
        min: -24.0,
        max: 12.0,
        default: 0.0,
        unit: "dB",
    },
    ParamDescriptor {
        name: "Mix",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "",
    },
];

/// The level a fully driven wave leaves at, so that driving is not simply
/// turning up.
const MAKEUP: f32 = 0.6;
/// The cut that takes out the offset a bent wave is left with.
const DC_HZ: f32 = 12.0;
const REST_SECONDS: f32 = 2.0;
/// How long a turned knob takes to arrive.
const GLIDE_SECONDS: f32 = 0.02;

/// The curve of `kind` for a driven sample.
pub fn shape(kind: usize, x: f32) -> f32 {
    match kind {
        0 => x.tanh(),
        1 => x / (1.0 + x.powi(4)).sqrt().sqrt(),
        // The two halves clip unalike, as one tired transistor does.
        2 if x >= 0.0 => 1.0 - (-3.0 * x).exp(),
        2 => -0.6 * (1.0 - (6.0 * x).exp()),
        3 => (x * std::f32::consts::FRAC_PI_2).sin(),
        _ => (0.25 * x + 0.75 * x.abs()).tanh(),
    }
}

/// `input` through the curve alone, without the filters or the mix: what a
/// card draws.
pub fn transfer(kind: usize, drive_db: f32, bias: f32, input: f32) -> f32 {
    let driven = input * db_to_gain(drive_db) + bias;
    shape(kind, driven) - shape(kind, bias)
}

fn db_to_gain(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

/// The share of the way a one pole low pass at `hz` moves each sample.
fn pole(hz: f32, sample_rate: f32) -> f32 {
    1.0 - (-std::f32::consts::TAU * hz.min(sample_rate * 0.45) / sample_rate).exp()
}

fn finite(sample: f32) -> f32 {
    if sample.is_finite() {
        sample
    } else {
        0.0
    }
}

/// One channel's filters.
#[derive(Clone, Copy, Default)]
struct Filters {
    /// What the low cut takes away, in two stages.
    low: [f32; 2],
    /// The high cut, in two stages.
    high: [f32; 2],
    dc: f32,
}

pub struct DistortionEffect {
    sample_rate: f32,
    params: [f32; param::COUNT],
    /// Drive gain, tone, tight, bias, output gain and mix as they glide to
    /// their knobs, `None` before the first block.
    glided: Option<[f32; 6]>,
    kind: Fade<TYPES>,
    paths: [Path; 2],
    filters: [Filters; 2],
    dry: Delay<LATENCY>,
    quiet: Quiet,
}

impl DistortionEffect {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 1.0 {
            sample_rate
        } else {
            48_000.0
        };
        let params: [f32; param::COUNT] =
            std::array::from_fn(|index| DISTORTION_PARAMS[index].default);
        Self {
            sample_rate,
            kind: Fade::at(params[param::TYPE] as usize),
            params,
            glided: None,
            paths: [Path::new(), Path::new()],
            filters: [Filters::default(); 2],
            dry: Delay::EMPTY,
            quiet: Quiet::default(),
        }
    }

    fn targets(&self) -> [f32; 6] {
        [
            db_to_gain(self.params[param::DRIVE]),
            self.params[param::TONE],
            self.params[param::TIGHT],
            self.params[param::BIAS],
            db_to_gain(self.params[param::OUTPUT]),
            self.params[param::MIX],
        ]
    }
}

impl AudioEffect for DistortionEffect {
    fn supports_level_meter(&self) -> bool {
        true
    }

    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate as u32)
    }

    fn latency_samples(&self) -> u32 {
        LATENCY_SAMPLES
    }

    fn effect_type(&self) -> EffectType {
        EffectType::Distortion
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        DISTORTION_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = DISTORTION_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let mut value = value.clamp(descriptor.min, descriptor.max);
        if index == param::TYPE {
            value = value.round();
            if self.glided.is_none() {
                self.kind = Fade::at(value as usize);
            } else if value != self.params[index] {
                self.kind.toward(value as usize);
            }
        }
        if value != self.params[index] {
            self.quiet.wake();
        }
        self.params[index] = value;
        true
    }

    fn get_param(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    fn process(&mut self, buffer: &mut [f32], channels: usize) {
        if channels == 0 {
            return;
        }
        let targets = self.targets();
        let heard_nothing = Quiet::silence(buffer);
        if self
            .quiet
            .rests(heard_nothing, REST_SECONDS, self.sample_rate)
        {
            self.glided = Some(targets);
            return;
        }
        let mut glided = self.glided.unwrap_or(targets);
        let step = 1.0 - (-1.0 / (GLIDE_SECONDS * self.sample_rate)).exp();
        let dc = pole(DC_HZ, self.sample_rate);
        let mut qualities = [0.0; quality::COUNT];
        qualities[quality::X4] = 1.0;
        // Channels past the second stay as they came in.
        for frame in buffer.chunks_exact_mut(channels) {
            for (value, target) in glided.iter_mut().zip(targets) {
                *value += (target - *value) * step;
            }
            let [gain, tone, tight, bias, output, mix] = glided;
            self.kind.advance();
            let kinds = self.kind.weights;
            let (low, high) = (pole(tight, self.sample_rate), pole(tone, self.sample_rate));
            let curve = |sample: f32| {
                let driven = sample * gain + bias;
                kinds
                    .iter()
                    .enumerate()
                    .filter(|(_, weight)| **weight > 0.0)
                    .map(|(kind, weight)| weight * (shape(kind, driven) - shape(kind, bias)))
                    .sum()
            };
            let mut dry = [0.0; 2];
            let mut wet = [0.0; 2];
            for (c, sample) in frame.iter().take(2).enumerate() {
                dry[c] = finite(*sample);
                let filters = &mut self.filters[c];
                let mut input = dry[c];
                for stage in &mut filters.low {
                    *stage += (input - *stage) * low;
                    input -= *stage;
                }
                wet[c] = finite(rates(&mut self.paths, c, input, &qualities, curve)[quality::X4]);
            }
            let dry = self.dry.push(dry);
            for (c, sample) in frame.iter_mut().take(2).enumerate() {
                let filters = &mut self.filters[c];
                let mut shaped = wet[c];
                for stage in &mut filters.high {
                    *stage += (shaped - *stage) * high;
                    shaped = *stage;
                }
                filters.dc += (shaped - filters.dc) * dc;
                let shaped = (shaped - filters.dc) * MAKEUP;
                *sample = finite((dry[c] * (1.0 - mix) + shaped * mix) * output);
            }
        }
        self.glided = Some(glided);
        self.quiet.note(heard_nothing, buffer, channels);
    }

    fn reset(&mut self) {
        self.quiet.wake();
        self.glided = None;
        self.kind = Fade::at(self.params[param::TYPE] as usize);
        self.paths.iter_mut().for_each(Path::reset);
        self.filters = [Filters::default(); 2];
        self.dry = Delay::EMPTY;
    }
}

#[cfg(test)]
#[path = "distortion_tests.rs"]
mod tests;
