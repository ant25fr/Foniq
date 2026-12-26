//! Mallets: a struck resonator per note, by modal synthesis, in the manner
//! of Live's Collision. A mallet (a short raised-cosine pulse, narrower as
//! it gets harder) and a burst of noise strike eight tuned two-pole
//! resonators. Their frequency ratios and levels come from the body struck:
//! a marimba or vibraphone bar, a glockenspiel beam, a bell, a tine, a
//! plate or a membrane. Where the bar is struck shapes the levels, Material
//! how much faster the high modes die than the low, and Inharmonic how far
//! the modes stray from their ratios.

use foniq_core::effect::ParamDescriptor;
use foniq_core::midi::InstrumentKind;

use crate::pitch_bend::PitchBend;
use crate::poly::PolyVoice;

/// The most voices a note can take.
pub const MAX_VOICES: usize = 16;
/// Modes each resonator rings with.
pub const MODES: usize = 8;

pub mod param {
    pub const TYPE: usize = 0;
    pub const HARDNESS: usize = 1;
    pub const NOISE: usize = 2;
    pub const POSITION: usize = 3;
    pub const DECAY: usize = 4;
    pub const MATERIAL: usize = 5;
    pub const INHARMONIC: usize = 6;
    pub const RELEASE: usize = 7;
    pub const TUNE: usize = 8;
    pub const VELOCITY: usize = 9;
    pub const VOICES: usize = 10;
    pub const VOLUME_DB: usize = 11;
    /// How deep the motor's tremolo sways the level, as on a vibraphone.
    pub const TREMOLO: usize = 12;
    pub const TREMOLO_RATE: usize = 13;
    /// How far the notes spread across the stereo field, low left and high
    /// right as a player faces the bars.
    pub const WIDTH: usize = 14;
    /// The damper pedal, as on a vibraphone: from half way down the dampers
    /// are lifted, and a key let go rings on until the pedal comes up.
    pub const PEDAL: usize = 15;
    pub const COUNT: usize = 16;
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

pub static MALLETS_PARAMS: &[ParamDescriptor] = &[
    knob("Type", 0.0, (Body::ALL.len() - 1) as f32, 0.0, ""),
    knob("Hardness", 0.0, 1.0, 0.5, ""),
    knob("Noise", 0.0, 1.0, 0.1, ""),
    knob("Position", 0.0, 0.5, 0.22, ""),
    knob("Decay", 0.05, 10.0, 1.2, "s"),
    knob("Material", 0.0, 1.0, 0.5, ""),
    knob("Inharmonic", -1.0, 1.0, 0.0, ""),
    knob("Release", 0.02, 5.0, 0.4, "s"),
    knob("Tune", -12.0, 12.0, 0.0, "st"),
    knob("Velocity", 0.0, 1.0, 0.8, ""),
    knob("Voices", 1.0, MAX_VOICES as f32, 8.0, ""),
    knob("Volume", -60.0, 6.0, -6.0, "dB"),
    knob("Tremolo", 0.0, 1.0, 0.0, ""),
    knob("Rate", 0.5, 12.0, 5.0, "Hz"),
    knob("Width", 0.0, 1.0, 0.0, ""),
    knob("Pedal", 0.0, 1.0, 0.0, ""),
];

/// The semitones either side of middle C a Width of 1 spreads across.
const WIDTH_SEMITONES: f32 = 24.0;

/// Equal-power gains of a note at `pitch` for `width`: both 1 at the centre,
/// so a Width of 0 sounds as a mono render did.
fn pan_gains(pitch: u8, width: f32) -> [f32; 2] {
    let pan = ((f32::from(pitch) - 60.0) / WIDTH_SEMITONES * width).clamp(-1.0, 1.0);
    let angle = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
    [
        angle.cos() * std::f32::consts::SQRT_2,
        angle.sin() * std::f32::consts::SQRT_2,
    ]
}

/// What the mallet strikes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Body {
    Marimba,
    Vibes,
    Glock,
    Bell,
    Tine,
    Plate,
    Membrane,
}

pub const BODY_NAMES: [&str; 7] = [
    "Marimba", "Vibes", "Glock", "Bell", "Tine", "Plate", "Membrane",
];

impl Body {
    pub const ALL: [Body; 7] = [
        Body::Marimba,
        Body::Vibes,
        Body::Glock,
        Body::Bell,
        Body::Tine,
        Body::Plate,
        Body::Membrane,
    ];

    /// The body the Type parameter names.
    pub fn from_param(value: f32) -> Self {
        let index = value.round().clamp(0.0, (Self::ALL.len() - 1) as f32) as usize;
        Self::ALL[index]
    }

    /// Each mode's frequency as a multiple of the note's. Bars are tuned so
    /// their first overtones fall on musical intervals; the glockenspiel is
    /// an untuned free bar, the bell's partials the hum, prime, tierce,
    /// quint and nominal, the tine a clamped bar, the plate and the
    /// membrane those of a square plate and of a round drum head.
    pub fn ratios(self) -> [f32; MODES] {
        match self {
            Body::Marimba => [1.0, 3.99, 9.83, 17.2, 26.1, 36.5, 48.4, 61.6],
            Body::Vibes => [1.0, 4.0, 10.0, 17.4, 26.8, 37.4, 49.9, 63.9],
            Body::Glock => [1.0, 2.756, 5.404, 8.933, 13.344, 18.638, 24.81, 31.87],
            Body::Bell => [0.5, 1.0, 1.183, 1.506, 2.0, 2.514, 2.662, 3.011],
            Body::Tine => [1.0, 6.267, 17.548, 34.387, 56.84, 84.91, 118.6, 157.9],
            Body::Plate => [1.0, 2.5, 4.0, 5.0, 6.5, 8.5, 9.0, 10.0],
            Body::Membrane => [1.0, 1.593, 2.136, 2.296, 2.653, 2.918, 3.156, 3.501],
        }
    }

    /// Each mode's level before the strike shapes it.
    pub fn levels(self) -> [f32; MODES] {
        match self {
            Body::Marimba | Body::Vibes => [1.0, 0.45, 0.25, 0.14, 0.09, 0.06, 0.04, 0.03],
            Body::Glock => [1.0, 0.7, 0.45, 0.3, 0.2, 0.14, 0.1, 0.07],
            Body::Bell => [0.6, 1.0, 0.7, 0.4, 0.8, 0.3, 0.3, 0.2],
            Body::Tine => [1.0, 0.25, 0.1, 0.05, 0.03, 0.02, 0.01, 0.01],
            Body::Plate => [1.0, 0.8, 0.7, 0.6, 0.5, 0.45, 0.4, 0.35],
            Body::Membrane => [1.0, 0.8, 0.6, 0.5, 0.4, 0.35, 0.3, 0.25],
        }
    }

    /// How much longer than Decay the body rings: a vibraphone's metal bar
    /// and a bell sustain, a drum head does not.
    pub fn sustain(self) -> f32 {
        match self {
            Body::Vibes | Body::Bell => 3.0,
            Body::Glock | Body::Tine => 2.0,
            Body::Membrane => 0.5,
            Body::Marimba | Body::Plate => 1.0,
        }
    }
}

/// How the parameters shape one mode, shared by the sound and its plots.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mode {
    /// Frequency as a multiple of the note's, after Inharmonic.
    pub ratio: f32,
    /// Level after the strike position.
    pub level: f32,
    /// Seconds to fall by 60 dB while the note is held.
    pub decay: f32,
}

fn value(params: &[f32], index: usize) -> f32 {
    params
        .get(index)
        .copied()
        .filter(|value| value.is_finite())
        .unwrap_or(MALLETS_PARAMS[index].default)
}

/// The modes `params` give, lowest ratio first as the body lists them.
pub fn modes(params: &[f32]) -> [Mode; MODES] {
    let body = Body::from_param(value(params, param::TYPE));
    let ratios = body.ratios();
    let levels = body.levels();
    let stretch = 1.0 + 0.15 * value(params, param::INHARMONIC);
    // At the very edge a bar still sounds a little.
    let position = value(params, param::POSITION).max(0.02);
    let decay = value(params, param::DECAY) * body.sustain();
    let material = value(params, param::MATERIAL);
    std::array::from_fn(|index| {
        let ratio = ratios[index].powf(stretch);
        let shape = (std::f32::consts::PI * (index + 1) as f32 * position)
            .sin()
            .abs();
        Mode {
            ratio,
            level: levels[index] * (0.2 + 0.8 * shape),
            decay: decay * ratio.max(1.0).powf(-1.5 * material),
        }
    })
}

/// The mallet's contact time in seconds: 8 ms for the softest, 0.3 ms for
/// the hardest.
pub fn contact_seconds(hardness: f32) -> f32 {
    0.008 * (0.3f32 / 8.0).powf(hardness.clamp(0.0, 1.0))
}

fn frequency(pitch: u8) -> f32 {
    440.0 * 2.0_f32.powf((pitch as f32 - 69.0) / 12.0)
}

/// Samples of 60 dB fall per second become a per-sample radius.
fn radius(seconds: f32, sample_rate: f32) -> f32 {
    (-6.908 / (seconds.max(0.005) * sample_rate)).exp()
}

/// A mode as a two-pole resonator.
#[derive(Debug, Clone, Copy, Default)]
struct Resonator {
    a1: f32,
    a2: f32,
    gain: f32,
    y1: f32,
    y2: f32,
    radius: f32,
    /// The mode's angular frequency, kept for a release to re-damp it.
    omega: f32,
}

impl Resonator {
    fn tune(&mut self, omega: f32, radius: f32, level: f32) {
        self.omega = omega;
        self.radius = radius;
        self.a1 = 2.0 * radius * omega.cos();
        self.a2 = radius * radius;
        // An impulse rings at `level`.
        self.gain = level * omega.sin();
    }

    fn damp(&mut self, radius: f32) {
        if radius < self.radius {
            self.radius = radius;
            self.a1 = 2.0 * radius * self.omega.cos();
            self.a2 = radius * radius;
        }
    }

    fn tick(&mut self, input: f32) -> f32 {
        let y = self.a1 * self.y1 - self.a2 * self.y2 + self.gain * input;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

#[derive(Clone)]
struct Voice {
    modes: [Resonator; MODES],
    /// The note's frequency before bend and Tune, and the modes' ratios.
    hz: f32,
    ratios: [f32; MODES],
    levels: [f32; MODES],
    pitch: u8,
    velocity: f32,
    age: u64,
    active: bool,
    released: bool,
    /// Let go while the pedal held the dampers off: it rings on, and is
    /// damped when the pedal comes up.
    held: bool,
    /// Samples into the strike, and how long the mallet touches.
    elapsed: u32,
    contact: u32,
    /// The noise burst's level and its fall per sample.
    noise: f32,
    noise_fall: f32,
    seed: u64,
    /// An upper bound on the ringing, and its fall per sample.
    bound: f32,
    bound_fall: f32,
    /// Left and right gains, set by the note and the Width.
    pan: [f32; 2],
    /// The last sample heard, and what is left of a voice this one replaced.
    last: f32,
    tail: f32,
    tail_fall: f32,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            modes: [Resonator::default(); MODES],
            hz: 440.0,
            ratios: [1.0; MODES],
            levels: [0.0; MODES],
            pitch: 0,
            velocity: 0.0,
            age: 0,
            active: false,
            released: false,
            held: false,
            elapsed: 0,
            contact: 1,
            noise: 0.0,
            noise_fall: 0.0,
            seed: 1,
            bound: 0.0,
            bound_fall: 0.0,
            pan: [1.0, 1.0],
            last: 0.0,
            tail: 0.0,
            tail_fall: 0.0,
        }
    }
}

impl PolyVoice for Voice {
    fn pitch(&self) -> u8 {
        self.pitch
    }
    fn age(&self) -> u64 {
        self.age
    }
    fn active(&self) -> bool {
        self.active
    }
    fn released(&self) -> bool {
        // A key the pedal holds is let go: its voice goes first.
        self.released || self.held
    }
}

/// The silence a voice ends at.
const SILENCE: f32 = 1e-5;
/// The noise burst's time constant.
const NOISE_SECONDS: f32 = 0.012;
/// Levels the resonators down so a default strike peaks near -6 dBFS.
const OUTPUT_GAIN: f32 = 0.5;
/// Time constant that carries a stolen voice's last sample down to zero.
const TAIL_SECONDS: f32 = 0.002;

impl Voice {
    fn white(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        ((self.seed >> 11) as f32 / (1u64 << 53) as f32) * 2.0 - 1.0
    }

    /// Tunes the modes to the note bent by `semitones`, keeping their state.
    fn retune(&mut self, semitones: f32, sample_rate: f32, decays: &[f32; MODES]) {
        let hz = self.hz * (semitones / 12.0).exp2();
        let nyquist = 0.45 * sample_rate;
        let mut slowest = 0.0f32;
        for (index, mode) in self.modes.iter_mut().enumerate() {
            let at = hz * self.ratios[index];
            // A mode past Nyquist would fold back: it stays silent.
            let level = if at < nyquist {
                self.levels[index]
            } else {
                0.0
            };
            let radius = radius(decays[index], sample_rate);
            mode.tune(std::f32::consts::TAU * at / sample_rate, radius, level);
            if level > 0.0 {
                slowest = slowest.max(radius);
            }
        }
        self.bound_fall = slowest;
    }

    #[allow(clippy::too_many_arguments)]
    fn start(
        &mut self,
        pitch: u8,
        velocity: u8,
        age: u64,
        params: &[f32; param::COUNT],
        bend: f32,
        sample_rate: f32,
    ) {
        let modes = modes(params);
        let velocity = f32::from(velocity) / 127.0;
        // The same bar struck again goes on vibrating under the new blow;
        // a voice taken for another note carries its last sample down.
        let again = self.active && self.pitch == pitch;
        let ringing = again.then_some((self.modes, self.bound));
        let tail = if self.active && !again {
            self.last + self.tail
        } else {
            self.tail
        };
        let (last, fall) = (self.last, (-1.0 / (TAIL_SECONDS * sample_rate)).exp());
        // A harder hit sounds harder.
        let hardness = (params[param::HARDNESS] + 0.3 * (velocity - 0.6)).clamp(0.0, 1.0);
        *self = Self {
            hz: frequency(pitch) * (params[param::TUNE] / 12.0).exp2(),
            ratios: modes.map(|mode| mode.ratio),
            levels: modes.map(|mode| mode.level),
            pitch,
            velocity,
            age,
            active: true,
            contact: (contact_seconds(hardness) * sample_rate).max(1.0) as u32,
            noise: params[param::NOISE],
            noise_fall: (-1.0 / (NOISE_SECONDS * sample_rate)).exp(),
            seed: age.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ u64::from(pitch) << 32 | 1,
            bound: modes.iter().map(|mode| mode.level).sum::<f32>() + 1.0,
            ..Self::default()
        };
        self.tail = tail;
        self.tail_fall = fall;
        if let Some((modes, bound)) = ringing {
            self.modes = modes;
            self.bound += bound;
            self.last = last;
        }
        self.retune(bend, sample_rate, &modes.map(|mode| mode.decay));
    }

    fn release(&mut self, seconds: f32, sample_rate: f32) {
        self.released = true;
        self.held = false;
        let damped = radius(seconds, sample_rate);
        for mode in &mut self.modes {
            mode.damp(damped);
        }
        self.bound_fall = self.bound_fall.min(damped);
    }

    fn generate(&mut self) -> f32 {
        // The mallet: a raised cosine of unit area over its contact time.
        let mut input = 0.0;
        if self.elapsed < self.contact {
            let phase = (self.elapsed as f32 + 0.5) / self.contact as f32;
            input = (1.0 - (std::f32::consts::TAU * phase).cos()) / self.contact as f32;
        }
        if self.noise > 1e-4 {
            input += self.white() * self.noise * 0.05;
            self.noise *= self.noise_fall;
        }
        self.elapsed = self.elapsed.saturating_add(1);
        let mut out = 0.0;
        for mode in &mut self.modes {
            out += mode.tick(input);
        }
        self.bound *= self.bound_fall;
        if self.elapsed > self.contact && self.noise <= 1e-4 && self.bound < SILENCE {
            self.active = false;
        }
        let carried = self.tail;
        self.tail *= self.tail_fall;
        if self.tail.abs() < SILENCE {
            self.tail = 0.0;
        }
        self.last = out * OUTPUT_GAIN + carried;
        self.last
    }
}

pub struct Mallets {
    voices: [Voice; MAX_VOICES],
    sample_rate: f32,
    params: [f32; param::COUNT],
    volume: f32,
    gain: f32,
    smoothing: f32,
    started: bool,
    age: u64,
    bend: PitchBend,
    tuned: f32,
    /// Where the tremolo's cycle is, in radians.
    tremolo_phase: f32,
    /// Whether the pedal held the dampers off at the last sample.
    pedal_down: bool,
}

/// From this far down the pedal lifts the dampers.
const PEDAL_DOWN: f32 = 0.5;

/// How fast the volume follows an edit.
const SMOOTHING_SECONDS: f32 = 0.005;

impl Mallets {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        let params: [f32; param::COUNT] =
            std::array::from_fn(|index| MALLETS_PARAMS[index].default);
        Self {
            voices: std::array::from_fn(|_| Voice::default()),
            sample_rate,
            volume: params[param::VOLUME_DB],
            gain: 10f32.powf(params[param::VOLUME_DB] / 20.0),
            params,
            smoothing: 1.0 - (-1.0 / (SMOOTHING_SECONDS * sample_rate)).exp(),
            started: false,
            age: 0,
            bend: PitchBend::new(sample_rate),
            tuned: 0.0,
            tremolo_phase: 0.0,
            pedal_down: false,
        }
    }

    pub fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = MALLETS_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let value = if matches!(index, param::VOICES | param::TYPE) {
            value.round()
        } else {
            value
        }
        .clamp(descriptor.min, descriptor.max);
        self.params[index] = value;
        if index == param::VOLUME_DB && !self.started {
            self.volume = value;
            self.gain = 10f32.powf(value / 20.0);
        }
        true
    }

    pub fn get_param(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    pub fn note_on(&mut self, pitch: u8, velocity: u8) {
        if velocity == 0 {
            self.note_off(pitch);
            return;
        }
        self.age += 1;
        let count = (self.params[param::VOICES] as usize).clamp(1, MAX_VOICES);
        let index = crate::poly::choose(&self.voices[..count], pitch);
        self.voices[index].start(
            pitch,
            velocity,
            self.age,
            &self.params,
            self.tuned,
            self.sample_rate,
        );
        self.voices[index].pan = pan_gains(pitch, self.params[param::WIDTH]);
    }

    pub fn note_off(&mut self, pitch: u8) {
        let release = self.params[param::RELEASE];
        let pedal = self.params[param::PEDAL] >= PEDAL_DOWN;
        for voice in &mut self.voices {
            if voice.active && !voice.released && !voice.held && voice.pitch == pitch {
                if pedal {
                    voice.held = true;
                } else {
                    voice.release(release, self.sample_rate);
                }
            }
        }
    }

    /// The pedal coming up damps what it held.
    fn follow_pedal(&mut self) {
        let down = self.params[param::PEDAL] >= PEDAL_DOWN;
        if self.pedal_down && !down {
            let release = self.params[param::RELEASE];
            for voice in self.voices.iter_mut().filter(|voice| voice.held) {
                voice.release(release, self.sample_rate);
            }
        }
        self.pedal_down = down;
    }

    fn sample(&mut self) -> [f32; 2] {
        self.started = true;
        self.follow_pedal();
        let target = self.params[param::VOLUME_DB];
        if self.volume != target {
            self.volume += (target - self.volume) * self.smoothing;
            if (target - self.volume).abs() < 1e-4 {
                self.volume = target;
            }
            self.gain = 10f32.powf(self.volume / 20.0);
        }
        let bend = self.bend.tick();
        if bend != self.tuned {
            self.tuned = bend;
            let decays = modes(&self.params).map(|mode| mode.decay);
            let release = radius(self.params[param::RELEASE], self.sample_rate);
            for voice in self.voices.iter_mut().filter(|voice| voice.active) {
                voice.retune(bend, self.sample_rate, &decays);
                if voice.released {
                    for mode in &mut voice.modes {
                        mode.damp(release);
                    }
                }
            }
        }
        let sense = self.params[param::VELOCITY];
        let mut sum = [0.0f32; 2];
        for voice in &mut self.voices {
            if voice.active {
                let gain = voice.velocity * (1.0 - sense) + sense * (0.3 + 0.7 * voice.velocity);
                let out = voice.generate() * gain;
                sum[0] += out * voice.pan[0];
                sum[1] += out * voice.pan[1];
            }
        }
        // The motor turns the discs over every bar at once: one sway for all.
        let depth = self.params[param::TREMOLO];
        let sway = 1.0 - depth * 0.5 * (1.0 - self.tremolo_phase.cos());
        let step = std::f32::consts::TAU * self.params[param::TREMOLO_RATE] / self.sample_rate;
        self.tremolo_phase = (self.tremolo_phase + step) % std::f32::consts::TAU;
        let gain = self.gain * sway;
        [sum[0] * gain, sum[1] * gain]
    }

    pub fn render(&mut self, buffer: &mut [f32], channels: usize) {
        if !self.voices.iter().any(|voice| voice.active) {
            if self.started {
                self.volume = self.params[param::VOLUME_DB];
                self.gain = 10f32.powf(self.volume / 20.0);
            }
            return;
        }
        for frame in buffer.chunks_exact_mut(channels.max(1)) {
            let [left, right] = self.sample();
            match frame {
                [mono] => *mono += 0.5 * (left + right),
                [first, second, rest @ ..] => {
                    *first += left;
                    *second += right;
                    // Further channels carry the middle, as a mono render did.
                    for channel in rest {
                        *channel += 0.5 * (left + right);
                    }
                }
                [] => {}
            }
        }
    }

    pub fn reset(&mut self) {
        self.voices = std::array::from_fn(|_| Voice::default());
        // The strikes' random choices start over too, so a restart sounds as
        // the first start does.
        self.age = 0;
        self.tremolo_phase = 0.0;
        self.pedal_down = false;
        self.volume = self.params[param::VOLUME_DB];
        self.gain = 10f32.powf(self.volume / 20.0);
    }
}

impl crate::Instrument for Mallets {
    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate as u32)
    }

    fn instrument_kind(&self) -> InstrumentKind {
        InstrumentKind::Mallets
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        MALLETS_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        self.set_param(index, value)
    }

    fn get_param(&self, index: usize) -> f32 {
        self.get_param(index)
    }

    fn note_on(&mut self, pitch: u8, velocity: u8) {
        self.note_on(pitch, velocity);
    }

    fn note_off(&mut self, pitch: u8) {
        self.note_off(pitch);
    }

    fn set_modulation(&mut self, amount: f32) {
        self.bend.set_modulation(amount);
    }

    fn set_pitch_bend(&mut self, semitones: f32) {
        self.bend.set(semitones);
        if !self.voices.iter().any(|voice| voice.active) {
            self.bend.snap();
            self.tuned = self.bend.tick();
        }
    }

    fn render(&mut self, buffer: &mut [f32], channels: usize) {
        self.render(buffer, channels);
    }

    fn reset(&mut self) {
        self.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn strike(mallets: &mut Mallets, pitch: u8, frames: usize) -> Vec<f32> {
        mallets.note_on(pitch, 100);
        let mut buffer = vec![0.0; frames];
        mallets.render(&mut buffer, 1);
        buffer
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0f32, |m, s| m.max(s.abs()))
    }

    /// The strongest frequency between `low` and `high` Hz, by a scan of
    /// single-bin DFTs.
    fn loudest(samples: &[f32], low: f32, high: f32) -> f32 {
        let mut best = (0.0, 0.0);
        let mut hz = low;
        while hz < high {
            let w = std::f32::consts::TAU * hz / SR;
            let (mut re, mut im) = (0.0f32, 0.0f32);
            for (i, s) in samples.iter().enumerate() {
                re += s * (w * i as f32).cos();
                im += s * (w * i as f32).sin();
            }
            let level = re * re + im * im;
            if level > best.1 {
                best = (hz, level);
            }
            hz += 1.0;
        }
        best.0
    }

    #[test]
    fn every_body_rings_at_the_note_and_decays_within_bounds() {
        for (index, body) in Body::ALL.iter().enumerate() {
            let mut mallets = Mallets::new(SR);
            mallets.set_param(param::TYPE, index as f32);
            let sound = strike(&mut mallets, 69, SR as usize);
            let head = peak(&sound[..4_800]);
            assert!(head > 0.02 && head < 1.0, "{body:?} peak {head}");
            assert!(peak(&sound[43_200..]) < head, "{body:?} does not decay");
            assert!(sound.iter().all(|s| s.is_finite()));
        }
        let mut marimba = Mallets::new(SR);
        let sound = strike(&mut marimba, 69, 24_000);
        let found = loudest(&sound[2_400..], 300.0, 600.0);
        assert!((found - 440.0).abs() < 3.0, "{found}");
    }

    #[test]
    fn a_harder_mallet_and_a_centre_strike_change_the_overtones() {
        // The marimba's second mode, near four times the note.
        let overtone = |params: &[(usize, f32)]| {
            let mut mallets = Mallets::new(SR);
            for (index, value) in params {
                mallets.set_param(*index, *value);
            }
            let sound = strike(&mut mallets, 57, 12_000);
            let w = std::f32::consts::TAU * 220.0 * 3.99 / SR;
            let (mut re, mut im) = (0.0f32, 0.0f32);
            for (i, s) in sound.iter().enumerate() {
                re += s * (w * i as f32).cos();
                im += s * (w * i as f32).sin();
            }
            (re * re + im * im).sqrt()
        };
        let soft = overtone(&[(param::HARDNESS, 0.0)]);
        let hard = overtone(&[(param::HARDNESS, 1.0)]);
        assert!(hard > 2.0 * soft, "{hard} {soft}");
        // Struck at the centre, the second mode's node: it nearly vanishes.
        let centre = overtone(&[(param::POSITION, 0.5)]);
        let quarter = overtone(&[(param::POSITION, 0.25)]);
        assert!(quarter > 2.0 * centre, "{quarter} {centre}");
    }

    #[test]
    fn the_tremolo_sways_the_level_at_its_rate_and_width_spreads_the_notes() {
        // A long vibraphone note with the motor at 4 Hz.
        let mut vibes = Mallets::new(SR);
        vibes.set_param(param::TYPE, 1.0);
        vibes.set_param(param::DECAY, 10.0);
        vibes.set_param(param::TREMOLO, 1.0);
        vibes.set_param(param::TREMOLO_RATE, 4.0);
        let sound = strike(&mut vibes, 69, SR as usize);
        // The level in 10 ms windows dips about every quarter second.
        let windows: Vec<f32> = sound[4_800..].chunks(480).map(peak).collect();
        let dips = windows
            .windows(3)
            .filter(|w| w[1] < w[0] && w[1] < w[2] && w[1] < 0.3 * w[0].max(w[2]))
            .count();
        assert!((3..=5).contains(&dips), "{dips} dips");

        // Width 0 is the mono sound on both sides; Width 1 leans a low note
        // left and a high note right.
        let sides = |width: f32, pitch: u8| {
            let mut mallets = Mallets::new(SR);
            mallets.set_param(param::WIDTH, width);
            mallets.note_on(pitch, 100);
            let mut buffer = vec![0.0; 9_600];
            mallets.render(&mut buffer, 2);
            let left: Vec<f32> = buffer.iter().step_by(2).copied().collect();
            let right: Vec<f32> = buffer.iter().skip(1).step_by(2).copied().collect();
            (peak(&left), peak(&right))
        };
        let (left, right) = sides(0.0, 48);
        assert!((left - right).abs() < 1e-6);
        let mono = {
            let mut mallets = Mallets::new(SR);
            peak(&strike(&mut mallets, 48, 4_800))
        };
        assert!((left - mono).abs() < 1e-4, "{left} {mono}");
        let (left, right) = sides(1.0, 48);
        assert!(left > 2.0 * right, "{left} {right}");
        let (left, right) = sides(1.0, 72);
        assert!(right > 2.0 * left, "{left} {right}");
    }

    #[test]
    fn note_off_releases_and_the_voice_ends() {
        let mut mallets = Mallets::new(SR);
        mallets.set_param(param::DECAY, 10.0);
        mallets.set_param(param::RELEASE, 0.05);
        strike(&mut mallets, 60, 4_800);
        mallets.note_off(60);
        let mut tail = vec![0.0; 48_000];
        mallets.render(&mut tail, 1);
        assert!(peak(&tail[24_000..]) < 1e-4);
        assert!(!mallets.voices.iter().any(|voice| voice.active));
    }

    #[test]
    fn material_shortens_the_high_modes_and_params_reject_garbage() {
        let wood = modes(&[0.0, 0.5, 0.1, 0.22, 1.0, 1.0]);
        let metal = modes(&[0.0, 0.5, 0.1, 0.22, 1.0, 0.0]);
        assert!(wood[3].decay < metal[3].decay / 10.0);
        assert!((wood[0].decay - metal[0].decay).abs() < 1e-6);
        let mut mallets = Mallets::new(SR);
        assert!(!mallets.set_param(param::DECAY, f32::NAN));
        assert!(!mallets.set_param(param::COUNT, 1.0));
        assert!(mallets.set_param(param::TYPE, 2.6));
        assert_eq!(mallets.get_param(param::TYPE), 3.0);
        // A very high note keeps its modes under Nyquist.
        let sound = strike(&mut mallets, 127, 4_800);
        assert!(sound.iter().all(|s| s.is_finite() && s.abs() < 2.0));
    }

    #[test]
    fn the_pedal_lets_a_bar_ring_after_its_key_until_it_comes_up() {
        let level_after_release = |pedal: f32, lift_at: Option<usize>| {
            let mut mallets = Mallets::new(SR);
            mallets.set_param(param::TYPE, 1.0);
            mallets.set_param(param::PEDAL, pedal);
            mallets.note_on(69, 100);
            let mut buffer = vec![0.0; 4_800];
            mallets.render(&mut buffer, 1);
            mallets.note_off(69);
            let mut tail = vec![0.0; 24_000];
            if let Some(at) = lift_at {
                mallets.render(&mut tail[..at], 1);
                mallets.set_param(param::PEDAL, 0.0);
                mallets.render(&mut tail[at..], 1);
            } else {
                mallets.render(&mut tail, 1);
            }
            peak(&tail[19_200..])
        };
        let damped = level_after_release(0.0, None);
        let held = level_after_release(1.0, None);
        let lifted = level_after_release(1.0, Some(9_600));
        assert!(held > 20.0 * damped.max(1e-6), "{held} {damped}");
        // Up again, the pedal damps the bar as a key let go would.
        assert!(lifted < 0.1 * held, "{lifted} {held}");
        // Half way is down.
        assert!(level_after_release(0.6, None) > 0.5 * held);
    }
}

#[cfg(test)]
mod restrike_tests {
    use super::*;

    /// Striking a bar that still rings, or taking its voice for another note,
    /// must not cut its wave short.
    #[test]
    fn a_ringing_bar_is_not_cut_by_the_next_strike() {
        for second in [60, 67] {
            let mut mallets = Mallets::new(48_000.0);
            mallets.set_param(param::VOICES, 1.0);
            mallets.set_param(param::NOISE, 0.0);
            mallets.note_on(60, 127);
            // Stop where the wave is high.
            let mut before = vec![0.0; 2_400];
            mallets.render(&mut before, 1);
            let mut last = before[2_399];
            let mut sample = [0.0];
            for _ in 0..2_000 {
                if last.abs() > 0.02 {
                    break;
                }
                sample = [0.0];
                mallets.render(&mut sample, 1);
                last = sample[0];
            }
            assert!(last.abs() > 0.02, "{last} {sample:?}");
            mallets.note_on(second, 127);
            let mut after = [0.0];
            mallets.render(&mut after, 1);
            assert!(
                (after[0] - last).abs() < 0.5 * last.abs(),
                "{second}: {last} {}",
                after[0]
            );
        }
    }
}
