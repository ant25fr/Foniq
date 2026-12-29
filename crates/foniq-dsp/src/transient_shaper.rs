//! Transient Shaper: a hit's attack and its sustain made louder or quieter
//! apart, as Cubase's EnvelopeShaper does. A fast and a slow follower of
//! the level part the two: while the fast one leads, the sound is starting;
//! while the slow one does, it is dying away.
//!
//! The detector listens to the sound as it comes in and the gain is laid on
//! the sound a millisecond later (the lookahead, reported as latency), so
//! the lifted attack is already in place when the hit itself arrives.

use crate::glide::Glide;
use foniq_core::effect::{EffectType, ParamDescriptor};

use crate::effect::AudioEffect;
use crate::quiet::Quiet;

pub mod param {
    pub const ATTACK: usize = 0;
    pub const LENGTH: usize = 1;
    pub const SUSTAIN: usize = 2;
    pub const OUTPUT: usize = 3;
    pub const MIX: usize = 4;
    pub const COUNT: usize = 5;
}

pub static TRANSIENT_SHAPER_PARAMS: &[ParamDescriptor] = &[
    ParamDescriptor {
        name: "Attack",
        min: -24.0,
        max: 24.0,
        default: 0.0,
        unit: "dB",
    },
    ParamDescriptor {
        name: "Length",
        min: 5.0,
        max: 200.0,
        default: 30.0,
        unit: "ms",
    },
    ParamDescriptor {
        name: "Sustain",
        min: -24.0,
        max: 24.0,
        default: 0.0,
        unit: "dB",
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

fn value(params: &[f32], index: usize) -> f32 {
    params
        .get(index)
        .copied()
        .filter(|v| v.is_finite())
        .unwrap_or(TRANSIENT_SHAPER_PARAMS[index].default)
}

/// The two level followers and the gain they set.
#[derive(Debug, Clone, Copy, Default)]
struct Detector {
    fast: f32,
    slow: f32,
}

impl Detector {
    /// The gain in dB for the next level heard.
    fn gain_db(&mut self, level: f32, params: &[f32], rate: f32) -> f32 {
        let length = value(params, param::LENGTH) / 1_000.0;
        let coefficient = |seconds: f32| 1.0 - (-1.0 / (seconds.max(1e-5) * rate)).exp();
        let fast_ease = if level > self.fast {
            coefficient(0.000_5)
        } else {
            coefficient(length)
        };
        let slow_ease = if level > self.slow {
            coefficient(length)
        } else {
            coefficient(length * 4.0)
        };
        self.fast += (level - self.fast) * fast_ease;
        self.slow += (level - self.slow) * slow_ease;
        let attack = ((self.fast - self.slow) / self.fast.max(1e-9)).clamp(0.0, 1.0);
        let sustain = ((self.slow - self.fast) / self.slow.max(1e-9)).clamp(0.0, 1.0);
        value(params, param::ATTACK) * attack + value(params, param::SUSTAIN) * sustain
    }
}

/// A drum hit's level and the gain the device gives it, `frames` long at
/// `rate`: the hit starts after a tenth of the span and dies away over 80
/// ms. For the plot.
pub fn shaped_hit(params: &[f32], rate: f32, frames: usize) -> Vec<(f32, f32)> {
    let mut detector = Detector::default();
    let start = frames / 10;
    (0..frames)
        .map(|frame| {
            let level = if frame < start {
                0.0
            } else {
                (-((frame - start) as f32 / rate) / 0.08).exp()
            };
            (level, detector.gain_db(level, params, rate))
        })
        .collect()
}

/// How far ahead of the sound the detector listens, in seconds.
const LOOKAHEAD_SECONDS: f32 = 0.001;
/// Channels that are delayed by the lookahead; any beyond them are shaped
/// without it (the device is meant for stereo, like its plot).
const DELAYED_CHANNELS: usize = 8;

pub struct TransientShaperEffect {
    params: [f32; param::COUNT],
    rate: f32,
    detector: Detector,
    quiet: Quiet,
    /// Output, Attack and Sustain as they glide to their knobs.
    knobs: Glide<3>,
    /// The last `lookahead` frames heard, `DELAYED_CHANNELS` values a frame.
    delayed: Box<[f32]>,
    lookahead: usize,
    position: usize,
}

impl TransientShaperEffect {
    pub fn new(sample_rate: f32) -> Self {
        let rate = if sample_rate.is_finite() && sample_rate >= 1_000.0 {
            sample_rate
        } else {
            48_000.0
        };
        let lookahead = ((rate * LOOKAHEAD_SECONDS).round() as usize).clamp(1, 512);
        Self {
            params: std::array::from_fn(|index| TRANSIENT_SHAPER_PARAMS[index].default),
            rate,
            detector: Detector::default(),
            quiet: Quiet::default(),
            knobs: Glide::new(rate),
            delayed: vec![0.0; lookahead * DELAYED_CHANNELS].into_boxed_slice(),
            lookahead,
            position: 0,
        }
    }
}

impl AudioEffect for TransientShaperEffect {
    fn supports_level_meter(&self) -> bool {
        true
    }

    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.rate as u32)
    }

    fn latency_samples(&self) -> u32 {
        self.lookahead as u32
    }

    fn effect_type(&self) -> EffectType {
        EffectType::TransientShaper
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        TRANSIENT_SHAPER_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = TRANSIENT_SHAPER_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        self.params[index] = value.clamp(descriptor.min, descriptor.max);
        self.quiet.wake();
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
        let hold = 4.0 * self.params[param::LENGTH] / 1_000.0 + 0.1;
        if self.quiet.rests(heard_nothing, hold, self.rate) {
            self.knobs.reset();
            return;
        }
        let mix = self.params[param::MIX];
        let output = 10f32.powf(self.params[param::OUTPUT] / 20.0);
        let mut params = self.params;
        let targets = [output, params[param::ATTACK], params[param::SUSTAIN]];
        for frame in buffer.chunks_exact_mut(channels) {
            let mut level = 0.0f32;
            for sample in frame.iter_mut() {
                if !sample.is_finite() {
                    *sample = 0.0;
                }
                level = level.max(sample.abs().min(1.0e6));
            }
            let [output, attack, sustain] = self.knobs.frame(targets);
            params[param::ATTACK] = attack;
            params[param::SUSTAIN] = sustain;
            let gain_db = self.detector.gain_db(level, &params, self.rate);
            let gain = (mix * 10f32.powf(gain_db / 20.0) + 1.0 - mix) * output;
            // The gain of the sound coming in goes on the sound that came in
            // a lookahead ago.
            let slot = self.position * DELAYED_CHANNELS;
            for (channel, sample) in frame.iter_mut().enumerate() {
                let heard = if channel < DELAYED_CHANNELS {
                    std::mem::replace(&mut self.delayed[slot + channel], *sample)
                } else {
                    *sample
                };
                let value = heard * gain;
                *sample = if value.is_finite() { value } else { 0.0 };
            }
            self.position = (self.position + 1) % self.lookahead;
        }
        self.quiet.note(heard_nothing, buffer, channels);
    }

    fn reset(&mut self) {
        self.detector = Detector::default();
        self.delayed.fill(0.0);
        self.position = 0;
        self.knobs.reset();
        self.quiet.wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(attack: f32, sustain: f32) -> Vec<f32> {
        let mut params: Vec<f32> = TRANSIENT_SHAPER_PARAMS.iter().map(|d| d.default).collect();
        params[param::ATTACK] = attack;
        params[param::SUSTAIN] = sustain;
        params
    }

    #[test]
    fn attack_lifts_the_start_and_sustain_the_tail_of_a_hit() {
        let hit = shaped_hit(&params(12.0, -12.0), 8_000.0, 4_000);
        let start = 400;
        let at_onset = hit[start + 40].1;
        assert!(at_onset > 6.0, "{at_onset}");
        let in_tail = hit[start + 1_600].1;
        assert!(in_tail < -3.0, "{in_tail}");
    }

    #[test]
    fn a_steady_tone_passes_untouched() {
        let mut shaper = TransientShaperEffect::new(8_000.0);
        shaper.set_param(param::ATTACK, 24.0);
        shaper.set_param(param::SUSTAIN, -24.0);
        let mut buffer = vec![0.25f32; 2 * 16_000];
        shaper.process(&mut buffer, 2);
        assert!(
            (buffer[2 * 15_000] - 0.25).abs() < 1e-3,
            "{}",
            buffer[2 * 15_000]
        );
        // The first lookahead of frames is the silence the delay starts with.
        assert_eq!(buffer[0], 0.0);
    }

    #[test]
    fn the_device_plays_the_gain_its_plot_draws() {
        let p = params(9.0, 6.0);
        let hit = shaped_hit(&p, 8_000.0, 2_000);
        let mut shaper = TransientShaperEffect::new(8_000.0);
        for (index, value) in p.iter().enumerate() {
            shaper.set_param(index, *value);
        }
        let mut buffer: Vec<f32> = hit.iter().map(|(level, _)| *level).collect();
        shaper.process(&mut buffer, 1);
        // The sound comes out a lookahead late, under the gain the plot draws
        // for the moment it comes out at: the gain leads the sound.
        let late = shaper.latency_samples() as usize;
        for (frame, (level, _)) in hit.iter().enumerate().step_by(50) {
            let gain_db = hit[frame + late].1;
            let want = level * 10f32.powf(gain_db / 20.0);
            assert!((buffer[frame + late] - want).abs() < 1e-4, "{frame}");
        }
    }

    /// A click after silence, mono: the output's peak and where it falls.
    fn click_peak(attack: f32, rate: f32) -> (f32, usize) {
        let mut shaper = TransientShaperEffect::new(rate);
        shaper.set_param(param::ATTACK, attack);
        shaper.set_param(param::SUSTAIN, 0.0);
        let mut buffer = vec![0.0f32; 4_000];
        for sample in &mut buffer[1_000..1_400] {
            *sample = 0.2;
        }
        shaper.process(&mut buffer, 1);
        let at =
            buffer.iter().enumerate().fold(
                (0, 0.0f32),
                |best, (i, v)| if *v > best.1 { (i, *v) } else { best },
            );
        (at.1, at.0)
    }

    #[test]
    fn the_lifted_attack_is_in_place_when_the_hit_arrives() {
        let rate = 48_000.0;
        let (flat, _) = click_peak(0.0, rate);
        let (lifted, at) = click_peak(12.0, rate);
        // The hit is 1 ms late, and its very first frames already carry the
        // gain: no unlifted start before the lift (the old delay-free
        // detector gave the first frame a gain near 0 dB).
        let lookahead = (rate * LOOKAHEAD_SECONDS).round() as usize;
        assert!(lifted > flat * 1.5, "{lifted} against {flat}");
        assert!(at >= 1_000 + lookahead, "{at}");
        let mut shaper = TransientShaperEffect::new(rate);
        shaper.set_param(param::ATTACK, 12.0);
        let mut buffer = vec![0.0f32; 4_000];
        for sample in &mut buffer[1_000..1_400] {
            *sample = 0.2;
        }
        shaper.process(&mut buffer, 1);
        let first = buffer[1_000 + lookahead];
        assert!(first > 0.2 * 1.5, "the first frame of the hit: {first}");
    }

    #[test]
    fn the_latency_is_a_millisecond_and_a_reset_forgets_the_delay() {
        for rate in [44_100.0f32, 48_000.0, 96_000.0] {
            let shaper = TransientShaperEffect::new(rate);
            assert_eq!(
                shaper.latency_samples(),
                (rate * LOOKAHEAD_SECONDS).round() as u32
            );
        }
        let mut shaper = TransientShaperEffect::new(48_000.0);
        let mut buffer = vec![0.5f32; 100];
        shaper.process(&mut buffer, 1);
        shaper.reset();
        let mut silence = vec![0.0f32; 100];
        shaper.process(&mut silence, 1);
        assert!(silence.iter().all(|v| *v == 0.0));
    }

    #[test]
    fn many_channels_and_hostile_input_stay_finite() {
        let mut shaper = TransientShaperEffect::new(48_000.0);
        shaper.set_param(param::ATTACK, 24.0);
        let mut buffer: Vec<f32> = (0..12 * 500)
            .map(|i| match i % 7 {
                0 => f32::NAN,
                1 => f32::INFINITY,
                _ => 0.3,
            })
            .collect();
        shaper.process(&mut buffer, 12);
        assert!(buffer.iter().all(|v| v.is_finite()));
    }
}
