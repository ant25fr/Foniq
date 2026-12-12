//! Key Finder: listens to what passes and names the key it is in, as Mixed
//! In Key and Cubase's chord tools do. The signal leaves untouched.
//!
//! A long FFT of the mono sum is folded into twelve pitch classes (the
//! chroma, C first): the strongest bin of each semitone counts, not the sum of
//! its bins, because the highs hold far more bins per semitone than the lows
//! and a sum would let noise and cymbals outvote the notes. Each frame is
//! normalised so a loud passage does not outvote a quiet one, and averaged
//! over Memory seconds. The average is correlated
//! with a profile of how much each degree of a major and of a minor key is
//! used, turned to each of the twelve tonics: the best of the 24 fits is the
//! key.
//!
//! The tuning of a song is found the same way, from the same spectrum: the
//! sharp peaks of tonal notes each sit some fraction of a semitone from the
//! nearest note of A = 440, and when they agree that fraction is how far the
//! song is tuned from 440. It is read as an angle (a semitone is one turn),
//! so 49 cents sharp and 49 flat are neighbours, and trusted only while the
//! peaks agree: noise has no tuning.

use std::sync::Arc;

use foniq_core::effect::{EffectType, KeyMeter, ParamDescriptor};
use rustfft::num_complex::Complex;
use rustfft::Fft;

use crate::effect::AudioEffect;

pub mod param {
    pub const MEMORY: usize = 0;
    pub const TUNING: usize = 1;
    pub const LOW_CUT: usize = 2;
    /// 0 Krumhansl-Kessler, 1 Temperley.
    pub const PROFILE: usize = 3;
    /// On, Tuning is found in the sound; off, Tuning is the one set.
    pub const AUTO_TUNE: usize = 4;
    pub const COUNT: usize = 5;
}

pub static KEY_FINDER_PARAMS: &[ParamDescriptor] = &[
    ParamDescriptor {
        name: "Memory",
        min: 2.0,
        max: 60.0,
        default: 20.0,
        unit: "s",
    },
    ParamDescriptor {
        name: "Tuning",
        min: 415.0,
        max: 466.0,
        default: 440.0,
        unit: "Hz",
    },
    ParamDescriptor {
        name: "Low Cut",
        min: 40.0,
        max: 400.0,
        default: 80.0,
        unit: "Hz",
    },
    ParamDescriptor {
        name: "Profile",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        unit: "",
    },
    ParamDescriptor {
        name: "Auto Tune",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "",
    },
];

/// Names of the Profile choices.
pub const PROFILE_NAMES: [&str; 2] = ["Krumhansl", "Temperley"];
/// Names of the pitch classes, C first.
pub const NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// Samples one measure covers: 3 Hz between bins at 48 kHz, fine enough to
/// tell the notes of the lowest octave apart.
const FFT_SIZE: usize = 16_384;
/// Samples between two measures.
const HOP: usize = 4_096;
/// The highest pitch read, above which little is tonal.
const HIGH_HZ: f32 = 5_000.0;
/// A frame whose summed amplitude is below this is silence: it says nothing.
const SILENCE: f32 = 1e-3;
/// The memory that must have built up before a key is named.
const MIN_WEIGHT: f32 = 0.15;
/// Peaks below this read as tuning only above it: lower notes sit too few
/// bins apart to place to a few cents.
const TUNING_LOW_HZ: f32 = 150.0;
/// ... and only below it, where partials of real instruments stay clean.
const TUNING_HIGH_HZ: f32 = 4_000.0;
/// A peak is tonal when it stands this many times above the bins around it.
const PEAK_OVER_FLOOR: f32 = 3.0;
/// How far the peaks must agree (0 none, 1 all the same) before the tuning
/// follows them.
const TUNING_AGREEMENT: f32 = 0.5;
/// The agreement must also beat what chance gives this many peaks, by this
/// many times its typical size: a few noise peaks agree by luck.
const TUNING_CHANCE: f32 = 3.0;
/// The tuning moves only when the reading is this many cents away: below
/// it the key does not change, and the bins are not laid out again.
const TUNING_STEP_CENTS: f32 = 2.0;

const KRUMHANSL: [[f32; 12]; 2] = [
    [
        6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
    ],
    [
        6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
    ],
];
const TEMPERLEY: [[f32; 12]; 2] = [
    [5.0, 2.0, 3.5, 2.0, 4.5, 4.0, 2.0, 4.5, 2.0, 3.5, 1.5, 4.0],
    [5.0, 2.0, 3.5, 4.5, 2.0, 4.0, 2.0, 4.5, 3.5, 2.0, 1.5, 4.0],
];

/// The Pearson correlation of two twelve-value vectors.
fn correlation(a: &[f32; 12], b: &[f32; 12]) -> f32 {
    let mean_a = a.iter().sum::<f32>() / 12.0;
    let mean_b = b.iter().sum::<f32>() / 12.0;
    let (mut cross, mut var_a, mut var_b) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        let (x, y) = (x - mean_a, y - mean_b);
        cross += x * y;
        var_a += x * x;
        var_b += y * y;
    }
    let scale = (var_a * var_b).sqrt();
    if scale > 1e-12 {
        cross / scale
    } else {
        0.0
    }
}

/// How well each of the 24 keys (majors from C, then minors from C) fits
/// `chroma`, as correlations from -1 to 1.
pub fn key_fits(chroma: &[f32; 12], profile: usize) -> [f32; 24] {
    let profiles = if profile == 0 { &KRUMHANSL } else { &TEMPERLEY };
    let mut fits = [0.0; 24];
    for (mode, weights) in profiles.iter().enumerate() {
        for tonic in 0..12 {
            let turned: [f32; 12] = std::array::from_fn(|degree| chroma[(tonic + degree) % 12]);
            fits[mode * 12 + tonic] = correlation(&turned, weights);
        }
    }
    fits
}

/// The reading for a chroma, as the device would give it once enough has
/// been heard.
pub fn reading(chroma: &[f32; 12], profile: usize) -> KeyMeter {
    let peak = chroma.iter().copied().fold(0.0_f32, f32::max);
    if !(peak.is_finite() && peak > 0.0) {
        return KeyMeter::SILENT;
    }
    let fits = key_fits(chroma, profile);
    let mut best = 0;
    for (index, fit) in fits.iter().enumerate() {
        if *fit > fits[best] {
            best = index;
        }
    }
    let second = fits
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != best)
        .map(|(_, fit)| *fit)
        .fold(f32::MIN, f32::max);
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    KeyMeter {
        chroma: std::array::from_fn(|index| byte(chroma[index] / peak)),
        scores: std::array::from_fn(|index| byte(fits[index])),
        key: best as u8,
        // A margin of a tenth of a correlation is already a clear call.
        confidence: byte((fits[best] - second) * 10.0).min(byte(fits[best])),
        tuning_cents: 0,
    }
}

/// The level below which three quarters of the semitones within an octave of
/// `note` lie: the noise floor there.
fn floor_around(levels: &[f32; 128], note: usize, range: (usize, usize)) -> f32 {
    // Only the semitones that are read: those outside it hold nothing, and a
    // window with them would lower the floor at the ends of the range.
    let from = note.saturating_sub(12).max(range.0);
    let to = (note + 13).min(range.1 + 1);
    let mut near = [0.0_f32; 25];
    let count = to - from;
    near[..count].copy_from_slice(&levels[from..to]);
    let near = &mut near[..count];
    near.sort_unstable_by(f32::total_cmp);
    near[count / 4]
}

pub struct KeyFinderEffect {
    params: [f32; param::COUNT],
    sample_rate: f32,
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    ring: Vec<f32>,
    write: usize,
    since_measure: usize,
    work: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    /// For each bin of the range read: its semitone (MIDI note) and how near
    /// the note it sits; 0 outside the range.
    bins: Vec<(u8, f32)>,
    /// The lowest and highest semitone `bins` reach.
    range: (usize, usize),
    /// The tuning found in the sound while Auto Tune is on.
    found_tuning: f32,
    /// What the peaks said, averaged over Memory like the chroma: the sum of
    /// their offsets from A = 440 as angles, and the weight behind it.
    offset_cos: f32,
    offset_sin: f32,
    offset_weight: f32,
    /// The squares of the weights, decayed twice as fast: with the weight it
    /// gives how many peaks the reading rests on.
    offset_squares: f32,
    /// Chroma averaged over Memory, and the weight of what it holds.
    chroma: [f32; 12],
    weight: f32,
    latest: KeyMeter,
}

impl KeyFinderEffect {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            sample_rate
        } else {
            48_000.0
        };
        let fft = rustfft::FftPlanner::<f32>::new().plan_fft_forward(FFT_SIZE);
        let window = (0..FFT_SIZE)
            .map(|index| 0.5 - 0.5 * (std::f32::consts::TAU * index as f32 / FFT_SIZE as f32).cos())
            .collect();
        let scratch = vec![Complex::new(0.0, 0.0); fft.get_inplace_scratch_len()];
        let mut effect = Self {
            params: std::array::from_fn(|index| KEY_FINDER_PARAMS[index].default),
            sample_rate,
            fft,
            window,
            ring: vec![0.0; FFT_SIZE],
            write: 0,
            since_measure: 0,
            work: vec![Complex::new(0.0, 0.0); FFT_SIZE],
            scratch,
            bins: vec![(0, 0.0); FFT_SIZE / 2],
            range: (0, 0),
            found_tuning: 440.0,
            offset_cos: 0.0,
            offset_sin: 0.0,
            offset_weight: 0.0,
            offset_squares: 0.0,
            chroma: [0.0; 12],
            weight: 0.0,
            latest: KeyMeter::SILENT,
        };
        effect.map_bins();
        effect
    }

    fn auto_tune(&self) -> bool {
        self.params[param::AUTO_TUNE] >= 0.5
    }

    /// The A, in hertz, the semitones are counted from: the one found in the
    /// sound under Auto Tune, otherwise Tuning.
    pub fn tuning_in_use(&self) -> f32 {
        if self.auto_tune() {
            self.found_tuning
        } else {
            self.params[param::TUNING]
        }
    }

    /// Lays each bin on its pitch class for the tuning and range in use.
    fn map_bins(&mut self) {
        let per_bin = self.sample_rate / FFT_SIZE as f32;
        let low = self.params[param::LOW_CUT];
        let tuning = self.tuning_in_use();
        let mut range = (usize::MAX, 0);
        for (index, slot) in self.bins.iter_mut().enumerate() {
            let frequency = index as f32 * per_bin;
            *slot = if frequency < low || frequency > HIGH_HZ {
                (0, 0.0)
            } else {
                let semitones = 69.0 + 12.0 * (frequency / tuning).log2();
                let nearest = semitones.round();
                // 1 within a quarter of a semitone of the note, 0 half a
                // semitone away. A peak between two bins puts the nearer
                // bin up to a bin's width from it, a good part of a
                // semitone in the lowest octaves: a point at the note and
                // nothing round it would drop such a peak by chance of
                // where it falls on the bins.
                let near = (4.0 * (0.5 - (semitones - nearest).abs())).clamp(0.0, 1.0);
                let note = (nearest as i64).clamp(0, 127) as u8;
                if near > 0.0 {
                    range = (
                        range.0.min(usize::from(note)),
                        range.1.max(usize::from(note)),
                    );
                }
                (note, near)
            };
        }
        self.range = if range.0 <= range.1 { range } else { (0, 0) };
    }

    fn measure(&mut self) {
        for (index, slot) in self.work.iter_mut().enumerate() {
            let sample = self.ring[(self.write + index) % FFT_SIZE];
            *slot = Complex::new(sample * self.window[index], 0.0);
        }
        self.fft
            .process_with_scratch(&mut self.work, &mut self.scratch);
        let scale = 4.0 / FFT_SIZE as f32;
        // The tuning first: this frame is laid on the notes it is heard on.
        if self.auto_tune() {
            let dt = HOP as f32 / self.sample_rate;
            self.follow_tuning(scale, (-dt / self.params[param::MEMORY]).exp());
        }
        // The strongest compressed bin of each semitone of the keyboard.
        let mut strongest = [0.0_f32; 128];
        let mut total = 0.0_f32;
        for (value, &(note, near)) in self.work.iter().zip(&self.bins) {
            if near <= 0.0 {
                continue;
            }
            let amplitude = value.norm() * scale;
            total += amplitude * near;
            // Compressed, so one loud partial does not hide the others.
            let level = (1.0 + 300.0 * amplitude).ln() * near;
            let slot = &mut strongest[usize::from(note)];
            *slot = slot.max(level);
        }
        // Only what stands above the floor around it is a note: noise lies at
        // about the same level on every semitone, and the lowest and highest
        // notes of the range would otherwise tilt the twelve classes.
        let mut frame = [0.0_f32; 12];
        for (note, level) in strongest.iter().enumerate() {
            if *level <= 0.0 {
                continue;
            }
            let floor = floor_around(&strongest, note, self.range);
            frame[note % 12] += (level - floor).max(0.0);
        }
        if !(total.is_finite() && total > SILENCE) {
            return;
        }
        let sum: f32 = frame.iter().sum();
        if !(sum.is_finite() && sum > 0.0) {
            return;
        }
        let dt = HOP as f32 / self.sample_rate;
        let keep = (-dt / self.params[param::MEMORY]).exp();
        for (held, new) in self.chroma.iter_mut().zip(frame) {
            *held = *held * keep + new / sum * (1.0 - keep);
        }
        self.weight = self.weight * keep + (1.0 - keep);
        self.latest = if self.weight >= MIN_WEIGHT {
            reading(&self.chroma, self.params[param::PROFILE] as usize)
        } else {
            KeyMeter::SILENT
        };
    }

    /// Adds what this frame's sharp peaks say of the tuning to what was heard
    /// before, and moves the tuning when they agree on a new one.
    fn follow_tuning(&mut self, scale: f32, keep: f32) {
        let per_bin = self.sample_rate / FFT_SIZE as f32;
        let from = ((TUNING_LOW_HZ / per_bin) as usize).max(10);
        let to = ((TUNING_HIGH_HZ / per_bin) as usize).min(FFT_SIZE / 2 - 10);
        let amplitude = |bin: usize| self.work[bin].norm() * scale;
        // Silence says nothing of the tuning, and does not make it forgotten.
        let loud: f32 = (from..to).map(amplitude).sum();
        if !(loud.is_finite() && loud > SILENCE) {
            return;
        }
        let (mut cos_sum, mut sin_sum, mut weight, mut squares) =
            (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
        for bin in from..to {
            let here = amplitude(bin);
            if !(here > amplitude(bin - 1)
                && here >= amplitude(bin + 1)
                && here > amplitude(bin - 2)
                && here >= amplitude(bin + 2))
            {
                continue;
            }
            let around: f32 = (3..=8)
                .map(|step| amplitude(bin - step) + amplitude(bin + step))
                .sum::<f32>()
                / 12.0;
            // Written so that a number that is not one is not a peak.
            let sharp = here > PEAK_OVER_FLOOR * around;
            if !sharp {
                continue;
            }
            // A parabola through the log amplitudes places the peak between
            // bins, as a fraction of a bin.
            let (a, b, c) = (
                amplitude(bin - 1).max(1e-12).ln(),
                here.max(1e-12).ln(),
                amplitude(bin + 1).max(1e-12).ln(),
            );
            let bend = a - 2.0 * b + c;
            let curved = bend < -1e-6;
            if !curved {
                continue;
            }
            let shift = (0.5 * (a - c) / bend).clamp(-0.5, 0.5);
            let hertz = (bin as f32 + shift) * per_bin;
            let semitones = 12.0 * (hertz / 440.0).log2();
            let off = semitones - semitones.round();
            let (sin, cos) = (std::f32::consts::TAU * off).sin_cos();
            let strength = (1.0 + 300.0 * here).ln();
            cos_sum += strength * cos;
            sin_sum += strength * sin;
            weight += strength;
            squares += strength * strength;
        }
        let fresh = 1.0 - keep;
        self.offset_cos = self.offset_cos * keep + cos_sum * fresh;
        self.offset_sin = self.offset_sin * keep + sin_sum * fresh;
        self.offset_weight = self.offset_weight * keep + weight * fresh;
        self.offset_squares = self.offset_squares * keep * keep + squares * fresh * fresh;
        if !(self.offset_weight > 1e-6 && self.offset_squares > 1e-12) {
            return;
        }
        let agreement = self.offset_cos.hypot(self.offset_sin) / self.offset_weight;
        // The peaks the reading rests on, counted so that a few strong ones
        // weigh as few.
        let peaks = self.offset_weight * self.offset_weight / self.offset_squares;
        let agree = agreement >= TUNING_AGREEMENT.max(TUNING_CHANCE / peaks.sqrt());
        if !agree {
            return;
        }
        let offset = self.offset_sin.atan2(self.offset_cos) / std::f32::consts::TAU;
        let tuning = (440.0 * 2.0_f32.powf(offset / 12.0)).clamp(
            KEY_FINDER_PARAMS[param::TUNING].min,
            KEY_FINDER_PARAMS[param::TUNING].max,
        );
        let cents = 1_200.0 * (tuning / self.found_tuning).log2();
        if cents.abs() >= TUNING_STEP_CENTS && tuning.is_finite() {
            self.found_tuning = tuning;
            self.map_bins();
        }
    }

    fn forget(&mut self) {
        self.ring.iter_mut().for_each(|sample| *sample = 0.0);
        self.since_measure = 0;
        self.chroma = [0.0; 12];
        self.weight = 0.0;
        self.latest = KeyMeter::SILENT;
        self.forget_tuning();
    }

    /// Back to A = 440 with nothing heard about the tuning.
    fn forget_tuning(&mut self) {
        self.offset_cos = 0.0;
        self.offset_sin = 0.0;
        self.offset_weight = 0.0;
        self.offset_squares = 0.0;
        if self.found_tuning != 440.0 {
            self.found_tuning = 440.0;
            if self.auto_tune() {
                self.map_bins();
            }
        }
    }
}

impl AudioEffect for KeyFinderEffect {
    fn supports_level_meter(&self) -> bool {
        true
    }

    fn take_key_reading(&mut self) -> Option<KeyMeter> {
        let mut meter = self.latest;
        if meter.key != KeyMeter::NO_KEY {
            let cents = 1_200.0 * (self.tuning_in_use() / 440.0).log2();
            if cents.is_finite() {
                meter.tuning_cents = cents.round().clamp(-100.0, 100.0) as i8;
            }
        }
        Some(meter)
    }

    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate as u32)
    }

    fn effect_type(&self) -> EffectType {
        EffectType::KeyFinder
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        KEY_FINDER_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = KEY_FINDER_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let value = value.clamp(descriptor.min, descriptor.max);
        let value = if matches!(index, param::PROFILE | param::AUTO_TUNE) {
            value.round()
        } else {
            value
        };
        if self.params[index] == value {
            return true;
        }
        self.params[index] = value;
        match index {
            // What was heard under another tuning or range no longer holds.
            // A set Tuning counts only while it is the one in use.
            param::TUNING if self.auto_tune() => {}
            param::AUTO_TUNE => {
                self.forget_tuning();
                self.map_bins();
                self.chroma = [0.0; 12];
                self.weight = 0.0;
                self.latest = KeyMeter::SILENT;
            }
            param::TUNING | param::LOW_CUT => {
                self.map_bins();
                self.chroma = [0.0; 12];
                self.weight = 0.0;
                self.latest = KeyMeter::SILENT;
            }
            param::PROFILE if self.weight >= MIN_WEIGHT => {
                self.latest = reading(&self.chroma, value as usize);
            }
            _ => {}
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
        for frame in buffer.chunks_exact(channels) {
            let sum: f32 = frame.iter().sum();
            let mono = sum / channels as f32;
            self.ring[self.write] = if mono.is_finite() { mono } else { 0.0 };
            self.write = (self.write + 1) % FFT_SIZE;
            self.since_measure += 1;
            if self.since_measure >= HOP {
                self.since_measure = 0;
                self.measure();
            }
        }
    }

    fn reset(&mut self) {
        self.forget();
    }
}

#[cfg(test)]
#[path = "key_finder_tests.rs"]
mod tests;
