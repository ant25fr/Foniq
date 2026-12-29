//! Cabinet: a guitar or bass speaker cabinet heard through a microphone, by
//! convolution with its impulse response. The responses are built in, made
//! from each cabinet's resonance, cone and mic, so no file is needed.

use foniq_core::effect::{EffectType, ParamDescriptor};

use crate::effect::AudioEffect;
use crate::glide::Glide;
use crate::quiet::Quiet;
use crate::rbj::Biquad;

pub mod param {
    pub const MODEL: usize = 0;
    pub const MIC: usize = 1;
    pub const DISTANCE: usize = 2;
    pub const MIX: usize = 3;
    pub const OUTPUT: usize = 4;
    pub const COUNT: usize = 5;
}

/// The cabinets, in the order of [`param::MODEL`].
pub const MODELS: [&str; 5] = [
    "1x12 Combo",
    "2x12 Open",
    "4x12 Closed",
    "1x10 Bright",
    "8x10 Bass",
];

/// Each cabinet: its low cut and the bump above it, its cone's presence,
/// and where its top falls away, in Hz and dB.
struct Model {
    low_cut: f32,
    thump: (f32, f32),
    presence: (f32, f32),
    top: f32,
}

const SHAPES: [Model; 5] = [
    Model {
        low_cut: 90.0,
        thump: (140.0, 3.0),
        presence: (2_200.0, 4.0),
        top: 5_200.0,
    },
    Model {
        low_cut: 75.0,
        thump: (110.0, 2.0),
        presence: (2_800.0, 5.0),
        top: 6_000.0,
    },
    Model {
        low_cut: 65.0,
        thump: (95.0, 6.0),
        presence: (1_900.0, 3.5),
        top: 4_800.0,
    },
    Model {
        low_cut: 120.0,
        thump: (180.0, 1.5),
        presence: (3_300.0, 6.0),
        top: 7_000.0,
    },
    Model {
        low_cut: 40.0,
        thump: (70.0, 5.0),
        presence: (1_200.0, 2.0),
        top: 3_800.0,
    },
];

/// The response's length, in seconds, and its longest, in frames.
const RESPONSE_SECONDS: f32 = 0.012;
const MAX_LENGTH: usize = 2_048;

pub static CABINET_PARAMS: &[ParamDescriptor] = &[
    ParamDescriptor {
        name: "Cabinet",
        min: 0.0,
        max: (MODELS.len() - 1) as f32,
        default: 2.0,
        unit: "",
    },
    ParamDescriptor {
        name: "Mic Position",
        min: 0.0,
        max: 1.0,
        default: 0.3,
        unit: "",
    },
    ParamDescriptor {
        name: "Distance",
        min: 0.0,
        max: 1.0,
        default: 0.2,
        unit: "",
    },
    ParamDescriptor {
        name: "Mix",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "",
    },
    ParamDescriptor {
        name: "Output",
        min: -24.0,
        max: 12.0,
        default: 0.0,
        unit: "dB",
    },
];

/// How long a new response takes to replace the old one, in seconds.
const FADE_SECONDS: f32 = 0.02;

pub struct CabinetEffect {
    params: [f32; param::COUNT],
    sample_rate: f32,
    /// The response reversed, so each output is one run along the history.
    response: Vec<f32>,
    /// The response being left, heard while `fade` runs out.
    previous: Vec<f32>,
    /// What is left of the old response, from 1 down to 0.
    fade: f32,
    /// Whether `response` has been heard, so a change must fade.
    heard: bool,
    /// Each channel's input, written twice so its last `length` samples
    /// always lie in one run.
    history: [Vec<f32>; 2],
    write: usize,
    length: usize,
    dirty: bool,
    quiet: Quiet,
    /// Mix and output gain as they glide to their knobs.
    knobs: Glide<2>,
}

impl CabinetEffect {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 1_000.0 {
            sample_rate
        } else {
            48_000.0
        };
        let length = ((RESPONSE_SECONDS * sample_rate) as usize).clamp(16, MAX_LENGTH);
        Self {
            params: std::array::from_fn(|index| CABINET_PARAMS[index].default),
            sample_rate,
            response: vec![0.0; length],
            previous: vec![0.0; length],
            fade: 0.0,
            heard: false,
            history: [vec![0.0; 2 * length], vec![0.0; 2 * length]],
            write: 0,
            length,
            dirty: true,
            quiet: Quiet::default(),
            knobs: Glide::new(sample_rate),
        }
    }

    /// The impulse response for the settings, in place: run the model's
    /// filters on an impulse, add the room, fade the end, and set it to
    /// unity at 1 kHz.
    fn build(&mut self) {
        let rate = self.sample_rate;
        let shape = &SHAPES[(self.params[param::MODEL].round() as usize).min(SHAPES.len() - 1)];
        let mic = self.params[param::MIC];
        let distance = self.params[param::DISTANCE];
        let mut low = Biquad::default();
        low.highpass(shape.low_cut, 0.8, rate);
        let mut thump = Biquad::default();
        thump.peaking(shape.thump.0, 1.2, shape.thump.1, rate);
        let mut presence = Biquad::default();
        // Off the cone's centre the mic hears less of its bite.
        presence.peaking(
            shape.presence.0,
            1.4,
            shape.presence.1 * (1.0 - 0.7 * mic),
            rate,
        );
        let top = shape.top * (1.0 - 0.45 * mic);
        let mut fall = [Biquad::default(); 2];
        fall[0].lowpass(top, 0.7, rate);
        fall[1].lowpass(top * 1.3, 0.6, rate);
        let length = self.length;
        let reflection = ((0.0015 + 0.006 * distance) * rate) as usize;
        let mut response = [0.0f32; MAX_LENGTH];
        for (index, slot) in response.iter_mut().take(length).enumerate() {
            let mut sample = if index == 0 { 1.0 } else { 0.0 };
            // A step back lets the room in: one reflection off the floor.
            if index == reflection {
                sample += 0.45 * distance;
            }
            sample = low.process(sample);
            sample = thump.process(sample);
            sample = presence.process(sample);
            sample = fall[0].process(sample);
            *slot = fall[1].process(sample);
        }
        let fade = length / 4;
        for index in 0..fade {
            response[length - 1 - index] *= index as f32 / fade as f32;
        }
        let unity = crate::rbj::level_at(&response[..length], 1_000.0, rate).max(1e-6);
        for (reversed, sample) in self
            .response
            .iter_mut()
            .zip(response[..length].iter().rev())
        {
            *reversed = sample / unity;
        }
        self.dirty = false;
    }
}

impl AudioEffect for CabinetEffect {
    fn supports_level_meter(&self) -> bool {
        true
    }

    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate as u32)
    }

    fn effect_type(&self) -> EffectType {
        EffectType::Cabinet
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        CABINET_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = CABINET_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let value = value.clamp(descriptor.min, descriptor.max);
        if self.params[index] != value {
            self.params[index] = value;
            self.dirty |= matches!(index, param::MODEL | param::MIC | param::DISTANCE);
            self.quiet.wake();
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
        // Once its history is silent, so is everything it gives.
        let hold = self.length as f32 / self.sample_rate + 0.05;
        let fade_step = 1.0 / (FADE_SECONDS * self.sample_rate);
        let mix = self.params[param::MIX];
        let output = 10f32.powf(self.params[param::OUTPUT] / 20.0);
        if self.quiet.rests(heard_nothing, hold, self.sample_rate) {
            self.knobs.jump([mix, output]);
            self.heard = false;
            self.fade = 0.0;
            return;
        }
        // One change at a time: a knob still turning is taken up once the
        // last fade is over.
        if self.dirty && self.fade <= 0.0 {
            if self.heard {
                std::mem::swap(&mut self.previous, &mut self.response);
                self.fade = 1.0;
            }
            self.build();
        }
        self.heard = true;
        let length = self.length;
        for frame in buffer.chunks_exact_mut(channels) {
            let [mix, output] = self.knobs.frame([mix, output]);
            for (channel, sample) in frame.iter_mut().take(2).enumerate() {
                let dry = if sample.is_finite() { *sample } else { 0.0 };
                let history = &mut self.history[channel];
                history[self.write] = dry;
                history[self.write + length] = dry;
                let recent = &history[self.write + 1..self.write + 1 + length];
                let through = |response: &[f32]| -> f32 {
                    recent
                        .iter()
                        .zip(response)
                        .map(|(input, tap)| input * tap)
                        .sum()
                };
                let mut wet = through(&self.response);
                if self.fade > 0.0 {
                    wet += (through(&self.previous) - wet) * self.fade;
                }
                *sample = (dry * (1.0 - mix) + wet * mix) * output;
            }
            self.write = (self.write + 1) % length;
            self.fade = (self.fade - fade_step).max(0.0);
        }
        self.quiet.note(heard_nothing, buffer, channels);
    }

    fn reset(&mut self) {
        self.quiet.wake();
        self.knobs.reset();
        self.heard = false;
        self.fade = 0.0;
        self.history
            .iter_mut()
            .for_each(|history| history.fill(0.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    fn tone(hz: f32, edits: &[(usize, f32)]) -> f32 {
        let mut cabinet = CabinetEffect::new(RATE);
        for &(index, value) in edits {
            cabinet.set_param(index, value);
        }
        let mut buffer: Vec<f32> = (0..24_000)
            .flat_map(|i| {
                let s = (i as f32 * std::f32::consts::TAU * hz / RATE).sin() * 0.5;
                [s, s]
            })
            .collect();
        cabinet.process(&mut buffer, 2);
        let left: Vec<f32> = buffer[24_000..].iter().step_by(2).copied().collect();
        2.0 * crate::rbj::level_at(&left, hz, RATE) / left.len() as f32
    }

    #[test]
    fn the_cabinet_keeps_the_middle_and_cuts_the_top_and_the_deep_bass() {
        let middle = tone(1_000.0, &[]);
        assert!((middle - 0.5).abs() < 0.05, "{middle}");
        assert!(tone(12_000.0, &[]) < 0.05);
        assert!(tone(30.0, &[]) < 0.2);
    }

    #[test]
    fn a_turned_output_glides_instead_of_clicking() {
        let mut cabinet = CabinetEffect::new(RATE);
        cabinet.set_param(param::MIX, 0.0);
        let mut first = vec![0.5_f32; 128];
        cabinet.process(&mut first, 1);
        cabinet.set_param(param::OUTPUT, -24.0);
        let mut next = vec![0.5_f32; 128];
        cabinet.process(&mut next, 1);
        assert!((next[0] - first[127]).abs() < 0.01, "{}", next[0]);
    }

    #[test]
    fn a_mic_off_the_centre_is_darker() {
        let centre = tone(4_000.0, &[(param::MIC, 0.0)]);
        let edge = tone(4_000.0, &[(param::MIC, 1.0)]);
        assert!(edge < 0.7 * centre, "{centre} {edge}");
    }

    #[test]
    fn a_dry_mix_passes_the_signal_untouched() {
        let dry = tone(12_000.0, &[(param::MIX, 0.0)]);
        assert!((dry - 0.5).abs() < 0.01, "{dry}");
    }
}
