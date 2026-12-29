//! Microshift: two copies of the signal, one tuned a few cents up on the left
//! and one as far down on the right, for width without an audible sweep.

use crate::glide::Glide;
use foniq_core::effect::{EffectType, ParamDescriptor};

use crate::effect::AudioEffect;
use crate::quiet::Quiet;

pub mod param {
    pub const DETUNE_CENTS: usize = 0;
    pub const DELAY_MS: usize = 1;
    pub const MIX: usize = 2;
    pub const COUNT: usize = 3;
}

/// Silence after which the delay lines hold nothing, longer than they are.
const REST_SECONDS: f32 = 0.5;
/// Span a read head travels before it wraps round.
const WINDOW_SECONDS: f32 = 0.04;
const MAX_DELAY_MS: f32 = 30.0;
const SMOOTHING_SECONDS: f32 = 0.05;
/// One voice for each channel a track carries; channels past them pass
/// untouched.
const VOICES: usize = 32;

pub static MICROSHIFT_PARAMS: &[ParamDescriptor] = &[
    ParamDescriptor {
        name: "Detune",
        min: 0.0,
        max: 50.0,
        default: 9.0,
        unit: "ct",
    },
    ParamDescriptor {
        name: "Delay",
        min: 0.0,
        max: MAX_DELAY_MS,
        default: 12.0,
        unit: "ms",
    },
    ParamDescriptor {
        name: "Mix",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        unit: "",
    },
];

struct Voice {
    line: Vec<f32>,
    /// Where the head is across the window, from 0 to 1; kept finely so it
    /// does not stray however long it runs.
    position: f64,
}

pub struct MicroshiftEffect {
    params: [f32; param::COUNT],
    delay_ms: f32,
    /// Mix as it glides to its knob.
    mix: Glide<1>,
    voices: [Voice; VOICES],
    write: usize,
    /// False until a sample has been heard: settings made before then apply
    /// at once.
    started: bool,
    sample_rate: f32,
    quiet: Quiet,
}

impl MicroshiftEffect {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 1.0 {
            sample_rate
        } else {
            48_000.0
        };
        let length = ((WINDOW_SECONDS + MAX_DELAY_MS * 0.001) * sample_rate).ceil() as usize + 4;
        let params: [f32; param::COUNT] =
            std::array::from_fn(|index| MICROSHIFT_PARAMS[index].default);
        let mut effect = Self {
            params,
            delay_ms: params[param::DELAY_MS],
            mix: Glide::new(sample_rate),
            voices: std::array::from_fn(|_| Voice {
                line: vec![0.0; length],
                position: 0.0,
            }),
            write: 0,
            started: false,
            sample_rate,
            quiet: Quiet::default(),
        };
        effect.reset();
        effect
    }

    fn read(line: &[f32], write: usize, delay: f32) -> f32 {
        let length = line.len();
        let whole = delay as usize;
        let fraction = delay - whole as f32;
        let newer = line[(write + length - whole % length) % length];
        let older = line[(write + length - (whole + 1) % length) % length];
        newer + (older - newer) * fraction
    }

    /// One voice's next sample: two heads half a window apart, each faded
    /// out as it wraps.
    fn shifted(&mut self, voice: usize, input: f32, ratio: f32) -> f32 {
        let window = WINDOW_SECONDS * self.sample_rate;
        let offset = self.delay_ms * 0.001 * self.sample_rate + 1.0;
        let state = &mut self.voices[voice];
        state.line[self.write] = input;
        let mut output = 0.0;
        for head in [0.0_f32, 0.5] {
            let position = (state.position as f32 + head).fract();
            let weight = (std::f32::consts::PI * position).sin().powi(2);
            output += weight * Self::read(&state.line, self.write, offset + position * window);
        }
        // A head closing in on the write point reads faster than real time.
        state.position = (state.position + f64::from((1.0 - ratio) / window)).rem_euclid(1.0);
        output
    }
}

impl AudioEffect for MicroshiftEffect {
    fn supports_level_meter(&self) -> bool {
        true
    }

    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate as u32)
    }

    fn effect_type(&self) -> EffectType {
        EffectType::Microshift
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        MICROSHIFT_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = MICROSHIFT_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let value = value.clamp(descriptor.min, descriptor.max);
        if self.params[index] != value {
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
        let [cents, delay_target, mix] = self.params;
        let up = 2f32.powf(cents / 1_200.0);
        let down = up.recip();
        let smoothing = 1.0 - (-1.0 / (SMOOTHING_SECONDS * self.sample_rate)).exp();
        let length = self.voices[0].line.len();
        let finite = |sample: f32| if sample.is_finite() { sample } else { 0.0 };
        if !self.started && !buffer.is_empty() {
            self.delay_ms = delay_target;
            self.started = true;
        }
        let heard_nothing = Quiet::silence(buffer);
        if self
            .quiet
            .rests(heard_nothing, REST_SECONDS, self.sample_rate)
        {
            // The heads go on across their window.
            let frames = buffer.len() / channels;
            let window = WINDOW_SECONDS * self.sample_rate;
            for (index, voice) in self.voices.iter_mut().enumerate() {
                let ratio = if index % 2 == 0 { up } else { down };
                let moved = f64::from((1.0 - ratio) / window) * frames as f64;
                voice.position = (voice.position + moved).rem_euclid(1.0);
                if index < channels.max(2) {
                    voice.line.fill(0.0);
                }
            }
            self.write = (self.write + frames) % length;
            self.delay_ms = delay_target;
            self.mix.reset();
            return;
        }
        // Each pair of channels has its two voices; a channel alone, as a
        // mono track, hears both.
        let pairs = channels.min(VOICES).div_ceil(2);
        for frame in buffer.chunks_exact_mut(channels) {
            self.delay_ms += (delay_target - self.delay_ms) * smoothing;
            let [mix] = self.mix.frame([mix]);
            for pair in 0..pairs {
                let first = 2 * pair;
                let left = finite(frame[first]);
                let stereo = first + 1 < channels;
                let right = if stereo {
                    finite(frame[first + 1])
                } else {
                    left
                };
                let high = self.shifted(first, left, up);
                let low = self.shifted(first + 1, right, down);
                if stereo {
                    frame[first] = left + (high - left) * mix;
                    frame[first + 1] = right + (low - right) * mix;
                } else {
                    frame[first] = left + (0.5 * (high + low) - left) * mix;
                }
            }
            self.write = (self.write + 1) % length;
        }
        self.quiet.note(heard_nothing, buffer, channels);
    }

    fn reset(&mut self) {
        self.quiet.wake();
        for (index, voice) in self.voices.iter_mut().enumerate() {
            voice.line.fill(0.0);
            // The two voices of a pair wrap at different moments.
            voice.position = 0.25 * (index % 2) as f64;
        }
        self.write = 0;
        self.started = false;
        self.mix.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(cents: f32, mix: f32) -> (Vec<f32>, Vec<f32>) {
        let mut fx = MicroshiftEffect::new(48_000.0);
        fx.set_param(param::DETUNE_CENTS, cents);
        fx.set_param(param::MIX, mix);
        fx.reset();
        let mut buffer: Vec<f32> = (0..192_000)
            .flat_map(|i| {
                let s = (i as f32 * std::f32::consts::TAU * 1_000.0 / 48_000.0).sin() * 0.5;
                [s, s]
            })
            .collect();
        fx.process(&mut buffer, 2);
        buffer[19_200..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|frame| (frame[0], frame[1]))
            .unzip()
    }

    fn strongest_near_1k(samples: &[f32]) -> f64 {
        (-80..=80)
            .map(|step| 1_000.0 + f64::from(step) * 0.5)
            .map(|hz| {
                let w = std::f64::consts::TAU * hz / 48_000.0;
                let (mut re, mut im) = (0.0_f64, 0.0_f64);
                for (i, &x) in samples.iter().enumerate() {
                    re += f64::from(x) * (w * i as f64).cos();
                    im += f64::from(x) * (w * i as f64).sin();
                }
                (hz, re * re + im * im)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(0.0, |(hz, _)| hz)
    }

    #[test]
    fn mix_zero_is_identity() {
        let (left, right) = run(30.0, 0.0);
        assert_eq!(left, right);
        let expected = (9_600.0_f32 * std::f32::consts::TAU * 1_000.0 / 48_000.0).sin() * 0.5;
        assert!((left[0] - expected).abs() < 1e-5);
    }

    #[test]
    fn tunes_the_left_up_and_the_right_down() {
        // 40 cents of 1 kHz is about 23 Hz.
        let (left, right) = run(40.0, 1.0);
        let (high, low) = (strongest_near_1k(&left), strongest_near_1k(&right));
        assert!(high > 1_010.0, "{high}");
        assert!(low < 990.0, "{low}");
    }

    #[test]
    fn a_delay_set_before_playing_applies_from_the_first_sample() {
        let mut fx = MicroshiftEffect::new(48_000.0);
        fx.set_param(param::DETUNE_CENTS, 0.0);
        fx.set_param(param::DELAY_MS, 0.0);
        fx.set_param(param::MIX, 1.0);
        let mut buffer = vec![0.0_f32; 4_000];
        buffer[0] = 1.0;
        fx.process(&mut buffer, 1);
        // With no detune the audible head rests half a window plus one
        // sample back.
        assert!(buffer[961].abs() > 0.4, "{}", buffer[961]);
    }

    #[test]
    fn short_blocks_and_one_channel_are_safe() {
        let mut fx = MicroshiftEffect::new(44_100.0);
        let mut mono = vec![0.5_f32; 3];
        fx.process(&mut mono, 1);
        fx.process(&mut [], 2);
        assert!(mono.iter().all(|s| s.is_finite()));
    }
}
