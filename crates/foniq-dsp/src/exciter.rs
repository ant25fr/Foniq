//! Exciter: saturates only the top of the spectrum and adds the harmonics
//! that makes back onto the untouched signal. The curve runs at twice the
//! rate, so its harmonics do not fold back below the band; the dry signal
//! waits for the halfband's `K1` samples, which the effect reports.

use foniq_core::effect::{EffectType, ParamDescriptor};

use crate::effect::AudioEffect;
use crate::oversampled::{BETA1, K1, T1};
use crate::oversampling::Stage;
use crate::quiet::Quiet;

pub mod param {
    pub const FREQUENCY: usize = 0;
    pub const DRIVE_DB: usize = 1;
    pub const AMOUNT: usize = 2;
    pub const COUNT: usize = 3;
}

/// Four pairs, as the Maximizer; channels past them pass untouched.
/// Far above anything meant to be heard, and far below where a filter overflows.
const LOUDEST: f32 = 1.0e6;
const CHANNELS: usize = 8;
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
    /// One halfband stage for each pair of channels.
    oversampling: [Stage<K1, T1>; CHANNELS / 2],
    /// The dry signal, held as long as the curve's trip takes.
    dry: [[f32; K1]; CHANNELS],
    dry_position: usize,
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
            oversampling: std::array::from_fn(|_| Stage::new(BETA1)),
            dry: [[0.0; K1]; CHANNELS],
            dry_position: 0,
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

    fn latency_samples(&self) -> u32 {
        K1 as u32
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
                // A finite sample near `f32::MAX` overflows the filters for good.
                let input = if sample.is_finite() {
                    sample.clamp(-LOUDEST, LOUDEST)
                } else {
                    0.0
                };
                let [first, second, cleanup] = &mut self.filters[channel];
                let band = second.next(first.next(input, coefficient), coefficient);
                let stage = &mut self.oversampling[channel / 2];
                let up = stage.up(channel % 2, band);
                let shaped = stage.down(channel % 2, up.map(|sample| shape(sample, drive)));
                let added = cleanup.next(shaped, coefficient);
                let held = &mut self.dry[channel][self.dry_position];
                let dry = std::mem::replace(held, input);
                *sample = dry + added * amount;
            }
            // Every channel waits as long, so the frame stays whole.
            self.dry_position = (self.dry_position + 1) % K1;
        }
        self.quiet.note(heard_nothing, buffer, channels);
    }

    fn reset(&mut self) {
        self.quiet.wake();
        self.filters = Default::default();
        self.oversampling.iter_mut().for_each(Stage::reset);
        self.dry = [[0.0; K1]; CHANNELS];
        self.dry_position = 0;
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
    fn a_bright_tone_driven_hard_folds_little_back() {
        // 7 kHz: its harmonics at 28 and 35 kHz would fold to 20 and 13 kHz.
        let output = run(7_000.0, 1.0);
        let folded = level(&output, 20_000.0).max(level(&output, 13_000.0));
        // The same chain with the curve at the host rate, as before.
        let mut filters: [HighPass; 3] = Default::default();
        let coefficient = highpass_coefficient(2_000.0, 48_000.0);
        let naive: Vec<f32> = (0..48_000)
            .map(|i| {
                let dry = (i as f32 * std::f32::consts::TAU * 7_000.0 / 48_000.0).sin() * 0.5;
                let [first, second, cleanup] = &mut filters;
                let band = second.next(first.next(dry, coefficient), coefficient);
                dry + cleanup.next(shape(band, 24.0), coefficient)
            })
            .skip(24_000)
            .collect();
        let naive = level(&naive, 20_000.0).max(level(&naive, 13_000.0));
        assert!(
            folded < naive / 4.0,
            "folded {folded} at the host rate {naive}"
        );
    }

    #[test]
    fn the_dry_signal_waits_for_the_reported_latency() {
        let mut fx = ExciterEffect::new(48_000.0);
        fx.set_param(param::AMOUNT, 0.0);
        let mut buffer = vec![0.0; 64];
        buffer[0] = 1.0;
        fx.process(&mut buffer, 1);
        let latency = fx.latency_samples() as usize;
        assert_eq!(buffer[latency], 1.0);
        assert!(buffer
            .iter()
            .enumerate()
            .all(|(i, s)| i == latency || *s == 0.0));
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
