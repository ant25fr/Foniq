//! Analog Drums: eight drum voices synthesized from oscillators and noise,
//! played on the General MIDI drum notes.

use foniq_core::effect::ParamDescriptor;
use foniq_core::midi::InstrumentKind;

use crate::pitch_bend::PitchBend;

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
    pub const KICK_PITCH: usize = 10;
    pub const KICK_CLICK: usize = 11;
    pub const SNARE_TONE: usize = 12;
    pub const HAT_TONE: usize = 13;
    pub const KICK_LEVEL: usize = 14;
    pub const SNARE_LEVEL: usize = 15;
    pub const CLAP_LEVEL: usize = 16;
    pub const HAT_LEVEL: usize = 17;
    pub const TOM_LEVEL: usize = 18;
    pub const CYMBAL_LEVEL: usize = 19;
    pub const CLAP_TONE: usize = 20;
    pub const CLAP_SPREAD: usize = 21;
    pub const OPEN_HAT: usize = 22;
    pub const TOM_TUNE: usize = 23;
    pub const TOM_SWEEP: usize = 24;
    pub const CYMBAL_TONE: usize = 25;
    pub const KICK_ATTACK: usize = 26;
    pub const KICK_SUSTAIN: usize = 27;
    pub const KICK_RELEASE: usize = 28;
    pub const SNARE_ATTACK: usize = 29;
    pub const SNARE_SUSTAIN: usize = 30;
    pub const SNARE_RELEASE: usize = 31;
    pub const CLAP_ATTACK: usize = 32;
    pub const CLAP_SUSTAIN: usize = 33;
    pub const CLAP_RELEASE: usize = 34;
    pub const HAT_ATTACK: usize = 35;
    pub const HAT_SUSTAIN: usize = 36;
    pub const HAT_RELEASE: usize = 37;
    pub const TOM_ATTACK: usize = 38;
    pub const TOM_SUSTAIN: usize = 39;
    pub const TOM_RELEASE: usize = 40;
    pub const CYMBAL_ATTACK: usize = 41;
    pub const CYMBAL_SUSTAIN: usize = 42;
    pub const CYMBAL_RELEASE: usize = 43;
    /// Added after the others: saved kits keep their places.
    pub const CLAP_DECAY: usize = 44;
    pub const COUNT: usize = 45;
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
    knob("Kick Pitch", 30.0, 90.0, 48.0, "Hz"),
    knob("Kick Click", 0.0, 1.0, 0.0, ""),
    knob("Snare Tone", 120.0, 300.0, 185.0, "Hz"),
    knob("Hat Tone", 3_000.0, 12_000.0, 7_500.0, "Hz"),
    knob("Kick Level", -36.0, 6.0, 0.0, "dB"),
    knob("Snare Level", -36.0, 6.0, 0.0, "dB"),
    knob("Clap Level", -36.0, 6.0, 0.0, "dB"),
    knob("Hat Level", -36.0, 6.0, 0.0, "dB"),
    knob("Tom Level", -36.0, 6.0, 0.0, "dB"),
    knob("Cym Level", -36.0, 6.0, 0.0, "dB"),
    knob("Clap Tone", 500.0, 3_000.0, 1_100.0, "Hz"),
    knob("Clap Spread", 0.005, 0.03, 0.011, "s"),
    knob("Open Length", 2.0, 16.0, 8.0, "x"),
    knob("Tom Tune", -12.0, 12.0, 0.0, "st"),
    knob("Tom Sweep", 0.0, 1.0, 0.6, ""),
    knob("Cym Tone", -12.0, 12.0, 0.0, "st"),
    knob("Kick Attack", 0.0, 0.5, 0.0, "s"),
    knob("Kick Sustain", 0.0, 1.0, 0.0, ""),
    knob("Kick Release", 0.005, 3.0, 0.1, "s"),
    knob("Snare Attack", 0.0, 0.5, 0.0, "s"),
    knob("Snare Sustain", 0.0, 1.0, 0.0, ""),
    knob("Snare Release", 0.005, 3.0, 0.1, "s"),
    knob("Clap Attack", 0.0, 0.5, 0.0, "s"),
    knob("Clap Sustain", 0.0, 1.0, 0.0, ""),
    knob("Clap Release", 0.005, 3.0, 0.1, "s"),
    knob("Hat Attack", 0.0, 0.5, 0.0, "s"),
    knob("Hat Sustain", 0.0, 1.0, 0.0, ""),
    knob("Hat Release", 0.005, 3.0, 0.1, "s"),
    knob("Tom Attack", 0.0, 0.5, 0.0, "s"),
    knob("Tom Sustain", 0.0, 1.0, 0.0, ""),
    knob("Tom Release", 0.005, 3.0, 0.1, "s"),
    knob("Cym Attack", 0.0, 0.5, 0.0, "s"),
    knob("Cym Sustain", 0.0, 1.0, 0.0, ""),
    knob("Cym Release", 0.005, 3.0, 0.1, "s"),
    knob("Clap Decay", 0.056, 1.12, 0.252, "s"),
];

/// The clap once rang 1.4 times as long as the snare's decay.
const OLD_CLAP_TIMES: f32 = 1.4;

/// Gives a kit saved before the clap had its own decay the one it was heard
/// with. A complete or empty kit is left as it is.
pub fn upgrade_params(saved: &mut Vec<f32>) {
    if saved.len() <= param::SNARE_DECAY || saved.len() > param::CLAP_DECAY {
        return;
    }
    let clap = saved[param::SNARE_DECAY] * OLD_CLAP_TIMES;
    let missing = ANALOG_DRUMS_PARAMS[saved.len()..param::CLAP_DECAY]
        .iter()
        .map(|d| d.default);
    saved.extend(missing);
    saved.push(clap);
}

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

    /// The control that sets how loud the drum is in the kit.
    pub fn level_param(self) -> usize {
        match self {
            Drum::Kick => param::KICK_LEVEL,
            Drum::Snare => param::SNARE_LEVEL,
            Drum::Clap => param::CLAP_LEVEL,
            Drum::ClosedHat | Drum::OpenHat => param::HAT_LEVEL,
            Drum::LowTom | Drum::HighTom => param::TOM_LEVEL,
            Drum::Cymbal => param::CYMBAL_LEVEL,
        }
    }

    /// The first of the drum's Attack, Sustain and Release controls.
    fn envelope_param(self) -> usize {
        param::KICK_ATTACK + 3 * (self.level_param() - param::KICK_LEVEL)
    }

    /// Seconds the drum takes to fall by 60 dB with these parameters.
    pub fn decay_seconds(self, params: &[f32; param::COUNT]) -> f32 {
        match self {
            Drum::Kick => params[param::KICK_DECAY],
            Drum::Snare => params[param::SNARE_DECAY],
            Drum::Clap => params[param::CLAP_DECAY],
            Drum::ClosedHat => params[param::HAT_DECAY],
            Drum::OpenHat => params[param::HAT_DECAY] * params[param::OPEN_HAT],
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
/// The shortest a hit takes to come in: a quicker rise cracks, above all on
/// the drums made of noise.
const SHORTEST_ATTACK_SECONDS: f32 = 0.0015;
/// Time a drum struck again takes to let the previous hit go.
const HANDOVER_SECONDS: f32 = 0.008;

#[derive(Debug, Clone, Copy, Default)]
struct Voice {
    active: bool,
    velocity: f32,
    age: u32,
    envelope: f32,
    choked: bool,
    /// The key is up: a sustained drum is fading out.
    released: bool,
    /// What the release, or a choke of a sustained drum, has left.
    fade: f32,
    /// The attack as it was when struck: moving it must not jump the level of
    /// a sounding drum.
    attack: f32,
    /// The sustain level as it was when struck, for the same reason.
    sustain: f32,
    /// Samples since a newer hit took the drum's place; 0 while it has it.
    leaving: u32,
    /// The level the drum was heard at when this hit took over; the attack
    /// rises from there, so that a drum struck again never drops.
    from: f32,
    /// The level now, for the next hit to start from.
    level: f32,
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

    /// The next sample; `bend` scales every frequency of the drum, from the
    /// pitch wheel and the vibrato.
    fn next(&mut self, drum: Drum, params: &[f32; param::COUNT], rate: f32, bend: f32) -> f32 {
        let tail = self.tail;
        self.tail *= (-1.0 / (DECLICK_SECONDS * rate)).exp();
        if !self.active {
            if self.tail.abs() < SILENCE {
                self.tail = 0.0;
            }
            return tail;
        }
        let seconds = self.age as f32 / rate;
        let tune = 2f32.powf(params[param::TUNE] / 12.0) * bend;
        let raw = match drum {
            Drum::Kick => {
                let sweep = params[param::KICK_SWEEP] * 4.0 * (-seconds / 0.025).exp();
                let body = self.tone(params[param::KICK_PITCH] * tune * (1.0 + sweep), rate);
                // The beater: a few milliseconds of bright noise on top.
                let click = params[param::KICK_CLICK];
                if click > 0.0 && seconds < 0.02 {
                    let noise = self.white();
                    let (_, _, high) = self.filter(noise, 3_000.0, 1.0, rate);
                    body + high * click * (-seconds / 0.003).exp()
                } else {
                    body
                }
            }
            Drum::Snare => {
                let snap = params[param::SNARE_SNAP];
                let body =
                    self.tone(params[param::SNARE_TONE] * tune, rate) * (-seconds / 0.04).exp();
                let noise = self.white();
                let (_, _, high) = self.filter(noise, 1_500.0 * tune, 1.2, rate);
                body * (1.0 - snap) + high * snap * 0.8
            }
            Drum::Clap => {
                let noise = self.white();
                let (_, band, _) = self.filter(noise, params[param::CLAP_TONE] * tune, 0.7, rate);
                // Three quick slaps ahead of the tail.
                let spread = params[param::CLAP_SPREAD];
                let burst = if seconds < spread * 3.0 {
                    1.0 - (seconds / spread).fract() * 0.85
                } else {
                    1.0
                };
                band * burst * 0.9
            }
            Drum::ClosedHat | Drum::OpenHat => {
                let metal = self.metal(tune, rate);
                let (_, _, high) = self.filter(metal, params[param::HAT_TONE] * tune, 0.9, rate);
                high * 0.9
            }
            Drum::LowTom | Drum::HighTom => {
                let base = if drum == Drum::LowTom { 95.0 } else { 160.0 };
                let base = base * 2f32.powf(params[param::TOM_TUNE] / 12.0);
                let sweep = params[param::TOM_SWEEP] * (-seconds / 0.05).exp();
                self.tone(base * tune * (1.0 + sweep), rate) * 0.85
            }
            Drum::Cymbal => {
                let metal = self.metal(tune * 1.35, rate) + self.white() * 0.25;
                // The cymbal sits two thirds of the hats' brightness.
                let bright = params[param::HAT_TONE] * 2.0 / 3.0
                    * 2f32.powf(params[param::CYMBAL_TONE] / 12.0);
                let (_, _, high) = self.filter(metal, bright * tune, 1.1, rate);
                high * 0.6
            }
        };
        let seconds_to_silence = if self.choked {
            CHOKE_SECONDS
        } else {
            drum.decay_seconds(params)
        };
        // 0 dB is a gain of exactly one, so an older kit sounds as it did.
        let level = 10f32.powf(params[drum.level_param()] / 20.0);
        let first = drum.envelope_param();
        let release = params[first + 2];
        if self.age == 0 {
            self.attack = params[first];
            self.sustain = params[first + 1];
        }
        let sustain = self.sustain;
        // Only a set attack holds the decay back; the fade-in alone leaves the
        // drum's fall where it was.
        let rising = seconds < self.attack;
        let along = (seconds / self.attack.max(SHORTEST_ATTACK_SECONDS)).min(1.0);
        let ease = |x: f32| 0.5 - 0.5 * (std::f32::consts::PI * x).cos();
        let rise = ease(along);
        // The decay falls towards the sustain level, which is zero unless set.
        let body = sustain + (1.0 - sustain) * self.envelope;
        let target = body * self.velocity * level;
        self.level = (self.from + (target - self.from) * rise) * self.fade;
        let mut output = raw * self.level;
        // A hit that has been replaced fades out along a smooth curve.
        let handover = HANDOVER_SECONDS * rate;
        // Over the same time the new hit's own sound comes in, the two
        // crossing whatever their waves are doing.
        if self.from > 0.0 {
            output *= ease((self.age as f32 / handover).min(1.0));
        }
        if self.leaving > 0 {
            output *= 1.0 - ease((self.leaving as f32 / handover).min(1.0));
            self.leaving = self.leaving.saturating_add(1);
        }
        // 60 dB over the decay time.
        if !rising {
            self.envelope *= (-6.908 / (seconds_to_silence * rate)).exp();
        }
        if sustain > 0.0 && (self.released || self.choked) {
            let over = if self.choked { CHOKE_SECONDS } else { release };
            self.fade *= (-6.908 / (over * rate)).exp();
        }
        self.age = self.age.saturating_add(1);
        // Left to shrink under a held sustain, it would turn subnormal.
        if self.envelope < 1e-9 {
            self.envelope = 0.0;
        }
        if (sustain + (1.0 - sustain) * self.envelope) * self.fade < SILENCE
            || self.leaving as f32 > handover
        {
            self.active = false;
        }
        self.last = output;
        output + tail
    }

    /// Starts a hit, on top of the fading end `tail` of one that was dropped.
    fn trigger(&mut self, velocity: u8, seed: u32, tail: f32) {
        *self = Voice {
            active: true,
            velocity: f32::from(velocity) / 127.0,
            envelope: 1.0,
            fade: 1.0,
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
    /// The previous hit of each drum, fading out under the new one.
    leaving: [Voice; Drum::ALL.len()],
    gain: f32,
    sample_rate: f32,
    /// The pitch wheel and vibrato, which tune the whole kit.
    bend: PitchBend,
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
            leaving: [Voice::default(); Drum::ALL.len()],
            gain: 10f32.powf(params[param::VOLUME_DB] / 20.0),
            sample_rate,
            bend: PitchBend::new(sample_rate),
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
        // A silent kit has nothing to glide: the next hit starts there.
        if index == param::VOLUME_DB
            && !self.voices.iter().chain(&self.leaving).any(Voice::sounding)
        {
            self.gain = 10f32.powf(self.params[index] / 20.0);
        }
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
        let voice = &mut self.voices[drum as usize];
        let mut tail = voice.tail;
        if voice.active {
            // A third hit within the handover drops the oldest, whose last
            // sample is carried down to zero.
            let leaving = &mut self.leaving[drum as usize];
            if leaving.active {
                tail += leaving.last;
            }
            *leaving = Voice {
                leaving: 1,
                // Its own declick tail passes to the new hit.
                tail: 0.0,
                ..*voice
            };
        }
        let from = if voice.active { voice.level } else { 0.0 };
        voice.trigger(velocity, seed, tail);
        voice.from = from;
    }

    /// Drums ring for their own decay, however short the note; only one with
    /// a sustain level holds while the key is down.
    fn note_off(&mut self, pitch: u8) {
        if let Some(drum) = Drum::from_note(pitch) {
            self.voices[drum as usize].released = true;
        }
    }

    fn set_pitch_bend(&mut self, semitones: f32) {
        self.bend.set(semitones);
    }

    fn set_modulation(&mut self, amount: f32) {
        self.bend.set_modulation(amount);
    }

    fn render(&mut self, buffer: &mut [f32], channels: usize) {
        let target = 10f32.powf(self.params[param::VOLUME_DB] / 20.0);
        if !self.voices.iter().chain(&self.leaving).any(Voice::sounding) {
            self.gain = target;
            // A silent kit takes the wheel at once, ready for the next hit.
            self.bend.snap();
            return;
        }
        let smoothing = 1.0 - (-1.0 / (0.01 * self.sample_rate)).exp();
        let amount = self.params[param::DRIVE];
        for frame in buffer.chunks_exact_mut(channels.max(1)) {
            self.gain += (target - self.gain) * smoothing;
            let semitones = self.bend.tick();
            let bend = if semitones == 0.0 {
                1.0
            } else {
                2f32.powf(semitones / 12.0)
            };
            let mut mix = 0.0;
            for voices in [&mut self.voices, &mut self.leaving] {
                for (drum, voice) in Drum::ALL.into_iter().zip(voices) {
                    if voice.sounding() {
                        mix += voice.next(drum, &self.params, self.sample_rate, bend);
                    }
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
        self.leaving = self.voices;
        self.gain = 10f32.powf(self.params[param::VOLUME_DB] / 20.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Instrument;

    #[test]
    fn a_volume_set_before_playing_holds_from_the_first_hit() {
        let mut drums = AnalogDrums::new(48_000.0);
        drums.set_param(param::VOLUME_DB, -60.0);
        let peak = hit(&mut drums, 36, 2_000)
            .iter()
            .fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak < 0.01, "{peak}");
    }

    fn hit(drums: &mut AnalogDrums, note: u8, frames: usize) -> Vec<f32> {
        drums.note_on(note, 127);
        let mut buffer = vec![0.0; frames];
        drums.render(&mut buffer, 1);
        buffer
    }

    #[test]
    fn the_pitch_wheel_tunes_the_kit() {
        let level_tom = |bend: f32| {
            let mut drums = AnalogDrums::new(48_000.0);
            drums.set_pitch_bend(bend);
            let tail = hit(&mut drums, Drum::LowTom.note(), 24_000);
            // The tom's body after its sweep, at 95 Hz or a whole tone up.
            let body = &tail[9_600..];
            (
                level_at(body, 95.0),
                level_at(body, 95.0 * 2f32.powf(2.0 / 12.0)),
            )
        };
        let (rest_at_95, rest_up) = level_tom(0.0);
        let (bent_at_95, bent_up) = level_tom(2.0);
        assert!(rest_at_95 > rest_up * 3.0, "{rest_at_95} {rest_up}");
        assert!(bent_up > bent_at_95 * 3.0, "{bent_up} {bent_at_95}");
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0, |top, s| top.max(s.abs()))
    }

    /// The level of `hz` in `samples` at 48 kHz.
    fn level_at(samples: &[f32], hz: f32) -> f32 {
        let w = std::f32::consts::TAU * hz / 48_000.0;
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (i, s) in samples.iter().enumerate() {
            re += s * (w * i as f32).cos();
            im += s * (w * i as f32).sin();
        }
        (re * re + im * im).sqrt()
    }

    #[test]
    fn kick_pitch_click_snare_and_hat_tone_change_their_drums() {
        let kick = |pitch: f32, click: f32| {
            let mut drums = AnalogDrums::new(48_000.0);
            drums.set_param(param::KICK_SWEEP, 0.0);
            drums.set_param(param::KICK_PITCH, pitch);
            drums.set_param(param::KICK_CLICK, click);
            hit(&mut drums, 36, 12_000)
        };
        let low = kick(40.0, 0.0);
        let high = kick(80.0, 0.0);
        assert!(level_at(&high, 80.0) > level_at(&high, 40.0));
        assert!(level_at(&low, 40.0) > level_at(&low, 80.0));
        // The click lives in the first milliseconds, high up.
        let clean = kick(48.0, 0.0);
        let clicked = kick(48.0, 1.0);
        assert!(level_at(&clicked[..480], 4_000.0) > 4.0 * level_at(&clean[..480], 4_000.0));
        assert_eq!(clean[2_000..], clicked[2_000..]);
        // A darker hat has less top.
        let hat = |tone: f32| {
            let mut drums = AnalogDrums::new(48_000.0);
            drums.set_param(param::HAT_TONE, tone);
            hit(&mut drums, 42, 2_400)
        };
        assert!(level_at(&hat(3_000.0), 3_000.0) > level_at(&hat(12_000.0), 3_000.0));
        let snare = |tone: f32| {
            let mut drums = AnalogDrums::new(48_000.0);
            drums.set_param(param::SNARE_SNAP, 0.0);
            drums.set_param(param::SNARE_TONE, tone);
            hit(&mut drums, 38, 4_800)
        };
        assert!(level_at(&snare(250.0), 250.0) > level_at(&snare(150.0), 250.0));
    }

    #[test]
    fn each_added_control_changes_its_own_drum_only() {
        let render = |drum: Drum, set: Option<(usize, f32)>| {
            let mut drums = AnalogDrums::new(48_000.0);
            if let Some((index, value)) = set {
                drums.set_param(index, value);
            }
            hit(&mut drums, drum.note(), 24_000)
        };
        for (index, value, changed) in [
            (param::KICK_LEVEL, -12.0, Drum::Kick),
            (param::SNARE_LEVEL, -12.0, Drum::Snare),
            (param::CLAP_LEVEL, -12.0, Drum::Clap),
            (param::HAT_LEVEL, -12.0, Drum::ClosedHat),
            (param::TOM_LEVEL, -12.0, Drum::LowTom),
            (param::CYMBAL_LEVEL, -12.0, Drum::Cymbal),
            (param::CLAP_TONE, 2_500.0, Drum::Clap),
            (param::CLAP_SPREAD, 0.025, Drum::Clap),
            (param::OPEN_HAT, 2.0, Drum::OpenHat),
            (param::TOM_TUNE, 7.0, Drum::HighTom),
            (param::TOM_SWEEP, 0.0, Drum::LowTom),
            (param::CYMBAL_TONE, -12.0, Drum::Cymbal),
        ] {
            assert_ne!(
                render(changed, None),
                render(changed, Some((index, value))),
                "{index}"
            );
            assert_eq!(
                render(Drum::Kick, None) == render(Drum::Kick, Some((index, value))),
                changed != Drum::Kick,
                "{index}"
            );
        }
    }

    #[test]
    fn a_sustain_holds_until_the_key_lifts_and_an_attack_fades_in() {
        for drum in Drum::ALL {
            let first = drum.envelope_param();
            let mut drums = AnalogDrums::new(48_000.0);
            drums.set_param(first + 1, 0.8);
            drums.set_param(first + 2, 0.02);
            hit(&mut drums, drum.note(), 48_000 * 5);
            let mut held = vec![0.0; 4_800];
            drums.render(&mut held, 1);
            assert!(peak(&held) > 0.01, "{}", drum.name());
            drums.note_off(drum.note());
            let mut after = vec![0.0; 9_600];
            drums.render(&mut after, 1);
            assert_eq!(peak(&after[4_800..]), 0.0, "{}", drum.name());

            let mut slow = AnalogDrums::new(48_000.0);
            slow.set_param(first, 0.2);
            let start = hit(&mut slow, drum.note(), 480);
            let mut quick = AnalogDrums::new(48_000.0);
            assert!(
                peak(&start) < 0.2 * peak(&hit(&mut quick, drum.note(), 480)),
                "{}",
                drum.name()
            );
        }
    }

    #[test]
    fn a_closed_hat_chokes_a_sustained_open_one() {
        let mut drums = AnalogDrums::new(48_000.0);
        drums.set_param(param::HAT_SUSTAIN, 1.0);
        hit(&mut drums, 46, 4_800);
        hit(&mut drums, 42, 4_800);
        drums.note_off(42);
        let mut buffer = vec![0.0; 9_600];
        drums.render(&mut buffer, 1);
        assert!(peak(&buffer[4_800..]) < 0.01);
    }

    /// A hit starts from silence, whatever the attack says, and moving the
    /// attack under a sounding drum does not jump.
    #[test]
    fn a_short_attack_does_not_crack() {
        for drum in Drum::ALL {
            let first = drum.envelope_param();
            for attack in [0.0, 0.000_2, 0.001] {
                let mut drums = AnalogDrums::new(48_000.0);
                drums.set_param(first, attack);
                let start = hit(&mut drums, drum.note(), 8);
                assert!(peak(&start) < 0.02, "{} {attack} {start:?}", drum.name());
            }
            let mut drums = AnalogDrums::new(48_000.0);
            let mut still = AnalogDrums::new(48_000.0);
            hit(&mut drums, drum.note(), 960);
            hit(&mut still, drum.note(), 960);
            drums.set_param(first, 0.5);
            let mut moved = vec![0.0; 480];
            let mut kept = vec![0.0; 480];
            drums.render(&mut moved, 1);
            still.render(&mut kept, 1);
            assert_eq!(moved, kept, "{}", drum.name());
        }
    }

    /// Striking a drum that still sounds loud must not cut its wave short.
    /// The kick is a low sine, on which any corner is heard as a click.
    #[test]
    fn striking_a_sustained_drum_again_does_not_crack() {
        let bend = |samples: &[f32]| {
            samples
                .windows(3)
                .fold(0.0f32, |m, w| m.max((w[2] - 2.0 * w[1] + w[0]).abs()))
        };
        // Held, then releasing, then struck again at every part of its wave.
        for offset in [0, 100, 250, 400, 600, 800] {
            let mut drums = AnalogDrums::new(48_000.0);
            drums.set_param(param::KICK_SWEEP, 0.0);
            drums.set_param(param::KICK_ATTACK, 0.17);
            drums.set_param(param::KICK_ATTACK + 1, 0.8);
            drums.set_param(param::KICK_ATTACK + 2, 1.52);
            drums.set_param(param::KICK_DECAY, 0.643);
            hit(&mut drums, 36, 48_000 + offset);
            drums.note_off(36);
            let mut around = vec![0.0; 960];
            drums.render(&mut around, 1);
            around.extend(hit(&mut drums, 36, 960));
            assert!(bend(&around) < 5e-4, "{offset}: {}", bend(&around));
        }
    }

    /// Nor may it drop the level: a hole refilled by a slow attack is heard
    /// as a crack. Every drum, held or releasing, at both ends of Attack.
    #[test]
    fn striking_a_sustained_drum_again_leaves_no_hole() {
        let rms = |s: &[f32]| (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
        for drum in Drum::ALL {
            for (attack, released) in [(0.0, false), (0.17, false), (0.17, true), (0.5, false)] {
                let first = drum.envelope_param();
                let mut drums = AnalogDrums::new(48_000.0);
                drums.set_param(first, attack);
                drums.set_param(first + 1, 0.8);
                drums.set_param(first + 2, 1.52);
                hit(&mut drums, drum.note(), 48_000);
                if released {
                    drums.note_off(drum.note());
                }
                let mut before = vec![0.0; 2_400];
                drums.render(&mut before, 1);
                let after = hit(&mut drums, drum.note(), 4_800);
                for (n, window) in after.chunks(1_200).enumerate() {
                    assert!(
                        rms(window) > 0.5 * rms(&before),
                        "{} {attack} {released} window {n}: {} {}",
                        drum.name(),
                        rms(window),
                        rms(&before)
                    );
                }
            }
        }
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

    /// The clap used to ring by the snare's decay: turning one turned both.
    #[test]
    fn the_clap_and_the_snare_have_their_own_envelopes() {
        for (index, other) in [
            (param::CLAP_DECAY, Drum::Snare),
            (param::CLAP_ATTACK, Drum::Snare),
            (param::SNARE_DECAY, Drum::Clap),
            (param::SNARE_ATTACK, Drum::Clap),
        ] {
            let mut still = AnalogDrums::new(48_000.0);
            let mut turned = AnalogDrums::new(48_000.0);
            turned.set_param(index, 0.5);
            assert_eq!(
                hit(&mut still, other.note(), 9_600),
                hit(&mut turned, other.note(), 9_600),
                "{index}"
            );
        }
    }

    #[test]
    fn an_older_kit_keeps_its_clap_length() {
        let mut saved: Vec<f32> = ANALOG_DRUMS_PARAMS[..26]
            .iter()
            .map(|d| d.default)
            .collect();
        saved[param::SNARE_DECAY] = 0.5;
        upgrade_params(&mut saved);
        assert_eq!(saved.len(), param::COUNT);
        assert!((saved[param::CLAP_DECAY] - 0.7).abs() < 1e-6);
        let kept = saved.clone();
        upgrade_params(&mut saved);
        assert_eq!(saved, kept);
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
