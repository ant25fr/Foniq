//! Maximizer: brings a mix up to loudness in one gesture. Lowering the
//! Threshold raises everything under a lookahead true-peak limiter, which
//! holds the Ceiling; Density lifts what stays under the threshold, and Gain
//! Match plays the result at the level it came in, to judge the sound apart
//! from its loudness.
//!
//! The limiting is [`crate::limiter`]'s. Density is an upward compressor
//! ahead of it: half of the distance below the threshold is made up, scaled
//! by the setting, up to [`BOOST_MAX_DB`], and fading out towards the noise
//! floor. It hears [`LOOKAHEAD_MS`] ahead, so its gain has come down by the
//! time a peak arrives; the gain moves too slowly to fold the spectrum.
//!
//! Channels past the second are taken two by two, each pair with a gain and a
//! limiter of its own, so all leave at the same time under the ceiling.

use vibez_core::effect::{DynamicsMeter, EffectType, ParamDescriptor};

use crate::delay::ramp::ScalarRamp;
use crate::effect::AudioEffect;
use crate::limiter::{self, LimiterEffect};
use crate::oversampled::RAMP_FRAMES;
use crate::quiet::Quiet;

pub mod param {
    pub const THRESHOLD_DB: usize = 0;
    pub const CEILING_DB: usize = 1;
    /// Milliseconds; below the limiter's Auto bound the release follows the
    /// material.
    pub const RELEASE_MS: usize = 2;
    pub const DENSITY: usize = 3;
    /// The limiter's style.
    pub const CHARACTER: usize = 4;
    pub const STEREO_LINK: usize = 5;
    pub const TRUE_PEAK: usize = 6;
    pub const GAIN_MATCH: usize = 7;
    pub const COUNT: usize = 8;
}

const fn descriptor(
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

pub static MAXIMIZER_PARAMS: &[ParamDescriptor] = &[
    descriptor("Threshold", -24.0, 0.0, -6.0, "dB"),
    descriptor("Ceiling", -12.0, 0.0, -0.3, "dB"),
    descriptor("Release", 0.0, 500.0, 0.0, "ms"),
    descriptor("Density", 0.0, 1.0, 0.0, ""),
    descriptor("Character", 0.0, 2.0, 0.0, ""),
    descriptor("Stereo Link", 0.0, 1.0, 1.0, ""),
    descriptor("True Peak", 0.0, 1.0, 1.0, ""),
    descriptor("Gain Match", 0.0, 1.0, 0.0, ""),
];

/// The most Density adds to a quiet passage.
pub const BOOST_MAX_DB: f32 = 12.0;
/// Below the first level nothing is lifted; the lift is whole from the second.
const FLOOR_DB: (f32, f32) = (-60.0, -48.0);
/// How far ahead Density hears.
pub const LOOKAHEAD_MS: f32 = 5.0;
/// Quick enough to arrive within the lookahead.
const ATTACK_MS: f32 = LOOKAHEAD_MS / 4.0;
const RELEASE_MS: f32 = 150.0;
/// The most pairs of channels the device carries.
const PAIRS: usize = 4;
/// Frames of an extra pair handled at a time.
const CHUNK: usize = 256;

/// The gain Density gives a signal following `level_db`, under a threshold.
pub fn boost_db(level_db: f32, threshold_db: f32, density: f32) -> f32 {
    let below = (threshold_db - level_db).max(0.0);
    let fade = ((level_db - FLOOR_DB.0) / (FLOOR_DB.1 - FLOOR_DB.0)).clamp(0.0, 1.0);
    (density * below * 0.5).min(BOOST_MAX_DB) * fade
}

fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// The delay Density's gain is applied after, and the highest level between
/// what leaves it and what has just come in.
struct Lookahead {
    frames: Vec<[f32; 2]>,
    at: usize,
    /// The levels still able to be the highest, oldest and largest first.
    peaks: std::collections::VecDeque<(u64, f32)>,
    heard: u64,
}

impl Lookahead {
    fn new(length: usize) -> Self {
        Self {
            frames: vec![[0.0; 2]; length],
            at: 0,
            peaks: std::collections::VecDeque::with_capacity(length + 2),
            heard: 0,
        }
    }

    /// Takes a frame and its level; gives the frame that leaves and the
    /// highest level from it to the newest.
    fn push(&mut self, frame: [f32; 2], peak: f32) -> ([f32; 2], f32) {
        while self.peaks.back().is_some_and(|&(_, level)| level <= peak) {
            self.peaks.pop_back();
        }
        self.peaks.push_back((self.heard, peak));
        let length = self.frames.len() as u64;
        while self
            .peaks
            .front()
            .is_some_and(|&(when, _)| when + length < self.heard)
        {
            self.peaks.pop_front();
        }
        self.heard += 1;
        let out = std::mem::replace(&mut self.frames[self.at], frame);
        self.at = (self.at + 1) % self.frames.len();
        (out, self.peaks.front().map_or(peak, |&(_, level)| level))
    }

    fn reset(&mut self) {
        self.frames.fill([0.0; 2]);
        self.at = 0;
        self.peaks.clear();
        self.heard = 0;
    }
}

/// Everything one pair of channels goes through.
struct Pair {
    limiter: LimiterEffect,
    lookahead: Lookahead,
    envelope: f32,
    threshold: ScalarRamp,
    density: ScalarRamp,
    matched: ScalarRamp,
}

impl Pair {
    /// Processes one or two interleaved channels.
    fn process(&mut self, buffer: &mut [f32], channels: usize, attack: f32, release: f32) {
        for frame in buffer.chunks_exact_mut(channels) {
            let threshold = self.threshold.next_frame();
            let density = self.density.next_frame();
            let peak = frame
                .iter()
                .filter(|sample| sample.is_finite())
                .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
            let given = [frame[0], frame.get(1).copied().unwrap_or(0.0)];
            let (leaving, ahead) = self.lookahead.push(given, peak);
            let coefficient = if ahead > self.envelope {
                attack
            } else {
                release
            };
            self.envelope = ahead + (self.envelope - ahead) * coefficient;
            let gain = if density > 0.0 {
                let level = 20.0 * self.envelope.max(1e-6).log10();
                db_to_gain(boost_db(level, threshold, density))
            } else {
                1.0
            };
            for (sample, leaving) in frame.iter_mut().zip(leaving) {
                *sample = leaving * gain;
            }
        }
        self.limiter.process(buffer, channels);
        for frame in buffer.chunks_exact_mut(channels) {
            let gain = self.matched.next_frame();
            if gain != 1.0 {
                for sample in frame {
                    *sample *= gain;
                }
            }
        }
    }
}

pub struct MaximizerEffect {
    params: [f32; param::COUNT],
    pairs: Vec<Pair>,
    attack: f32,
    release: f32,
    sample_rate: f32,
    quiet: Quiet,
}

impl MaximizerEffect {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 2.0 {
            sample_rate
        } else {
            48_000.0
        };
        let coefficient = |ms: f32| (-1.0 / (ms * 0.001 * sample_rate)).exp();
        let params: [f32; param::COUNT] =
            std::array::from_fn(|index| MAXIMIZER_PARAMS[index].default);
        let length = ((LOOKAHEAD_MS * 0.001 * sample_rate).round() as usize).max(1);
        let pair = || Pair {
            limiter: LimiterEffect::new(sample_rate),
            lookahead: Lookahead::new(length),
            envelope: 0.0,
            threshold: ScalarRamp::new(params[param::THRESHOLD_DB]),
            density: ScalarRamp::new(params[param::DENSITY]),
            matched: ScalarRamp::new(1.0),
        };
        let mut maximizer = Self {
            params,
            pairs: (0..PAIRS).map(|_| pair()).collect(),
            attack: coefficient(ATTACK_MS),
            release: coefficient(RELEASE_MS),
            sample_rate,
            quiet: Quiet::default(),
        };
        for (index, value) in params.iter().enumerate() {
            maximizer.forward(index, *value, true);
        }
        maximizer
    }

    /// Hands the limiters their share of a setting.
    fn forward(&mut self, index: usize, value: f32, automated: bool) {
        use limiter::param as of;
        let (target, value) = match index {
            param::THRESHOLD_DB => (of::INPUT_DB, -value),
            param::CEILING_DB => (of::CEILING_DB, value),
            param::RELEASE_MS => (of::RELEASE_MS, value),
            param::CHARACTER => (of::STYLE, value),
            param::STEREO_LINK => (of::STEREO_LINK, value),
            param::TRUE_PEAK => (of::TRUE_PEAK, value),
            _ => return,
        };
        for pair in &mut self.pairs {
            if automated {
                pair.limiter.set_automated_param(target, value);
            } else {
                pair.limiter.set_param(target, value);
            }
        }
    }

    /// What Gain Match plays the output at.
    fn match_gain(&self) -> f32 {
        if self.params[param::GAIN_MATCH] >= 0.5 {
            db_to_gain(self.params[param::THRESHOLD_DB])
        } else {
            1.0
        }
    }

    fn edit(&mut self, index: usize, value: f32, automated: bool) -> bool {
        let Some(descriptor) = MAXIMIZER_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let value = match index {
            param::TRUE_PEAK | param::GAIN_MATCH => f32::from(value >= 0.5),
            param::CHARACTER => value.round(),
            _ => value,
        }
        .clamp(descriptor.min, descriptor.max);
        if self.params[index] != value {
            self.quiet.wake();
        }
        self.params[index] = value;
        let frames = RAMP_FRAMES as usize;
        let matched = self.match_gain();
        for pair in &mut self.pairs {
            match index {
                param::THRESHOLD_DB => pair.threshold.edit(value, automated, frames),
                param::DENSITY => pair.density.edit(value, automated, frames),
                _ => {}
            }
            if matches!(index, param::THRESHOLD_DB | param::GAIN_MATCH) {
                pair.matched.edit(matched, automated, frames);
            }
        }
        self.forward(index, value, automated);
        true
    }
}

impl AudioEffect for MaximizerEffect {
    fn supports_level_meter(&self) -> bool {
        true
    }

    fn take_dynamics_meter(&mut self) -> Option<DynamicsMeter> {
        self.pairs[0].limiter.take_dynamics_meter()
    }

    fn activation_sample_rate(&self) -> Option<u32> {
        self.pairs[0].limiter.activation_sample_rate()
    }

    fn latency_samples(&self) -> u32 {
        let pair = &self.pairs[0];
        pair.limiter.latency_samples() + pair.lookahead.frames.len() as u32
    }

    fn effect_type(&self) -> EffectType {
        EffectType::Maximizer
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        MAXIMIZER_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        self.edit(index, value, false)
    }

    fn set_automated_param(&mut self, index: usize, value: f32) -> bool {
        self.edit(index, value, true)
    }

    fn get_param(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    fn process(&mut self, buffer: &mut [f32], channels: usize) {
        if channels == 0 {
            return;
        }
        // The limiter's rest covers Density's follower, which is quicker.
        let heard_nothing = Quiet::silence(buffer);
        let hold = self.pairs[0].limiter.rest_seconds();
        if self.quiet.rests(heard_nothing, hold, self.sample_rate) {
            return;
        }
        let (attack, release) = (self.attack, self.release);
        if channels <= 2 {
            self.pairs[0].process(buffer, channels, attack, release);
        } else {
            let frames = buffer.len() / channels;
            for (index, pair) in self.pairs.iter_mut().enumerate() {
                let first = index * 2;
                if first >= channels {
                    break;
                }
                // A channel left over goes alone.
                let width = (channels - first).min(2);
                let mut taken = [0.0f32; CHUNK * 2];
                for start in (0..frames).step_by(CHUNK) {
                    let count = CHUNK.min(frames - start);
                    let part = &mut buffer[start * channels..(start + count) * channels];
                    let run = &mut taken[..count * width];
                    for (own, all) in run.chunks_exact_mut(width).zip(part.chunks_exact(channels)) {
                        own.copy_from_slice(&all[first..first + width]);
                    }
                    pair.process(run, width, attack, release);
                    for (own, all) in run.chunks_exact(width).zip(part.chunks_exact_mut(channels)) {
                        all[first..first + width].copy_from_slice(own);
                    }
                }
            }
        }
        self.quiet.note(heard_nothing, buffer, channels);
    }

    fn reset(&mut self) {
        self.quiet.wake();
        for pair in &mut self.pairs {
            pair.envelope = 0.0;
            pair.lookahead.reset();
            pair.limiter.reset();
        }
    }
}

#[cfg(test)]
#[path = "maximizer_tests.rs"]
mod tests;
