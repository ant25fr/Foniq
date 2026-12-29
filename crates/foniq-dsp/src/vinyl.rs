//! Vinyl: the sound of a record, as Live's Vinyl Distortion gives it. The
//! stylus tracing the groove adds even harmonics, pinch adds them out of
//! phase between the sides, age narrows the band, wow bends the pitch, and
//! dust crackles while the record turns.

use crate::glide::Glide;
use foniq_core::effect::{EffectType, ParamDescriptor};

use crate::effect::AudioEffect;
use crate::quiet::Quiet;
use crate::rbj::Biquad;

pub mod param {
    pub const TRACING: usize = 0;
    pub const TRACING_FREQUENCY: usize = 1;
    pub const PINCH: usize = 2;
    pub const CRACKLE: usize = 3;
    pub const DENSITY: usize = 4;
    pub const AGE: usize = 5;
    pub const WOW: usize = 6;
    pub const MIX: usize = 7;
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

pub static VINYL_PARAMS: &[ParamDescriptor] = &[
    descriptor("Tracing", 0.0, 1.0, 0.3, ""),
    descriptor("Tracing Freq", 500.0, 12_000.0, 3_000.0, "Hz"),
    descriptor("Pinch", 0.0, 1.0, 0.0, ""),
    descriptor("Crackle", 0.0, 1.0, 0.3, ""),
    descriptor("Density", 0.0, 1.0, 0.4, ""),
    descriptor("Age", 0.0, 1.0, 0.3, ""),
    descriptor("Wow", 0.0, 1.0, 0.1, ""),
    descriptor("Mix", 0.0, 1.0, 1.0, ""),
];

/// The deepest pitch bend, in seconds of travel, and how fast it turns:
/// a record at 33 rpm.
const WOW_SECONDS: f32 = 0.0015;
const WOW_HZ: f32 = 0.55;
const WOW_BUFFER_SECONDS: f32 = 0.01;
/// Silence after which the filters and the wow buffer are empty.
const REST_SECONDS: f32 = 0.5;
/// With the record stopped, the output under this is only its dust.
const IDLE_CEILING: f32 = 0.02;

/// Where the crackle's random run starts, at creation and at every reset.
const RANDOM_SEED: u32 = 0x2F6B_4A1D;

pub struct VinylEffect {
    params: [f32; param::COUNT],
    sample_rate: f32,
    tracing: [Biquad; 2],
    dc: [Biquad; 2],
    age_low: [[Biquad; 2]; 2],
    age_high: [Biquad; 2],
    dust: [Biquad; 2],
    wow: [Vec<f32>; 2],
    wow_write: usize,
    wow_phase: f32,
    /// Wow depth and Mix as they glide to their knobs.
    knobs: Glide<2>,
    click: [f32; 2],
    click_decay: f32,
    random: u32,
    dirty: bool,
    playing: bool,
    quiet: Quiet,
    idle: Quiet,
}

impl VinylEffect {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 1_000.0 {
            sample_rate
        } else {
            48_000.0
        };
        let wow = (WOW_BUFFER_SECONDS * sample_rate) as usize + 4;
        Self {
            params: std::array::from_fn(|index| VINYL_PARAMS[index].default),
            sample_rate,
            tracing: Default::default(),
            dc: Default::default(),
            age_low: Default::default(),
            age_high: Default::default(),
            dust: Default::default(),
            wow: [vec![0.0; wow], vec![0.0; wow]],
            wow_write: 0,
            wow_phase: 0.0,
            knobs: Glide::new(sample_rate),
            click: [0.0; 2],
            // A click dies in about a third of a millisecond.
            click_decay: (-1.0 / (0.000_3 * sample_rate)).exp(),
            random: RANDOM_SEED,
            dirty: true,
            playing: false,
            quiet: Quiet::default(),
            idle: Quiet::default(),
        }
    }

    fn tune(&mut self) {
        let rate = self.sample_rate;
        let age = self.params[param::AGE];
        for side in 0..2 {
            self.tracing[side].bandpass(self.params[param::TRACING_FREQUENCY], 0.7, rate);
            self.dc[side].highpass(25.0, 0.7, rate);
            for stage in &mut self.age_low[side] {
                stage.lowpass(20_000.0 * (1.0 - 0.8 * age), 0.6, rate);
            }
            self.age_high[side].highpass(20.0 + 110.0 * age, 0.7, rate);
            self.dust[side].highpass(1_500.0, 0.7, rate);
        }
        self.dirty = false;
    }

    fn random(&mut self) -> f32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 17;
        self.random ^= self.random << 5;
        self.random as f32 / u32::MAX as f32
    }

    /// The groove's even harmonics of one side's band.
    fn traced(band: f32, amount: f32) -> f32 {
        amount * 3.0 * band * band
    }
}

impl AudioEffect for VinylEffect {
    fn supports_level_meter(&self) -> bool {
        true
    }

    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate as u32)
    }

    fn effect_type(&self) -> EffectType {
        EffectType::Vinyl
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        VINYL_PARAMS
    }

    fn set_audio_context(&mut self, context: foniq_core::audio_context::DeviceAudioContext) {
        if context.playing && !self.playing {
            self.idle.wake();
        }
        self.playing = context.playing;
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = VINYL_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let value = value.clamp(descriptor.min, descriptor.max);
        if self.params[index] != value {
            self.params[index] = value;
            self.dirty = true;
            self.quiet.wake();
            self.idle.wake();
        }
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
        // The dust crackles while the record turns or something plays; a
        // stopped, silent record rests once its tails are gone.
        let turning = self.playing || !heard_nothing;
        let crackle = if turning {
            self.params[param::CRACKLE]
        } else {
            0.0
        };
        if (crackle == 0.0
            && self
                .quiet
                .rests(heard_nothing, REST_SECONDS, self.sample_rate))
            || (!self.playing
                && self
                    .idle
                    .rests(heard_nothing, REST_SECONDS, self.sample_rate))
        {
            // The motor turns on: wow stays where the time puts it.
            let turns = (buffer.len() / channels) as f64 * f64::from(WOW_HZ / self.sample_rate);
            self.wow_phase = (f64::from(self.wow_phase) + turns).fract() as f32;
            self.knobs.reset();
            return;
        }
        if self.dirty {
            self.tune();
        }
        let [tracing, _, pinch, _, density, _, wow, mix] = self.params;
        // From one click every two seconds to sixty a second.
        let clicks = 0.5 * 120f32.powf(density) / self.sample_rate;
        let wow_depth = wow * WOW_SECONDS * self.sample_rate;
        let wow_step = WOW_HZ / self.sample_rate;
        let length = self.wow[0].len();
        let finite = |sample: f32| if sample.is_finite() { sample } else { 0.0 };
        for frame in buffer.chunks_exact_mut(channels) {
            self.wow_phase = (self.wow_phase + wow_step).fract();
            let [wow_depth, mix] = self.knobs.frame([wow_depth, mix]);
            let lag = wow_depth * 0.5 * (1.0 - (std::f32::consts::TAU * self.wow_phase).cos());
            if crackle > 0.0 && self.random() < clicks {
                let strength = crackle * (0.05 + 0.25 * self.random());
                let sign = if self.random() < 0.5 { -1.0 } else { 1.0 };
                let side = if self.random() < 0.5 { 0 } else { 1 };
                self.click[side] += sign * strength;
                self.click[1 - side] += sign * strength * 0.5;
            }
            let hiss = crackle * 0.002 * (self.random() * 2.0 - 1.0);
            let stereo = frame.len() > 1;
            for side in 0..frame.len().min(2) {
                let dry = finite(frame[side]);
                // The groove first: the stylus and its pinch.
                let band = self.tracing[side].process(dry);
                let pinched = if side == 0 { pinch } else { -pinch };
                let groove = dry
                    + self.dc[side].process(
                        Self::traced(band, tracing)
                            + Self::traced(band, pinched.abs()) * pinched.signum(),
                    );
                // Then the turntable: wow, age, dust.
                let line = &mut self.wow[side];
                line[self.wow_write] = groove;
                let back = lag.min((length - 3) as f32);
                let at = self.wow_write as f32 - back;
                let at = if at < 0.0 { at + length as f32 } else { at };
                let (index, fraction) = (at as usize % length, at.fract());
                let bent = line[index] * (1.0 - fraction) + line[(index + 1) % length] * fraction;
                let mut aged = bent;
                for stage in &mut self.age_low[side] {
                    aged = stage.process(aged);
                }
                aged = self.age_high[side].process(aged);
                let dust = self.dust[side].process(self.click[side] + hiss);
                let wet = aged + dust;
                frame[side] = dry * (1.0 - mix) + wet * mix;
                if !stereo {
                    break;
                }
            }
            for click in &mut self.click {
                *click *= self.click_decay;
                if click.abs() < 1e-9 {
                    *click = 0.0;
                }
            }
            self.wow_write = (self.wow_write + 1) % length;
        }
        self.quiet.note(heard_nothing, buffer, channels);
        self.idle.note_under(
            IDLE_CEILING,
            heard_nothing && !self.playing,
            buffer,
            channels,
        );
    }

    fn reset(&mut self) {
        self.quiet.wake();
        self.idle.wake();
        self.wow.iter_mut().for_each(|line| line.fill(0.0));
        // The wobble and the crackle start over, so a restart sounds as the
        // first start does.
        self.wow_write = 0;
        self.wow_phase = 0.0;
        self.knobs.reset();
        self.random = RANDOM_SEED;
        self.click = [0.0; 2];
        for side in 0..2 {
            self.tracing[side].clear();
            self.dc[side].clear();
            self.age_low[side].iter_mut().for_each(Biquad::clear);
            self.age_high[side].clear();
            self.dust[side].clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use foniq_core::audio_context::DeviceAudioContext;

    const RATE: f32 = 48_000.0;

    fn context(playing: bool) -> DeviceAudioContext {
        DeviceAudioContext {
            musical_sample: 0,
            continuous_sample: 0,
            sample_rate: RATE as u32,
            bpm: 120.0,
            playing,
        }
    }

    fn tone(hz: f32) -> Vec<f32> {
        (0..RATE as usize)
            .flat_map(|i| {
                let s = (i as f32 * std::f32::consts::TAU * hz / RATE).sin() * 0.4;
                [s, s]
            })
            .collect()
    }

    #[test]
    fn tracing_adds_the_second_harmonic() {
        let level = |tracing: f32| {
            let mut vinyl = VinylEffect::new(RATE);
            for (index, value) in [
                (param::TRACING, tracing),
                (param::CRACKLE, 0.0),
                (param::AGE, 0.0),
                (param::WOW, 0.0),
            ] {
                vinyl.set_param(index, value);
            }
            let mut buffer = tone(1_500.0);
            vinyl.process(&mut buffer, 2);
            let left: Vec<f32> = buffer[48_000..].iter().step_by(2).copied().collect();
            crate::rbj::level_at(&left, 3_000.0, RATE) / left.len() as f32
        };
        assert!(
            level(1.0) > 20.0 * level(0.0).max(1e-6),
            "{} {}",
            level(1.0),
            level(0.0)
        );
    }

    #[test]
    fn dust_crackles_while_the_record_turns_and_stops_with_it() {
        let mut vinyl = VinylEffect::new(RATE);
        vinyl.set_param(param::CRACKLE, 1.0);
        vinyl.set_param(param::DENSITY, 1.0);
        vinyl.set_audio_context(context(true));
        let mut buffer = vec![0.0; 9_600];
        vinyl.process(&mut buffer, 2);
        assert!(buffer.iter().any(|sample| sample.abs() > 0.01));

        vinyl.set_audio_context(context(false));
        for _ in 0..20 {
            buffer.fill(0.0);
            vinyl.process(&mut buffer, 2);
        }
        assert!(buffer.iter().all(|sample| *sample == 0.0));
    }

    #[test]
    fn a_dry_mix_passes_the_signal_untouched() {
        let mut vinyl = VinylEffect::new(RATE);
        vinyl.set_param(param::MIX, 0.0);
        vinyl.set_audio_context(context(true));
        let input = tone(440.0);
        let mut buffer = input.clone();
        vinyl.process(&mut buffer, 2);
        assert_eq!(buffer, input);
    }

    #[test]
    fn a_reset_record_sounds_as_a_new_one_does() {
        let play = |vinyl: &mut VinylEffect| {
            vinyl.set_audio_context(context(true));
            let mut buffer = tone(440.0);
            vinyl.process(&mut buffer, 2);
            buffer
        };
        let mut used = VinylEffect::new(RATE);
        play(&mut used);
        used.reset();
        let mut fresh = VinylEffect::new(RATE);
        assert_eq!(play(&mut used), play(&mut fresh));
    }
}
