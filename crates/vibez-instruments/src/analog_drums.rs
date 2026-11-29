//! Analog Drums: eight drum voices synthesized from oscillators and noise,
//! played on the General MIDI drum notes.

use vibez_core::effect::ParamDescriptor;
use vibez_core::midi::InstrumentKind;

pub mod param {
    pub const TUNE: usize = 0;
    pub const KICK_DECAY: usize = 1;
    pub const KICK_SWEEP: usize = 2;
    pub const SNARE_DECAY: usize = 3;
    pub const SNARE_SNAP: usize = 4;
    pub const HAT_DECAY: usize = 5;
    pub const TOM_DECAY: usize = 6;
    pub const CYMBAL_DECAY: usize = 7;
    pub const DRIVE: usize = 8;
    pub const VOLUME_DB: usize = 9;
    pub const COUNT: usize = 10;
}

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

pub static ANALOG_DRUMS_PARAMS: &[ParamDescriptor] = &[
    knob("Tune", -12.0, 12.0, 0.0, "st"),
    knob("Kick Decay", 0.05, 1.5, 0.45, "s"),
    knob("Kick Sweep", 0.0, 1.0, 0.5, ""),
    knob("Snare Decay", 0.04, 0.8, 0.18, "s"),
    knob("Snare Snap", 0.0, 1.0, 0.6, ""),
    knob("Hat Decay", 0.01, 0.2, 0.05, "s"),
    knob("Tom Decay", 0.08, 1.2, 0.35, "s"),
    knob("Cym Decay", 0.2, 4.0, 1.4, "s"),
    knob("Drive", 0.0, 1.0, 0.15, ""),
    knob("Volume", -60.0, 6.0, -6.0, "dB"),
];

/// One drum of the kit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drum {
    Kick,
    Snare,
    Clap,
    ClosedHat,
    OpenHat,
    LowTom,
    HighTom,
    Cymbal,
}

impl Drum {
    pub const ALL: [Drum; 8] = [
        Drum::Kick,
        Drum::Snare,
        Drum::Clap,
        Drum::ClosedHat,
        Drum::OpenHat,
        Drum::LowTom,
        Drum::HighTom,
        Drum::Cymbal,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Drum::Kick => "Kick",
            Drum::Snare => "Snare",
            Drum::Clap => "Clap",
            Drum::ClosedHat => "Closed Hat",
            Drum::OpenHat => "Open Hat",
            Drum::LowTom => "Low Tom",
            Drum::HighTom => "High Tom",
            Drum::Cymbal => "Cymbal",
        }
    }

    /// The note the drum is written on.
    pub fn note(self) -> u8 {
        match self {
            Drum::Kick => 36,
            Drum::Snare => 38,
            Drum::Clap => 39,
            Drum::ClosedHat => 42,
            Drum::LowTom => 45,
            Drum::OpenHat => 46,
            Drum::Cymbal => 49,
            Drum::HighTom => 50,
        }
    }

    /// The drum a note plays; the neighbouring General MIDI notes of a drum
    /// play it too.
    pub fn from_note(note: u8) -> Option<Self> {
        match note {
            35 | 36 => Some(Drum::Kick),
            38 | 40 => Some(Drum::Snare),
            39 => Some(Drum::Clap),
            42 | 44 => Some(Drum::ClosedHat),
            46 => Some(Drum::OpenHat),
            41 | 43 | 45 => Some(Drum::LowTom),
            47 | 48 | 50 => Some(Drum::HighTom),
            49 | 51 | 57 => Some(Drum::Cymbal),
            _ => None,
        }
    }

    /// Seconds the drum takes to fall by 60 dB with these parameters.
    pub fn decay_seconds(self, params: &[f32; param::COUNT]) -> f32 {
        match self {
            Drum::Kick => params[param::KICK_DECAY],
            Drum::Snare => params[param::SNARE_DECAY],
            Drum::Clap => params[param::SNARE_DECAY] * 1.4,
            Drum::ClosedHat => params[param::HAT_DECAY],
            Drum::OpenHat => params[param::HAT_DECAY] * 8.0,
            Drum::LowTom | Drum::HighTom => params[param::TOM_DECAY],
            Drum::Cymbal => params[param::CYMBAL_DECAY],
        }
    }
}

/// Frequencies of the square waves that make the metal of hats and cymbal.
const METAL_HZ: [f32; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];
/// A voice quieter than this is over.
const SILENCE: f32 = 1e-4;
/// Time constant that carries a retriggered voice's last sample down to zero.
const DECLICK_SECONDS: f32 = 0.002;
/// Time a closed hat takes to choke the open one.
const CHOKE_SECONDS: f32 = 0.008;
const CLAP_BURST_SECONDS: f32 = 0.011;

#[derive(Debug, Clone, Copy, Default)]
struct Voice {
    active: bool,
    velocity: f32,
    age: u32,
    envelope: f32,
    choked: bool,
    phase: f32,
    metal: [f32; METAL_HZ.len()],
    low: f32,
    band: f32,
    noise: u32,
    last: f32,
    tail: f32,
}

impl Voice {
    fn white(&mut self) -> f32 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        (self.noise as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    /// A two-pole state-variable filter's low, band and high outputs.
    fn filter(&mut self, input: f32, frequency: f32, damping: f32, rate: f32) -> (f32, f32, f32) {
        let g = (std::f32::consts::PI * (frequency / rate).min(0.45)).tan();
        let high = (input - (damping + g) * self.band - self.low) / (1.0 + damping * g + g * g);
        let band = g * high + self.band;
        let low = g * band + self.low;
        self.band = g * high + band;
        self.low = g * band + low;
        (low, band, high)
    }

    fn tone(&mut self, frequency: f32, rate: f32) -> f32 {
        let value = (std::f32::consts::TAU * self.phase).sin();
        self.phase = (self.phase + frequency / rate).fract();
        value
    }

    fn metal(&mut self, tune: f32, rate: f32) -> f32 {
        let mut sum = 0.0;
        for (phase, frequency) in self.metal.iter_mut().zip(METAL_HZ) {
            sum += if *phase < 0.5 { 1.0 } else { -1.0 };
            *phase = (*phase + frequency * tune / rate).fract();
        }
        sum / METAL_HZ.len() as f32
    }

    fn next(&mut self, drum: Drum, params: &[f32; param::COUNT], rate: f32) -> f32 {
        let tail = self.tail;
        self.tail *= (-1.0 / (DECLICK_SECONDS * rate)).exp();
        if !self.active {
            if self.tail.abs() < SILENCE {
                self.tail = 0.0;
            }
            return tail;
        }
        let seconds = self.age as f32 / rate;
        let tune = 2f32.powf(params[param::TUNE] / 12.0);
        let raw = match drum {
            Drum::Kick => {
                let sweep = params[param::KICK_SWEEP] * 4.0 * (-seconds / 0.025).exp();
                self.tone(48.0 * tune * (1.0 + sweep), rate)
            }
            Drum::Snare => {
                let snap = params[param::SNARE_SNAP];
                let body = self.tone(185.0 * tune, rate) * (-seconds / 0.04).exp();
                let noise = self.white();
                let (_, _, high) = self.filter(noise, 1_500.0 * tune, 1.2, rate);
                body * (1.0 - snap) + high * snap * 0.8
            }
            Drum::Clap => {
                let noise = self.white();
                let (_, band, _) = self.filter(noise, 1_100.0 * tune, 0.7, rate);
                // Three quick slaps ahead of the tail.
                let burst = if seconds < CLAP_BURST_SECONDS * 3.0 {
                    1.0 - (seconds / CLAP_BURST_SECONDS).fract() * 0.85
                } else {
                    1.0
                };
                band * burst * 0.9
            }
            Drum::ClosedHat | Drum::OpenHat => {
                let metal = self.metal(tune, rate);
                let (_, _, high) = self.filter(metal, 7_500.0 * tune, 0.9, rate);
                high * 0.9
            }
            Drum::LowTom | Drum::HighTom => {
                let base = if drum == Drum::LowTom { 95.0 } else { 160.0 };
                let sweep = 0.6 * (-seconds / 0.05).exp();
                self.tone(base * tune * (1.0 + sweep), rate) * 0.85
            }
            Drum::Cymbal => {
                let metal = self.metal(tune * 1.35, rate) + self.white() * 0.25;
                let (_, _, high) = self.filter(metal, 5_000.0 * tune, 1.1, rate);
                high * 0.6
            }
        };
        let seconds_to_silence = if self.choked {
            CHOKE_SECONDS
        } else {
            drum.decay_seconds(params)
        };
        let output = raw * self.envelope * self.velocity;
        // 60 dB over the decay time.
        self.envelope *= (-6.908 / (seconds_to_silence * rate)).exp();
        self.age = self.age.saturating_add(1);
        if self.envelope < SILENCE {
            self.active = false;
        }
        self.last = output;
        output + tail
    }

    fn trigger(&mut self, velocity: u8, seed: u32) {
        let tail = if self.active {
            self.last + self.tail
        } else {
            self.tail
        };
        *self = Voice {
            active: true,
            velocity: f32::from(velocity) / 127.0,
            envelope: 1.0,
            noise: seed,
            tail,
            ..Voice::default()
        };
    }

    fn sounding(&self) -> bool {
        self.active || self.tail != 0.0
    }
}

/// The kit's soft clipper: identity at no drive, thicker and level-matched
/// as it rises.
pub fn drive(sample: f32, amount: f32) -> f32 {
    if amount <= 0.0 {
        return sample;
    }
    let gain = 1.0 + amount * 5.0;
    let shaped = (sample * gain).tanh() / gain.tanh();
    sample + (shaped - sample) * amount
}

pub struct AnalogDrums {
    params: [f32; param::COUNT],
    voices: [Voice; Drum::ALL.len()],
    gain: f32,
    sample_rate: f32,
}

impl AnalogDrums {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 1.0 {
            sample_rate
        } else {
            48_000.0
        };
        let params: [f32; param::COUNT] =
            std::array::from_fn(|index| ANALOG_DRUMS_PARAMS[index].default);
        Self {
            params,
            voices: [Voice::default(); Drum::ALL.len()],
            gain: 10f32.powf(params[param::VOLUME_DB] / 20.0),
            sample_rate,
        }
    }
}

impl crate::Instrument for AnalogDrums {
    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate as u32)
    }

    fn instrument_kind(&self) -> InstrumentKind {
        InstrumentKind::AnalogDrums
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        ANALOG_DRUMS_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = ANALOG_DRUMS_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        self.params[index] = value.clamp(descriptor.min, descriptor.max);
        true
    }

    fn get_param(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    fn note_on(&mut self, pitch: u8, velocity: u8) {
        let Some(drum) = Drum::from_note(pitch) else {
            return;
        };
        if velocity == 0 {
            return;
        }
        if drum == Drum::ClosedHat {
            self.voices[Drum::OpenHat as usize].choked = true;
        }
        // The same hit always draws the same noise, so renders repeat.
        let seed = 0x9E37_79B9_u32.wrapping_mul(drum as u32 + 1) | 1;
        self.voices[drum as usize].trigger(velocity, seed);
    }

    /// Drums ring for their own decay, however short the note.
    fn note_off(&mut self, _pitch: u8) {}

    fn render(&mut self, buffer: &mut [f32], channels: usize) {
        let target = 10f32.powf(self.params[param::VOLUME_DB] / 20.0);
        if !self.voices.iter().any(Voice::sounding) {
            self.gain = target;
            return;
        }
        let smoothing = 1.0 - (-1.0 / (0.01 * self.sample_rate)).exp();
        let amount = self.params[param::DRIVE];
        for frame in buffer.chunks_exact_mut(channels.max(1)) {
            self.gain += (target - self.gain) * smoothing;
            let mut mix = 0.0;
            for (drum, voice) in Drum::ALL.into_iter().zip(&mut self.voices) {
                if voice.sounding() {
                    mix += voice.next(drum, &self.params, self.sample_rate);
                }
            }
            let sample = drive(mix, amount) * self.gain;
            for channel in frame {
                *channel += sample;
            }
        }
    }

    fn reset(&mut self) {
        self.voices = [Voice::default(); Drum::ALL.len()];
        self.gain = 10f32.powf(self.params[param::VOLUME_DB] / 20.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Instrument;

    fn hit(drums: &mut AnalogDrums, note: u8, frames: usize) -> Vec<f32> {
        drums.note_on(note, 127);
        let mut buffer = vec![0.0; frames];
        drums.render(&mut buffer, 1);
        buffer
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0, |top, s| top.max(s.abs()))
    }

    #[test]
    fn every_drum_sounds_on_its_note_and_ends() {
        for drum in Drum::ALL {
            assert_eq!(Drum::from_note(drum.note()), Some(drum));
            let mut drums = AnalogDrums::new(48_000.0);
            let output = hit(&mut drums, drum.note(), 48_000 * 6);
            assert!(output.iter().all(|s| s.is_finite()), "{}", drum.name());
            let loudest = peak(&output);
            assert!((0.03..1.5).contains(&loudest), "{} {loudest}", drum.name());
            assert_eq!(peak(&output[48_000 * 5..]), 0.0, "{}", drum.name());
        }
    }

    #[test]
    fn other_notes_stay_silent() {
        let mut drums = AnalogDrums::new(48_000.0);
        assert_eq!(peak(&hit(&mut drums, 60, 4_800)), 0.0);
    }

    #[test]
    fn note_off_does_not_cut_a_drum() {
        let mut drums = AnalogDrums::new(48_000.0);
        drums.note_on(36, 100);
        drums.note_off(36);
        let mut buffer = vec![0.0; 4_800];
        drums.render(&mut buffer, 1);
        assert!(peak(&buffer[2_400..]) > 0.01);
    }

    #[test]
    fn a_closed_hat_chokes_the_open_one() {
        let ring = |choke: bool| {
            let mut drums = AnalogDrums::new(48_000.0);
            hit(&mut drums, 46, 960);
            if choke {
                hit(&mut drums, 42, 960);
            }
            let mut buffer = vec![0.0; 4_800];
            drums.render(&mut buffer, 1);
            peak(&buffer[2_400..])
        };
        assert!(ring(false) > 0.001);
        assert!(ring(true) < ring(false) * 0.1);
    }

    #[test]
    fn renders_repeat_and_do_not_depend_on_the_block_size() {
        let mut whole = AnalogDrums::new(48_000.0);
        let expected = hit(&mut whole, 38, 4_800);
        let mut pieces = AnalogDrums::new(48_000.0);
        pieces.note_on(38, 127);
        let mut actual = vec![0.0; 4_800];
        for block in actual.chunks_mut(37) {
            pieces.render(block, 1);
        }
        assert_eq!(expected, actual);
    }

    #[test]
    fn retriggering_does_not_jump() {
        let mut drums = AnalogDrums::new(48_000.0);
        let first = hit(&mut drums, 36, 1_003);
        let second = hit(&mut drums, 36, 4);
        let step = (second[0] - first[1_002]).abs();
        assert!(step < 0.05, "{step}");
    }
}
