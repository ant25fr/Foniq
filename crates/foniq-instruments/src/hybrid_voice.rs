//! One voice of the Hybrid Synth: an oscillator module, a filter module and
//! two envelopes, each worked out sample by sample so a voice sounds the
//! same however its block is cut.

use crate::synth_filter::{Coefficients, Svf};
use crate::velocity::Velocity;
use crate::wavetables::TableRef;

/// Detuned saws in the Swarm oscillator.
pub const SWARM: usize = 7;
/// Harmonics of the Sines oscillator.
pub const SINES: usize = 8;
/// Samples between two updates of a voice's pitch and filter coefficients.
const CONTROL_PERIOD: u32 = 8;
/// The lowest frequency the Comb filter tunes to.
pub const COMB_LOWEST_HZ: f32 = 15.0;

/// The oscillator modules.
pub mod oscillator {
    pub const CLASSIC: usize = 0;
    pub const SWARM: usize = 1;
    pub const PULSAR: usize = 2;
    pub const SINES: usize = 3;
    pub const WAVETABLE: usize = 4;
    pub const NAMES: [&str; 5] = ["Classic", "Swarm", "Pulsar", "Sines", "Wavetable"];
}

/// The filter modules.
pub mod filter {
    pub const LADDER: usize = 0;
    pub const SVF: usize = 1;
    pub const COMB: usize = 2;
    pub const VOWEL: usize = 3;
    pub const OFF: usize = 4;
    pub const NAMES: [&str; 5] = ["Ladder", "SVF", "Comb", "Vowel", "Off"];
}

/// How the amplitude envelope runs.
pub mod envelope_mode {
    /// Attack, decay, sustain while held, release.
    pub const ADSR: usize = 0;
    /// Attack then decay to silence, whatever the key does.
    pub const AD: usize = 1;
    /// Attack, full level while held, release.
    pub const AR: usize = 2;
    pub const NAMES: [&str; 3] = ["ADSR", "AD", "AR"];
}

/// -60 dB, where a decay or a release counts as done.
const DONE: f32 = 0.001;
/// Below this a falling envelope is silent and stops.
const SILENT: f32 = 0.0001;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

/// An envelope's per-sample steps, worked out when a control changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnvelopeTimes {
    attack_step: f32,
    decay_falloff: f32,
    sustain: f32,
    /// How much of the way to a moved Sustain a held note goes each sample.
    follow: f32,
    release_falloff: f32,
    mode: usize,
}

/// The per-sample multiplier that brings a distance down to -60 dB in
/// `seconds`.
fn falloff(seconds: f32, sample_rate: f32) -> f32 {
    DONE.powf(1.0 / (seconds * sample_rate).max(1.0))
}

impl EnvelopeTimes {
    pub fn new(mode: usize, [attack, decay, sustain, release]: [f32; 4], sample_rate: f32) -> Self {
        Self {
            attack_step: 1.0 / (attack * sample_rate).max(1.0),
            decay_falloff: falloff(decay, sample_rate),
            sustain: match mode {
                envelope_mode::AD => 0.0,
                envelope_mode::AR => 1.0,
                _ => sustain.clamp(0.0, 1.0),
            },
            follow: (1.0 / (0.005 * sample_rate)).min(1.0),
            release_falloff: falloff(release, sample_rate),
            mode,
        }
    }
}

/// A straight attack, then a decay and a release falling exponentially, as
/// the other instruments' envelopes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Envelope {
    stage: Stage,
    level: f32,
    /// The key went up while an AD envelope played out: owed a release
    /// should the mode change under it.
    let_go: bool,
}

impl Envelope {
    /// Starts again from the level reached, so a retrigger never clicks.
    pub fn trigger(&mut self) {
        self.stage = Stage::Attack;
        self.let_go = false;
    }

    pub fn release(&mut self, times: &EnvelopeTimes) {
        // An AD envelope plays out whatever the key does.
        match (self.stage, times.mode) {
            (Stage::Idle, _) => {}
            (_, envelope_mode::AD) => self.let_go = true,
            _ => self.stage = Stage::Release,
        }
    }

    pub fn active(&self) -> bool {
        self.stage != Stage::Idle
    }

    pub fn released(&self) -> bool {
        matches!(self.stage, Stage::Release | Stage::Idle)
    }

    #[cfg(test)]
    pub fn level(&self) -> f32 {
        self.level
    }

    pub fn tick(&mut self, times: &EnvelopeTimes) -> f32 {
        if self.let_go && times.mode != envelope_mode::AD && self.stage != Stage::Idle {
            self.let_go = false;
            self.stage = Stage::Release;
        }
        match self.stage {
            Stage::Idle => return 0.0,
            Stage::Attack => {
                self.level += times.attack_step;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                let sustain = times.sustain;
                self.level = sustain + (self.level - sustain) * times.decay_falloff;
                if times.mode == envelope_mode::AD {
                    // Plays out to silence rather than resting at zero.
                    if self.level < SILENT {
                        self.level = 0.0;
                        self.stage = Stage::Idle;
                    }
                } else if (self.level - sustain).abs() <= DONE * (1.0 - sustain).max(DONE) {
                    self.level = sustain;
                    self.stage = Stage::Sustain;
                }
            }
            Stage::Sustain => {
                if self.level != times.sustain {
                    self.level += (times.sustain - self.level) * times.follow;
                    if (times.sustain - self.level).abs() < 1e-4 {
                        self.level = times.sustain;
                    }
                }
            }
            Stage::Release => {
                self.level *= times.release_falloff;
                if self.level < SILENT {
                    self.level = 0.0;
                    self.stage = Stage::Idle;
                }
            }
        }
        self.level
    }
}

/// Zero for a value too small to hear, so a silent filter stops instead of
/// crawling through slow denormal numbers.
fn flush(value: f32) -> f32 {
    if value.abs() < 1e-15 {
        0.0
    } else {
        value
    }
}

/// The two-sided step a hard edge leaves, rounded off over one sample
/// (PolyBLEP), so the classic shapes do not alias.
fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let t = t / dt;
        2.0 * t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + 2.0 * t + 1.0
    } else {
        0.0
    }
}

fn saw(t: f32, dt: f32) -> f32 {
    2.0 * t - 1.0 - blep(t, dt)
}

fn square(t: f32, dt: f32, width: f32) -> f32 {
    let naive = if t < width { 1.0 } else { -1.0 };
    naive + blep(t, dt) - blep((t - width).rem_euclid(1.0), dt)
}

fn triangle(t: f32) -> f32 {
    1.0 - 4.0 * (t - 0.5).abs()
}

fn sine(t: f32) -> f32 {
    (std::f32::consts::TAU * t).sin()
}

/// The Classic oscillator: Shape morphs sine, triangle, saw and square;
/// Timbre sets the square's pulse width.
pub fn classic(t: f32, dt: f32, shape: f32, timbre: f32) -> f32 {
    let place = shape.clamp(0.0, 1.0) * 3.0;
    let segment = (place as usize).min(2);
    let between = place - segment as f32;
    let width = 0.5 - 0.45 * timbre.clamp(0.0, 1.0);
    let at = |index: usize| match index {
        0 => sine(t),
        1 => triangle(t),
        2 => saw(t, dt),
        _ => square(t, dt, width),
    };
    let first = at(segment);
    if between <= 0.0 {
        first
    } else {
        first + between * (at(segment + 1) - first)
    }
}

/// The Pulsar oscillator: a windowed burst of sine at the start of each
/// period. Shape narrows the burst, Timbre raises the formant inside it.
pub fn pulsar(t: f32, dt: f32, shape: f32, timbre: f32) -> f32 {
    let duty = 1.0 - 0.95 * shape.clamp(0.0, 1.0);
    if t >= duty {
        return 0.0;
    }
    // The formant stays under 40 % of the sample rate.
    let highest = (0.4 * duty / dt.max(1e-9)).max(1.0);
    let formant = (1.0 + 7.0 * timbre.clamp(0.0, 1.0)).min(highest);
    let x = t / duty;
    sine(formant * x) * (0.5 - 0.5 * (std::f32::consts::TAU * x).cos())
}

/// The Sines oscillator: eight harmonics; Timbre brightens their fall,
/// Shape takes out the even ones. Harmonics past 45 % of the sample rate
/// are left out.
pub fn sines(t: f32, dt: f32, shape: f32, timbre: f32) -> f32 {
    let theta = std::f32::consts::TAU * t;
    let (s1, c) = theta.sin_cos();
    let tilt = 2.0 * (1.0 - timbre.clamp(0.0, 1.0));
    let even = 1.0 - shape.clamp(0.0, 1.0);
    let (mut previous, mut current) = (0.0f32, s1);
    let (mut sum, mut weight) = (0.0f32, 0.0f32);
    for harmonic in 1..=SINES {
        if harmonic as f32 * dt >= 0.45 {
            break;
        }
        let mut level = (harmonic as f32).powf(-tilt);
        if harmonic % 2 == 0 {
            level *= even;
        }
        sum += level * current;
        weight += level;
        let next = 2.0 * c * current - previous;
        previous = current;
        current = next;
    }
    if weight > 0.0 {
        sum / weight.max(1.0)
    } else {
        0.0
    }
}

/// The Swarm oscillator's saws, spread by Shape and panned by Timbre.
pub const SWARM_PLACES: [f32; SWARM] = [-1.0, -0.66, -0.33, 0.0, 0.33, 0.66, 1.0];

/// What every voice reads of the controls for one sample.
#[derive(Clone, Copy, Debug)]
pub struct Controls {
    pub sample_rate: f32,
    pub oscillator: usize,
    pub shape: f32,
    pub timbre: f32,
    /// Semitones added to every note: octave, tune and the wheel.
    pub transpose: f32,
    pub sub: f32,
    pub noise: f32,
    pub filter: usize,
    pub cutoff: f32,
    pub resonance: f32,
    pub character: f32,
    pub key_track: f32,
    pub filter_env: f32,
    pub velocity: f32,
    pub glide_coefficient: f32,
    pub amp_times: EnvelopeTimes,
    pub filter_times: EnvelopeTimes,
}

/// The formants of the vowels a, e, i, o and u.
const VOWELS: [[f32; 3]; 5] = [
    [730.0, 1090.0, 2440.0],
    [530.0, 1840.0, 2480.0],
    [270.0, 2290.0, 3010.0],
    [570.0, 840.0, 2410.0],
    [300.0, 870.0, 2240.0],
];
pub const VOWEL_GAINS: [f32; 3] = [1.0, 0.6, 0.4];

/// The three formants of the vowel Character (0 to 1) morphs through,
/// moved by the cutoff: up an octave at 4 kHz.
pub fn vowel_formants(character: f32, cutoff: f32, sample_rate: f32) -> [f32; 3] {
    let place = character.clamp(0.0, 1.0) * (VOWELS.len() - 1) as f32;
    let first = (place as usize).min(VOWELS.len() - 2);
    let between = place - first as f32;
    let shift = (cutoff / 1000.0).sqrt().clamp(0.35, 2.8);
    std::array::from_fn(|formant| {
        let hz = VOWELS[first][formant]
            + between * (VOWELS[first + 1][formant] - VOWELS[first][formant]);
        (hz * shift).min(sample_rate * 0.45)
    })
}

pub struct Voice {
    pub pitch: u8,
    pub age: u64,
    velocity: Velocity,
    /// How far the note sounding lies from `pitch`, in semitones, shrinking
    /// to zero under glide; kept apart from the pitch so a slow glide does
    /// not stall on the rounding of a large number.
    offset: f32,
    phase: f32,
    sub_phase: f32,
    swarm: [f32; SWARM],
    noise: u32,
    increment: f32,
    swarm_increments: [f32; SWARM],
    amp: Envelope,
    filter_envelope: Envelope,
    svf: [Svf; 3],
    /// The Vowel's formants on what differs between the two sides.
    vowel_side: [Svf; 3],
    svf_coefficients: [Coefficients; 3],
    ladder: [f32; 4],
    ladder_g: f32,
    comb: Box<[f32]>,
    comb_write: usize,
    comb_delay: f32,
    comb_low: f32,
    /// Samples generated: the control updates fall on its multiples.
    count: u32,
}

impl Voice {
    /// A silent voice whose Comb can tune down to [`COMB_LOWEST_HZ`].
    pub fn new(sample_rate: f32) -> Self {
        let comb = (sample_rate / COMB_LOWEST_HZ).ceil() as usize + 4;
        let flat = Coefficients::new(sample_rate, 1000.0, 0.7);
        Self {
            pitch: 0,
            age: 0,
            velocity: Velocity::default(),
            offset: 0.0,
            phase: 0.0,
            sub_phase: 0.0,
            swarm: [0.0; SWARM],
            noise: 1,
            increment: 0.0,
            swarm_increments: [0.0; SWARM],
            amp: Envelope::default(),
            filter_envelope: Envelope::default(),
            svf: [Svf::default(); 3],
            vowel_side: [Svf::default(); 3],
            svf_coefficients: [flat; 3],
            ladder: [0.0; 4],
            ladder_g: 0.0,
            comb: vec![0.0; comb].into_boxed_slice(),
            comb_write: 0,
            comb_delay: 1.0,
            comb_low: 0.0,
            count: 0,
        }
    }

    /// Back to silence; keeps its buffers.
    pub fn clear(&mut self) {
        self.amp = Envelope::default();
        self.filter_envelope = Envelope::default();
        self.svf = [Svf::default(); 3];
        self.vowel_side = [Svf::default(); 3];
        self.ladder = [0.0; 4];
        self.comb.fill(0.0);
        self.comb_low = 0.0;
        self.count = 0;
    }

    pub fn active(&self) -> bool {
        self.amp.active()
    }

    pub fn released(&self) -> bool {
        self.amp.released()
    }

    /// The amplitude envelope's level.
    #[cfg(test)]
    pub fn amp_level(&self) -> f32 {
        self.amp.level()
    }

    /// The note it is heading for, or sounding.
    pub fn sounding(&self) -> f32 {
        f32::from(self.pitch) + self.offset
    }

    /// Starts `pitch` from `from` (a gliding start) or at once. A new note
    /// starts its phases and filter afresh; a legato one keeps them.
    pub fn start(&mut self, pitch: u8, velocity: u8, age: u64, from: Option<f32>, retrigger: bool) {
        let was_silent = !self.active();
        self.pitch = pitch.min(127);
        self.age = age;
        self.velocity.strike(velocity, !was_silent);
        self.offset = from.map_or(0.0, |from| from - f32::from(self.pitch));
        if was_silent {
            // Every voice of a chord starts from its own place in the swarm.
            self.noise = 0x9E37_79B9 ^ (u32::from(pitch) << 8) ^ age as u32;
            self.noise |= 1;
            for (index, phase) in self.swarm.iter_mut().enumerate() {
                *phase = (index as f32 * 0.618_034 + f32::from(pitch) * 0.137).fract();
            }
            self.phase = 0.0;
            self.sub_phase = 0.0;
            self.svf = [Svf::default(); 3];
            self.vowel_side = [Svf::default(); 3];
            self.ladder = [0.0; 4];
            self.comb.fill(0.0);
            self.comb_low = 0.0;
        }
        // The pitch and the filter are worked out on the first sample.
        self.count = 0;
        if retrigger || was_silent {
            self.amp.trigger();
            self.filter_envelope.trigger();
        }
    }

    pub fn release(&mut self, controls: &Controls) {
        self.amp.release(&controls.amp_times);
        self.filter_envelope.release(&controls.filter_times);
    }

    fn noise(&mut self) -> f32 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        self.noise as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// New pitch and filter coefficients, every few samples.
    fn update(&mut self, c: &Controls, envelope: f32) {
        let rate = c.sample_rate;
        let note = self.sounding() + c.transpose;
        let hz = 440.0 * ((note - 69.0) / 12.0).exp2();
        self.increment = (hz / rate).clamp(0.0, 0.49);
        if c.oscillator == oscillator::SWARM {
            // Up to 0.7 semitone either way at full Shape.
            let spread = 0.7 * c.shape * c.shape;
            for (increment, place) in self.swarm_increments.iter_mut().zip(SWARM_PLACES) {
                *increment = (self.increment * (place * spread / 12.0).exp2()).min(0.49);
            }
        }
        let tracked = c.key_track * (f32::from(self.pitch) - 60.0) / 12.0;
        let cutoff =
            (c.cutoff * (tracked + c.filter_env * envelope).exp2()).clamp(20.0, rate * 0.45);
        match c.filter {
            filter::LADDER => {
                self.ladder_g = 1.0 - (-std::f32::consts::TAU * cutoff / rate).exp();
            }
            filter::SVF => {
                let q = 0.5 + 19.5 * c.resonance * c.resonance;
                self.svf_coefficients[0] = Coefficients::new(rate, cutoff, q);
            }
            filter::COMB => {
                let lowest = rate / (self.comb.len() - 3) as f32;
                self.comb_delay = rate / cutoff.max(lowest);
            }
            filter::VOWEL => {
                let q = 4.0 + 16.0 * c.resonance;
                let formants = vowel_formants(c.character, cutoff, rate);
                for (coefficients, hz) in self.svf_coefficients.iter_mut().zip(formants) {
                    *coefficients = Coefficients::new(rate, hz, q);
                }
            }
            _ => {}
        }
    }

    fn oscillate(&mut self, c: &Controls, table: TableRef<'_>) -> [f32; 2] {
        let dt = self.increment;
        let t = self.phase;
        let mono = match c.oscillator {
            oscillator::SWARM => None,
            oscillator::PULSAR => Some(pulsar(t, dt, c.shape, c.timbre)),
            oscillator::SINES => Some(sines(t, dt, c.shape, c.timbre)),
            oscillator::WAVETABLE => {
                let level = crate::wavetables::level_for(f64::from(dt));
                Some(table.read(c.shape, t, level))
            }
            _ => Some(classic(t, dt, c.shape, c.timbre)),
        };
        self.phase = (self.phase + dt).fract();
        let [mut left, mut right] = match mono {
            Some(sample) => [sample, sample],
            None => {
                // The centre saw in both sides, the others panned out as
                // Timbre widens them.
                let width = c.timbre.clamp(0.0, 1.0);
                let (mut left, mut right) = (0.0, 0.0);
                let voices = self
                    .swarm
                    .iter_mut()
                    .zip(&self.swarm_increments)
                    .zip(&SWARM_PLACES);
                for ((phase, &increment), &place) in voices {
                    let sample = saw(*phase, increment);
                    *phase = (*phase + increment).fract();
                    let pan = place * width;
                    left += sample * (1.0 - pan) * 0.5;
                    right += sample * (1.0 + pan) * 0.5;
                }
                [left * 0.55, right * 0.55]
            }
        };
        if c.sub > 0.0 {
            let sub = sine(self.sub_phase) * c.sub;
            left += sub;
            right += sub;
        }
        self.sub_phase = (self.sub_phase + dt * 0.5).fract();
        if c.noise > 0.0 {
            let noise = self.noise() * c.noise;
            left += noise;
            right += noise;
        }
        [left, right]
    }

    fn filter_one(&mut self, c: &Controls, input: f32, side: usize) -> f32 {
        match c.filter {
            filter::SVF => {
                let out = self.svf[side].process(input, self.svf_coefficients[0]);
                let morph = c.character.clamp(0.0, 1.0) * 2.0;
                if morph <= 1.0 {
                    out.low + morph * (out.band - out.low)
                } else {
                    out.band + (morph - 1.0) * (out.high - out.band)
                }
            }
            _ => input,
        }
    }

    /// The filter module on the voice's two sides; the Ladder and the Comb
    /// work on their sum, the SVF and the Vowel keep the width.
    fn filter(&mut self, c: &Controls, [left, right]: [f32; 2]) -> [f32; 2] {
        match c.filter {
            filter::OFF => [left, right],
            filter::SVF => [self.filter_one(c, left, 0), self.filter_one(c, right, 1)],
            filter::LADDER => {
                // Character drives the stages into saturation; four poles
                // with feedback that rings towards self-oscillation.
                let drive = 1.0 + 7.0 * c.character.clamp(0.0, 1.0);
                let feedback = 3.9 * c.resonance.clamp(0.0, 1.0);
                let g = self.ladder_g;
                let mid = 0.5 * (left + right);
                let side = 0.5 * (left - right);
                let u = (drive * mid - feedback * self.ladder[3]).tanh();
                self.ladder[0] = flush(self.ladder[0] + g * (u - self.ladder[0]));
                self.ladder[1] = flush(self.ladder[1] + g * (self.ladder[0] - self.ladder[1]));
                self.ladder[2] = flush(self.ladder[2] + g * (self.ladder[1] - self.ladder[2]));
                self.ladder[3] = flush(self.ladder[3] + g * (self.ladder[2] - self.ladder[3]));
                let out = self.ladder[3] * (1.0 + 0.5 * feedback) / drive.sqrt();
                // The width of a Swarm rides on top of the low-passed sum,
                // through the same first stage.
                [out + side * g.min(1.0), out - side * g.min(1.0)]
            }
            filter::COMB => {
                let feedback = 0.97 * c.resonance.clamp(0.0, 1.0);
                let damping = 0.9 * c.character.clamp(0.0, 1.0);
                let len = self.comb.len();
                let read = self.comb_write as f32 + len as f32 - self.comb_delay;
                let first = read as usize % len;
                let between = read.fract();
                let delayed =
                    self.comb[first] + between * (self.comb[(first + 1) % len] - self.comb[first]);
                self.comb_low = flush(self.comb_low + (1.0 - damping) * (delayed - self.comb_low));
                let mid = 0.5 * (left + right);
                let out = mid + feedback * self.comb_low;
                self.comb[self.comb_write] = flush(out.clamp(-4.0, 4.0));
                self.comb_write = (self.comb_write + 1) % len;
                let side = 0.5 * (left - right);
                let level = out * (1.0 - 0.6 * feedback);
                [level + side, level - side]
            }
            _ => {
                // The filter is linear: sum and difference filtered apart
                // are the two sides filtered.
                let mid = 0.5 * (left + right);
                let side = 0.5 * (left - right);
                let (mut out, mut width) = (0.0, 0.0);
                let formants = self
                    .svf
                    .iter_mut()
                    .zip(&mut self.vowel_side)
                    .zip(&self.svf_coefficients)
                    .zip(&VOWEL_GAINS);
                for (((svf, other), &coefficients), &gain) in formants {
                    out += svf.process(mid, coefficients).band * gain;
                    width += other.process(side, coefficients).band * gain;
                }
                [out + width, out - width]
            }
        }
    }

    /// The voice's next sample, both sides.
    pub fn generate(&mut self, c: &Controls, table: TableRef<'_>) -> [f32; 2] {
        if self.offset != 0.0 {
            self.offset -= self.offset * c.glide_coefficient;
            if self.offset.abs() < 1e-3 {
                self.offset = 0.0;
            }
        }
        let envelope = self.filter_envelope.tick(&c.filter_times);
        if self.count.is_multiple_of(CONTROL_PERIOD) {
            self.update(c, envelope);
        }
        self.count = self.count.wrapping_add(1);
        let raw = self.oscillate(c, table);
        let [left, right] = self.filter(c, raw);
        let amp = self.amp.tick(&c.amp_times);
        let velocity = self.velocity.tick(c.sample_rate);
        let gain = amp * (1.0 - c.velocity + c.velocity * velocity);
        let out = [left * gain, right * gain];
        if out.iter().all(|sample| sample.is_finite()) {
            out
        } else {
            // Never let a broken sample through, nor keep the state that
            // made it.
            self.svf = [Svf::default(); 3];
            self.vowel_side = [Svf::default(); 3];
            self.ladder = [0.0; 4];
            self.comb.fill(0.0);
            self.comb_low = 0.0;
            [0.0, 0.0]
        }
    }
}

impl crate::poly::PolyVoice for Voice {
    fn pitch(&self) -> u8 {
        self.pitch
    }
    fn age(&self) -> u64 {
        self.age
    }
    fn active(&self) -> bool {
        Voice::active(self)
    }
    fn released(&self) -> bool {
        Voice::released(self)
    }
}
