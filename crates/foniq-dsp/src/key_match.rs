//! Key Match: tunes a track to a key, the one heard on another track or one
//! set by hand.
//!
//! The other track comes in through the sidechain and is analysed as the
//! Key Finder does, so nothing has to be set up over there, and an export
//! tunes as playback does. Two ways to tune:
//!
//! - **Notes** pulls each note to the nearest note of the key's scale, as
//!   Auto-Tune does. It reads one pitch at a time: for a voice or a lead.
//! - **Transpose** moves the whole track by the semitones between its own
//!   key, found by the same analysis, and the target: for loops and chords,
//!   which a note by note correction would tear apart.

use foniq_core::effect::{EffectType, KeyMeter, ParamDescriptor};
use foniq_core::routing::{ExternalInputBlock, ExternalInputDescriptor, ExternalInputId};

use crate::effect::AudioEffect;
use crate::key_finder::KeyFinderEffect;
use crate::pitch_shifter::Voice;

pub mod param {
    pub const MODE: usize = 0;
    /// The tonic used with no sidechain, 0 for C.
    pub const KEY: usize = 1;
    /// The scale used with no sidechain.
    pub const SCALE: usize = 2;
    /// How long a correction takes to arrive.
    pub const SPEED: usize = 3;
    pub const AMOUNT: usize = 4;
    pub const MIX: usize = 5;
    pub const COUNT: usize = 6;
}

pub const MODE_NAMES: [&str; 2] = ["Notes", "Transpose"];
pub const SCALE_NAMES: [&str; 3] = ["Major", "Minor", "Chromatic"];
/// The semitones of each scale of [`SCALE_NAMES`], from its tonic.
const SCALES: [&[usize]; 3] = [
    &[0, 2, 4, 5, 7, 9, 11],
    &[0, 2, 3, 5, 7, 8, 10],
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
];

/// The sidechain whose key is followed.
pub const KEY_FROM: ExternalInputId = ExternalInputId(1);

pub static KEY_MATCH_PARAMS: &[ParamDescriptor] = &[
    ParamDescriptor {
        name: "Mode",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        unit: "",
    },
    ParamDescriptor {
        name: "Key",
        min: 0.0,
        max: 11.0,
        default: 0.0,
        unit: "",
    },
    ParamDescriptor {
        name: "Scale",
        min: 0.0,
        max: 2.0,
        default: 0.0,
        unit: "",
    },
    ParamDescriptor {
        name: "Speed",
        min: 0.0,
        max: 400.0,
        default: 40.0,
        unit: "ms",
    },
    ParamDescriptor {
        name: "Amount",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "",
    },
    ParamDescriptor {
        name: "Mix",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "",
    },
];

/// The fixed delay of the effect, and the length of a Transpose grain.
const GRAIN_MS: f32 = 40.0;
/// Even at Speed 0 a correction glides this long, or it would click.
const SHORTEST_GLIDE_MS: f32 = 3.0;
/// The rate the pitch is read at, near enough.
const DETECT_RATE: f32 = 12_000.0;
/// Samples the pitch compares, at the detection rate: 32 ms.
const WINDOW: usize = 384;
/// The shortest and longest periods read: 1 200 Hz down to 80 Hz.
const MIN_LAG: usize = 10;
const MAX_LAG: usize = 150;
/// Samples between two readings, at the detection rate.
const DETECT_HOP: usize = 64;
/// A period fits when its normalised difference is under this.
const PERIODIC: f32 = 0.15;
/// A key is followed from this confidence on.
const SURE: u8 = 40;
/// The channels delayed with the effect; any past these stay as they came.
const DRY_CHANNELS: usize = 8;
/// Frames of sidechain mixed to the analyser at a time.
const CHUNK: usize = 256;

/// Reads one channel a fixed time behind, faster or slower than it came in.
/// As the reader drifts from that time it jumps by one period of the note,
/// where the waveform repeats, with a short crossfade.
struct Splicer {
    ring: Vec<f32>,
    written: u64,
    delay: f64,
    read: f64,
    /// Where the reader left from, and the samples its fade still lasts.
    left: f64,
    fading: f64,
    fade: f64,
}

impl Splicer {
    fn new(sample_rate: f32, delay: u32) -> Self {
        let mut splicer = Self {
            ring: vec![0.0; delay as usize * 4 + 64],
            written: 0,
            delay: f64::from(delay),
            read: 0.0,
            left: 0.0,
            fading: 0.0,
            fade: (f64::from(sample_rate) * 0.004).max(1.0),
        };
        splicer.clear();
        splicer
    }

    fn clear(&mut self) {
        self.ring.fill(0.0);
        self.written = 0;
        self.read = -self.delay;
        self.fading = 0.0;
    }

    fn at(&self, position: f64) -> f32 {
        if position < 0.0 {
            return 0.0;
        }
        let index = position as usize % self.ring.len();
        let next = (index + 1) % self.ring.len();
        let between = position.fract() as f32;
        self.ring[index] + (self.ring[next] - self.ring[index]) * between
    }

    /// One sample out for `input`, `period` samples being what a jump spans.
    fn process_sample(&mut self, input: f32, ratio: f64, period: f64) -> f32 {
        let index = self.written as usize % self.ring.len();
        self.ring[index] = input;
        self.written += 1;
        let newest = (self.written - 1) as f64;
        let behind = newest - self.read;
        if self.fading <= 0.0 && (behind - self.delay).abs() > period / 2.0 {
            self.left = self.read;
            self.read += if behind > self.delay { period } else { -period };
            self.fading = self.fade.min(period);
        }
        // Never past what was written, whatever the drift.
        self.read = self.read.min(newest);
        let mut out = self.at(self.read);
        if self.fading > 0.0 {
            let old = (self.fading / self.fade.min(period)).clamp(0.0, 1.0) as f32;
            out += (self.at(self.left.min(newest)) - out) * old;
            self.left += ratio;
            self.fading -= 1.0;
        }
        self.read += ratio;
        out
    }
}

/// The period of the pitch in `frame`, in its samples, by the YIN method, or
/// `None` for silence, noise or a chord. `frame` holds `WINDOW + MAX_LAG`
/// samples; `difference` is scratch of `MAX_LAG + 1`.
fn period(frame: &[f32], difference: &mut [f32]) -> Option<f32> {
    let energy: f32 = frame.iter().take(WINDOW).map(|s| s * s).sum();
    if !(energy > 1e-4 && energy.is_finite()) {
        return None;
    }
    let mut running = 0.0;
    difference[0] = 1.0;
    for lag in 1..=MAX_LAG {
        let sum: f32 = frame[..WINDOW]
            .iter()
            .zip(&frame[lag..lag + WINDOW])
            .map(|(a, b)| (a - b) * (a - b))
            .sum();
        running += sum;
        difference[lag] = if running > 0.0 {
            sum * lag as f32 / running
        } else {
            1.0
        };
    }
    let mut lag = MIN_LAG;
    while lag < MAX_LAG && difference[lag] >= PERIODIC {
        lag += 1;
    }
    if lag >= MAX_LAG {
        return None;
    }
    while lag + 1 < MAX_LAG && difference[lag + 1] < difference[lag] {
        lag += 1;
    }
    // Between samples: the bottom of the parabola through the three around.
    let (left, mid, right) = (difference[lag - 1], difference[lag], difference[lag + 1]);
    let curve = left - 2.0 * mid + right;
    let offset = if curve > 1e-9 {
        (0.5 * (left - right) / curve).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    Some(lag as f32 + offset)
}

/// The semitones from `note`, a MIDI note with its fraction, to the nearest
/// note of the scale.
pub fn correction(note: f32, tonic: usize, scale: usize) -> f32 {
    let degrees = SCALES[scale.min(SCALES.len() - 1)];
    let floor = note.floor() as i32;
    (floor - 2..=floor + 3)
        .filter(|&candidate| {
            let degree = (candidate - tonic as i32).rem_euclid(12) as usize;
            degrees.contains(&degree)
        })
        .map(|candidate| candidate as f32 - note)
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))
        .unwrap_or(0.0)
}

/// The shortest way, in semitones, from one key to another. A minor key is
/// taken as its relative major, whose notes it shares.
pub fn transposition(from: (usize, bool), to: (usize, bool)) -> i32 {
    let major = |(tonic, minor): (usize, bool)| (tonic + if minor { 3 } else { 0 }) as i32;
    (major(to) - major(from) + 6).rem_euclid(12) - 6
}

pub struct KeyMatchEffect {
    params: [f32; param::COUNT],
    inputs: [ExternalInputDescriptor; 1],
    sample_rate: f32,
    /// The readers of each mode: grains for Transpose, one period at a time
    /// for Notes.
    voices: [Voice; 2],
    splicers: [Splicer; 2],
    /// The period of the note now heard, in samples.
    period: f64,
    /// Analyses of the sidechain and of the signal itself.
    target_ear: KeyFinderEffect,
    own_ear: KeyFinderEffect,
    /// The last sure keys heard.
    heard_target: Option<(usize, bool)>,
    heard_own: Option<(usize, bool)>,
    following: bool,
    /// The pitch detector: the signal at the detection rate, round a ring.
    ring: [f32; WINDOW + MAX_LAG],
    write: usize,
    since_reading: usize,
    frame: [f32; WINDOW + MAX_LAG],
    difference: [f32; MAX_LAG + 1],
    decimation: usize,
    sum: f32,
    summed: usize,
    /// The semitones asked for, and those applied as they glide there.
    wanted: f32,
    applied: f32,
    scratch: [f32; CHUNK],
    /// The signal as it came in, `latency_samples` behind, to mix with: one
    /// ring per channel.
    dry: Vec<Vec<f32>>,
    dry_at: usize,
}

impl KeyMatchEffect {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 1.0 {
            sample_rate
        } else {
            48_000.0
        };
        Self {
            params: std::array::from_fn(|index| KEY_MATCH_PARAMS[index].default),
            inputs: [ExternalInputDescriptor {
                id: KEY_FROM,
                name: "Key from".into(),
                channels: 2,
            }],
            sample_rate,
            voices: std::array::from_fn(|_| Voice::with_longest_grain(sample_rate, GRAIN_MS)),
            splicers: std::array::from_fn(|_| {
                Splicer::new(sample_rate, (GRAIN_MS / 1000.0 * sample_rate) as u32)
            }),
            period: f64::from(sample_rate) * 0.01,
            target_ear: KeyFinderEffect::new(sample_rate),
            own_ear: KeyFinderEffect::new(sample_rate),
            heard_target: None,
            heard_own: None,
            following: false,
            ring: [0.0; WINDOW + MAX_LAG],
            write: 0,
            since_reading: 0,
            frame: [0.0; WINDOW + MAX_LAG],
            difference: [0.0; MAX_LAG + 1],
            decimation: ((sample_rate / DETECT_RATE).round() as usize).max(1),
            sum: 0.0,
            summed: 0,
            wanted: 0.0,
            applied: 0.0,
            scratch: [0.0; CHUNK],
            dry: vec![vec![0.0; (GRAIN_MS / 1000.0 * sample_rate) as usize]; DRY_CHANNELS],
            dry_at: 0,
        }
    }

    fn choice(&self, index: usize) -> usize {
        self.params[index].round().max(0.0) as usize
    }

    fn transposes(&self) -> bool {
        self.choice(param::MODE) == 1
    }

    /// The key tuned to: tonic, and scale of [`SCALE_NAMES`].
    fn target(&self) -> (usize, usize) {
        match self.heard_target {
            Some((tonic, minor)) if self.following => (tonic, usize::from(minor)),
            _ => (self.choice(param::KEY) % 12, self.choice(param::SCALE)),
        }
    }

    /// Plugged into a track no key has been heard on: nothing is moved, as
    /// the key set by hand is not the one asked for.
    fn waiting(&self) -> bool {
        self.following && self.heard_target.is_none()
    }

    /// Takes the key `ear` hears into `heard`, once it is sure of it.
    fn take(ear: &mut KeyFinderEffect, heard: &mut Option<(usize, bool)>) {
        if let Some(reading) = ear.take_key_reading() {
            if reading.confidence >= SURE {
                if let Some(key) = reading.tonic_and_mode() {
                    *heard = Some(key);
                }
            }
        }
    }

    /// Feeds the detector one mono sample, and asks for a new correction
    /// when a reading is due.
    fn detect(&mut self, mono: f32) {
        self.sum += mono;
        self.summed += 1;
        if self.summed < self.decimation {
            return;
        }
        self.ring[self.write] = self.sum / self.summed as f32;
        (self.sum, self.summed) = (0.0, 0);
        self.write = (self.write + 1) % self.ring.len();
        self.since_reading += 1;
        if self.since_reading < DETECT_HOP {
            return;
        }
        self.since_reading = 0;
        // The ring from its oldest sample, in one piece.
        let (newer, older) = self.ring.split_at(self.write);
        self.frame[..older.len()].copy_from_slice(older);
        self.frame[older.len()..].copy_from_slice(newer);
        self.wanted = match period(&self.frame, &mut self.difference) {
            Some(period) => {
                let rate = self.sample_rate / self.decimation as f32;
                let note = 69.0 + 12.0 * (rate / period / 440.0).log2();
                let (tonic, scale) = self.target();
                self.period = f64::from(period) * self.decimation as f64;
                if self.waiting() {
                    0.0
                } else {
                    correction(note, tonic, scale)
                }
            }
            // Between notes and in breaths nothing is moved.
            None => 0.0,
        };
    }
}

impl AudioEffect for KeyMatchEffect {
    fn supports_level_meter(&self) -> bool {
        true
    }

    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate as u32)
    }

    fn latency_samples(&self) -> u32 {
        (GRAIN_MS / 1000.0 * self.sample_rate) as u32
    }

    fn external_inputs(&self) -> &[ExternalInputDescriptor] {
        &self.inputs
    }

    /// The key tuned to, its confidence 0 when it was set by hand, and in
    /// `tuning_cents` the correction now applied, within a semitone.
    fn take_key_reading(&mut self) -> Option<KeyMeter> {
        let (tonic, scale) = self.target();
        let follows = self.following && self.heard_target.is_some();
        Some(KeyMeter {
            key: (tonic + if scale == 1 { 12 } else { 0 }) as u8,
            confidence: if follows { 255 } else { 0 },
            tuning_cents: (self.applied * 100.0).round().clamp(-100.0, 100.0) as i8,
            ..KeyMeter::SILENT
        })
    }

    fn effect_type(&self) -> EffectType {
        EffectType::KeyMatch
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        KEY_MATCH_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = KEY_MATCH_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let value = value.clamp(descriptor.min, descriptor.max);
        if matches!(index, param::MODE | param::KEY | param::SCALE) {
            self.params[index] = value.round();
        } else {
            self.params[index] = value;
        }
        true
    }

    fn get_param(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    fn process(&mut self, buffer: &mut [f32], channels: usize) {
        self.process_with_inputs(buffer, channels, &[]);
    }

    fn process_with_inputs(
        &mut self,
        buffer: &mut [f32],
        channels: usize,
        inputs: &[ExternalInputBlock<'_>],
    ) {
        if channels == 0 {
            return;
        }
        let sidechain = inputs
            .iter()
            .find(|input| input.id == KEY_FROM && input.connected && input.channels > 0);
        self.following = sidechain.is_some();
        match sidechain {
            Some(input) => {
                self.target_ear.listen(input.samples, input.channels);
                Self::take(&mut self.target_ear, &mut self.heard_target);
            }
            None => self.heard_target = None,
        }
        let transposes = self.transposes();
        if transposes {
            // Mixed to mono a chunk at a time, as the block may be long.
            for chunk in buffer.chunks(CHUNK * channels) {
                let mut frames = 0;
                for frame in chunk.chunks_exact(channels) {
                    let mono = frame.iter().sum::<f32>() / channels as f32;
                    self.scratch[frames] = if mono.is_finite() { mono } else { 0.0 };
                    frames += 1;
                }
                self.own_ear.listen(&self.scratch[..frames], 1);
            }
            Self::take(&mut self.own_ear, &mut self.heard_own);
            let own_key = self.heard_own.filter(|_| !self.waiting());
            self.wanted = own_key.map_or(0.0, |own| {
                let (tonic, scale) = self.target();
                // A chromatic target has no mode of its own.
                let minor = scale == 1 || (scale == 2 && own.1);
                transposition(own, (tonic, minor)) as f32
            });
        }
        let amount = self.params[param::AMOUNT];
        let mix = self.params[param::MIX];
        let glide_ms = self.params[param::SPEED].max(SHORTEST_GLIDE_MS);
        let glide = 1.0 - (-1.0 / (glide_ms * 0.001 * self.sample_rate)).exp();
        let hop = (f64::from(GRAIN_MS) * 0.001 * f64::from(self.sample_rate) * 0.5).max(8.0);
        for frame in buffer.chunks_exact_mut(channels) {
            if !transposes {
                let mono = frame.iter().sum::<f32>() / channels as f32;
                self.detect(if mono.is_finite() { mono } else { 0.0 });
            }
            self.applied += (self.wanted * amount - self.applied) * glide;
            if self.applied.abs() < 1e-4 && self.wanted == 0.0 {
                self.applied = 0.0;
            }
            let ratio = 2.0_f64.powf(f64::from(self.applied) / 12.0);
            // Channels past the second stay dry: they have no voice.
            let length = self.dry.first().map_or(0, Vec::len);
            for (channel, sample) in frame.iter_mut().enumerate().take(DRY_CHANNELS) {
                let input = if sample.is_finite() { *sample } else { 0.0 };
                // What came in a latency ago, in time with the wet signal.
                let Some(held) = self.dry[channel].get_mut(self.dry_at) else {
                    continue;
                };
                let dry = std::mem::replace(held, input);
                // Channels past the second have no reader: delayed only.
                if channel >= 2 {
                    *sample = dry;
                    continue;
                }
                // Both keep their history, so Mode changes without a gap.
                let grains = self.voices[channel].process_sample(
                    input,
                    if transposes { ratio } else { 1.0 },
                    hop,
                );
                let periods = self.splicers[channel].process_sample(
                    input,
                    if transposes { 1.0 } else { ratio },
                    self.period,
                );
                let wet = if transposes { grains } else { periods };
                *sample = dry + (wet - dry) * mix;
                if !sample.is_finite() {
                    *sample = 0.0;
                }
            }
            if length > 0 {
                self.dry_at = (self.dry_at + 1) % length;
            }
        }
    }

    fn reset(&mut self) {
        self.voices.iter_mut().for_each(Voice::clear);
        self.splicers.iter_mut().for_each(Splicer::clear);
        self.target_ear.reset();
        self.own_ear.reset();
        self.heard_target = None;
        self.heard_own = None;
        self.ring = [0.0; WINDOW + MAX_LAG];
        (self.write, self.since_reading, self.summed) = (0, 0, 0);
        self.sum = 0.0;
        self.wanted = 0.0;
        self.applied = 0.0;
        self.dry.iter_mut().for_each(|ring| ring.fill(0.0));
        self.dry_at = 0;
    }
}

#[cfg(test)]
#[path = "key_match_tests.rs"]
mod tests;
