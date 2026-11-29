//! Exciter: saturates only the top of the spectrum and adds the harmonics
//! that makes back onto the untouched signal.

use vibez_core::effect::{EffectType, ParamDescriptor};

use crate::effect::AudioEffect;
use crate::quiet::Quiet;

pub mod param {
    pub const FREQUENCY: usize = 0;
    pub const DRIVE_DB: usize = 1;
    pub const AMOUNT: usize = 2;
    pub const COUNT: usize = 3;
}

const CHANNELS: usize = 2;
/// Leans the curve so that even harmonics appear beside the odd ones.
const BIAS: f32 = 0.35;

pub static EXCITER_PARAMS: &[ParamDescriptor] = &[
    ParamDescriptor {
        name: "Frequency",
        min: 1_000.0,
        max: 12_000.0,
        default: 3_500.0,
        unit: "Hz",
    },
    ParamDescriptor {
        name: "Drive",
        min: 0.0,
        max: 30.0,
        default: 12.0,
        unit: "dB",
    },
    ParamDescriptor {
        name: "Amount",
        min: 0.0,
        max: 1.0,
        default: 0.3,
        unit: "",
    },
];

/// The harmonic generator, through zero for a silent input.
pub fn shape(sample: f32, drive_db: f32) -> f32 {
    let gain = 10f32.powf(drive_db / 20.0);
    ((gain * sample + BIAS).tanh() - BIAS.tanh()) / gain.sqrt()
}

/// One-pole coefficient of the high-pass stages at `frequency`.
pub fn highpass_coefficient(frequency: f32, sample_rate: f32) -> f32 {
    (-std::f32::consts::TAU * frequency / sample_rate).exp()
}

#[derive(Debug, Clone, Copy, Default)]
struct HighPass {
    input: f32,
    output: f32,
}

impl HighPass {
    fn next(&mut self, input: f32, coefficient: f32) -> f32 {
        let output = 0.5 * (1.0 + coefficient) * (input - self.input) + coefficient * self.output;
        self.input = input;
        self.output = if output.abs() < 1e-20 { 0.0 } else { output };
        self.output
    }
}

/// Silence after which the filters have died away.
const REST_SECONDS: f32 = 2.0;

pub struct ExciterEffect {
    params: [f32; param::COUNT],
    /// Two stages that pick the band, one that clears what the curve adds
    /// below it.
    filters: [[HighPass; 3]; CHANNELS],
    sample_rate: f32,
    quiet: Quiet,
}

impl ExciterEffect {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 1.0 {
            sample_rate
        } else {
            48_000.0
        };
        Self {
            quiet: Quiet::default(),
            params: std::array::from_fn(|index| EXCITER_PARAMS[index].default),
            filters: Default::default(),
            sample_rate,
        }
    }
}

impl AudioEffect for ExciterEffect {
    fn supports_level_meter(&self) -> bool {
        true
    }

    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate as u32)
    }

    fn effect_type(&self) -> EffectType {
        EffectType::Exciter
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        EXCITER_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = EXCITER_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        if self.params[index] != value.clamp(descriptor.min, descriptor.max) {
            self.quiet.wake();
        }
        self.params[index] = value.clamp(descriptor.min, descriptor.max);
        true
    }

    fn get_param(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    fn process(&mut self, buffer: &mut [f32], channels: usize) {
        if channels == 0 {
            return;
        }
        let heard_nothing = Quiet::silence(buffer);
        if self
            .quiet
            .rests(heard_nothing, REST_SECONDS, self.sample_rate)
        {
            return;
        }
        let [frequency, drive, amount] = self.params;
        let coefficient = highpass_coefficient(frequency, self.sample_rate);
        for frame in buffer.chunks_exact_mut(channels) {
            for (channel, sample) in frame.iter_mut().take(CHANNELS).enumerate() {
                let dry = if sample.is_finite() { *sample } else { 0.0 };
                let [first, second, cleanup] = &mut self.filters[channel];
                let band = second.next(first.next(dry, coefficient), coefficient);
                let added = cleanup.next(shape(band, drive), coefficient);
                *sample = dry + added * amount;
            }
        }
        self.quiet.note(heard_nothing, buffer, channels);
    }

    fn reset(&mut self) {
        self.quiet.wake();
        self.filters = Default::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(hz: f32, amount: f32) -> Vec<f32> {
        let mut fx = ExciterEffect::new(48_000.0);
        fx.set_param(param::FREQUENCY, 2_000.0);
        fx.set_param(param::DRIVE_DB, 24.0);
        fx.set_param(param::AMOUNT, amount);
        let mut buffer: Vec<f32> = (0..48_000)
            .map(|i| (i as f32 * std::f32::consts::TAU * hz / 48_000.0).sin() * 0.5)
            .collect();
        fx.process(&mut buffer, 1);
        buffer.split_off(24_000)
    }

    fn level(samples: &[f32], hz: f64) -> f64 {
        let w = std::f64::consts::TAU * hz / 48_000.0;
        let (mut re, mut im) = (0.0_f64, 0.0_f64);
        for (i, &x) in samples.iter().enumerate() {
            re += f64::from(x) * (w * i as f64).cos();
            im += f64::from(x) * (w * i as f64).sin();
        }
        2.0 * (re * re + im * im).sqrt() / samples.len() as f64
    }

    #[test]
    fn amount_zero_is_identity() {
        let output = run(5_000.0, 0.0);
        assert!((level(&output, 5_000.0) - 0.5).abs() < 1e-4);
        assert!(level(&output, 10_000.0) < 1e-5);
    }

    #[test]
    fn adds_harmonics_above_the_split_and_leaves_the_bass_alone() {
        let high = run(4_000.0, 1.0);
        assert!(level(&high, 8_000.0) > 0.005, "{}", level(&high, 8_000.0));
        let low = run(100.0, 1.0);
        assert!(level(&low, 200.0) < 0.001, "{}", level(&low, 200.0));
        assert!((level(&low, 100.0) - 0.5).abs() < 0.01);
    }
}
