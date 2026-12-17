//! Tape: soft saturation, the slow wow and fast flutter of an uneven
//! transport read from a short delay line, and the tape's high-frequency loss.
//! The saturation runs at twice the rate, so a high Drive on a bright signal
//! does not fold its harmonics back; the halfband's delay is taken from the
//! read head's, so the latency stays the resting delay.

use foniq_core::effect::{EffectType, ParamDescriptor};

use crate::effect::AudioEffect;
use crate::oversampled::{BETA1, K1, T1};
use crate::oversampling::Stage;
use crate::quiet::Quiet;

pub mod param {
    pub const DRIVE_DB: usize = 0;
    pub const WOW: usize = 1;
    pub const FLUTTER: usize = 2;
    pub const TONE: usize = 3;
    pub const MIX: usize = 4;
    pub const COUNT: usize = 5;
}

/// Delay of the resting read head: the latency the effect reports.
pub const BASE_DELAY_SECONDS: f32 = 0.005;
pub const WOW_HZ: f32 = 0.6;
pub const FLUTTER_HZ: f32 = 7.3;
/// Peak pitch deviation at full Wow and full Flutter, in cents.
pub const WOW_CENTS: f32 = 18.0;
pub const FLUTTER_CENTS: f32 = 9.0;
const SMOOTHING_SECONDS: f32 = 0.02;
/// As many as a track carries; channels past them pass untouched.
const CHANNELS: usize = 32;

pub static TAPE_PARAMS: &[ParamDescriptor] = &[
    ParamDescriptor {
        name: "Drive",
        min: 0.0,
        max: 24.0,
        default: 6.0,
        unit: "dB",
    },
    ParamDescriptor {
        name: "Wow",
        min: 0.0,
        max: 1.0,
        default: 0.25,
        unit: "",
    },
    ParamDescriptor {
        name: "Flutter",
        min: 0.0,
        max: 1.0,
        default: 0.2,
        unit: "",
    },
    ParamDescriptor {
        name: "Tone",
        min: 1_000.0,
        max: 18_000.0,
        default: 12_000.0,
        unit: "Hz",
    },
    ParamDescriptor {
        name: "Mix",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "",
    },
];

/// The saturation curve: unity slope for small signals at 0 dB of drive,
/// louder and flatter as the drive rises.
pub fn saturate(sample: f32, drive_db: f32) -> f32 {
    let gain = 10f32.powf(drive_db / 20.0);
    (gain * sample).tanh() / gain.sqrt()
}

/// Delay swing in seconds that bends a tone by `cents` at `rate` Hz.
fn swing_seconds(cents: f32, rate: f32) -> f32 {
    (2f32.powf(cents / 1_200.0) - 1.0) / (std::f32::consts::TAU * rate)
}

/// Silence after which the tape lines hold nothing.
const REST_SECONDS: f32 = 2.0;

pub struct TapeEffect {
    params: [f32; param::COUNT],
    smoothed: [f32; param::COUNT],
    wet: [Vec<f32>; CHANNELS],
    dry: [Vec<f32>; CHANNELS],
    write: usize,
    lowpass: [f32; CHANNELS],
    /// The saturation's trip to twice the rate and back, `K1` samples long.
    oversampling: [Stage<K1, T1>; CHANNELS / 2],
    wow_phase: f32,
    flutter_phase: f32,
    /// False until a sample has been heard: settings made before then apply
    /// at once, so a render starts the way the saved project reads.
    started: bool,
    base: usize,
    sample_rate: f32,
    quiet: Quiet,
}

impl TapeEffect {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 1.0 {
            sample_rate
        } else {
            48_000.0
        };
        let base = (BASE_DELAY_SECONDS * sample_rate).round().max(2.0) as usize;
        // The head never swings further than the resting delay.
        let length = base * 2 + 4;
        let params = std::array::from_fn(|index| TAPE_PARAMS[index].default);
        Self {
            quiet: Quiet::default(),
            params,
            smoothed: params,
            wet: std::array::from_fn(|_| vec![0.0; length]),
            dry: std::array::from_fn(|_| vec![0.0; length]),
            write: 0,
            lowpass: [0.0; CHANNELS],
            oversampling: std::array::from_fn(|_| Stage::new(BETA1)),
            wow_phase: 0.0,
            flutter_phase: 0.0,
            started: false,
            base,
            sample_rate,
        }
    }

    /// The sample `delay` samples before the one just written.
    fn read(line: &[f32], write: usize, delay: f32) -> f32 {
        let length = line.len();
        let whole = delay as usize;
        let fraction = delay - whole as f32;
        let newer = line[(write + length - whole) % length];
        let older = line[(write + length - whole - 1) % length];
        newer + (older - newer) * fraction
    }
}

impl AudioEffect for TapeEffect {
    fn supports_level_meter(&self) -> bool {
        true
    }

    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate as u32)
    }

    fn latency_samples(&self) -> u32 {
        self.base as u32
    }

    fn effect_type(&self) -> EffectType {
        EffectType::Tape
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        TAPE_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = TAPE_PARAMS.get(index) else {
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
            // The wow and flutter run on, as if the frames had been worked.
            let step = std::f32::consts::TAU / self.sample_rate;
            for _ in buffer.chunks_exact(channels) {
                self.wow_phase = (self.wow_phase + WOW_HZ * step) % std::f32::consts::TAU;
                self.flutter_phase =
                    (self.flutter_phase + FLUTTER_HZ * step) % std::f32::consts::TAU;
            }
            return;
        }
        let smoothing = 1.0 - (-1.0 / (SMOOTHING_SECONDS * self.sample_rate)).exp();
        let base = self.base as f32;
        let wow_swing = swing_seconds(WOW_CENTS, WOW_HZ) * self.sample_rate;
        let flutter_swing = swing_seconds(FLUTTER_CENTS, FLUTTER_HZ) * self.sample_rate;
        let length = self.wet[0].len();
        if !self.started && !buffer.is_empty() {
            self.smoothed = self.params;
            self.started = true;
        }
        for frame in buffer.chunks_exact_mut(channels) {
            for (value, target) in self.smoothed.iter_mut().zip(self.params) {
                *value += (target - *value) * smoothing;
            }
            let [drive, wow, flutter, tone, mix] = self.smoothed;
            let swing = wow * wow_swing * self.wow_phase.sin()
                + flutter * flutter_swing * self.flutter_phase.sin();
            let delay = (base + swing).clamp(1.0, base * 2.0);
            // The wet line is already `K1` samples late from the halfband.
            let wet_delay = (delay - K1 as f32).max(1.0);
            let coefficient = 1.0 - (-std::f32::consts::TAU * tone / self.sample_rate).exp();
            for (channel, sample) in frame.iter_mut().take(CHANNELS).enumerate() {
                let input = if sample.is_finite() { *sample } else { 0.0 };
                self.dry[channel][self.write] = input;
                let stage = &mut self.oversampling[channel / 2];
                let up = stage.up(channel % 2, input);
                let saturated = stage.down(channel % 2, up.map(|sample| saturate(sample, drive)));
                self.wet[channel][self.write] = saturated;
                let played = Self::read(&self.wet[channel], self.write, wet_delay);
                let state = &mut self.lowpass[channel];
                *state += (played - *state) * coefficient;
                if state.abs() < 1e-20 {
                    *state = 0.0;
                }
                let aligned = Self::read(&self.dry[channel], self.write, base);
                *sample = aligned + (*state - aligned) * mix;
            }
            self.write = (self.write + 1) % length;
            let step = std::f32::consts::TAU / self.sample_rate;
            self.wow_phase = (self.wow_phase + WOW_HZ * step) % std::f32::consts::TAU;
            self.flutter_phase = (self.flutter_phase + FLUTTER_HZ * step) % std::f32::consts::TAU;
        }
        self.quiet.note(heard_nothing, buffer, channels);
    }

    fn reset(&mut self) {
        self.quiet.wake();
        for line in self.wet.iter_mut().chain(self.dry.iter_mut()) {
            line.fill(0.0);
        }
        self.write = 0;
        self.lowpass = [0.0; CHANNELS];
        self.oversampling.iter_mut().for_each(Stage::reset);
        self.wow_phase = 0.0;
        self.flutter_phase = 0.0;
        self.started = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tape_exciter_and_microshift_treat_each_pair_of_channels_alike() {
        use foniq_core::effect::EffectType;
        for kind in [
            EffectType::Tape,
            EffectType::Exciter,
            EffectType::Microshift,
        ] {
            let mut fx = crate::factory::create_effect(kind, 48_000.0);
            // Six channels: the same stereo pair twice, then a mono channel.
            let frames = 9_600;
            let mut buffer = Vec::with_capacity(frames * 6);
            for i in 0..frames {
                let t = i as f32 / 48_000.0;
                let left = (t * std::f32::consts::TAU * 440.0).sin() * 0.5;
                let right = (t * std::f32::consts::TAU * 660.0).sin() * 0.4;
                buffer.extend_from_slice(&[left, right, left, right, left, 0.0]);
            }
            let input = buffer.clone();
            for block in buffer.chunks_mut(256 * 6) {
                fx.process(block, 6);
            }
            let changed = buffer
                .iter()
                .zip(&input)
                .step_by(6)
                .any(|(out, dry)| (out - dry).abs() > 1e-3);
            assert!(changed, "{kind:?} left the first channel as it was");
            for frame in buffer.as_chunks::<6>().0 {
                assert_eq!(frame[0].to_bits(), frame[2].to_bits(), "{kind:?}");
                assert_eq!(frame[1].to_bits(), frame[3].to_bits(), "{kind:?}");
                assert!(frame[4].is_finite() && frame[5].is_finite(), "{kind:?}");
            }
        }
    }

    #[test]
    fn tape_exciter_and_microshift_reach_every_channel_of_a_wide_track() {
        use foniq_core::effect::EffectType;
        for kind in [
            EffectType::Tape,
            EffectType::Exciter,
            EffectType::Microshift,
        ] {
            let mut fx = crate::factory::create_effect(kind, 48_000.0);
            let frames = 9_600;
            let mut buffer: Vec<f32> = (0..frames)
                .flat_map(|i| {
                    let t = i as f32 / 48_000.0;
                    [(t * std::f32::consts::TAU * 440.0).sin() * 0.5; 32]
                })
                .collect();
            for block in buffer.chunks_mut(256 * 32) {
                fx.process(block, 32);
            }
            for frame in buffer.as_chunks::<32>().0 {
                for pair in 1..16 {
                    assert_eq!(frame[2 * pair].to_bits(), frame[0].to_bits(), "{kind:?}");
                    assert_eq!(
                        frame[2 * pair + 1].to_bits(),
                        frame[1].to_bits(),
                        "{kind:?}"
                    );
                }
            }
        }
    }

    fn sine(hz: f32, frames: usize) -> Vec<f32> {
        (0..frames)
            .flat_map(|i| {
                let s = (i as f32 * std::f32::consts::TAU * hz / 48_000.0).sin() * 0.5;
                [s, s]
            })
            .collect()
    }

    #[test]
    fn mix_zero_is_the_input_delayed_by_the_reported_latency() {
        let mut fx = TapeEffect::new(48_000.0);
        fx.set_param(param::MIX, 0.0);
        let input = sine(440.0, 2_048);
        let mut output = input.clone();
        fx.process(&mut output, 2);
        let latency = fx.latency_samples() as usize * 2;
        assert_eq!(latency, 480);
        for (i, sample) in output.iter().enumerate().skip(latency) {
            assert!((sample - input[i - latency]).abs() < 1e-6, "sample {i}");
        }
    }

    #[test]
    fn drive_compresses_loud_signals_more_than_quiet_ones() {
        let quiet = saturate(0.01, 18.0) / 0.01;
        let loud = saturate(0.8, 18.0) / 0.8;
        assert!(quiet > loud * 2.0, "quiet {quiet} loud {loud}");
        assert!((saturate(0.001, 0.0) - 0.001).abs() < 1e-6);
    }

    #[test]
    fn wow_bends_the_pitch_and_its_absence_holds_it() {
        // The spread of the periods between rising zero crossings.
        let spread = |wow: f32| {
            let mut fx = TapeEffect::new(48_000.0);
            fx.set_param(param::DRIVE_DB, 0.0);
            fx.set_param(param::WOW, wow);
            fx.set_param(param::FLUTTER, 0.0);
            fx.reset();
            let mut buffer = sine(1_000.0, 96_000);
            fx.process(&mut buffer, 2);
            let left: Vec<f32> = buffer.as_chunks::<2>().0.iter().map(|f| f[0]).collect();
            let crossings: Vec<f32> = (4_800..left.len() - 1)
                .filter(|&i| left[i] <= 0.0 && left[i + 1] > 0.0)
                .map(|i| i as f32 - left[i] / (left[i + 1] - left[i]))
                .collect();
            let periods: Vec<f32> = crossings.windows(2).map(|w| w[1] - w[0]).collect();
            let low = periods.iter().copied().fold(f32::MAX, f32::min);
            let high = periods.iter().copied().fold(f32::MIN, f32::max);
            high - low
        };
        assert!(spread(0.0) < 0.05, "{}", spread(0.0));
        assert!(spread(1.0) > 0.5, "{}", spread(1.0));
    }

    /// The level at `hz` of a mono signal at 48 kHz.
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
    fn a_high_drive_on_a_bright_tone_folds_little_back() {
        // 9 kHz driven hard: its third harmonic, 27 kHz, would fold to 21 kHz
        // at 48 kHz without the trip to twice the rate.
        let mut fx = TapeEffect::new(48_000.0);
        fx.set_param(param::DRIVE_DB, 24.0);
        fx.set_param(param::WOW, 0.0);
        fx.set_param(param::FLUTTER, 0.0);
        fx.set_param(param::TONE, 18_000.0);
        let mut buffer = sine(9_000.0, 48_000);
        fx.process(&mut buffer, 2);
        let left: Vec<f32> = buffer
            .as_chunks::<2>()
            .0
            .iter()
            .map(|f| f[0])
            .skip(24_000)
            .collect();
        let folded = level(&left, 21_000.0);
        // The same curve at the host rate, as the effect ran before.
        let naive: Vec<f32> = sine(9_000.0, 48_000)
            .iter()
            .step_by(2)
            .skip(24_000)
            .map(|&sample| saturate(sample, 24.0))
            .collect();
        let naive = level(&naive, 21_000.0);
        assert!(
            folded < naive / 4.0,
            "folded {folded} at the host rate {naive}"
        );
    }

    #[test]
    fn non_finite_input_does_not_poison_the_line() {
        let mut fx = TapeEffect::new(48_000.0);
        let mut buffer = vec![f32::NAN, f32::INFINITY, 0.0, 0.0];
        fx.process(&mut buffer, 2);
        let mut next = sine(440.0, 1_024);
        fx.process(&mut next, 2);
        assert!(next.iter().all(|s| s.is_finite()));
    }
}
