//! Spyglass: an analyser that leaves the signal as it is and measures it, its
//! loudness and peak, its spectrum in third-octave bands and the balance
//! between its two sides.

use vibez_core::effect::{
    AnalyzerMeter, EffectType, ParamDescriptor, ANALYZER_BANDS, ANALYZER_FLOOR_DB,
};

use crate::effect::AudioEffect;
use crate::loudness::LoudnessMeter;
use crate::quiet::Quiet;

pub mod param {
    /// How fast the spectrum and the balance follow the signal.
    pub const SPEED: usize = 0;
    /// Decibels per octave the displayed spectrum is raised towards the top.
    pub const TILT: usize = 1;
    /// Every change starts the measures again.
    pub const RESET: usize = 2;
    /// How the spectrum is drawn, a choice among [`super::VIEW_NAMES`].
    pub const VIEW: usize = 3;
    pub const COUNT: usize = 4;
}

/// The values of [`param::VIEW`].
pub mod view {
    pub const THIRDS: usize = 0;
    pub const OCTAVES: usize = 1;
    pub const CURVE: usize = 2;
    pub const PEAKS: usize = 3;
    pub const SPECTROGRAM: usize = 4;
}

pub const VIEW_NAMES: [&str; 5] = ["1/3 Octave", "Octave", "Curve", "Peaks", "Spectrogram"];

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

pub static SPYGLASS_PARAMS: &[ParamDescriptor] = &[
    knob("Speed", 0.0, 1.0, 0.5, ""),
    knob("Tilt", 0.0, 6.0, 3.0, "dB/oct"),
    knob("Reset", 0.0, 1.0, 0.0, ""),
    knob("View", 0.0, (VIEW_NAMES.len() - 1) as f32, 0.0, ""),
];

/// The time the readings take to settle, from the slowest speed to the
/// fastest.
const SLOWEST_SECONDS: f32 = 2.0;
const FASTEST_SECONDS: f32 = 0.05;
/// Width of a third of an octave, as a filter's Q, widened because two equal
/// sections in series narrow it.
const BAND_Q: f64 = 4.318 * 0.6436;
/// Bands centred above this share of the sample rate are not measured.
const HIGHEST_CENTRE: f64 = 0.47;
/// Filter memories below this are cleared, so silence costs no more than
/// sound.
const QUIET: f64 = 1e-24;
/// Silence after which the loudness windows hold nothing but silence.
const REST_SECONDS: f32 = 8.0;

/// Centre of third-octave band `index`, in hertz: 20 Hz to 20 kHz, with
/// 1 kHz the eighteenth.
pub fn band_centre(index: usize) -> f64 {
    1_000.0 * 2f64.powf((index as f64 - 17.0) / 3.0)
}

/// One section of a band-pass, unity gain at its centre.
#[derive(Debug, Clone, Copy, Default)]
struct Section {
    state: [f64; 2],
}

#[derive(Debug, Clone, Copy, Default)]
struct Band {
    /// `b0` (and `-b2`), then `a1` and `a2`.
    gain: f64,
    a: [f64; 2],
    sections: [Section; 2],
    power: f64,
}

impl Band {
    fn at(centre: f64, sample_rate: f64) -> Self {
        if centre > sample_rate * HIGHEST_CENTRE {
            return Self::default();
        }
        let omega = std::f64::consts::TAU * centre / sample_rate;
        let alpha = omega.sin() / (2.0 * BAND_Q);
        let a0 = 1.0 + alpha;
        Self {
            gain: alpha / a0,
            a: [-2.0 * omega.cos() / a0, (1.0 - alpha) / a0],
            ..Self::default()
        }
    }

    fn run(&mut self, input: f64, keep: f64) {
        let mut sample = input;
        for section in &mut self.sections {
            let output = self.gain * sample + section.state[0];
            section.state[0] = section.state[1] - self.a[0] * output;
            section.state[1] = -self.gain * sample - self.a[1] * output;
            sample = output;
        }
        let power = sample * sample;
        self.power = power + (self.power - power) * keep;
    }

    fn settle(&mut self) {
        for section in &mut self.sections {
            for value in &mut section.state {
                if value.abs() < QUIET {
                    *value = 0.0;
                }
            }
        }
        if self.power < QUIET {
            self.power = 0.0;
        }
    }
}

/// A sine's level from its mean power, so a full-scale sine reads 0 dB.
fn power_db(power: f64) -> f32 {
    (10.0 * (2.0 * power).max(1e-30).log10() as f32).max(ANALYZER_FLOOR_DB)
}

pub struct SpyglassEffect {
    params: [f32; param::COUNT],
    sample_rate: f32,
    /// Share of a mean kept from one frame to the next.
    keep: f64,
    loudness: LoudnessMeter,
    bands: [Band; ANALYZER_BANDS],
    /// Largest sample since the last reset.
    peak: f32,
    /// Mean powers of the left and right sides, and of their product.
    sides: [f64; 3],
    quiet: Quiet,
}

impl SpyglassEffect {
    pub fn new(sample_rate: f32) -> Self {
        let rate = f64::from(sample_rate.max(1_000.0));
        let mut effect = Self {
            params: std::array::from_fn(|index| SPYGLASS_PARAMS[index].default),
            sample_rate: rate as f32,
            keep: 0.0,
            loudness: LoudnessMeter::new(rate as u32),
            bands: std::array::from_fn(|index| Band::at(band_centre(index), rate)),
            peak: 0.0,
            sides: [0.0; 3],
            quiet: Quiet::default(),
        };
        effect.follow_speed();
        effect
    }

    fn follow_speed(&mut self) {
        let speed = self.params[param::SPEED];
        let seconds = SLOWEST_SECONDS * (FASTEST_SECONDS / SLOWEST_SECONDS).powf(speed);
        self.keep = f64::from((-1.0 / (seconds * self.sample_rate)).exp());
    }

    /// What has been measured up to now.
    pub fn reading(&self) -> AnalyzerMeter {
        let loudness = self.loudness.reading();
        let [left, right, both] = self.sides;
        let sides = (left * right).sqrt();
        let audible = left + right > 1e-12;
        AnalyzerMeter {
            momentary_lufs: loudness.momentary,
            short_term_lufs: loudness.short_term,
            integrated_lufs: loudness.integrated,
            peak_db: (20.0 * self.peak.max(1e-9).log10()).max(ANALYZER_FLOOR_DB),
            balance_db: if audible {
                (10.0 * ((right + 1e-12) / (left + 1e-12)).log10()) as f32
            } else {
                0.0
            },
            // A silent side has nothing to agree or disagree with.
            correlation: if sides > 1e-12 {
                (both / sides).clamp(-1.0, 1.0) as f32
            } else {
                0.0
            },
            bands_db: std::array::from_fn(|index| power_db(self.bands[index].power)),
        }
    }
}

impl AudioEffect for SpyglassEffect {
    fn supports_level_meter(&self) -> bool {
        true
    }

    fn take_analysis(&mut self) -> Option<AnalyzerMeter> {
        Some(self.reading())
    }

    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate as u32)
    }

    fn effect_type(&self) -> EffectType {
        EffectType::Spyglass
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        SPYGLASS_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = SPYGLASS_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let mut value = value.clamp(descriptor.min, descriptor.max);
        if index == param::VIEW {
            value = value.round();
        }
        let changed = self.params[index] != value;
        if changed {
            self.quiet.wake();
        }
        self.params[index] = value;
        match index {
            param::SPEED => self.follow_speed(),
            param::RESET if changed => self.reset(),
            _ => {}
        }
        true
    }

    fn get_param(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    /// Measures `buffer` and leaves it untouched.
    fn process(&mut self, buffer: &mut [f32], channels: usize) {
        if channels == 0 {
            return;
        }
        // Once every reading has fallen to its floor, silence changes none.
        let heard_nothing = Quiet::silence(buffer);
        if self
            .quiet
            .rests(heard_nothing, REST_SECONDS, self.sample_rate)
            && self.sides[0] + self.sides[1] <= 1e-12
            && self
                .bands
                .iter()
                .all(|band| power_db(band.power) <= ANALYZER_FLOOR_DB)
        {
            return;
        }
        self.loudness.process(buffer, channels, true);
        let keep = self.keep;
        let finite = |sample: f32| if sample.is_finite() { sample } else { 0.0 };
        for frame in buffer.chunks_exact(channels) {
            let left = finite(frame[0]);
            let right = frame.get(1).map_or(left, |&sample| finite(sample));
            self.peak = self.peak.max(left.abs()).max(right.abs());
            let (left, right) = (f64::from(left), f64::from(right));
            for (mean, now) in self
                .sides
                .iter_mut()
                .zip([left * left, right * right, left * right])
            {
                *mean = now + (*mean - now) * keep;
            }
            // Each side is half the picture; the sum of both would lose what
            // they hold in opposition, which the correlation reports.
            let middle = (left + right) * 0.5;
            for band in self.bands.iter_mut().filter(|band| band.gain > 0.0) {
                band.run(middle, keep);
            }
        }
        for band in &mut self.bands {
            band.settle();
        }
        self.quiet.note(heard_nothing, buffer, channels);
    }

    fn reset(&mut self) {
        self.quiet.wake();
        self.loudness.reset();
        for band in &mut self.bands {
            band.sections = Default::default();
            band.power = 0.0;
        }
        self.peak = 0.0;
        self.sides = [0.0; 3];
    }
}

#[cfg(test)]
#[path = "spyglass_tests.rs"]
mod tests;
