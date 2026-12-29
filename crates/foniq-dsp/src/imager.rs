//! Imager: a four-band stereo imager. The signal is split into four bands by
//! Linkwitz-Riley (24 dB per octave) crossovers, the side of each band is
//! scaled by that band's Width (1 leaves it, 0 collapses it to mono, above 1
//! exaggerates it), and the bands are summed back.
//!
//! The split is a tree: the middle crossover cuts the signal in two, and each
//! half is cut again at its own crossover. Every half also runs through an
//! all-pass of the other half's crossover, so that both arrive through the
//! same phase response and the sum of the bands, at Width 1, is flat.
//!
//! Each band's spectrum after its Width is measured on the way, for the
//! card's scopes.

use foniq_core::effect::{BandSpectraMeter, EffectType, ParamDescriptor, BAND_SPECTRUM_BANDS};

use crate::band_analysis::BandAnalysis;
use crate::butterworth_filter::ButterworthFilter;
use crate::effect::AudioEffect;
use crate::glide::Sweep;
use crate::quiet::Quiet;

pub mod param {
    pub const XOVER_1: usize = 0;
    pub const XOVER_2: usize = 1;
    pub const XOVER_3: usize = 2;
    pub const WIDTH_LOW: usize = 3;
    pub const WIDTH_LOW_MID: usize = 4;
    pub const WIDTH_HIGH_MID: usize = 5;
    pub const WIDTH_HIGH: usize = 6;
    /// The one band heard, from 1 for the lowest; 0 hears them all.
    pub const SOLO: usize = 7;
    pub const COUNT: usize = 8;
}

/// What [`param::SOLO`] reads as.
pub const SOLO_NAMES: [&str; 5] = ["Off", "Low", "Low Mid", "High Mid", "High"];

/// Bands the signal is split into.
pub const BANDS: usize = BAND_SPECTRUM_BANDS;

/// The width parameter of each band, lowest first.
pub const WIDTH_PARAMS: [usize; BANDS] = [
    param::WIDTH_LOW,
    param::WIDTH_LOW_MID,
    param::WIDTH_HIGH_MID,
    param::WIDTH_HIGH,
];

const fn knob(
    name: &'static str,
    min: f32,
    max: f32,
    default: f32,
    unit: &'static str,
) -> ParamDescriptor {
    ParamDescriptor {
        name,
        min,
        max,
        default,
        unit,
    }
}

pub static IMAGER_PARAMS: &[ParamDescriptor] = &[
    knob("Xover 1", 40.0, 1_000.0, 150.0, "Hz"),
    knob("Xover 2", 150.0, 6_000.0, 1_200.0, "Hz"),
    knob("Xover 3", 1_500.0, 16_000.0, 6_000.0, "Hz"),
    knob("Low Width", 0.0, 2.0, 1.0, ""),
    knob("Low-Mid Width", 0.0, 2.0, 1.0, ""),
    knob("High-Mid Width", 0.0, 2.0, 1.0, ""),
    knob("High Width", 0.0, 2.0, 1.0, ""),
    knob("Solo", 0.0, 4.0, 0.0, ""),
];

/// The crossovers are kept at least this far apart, as a ratio.
const MIN_SPACING: f32 = 1.2;
/// Time the widths take to follow a change, so that moving one does not click.
const WIDTH_SMOOTHING_MS: f32 = 8.0;
/// Silence after which the crossover filters have died away.
const REST_SECONDS: f32 = 2.0;

/// The crossover frequencies in effect, in order and apart, whatever the
/// parameters say.
pub fn crossovers(params: &[f32], sample_rate: f32) -> [f32; 3] {
    let at = |index: usize| {
        params
            .get(index)
            .copied()
            .filter(|value| value.is_finite())
            .unwrap_or(IMAGER_PARAMS[index].default)
    };
    let ceiling = sample_rate * 0.45;
    let first = at(param::XOVER_1).min(ceiling);
    let second = at(param::XOVER_2).max(first * MIN_SPACING).min(ceiling);
    let third = at(param::XOVER_3).max(second * MIN_SPACING).min(ceiling);
    [first, second, third]
}

/// A fourth-order Linkwitz-Riley split: two Butterworth sections in series
/// per side.
#[derive(Clone, Copy)]
struct Split {
    low: [ButterworthFilter; 2],
    high: [ButterworthFilter; 2],
}

impl Split {
    const EMPTY: Self = Self {
        low: [ButterworthFilter::EMPTY; 2],
        high: [ButterworthFilter::EMPTY; 2],
    };

    fn configure(&mut self, rate: f32, frequency: f32) {
        for filter in &mut self.low {
            filter.configure(rate, frequency, false);
        }
        for filter in &mut self.high {
            filter.configure(rate, frequency, true);
        }
    }

    /// The part of `input` under the crossover and the part over it.
    fn split(&mut self, input: f32, channel: usize) -> (f32, f32) {
        let low = self.low[0].process(input, channel);
        let low = self.low[1].process(low, channel);
        let high = self.high[0].process(input, channel);
        let high = self.high[1].process(high, channel);
        (low, high)
    }

    /// The input through the all-pass the two parts add up to.
    fn all_pass(&mut self, input: f32, channel: usize) -> f32 {
        let (low, high) = self.split(input, channel);
        low + high
    }

    fn reset(&mut self) {
        for filter in self.low.iter_mut().chain(&mut self.high) {
            filter.reset();
        }
    }
}

pub struct ImagerEffect {
    params: [f32; param::COUNT],
    sample_rate: f32,
    /// The split at the middle crossover, then the one of each half.
    middle: Split,
    lower: Split,
    upper: Split,
    /// Each half through the other's all-pass.
    lower_phase: Split,
    upper_phase: Split,
    /// The width of each band as heard, following the parameters.
    widths: [f32; BANDS],
    /// How much of each band is heard, following Solo.
    levels: [f32; BANDS],
    width_coefficient: f32,
    /// The three crossovers as they are tuned, sweeping to their knobs.
    sweeps: [Sweep; 3],
    tuned: [f32; 3],
    analysis: BandAnalysis,
    quiet: Quiet,
}

impl ImagerEffect {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            sample_rate
        } else {
            48_000.0
        };
        let params = std::array::from_fn(|index| IMAGER_PARAMS[index].default);
        let mut effect = Self {
            params,
            sample_rate,
            middle: Split::EMPTY,
            lower: Split::EMPTY,
            upper: Split::EMPTY,
            lower_phase: Split::EMPTY,
            upper_phase: Split::EMPTY,
            widths: WIDTH_PARAMS.map(|index| params[index]),
            levels: [1.0; BANDS],
            width_coefficient: 1.0 - (-1.0 / (WIDTH_SMOOTHING_MS * 0.001 * sample_rate)).exp(),
            sweeps: std::array::from_fn(|_| Sweep::new(sample_rate)),
            tuned: crossovers(&params, sample_rate),
            analysis: BandAnalysis::new(sample_rate, BANDS),
            quiet: Quiet::default(),
        };
        effect.configure_crossovers();
        effect
    }

    /// One frame of the crossovers toward their knobs.
    fn follow_crossovers(&mut self) {
        let targets = crossovers(&self.params, self.sample_rate);
        let mut moved = false;
        for ((sweep, tuned), target) in self.sweeps.iter_mut().zip(&mut self.tuned).zip(targets) {
            if let Some(hz) = sweep.frame(target) {
                moved |= hz != *tuned;
                *tuned = hz;
            }
        }
        if moved {
            self.configure_crossovers();
        }
    }

    fn configure_crossovers(&mut self) {
        let [first, second, third] = self.tuned;
        let rate = self.sample_rate;
        self.middle.configure(rate, second);
        self.lower.configure(rate, first);
        self.upper.configure(rate, third);
        // The lower half is given the upper half's phase, and the reverse.
        self.lower_phase.configure(rate, third);
        self.upper_phase.configure(rate, first);
    }

    /// One channel's sample through the split: its four bands.
    fn bands(&mut self, input: f32, channel: usize) -> [f32; BANDS] {
        let (low_half, high_half) = self.middle.split(input, channel);
        let low_half = self.lower_phase.all_pass(low_half, channel);
        let high_half = self.upper_phase.all_pass(high_half, channel);
        let (low, low_mid) = self.lower.split(low_half, channel);
        let (high_mid, high) = self.upper.split(high_half, channel);
        [low, low_mid, high_mid, high]
    }

    fn solo_level(&self, band: usize) -> f32 {
        let solo = self.params[param::SOLO].round() as usize;
        f32::from(u8::from(solo == 0 || solo == band + 1))
    }

    /// Takes the widths and the soloed band at once, with no glide.
    fn snap(&mut self) {
        self.widths = WIDTH_PARAMS.map(|index| self.params[index]);
        self.levels = std::array::from_fn(|band| self.solo_level(band));
        self.sweeps.iter_mut().for_each(Sweep::reset);
        self.tuned = crossovers(&self.params, self.sample_rate);
        self.configure_crossovers();
    }

    fn follow_widths(&mut self) {
        for (shown, index) in self.widths.iter_mut().zip(WIDTH_PARAMS) {
            *shown += (self.params[index] - *shown) * self.width_coefficient;
        }
        for band in 0..BANDS {
            let target = self.solo_level(band);
            self.levels[band] += (target - self.levels[band]) * self.width_coefficient;
        }
    }
}

impl AudioEffect for ImagerEffect {
    fn supports_level_meter(&self) -> bool {
        true
    }

    fn take_band_spectra(&mut self) -> Option<BandSpectraMeter> {
        Some(self.analysis.meter())
    }

    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate as u32)
    }

    fn effect_type(&self) -> EffectType {
        EffectType::Imager
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        IMAGER_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = IMAGER_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let value = value.clamp(descriptor.min, descriptor.max);
        if self.params[index] == value {
            return true;
        }
        self.quiet.wake();
        self.params[index] = value;
        true
    }

    fn get_param(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    fn settle(&mut self) {
        self.snap();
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
            self.analysis.clear();
            return;
        }
        for frame in buffer.chunks_exact_mut(channels) {
            self.follow_widths();
            self.follow_crossovers();
            // A stray NaN or infinity would stay in the filters for good.
            let finite = |sample: f32| if sample.is_finite() { sample } else { 0.0 };
            let left = self.bands(finite(frame[0]), 0);
            // Mono has no side to widen, but its bands still take their levels.
            let right = if channels >= 2 {
                self.bands(finite(frame[1]), 1)
            } else {
                left
            };
            let mut out = [0.0_f32; 2];
            let mut heard = [[0.0_f32; 2]; BANDS];
            for band in 0..BANDS {
                let mid = (left[band] + right[band]) * 0.5;
                let side = (left[band] - right[band]) * 0.5 * self.widths[band];
                heard[band] = [mid + side, mid - side];
                out[0] += heard[band][0] * self.levels[band];
                out[1] += heard[band][1] * self.levels[band];
            }
            self.analysis.push(&heard);
            for (sample, value) in frame.iter_mut().zip(out) {
                *sample = if value.is_finite() { value } else { 0.0 };
            }
        }
        self.quiet.note(heard_nothing, buffer, channels);
    }

    fn reset(&mut self) {
        self.quiet.wake();
        for split in [
            &mut self.middle,
            &mut self.lower,
            &mut self.upper,
            &mut self.lower_phase,
            &mut self.upper_phase,
        ] {
            split.reset();
        }
        self.snap();
        self.analysis.clear();
    }
}

#[cfg(test)]
#[path = "imager_tests.rs"]
mod tests;
