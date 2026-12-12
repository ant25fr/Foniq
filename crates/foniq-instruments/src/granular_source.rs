//! The Granular Synth's sources: loops of two seconds that its grains cut
//! pieces from, built once by additive synthesis so the project needs no
//! sample file, and so each loop is exact.
//!
//! Every partial sits on a multiple of 0.5 Hz, so it completes whole cycles
//! in the loop and the end meets the start without a seam. The loops are
//! tuned to [`BASE_HZ`]: a grain read at the speed of a note's frequency over
//! it sounds that note. Their partial levels drift slowly through the loop,
//! which is what Position scans through.

use std::sync::OnceLock;

/// The rate the loops are drawn at; a grain reads them at its own speed.
pub const SOURCE_RATE: f32 = 48_000.0;
/// Samples in a loop: two seconds.
pub const LENGTH: usize = 96_000;
/// The pitch the loops sound at when read at their own speed.
pub const BASE_HZ: f32 = 100.0;
/// Columns of a source's overview, for drawing.
pub const OVERVIEW: usize = 256;
/// Samples worked out between two updates of a partial's level.
const CHUNK: usize = 64;

pub mod source {
    pub const CHOIR: usize = 0;
    pub const STRINGS: usize = 1;
    pub const GLASS: usize = 2;
    pub const BREATH: usize = 3;
    pub const ORGAN: usize = 4;
    pub const COUNT: usize = 5;
    pub const NAMES: [&str; COUNT] = ["Choir", "Strings", "Glass", "Breath", "Organ"];
}

/// One loop, padded so a cubic read never wraps by hand.
pub struct Source {
    /// One sample before the loop, the loop, then three after it.
    padded: Vec<f32>,
    overview: Vec<(f32, f32)>,
}

impl Source {
    fn new(samples: Vec<f32>) -> Self {
        debug_assert_eq!(samples.len(), LENGTH);
        let overview = (0..OVERVIEW)
            .map(|column| {
                let from = column * LENGTH / OVERVIEW;
                let to = (column + 1) * LENGTH / OVERVIEW;
                samples[from..to]
                    .iter()
                    .fold((f32::MAX, f32::MIN), |(low, high), &s| {
                        (low.min(s), high.max(s))
                    })
            })
            .collect();
        let mut padded = Vec::with_capacity(LENGTH + 4);
        padded.push(samples[LENGTH - 1]);
        padded.extend_from_slice(&samples);
        padded.extend_from_slice(&samples[..3]);
        Self { padded, overview }
    }

    /// The loop at `position` samples, which may be anywhere: it wraps.
    /// Four-point cubic, so a grain read faster or slower than the loop
    /// stays clean.
    pub fn read(&self, position: f64) -> f32 {
        let wrapped = position.rem_euclid(LENGTH as f64);
        let index = (wrapped as usize).min(LENGTH - 1);
        let t = (wrapped - index as f64) as f32;
        let [a, b, c, d] = [
            self.padded[index],
            self.padded[index + 1],
            self.padded[index + 2],
            self.padded[index + 3],
        ];
        // Catmull-Rom through b and c.
        b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
    }

    /// The loop's lowest and highest sample in each of [`OVERVIEW`] columns.
    pub fn overview(&self) -> &[(f32, f32)] {
        &self.overview
    }
}

/// The five sources, built on first use. Built where the synth is made, never
/// in the audio callback.
pub fn sources() -> &'static [Source; source::COUNT] {
    static SOURCES: OnceLock<[Source; source::COUNT]> = OnceLock::new();
    SOURCES.get_or_init(|| {
        [
            Source::new(choir()),
            Source::new(strings()),
            Source::new(glass()),
            Source::new(breath()),
            Source::new(organ()),
        ]
    })
}

/// A small deterministic generator for the loops' random choices.
struct Random(u32);

impl Random {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f64::from(self.0) / f64::from(u32::MAX)
    }
}

/// The nearest frequency that completes whole cycles in the loop.
fn on_grid(hz: f64) -> f64 {
    (hz * 2.0).round() / 2.0
}

/// How far into the loop a chunk starts, 0 to 1.
fn at(chunk: usize) -> f32 {
    (chunk * CHUNK) as f32 / LENGTH as f32
}

/// A sine of `cycles` whole turns across the loop, from `phase` turns.
fn turns(cycles: u32, phase: f32, time: f32) -> f32 {
    (std::f32::consts::TAU * (cycles as f32 * time + phase)).sin()
}

/// A partial: its frequency, its starting phase in turns and how its level
/// moves with the time in the loop.
type Partial = (f64, f64, Box<dyn Fn(f32) -> f32>);

/// Sums partials.
fn additive(partials: Vec<Partial>) -> Vec<f32> {
    let mut out = vec![0.0f32; LENGTH];
    let chunks = LENGTH / CHUNK;
    for (hz, phase, level) in partials {
        let step = std::f64::consts::TAU * hz / f64::from(SOURCE_RATE);
        let (sin_step, cos_step) = step.sin_cos();
        let (mut sin, mut cos) = (std::f64::consts::TAU * phase).sin_cos();
        for chunk in 0..chunks {
            // The levels at both ends of the chunk; the last meets the first
            // because every movement is a whole number of turns.
            let (from, to) = (level(at(chunk)), level(at(chunk + 1)));
            let slope = (to - from) / CHUNK as f32;
            for (n, sample) in out[chunk * CHUNK..(chunk + 1) * CHUNK]
                .iter_mut()
                .enumerate()
            {
                *sample += (from + slope * n as f32) * sin as f32;
                (sin, cos) = (
                    sin * cos_step + cos * sin_step,
                    cos * cos_step - sin * sin_step,
                );
            }
            // Keeps the rotation on the unit circle over a long loop.
            let norm = (sin * sin + cos * cos).sqrt();
            sin /= norm;
            cos /= norm;
        }
    }
    out
}

/// Scales to a level the grains can sum at, and keeps the peak in range.
fn normalised(mut samples: Vec<f32>) -> Vec<f32> {
    let mean = samples.iter().sum::<f32>() / samples.len() as f32;
    for sample in &mut samples {
        *sample -= mean;
    }
    let power = samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32;
    let peak = samples.iter().fold(1e-9f32, |m, s| m.max(s.abs()));
    let scale = (0.25 / power.sqrt().max(1e-9)).min(0.95 / peak);
    for sample in &mut samples {
        *sample *= scale;
    }
    samples
}

/// A smooth bump around `centre` Hz, `width` wide, in the log of frequency.
fn formant(hz: f32, centre: f32, width: f32) -> f32 {
    let x = (hz / centre.max(1.0)).ln() / width;
    (-x * x).exp()
}

/// A choir: two voices a hair apart on each harmonic, under two formants
/// that drift between vowels.
fn choir() -> Vec<f32> {
    let mut partials: Vec<Partial> = Vec::new();
    let mut random = Random(0x1234_5678);
    for harmonic in 1..=48u32 {
        for voice in 0..2u32 {
            let nominal = f64::from(BASE_HZ) * f64::from(harmonic);
            let hz = on_grid(nominal * (1.0 + 0.0035 * f64::from(voice) * 2.0 - 0.0035));
            let phase = random.next();
            let level = move |time: f32| {
                let first = 620.0 + 260.0 * turns(1, 0.0, time);
                let second = 1_350.0 + 650.0 * turns(1, 0.3, time);
                let h = hz as f32;
                let vowels = 0.7 * formant(h, first, 0.35) + 0.5 * formant(h, second, 0.3);
                let body = 1.0 / (harmonic as f32).powf(0.8);
                body * (0.12 + vowels) * (1.0 + 0.2 * turns(2 + voice, phase as f32, time))
            };
            partials.push((hz, phase, Box::new(level)));
        }
    }
    normalised(additive(partials))
}

/// A string section: three detuned saws whose brightness opens and closes.
fn strings() -> Vec<f32> {
    let mut partials: Vec<Partial> = Vec::new();
    let mut random = Random(0x0BAD_CAFE);
    for harmonic in 1..=40u32 {
        for detune in [-0.0045, 0.0, 0.0045] {
            let hz = on_grid(f64::from(BASE_HZ) * f64::from(harmonic) * (1.0 + detune));
            let phase = random.next();
            let level = move |time: f32| {
                let cutoff = 1_300.0 + 2_300.0 * (0.5 + 0.5 * turns(1, 0.0, time));
                let ratio = hz as f32 / cutoff;
                (1.0 / harmonic as f32) / (1.0 + ratio * ratio)
            };
            partials.push((hz, phase, Box::new(level)));
        }
    }
    normalised(additive(partials))
}

/// Glass: the inharmonic partials of a struck bell, each swelling and fading
/// on its own turn through the loop.
fn glass() -> Vec<f32> {
    const RATIOS: [f64; 12] = [
        1.0, 2.0, 2.76, 4.07, 5.4, 6.8, 8.93, 11.34, 13.34, 16.0, 18.64, 21.0,
    ];
    let mut partials: Vec<Partial> = Vec::new();
    let mut random = Random(0x5EED_0042);
    for (index, ratio) in RATIOS.into_iter().enumerate() {
        let hz = on_grid(f64::from(BASE_HZ) * ratio);
        let phase = random.next();
        let cycles = 1 + (index as u32 % 3);
        let offset = random.next() as f32;
        let level = move |time: f32| {
            let swell = 0.55 + 0.45 * turns(cycles, offset, time);
            swell / (ratio as f32).powf(0.7)
        };
        partials.push((hz, phase, Box::new(level)));
    }
    normalised(additive(partials))
}

/// A breath: a hundred and sixty partials scattered through the upper
/// register, each coming and going, so nothing in it has a pitch to hear.
fn breath() -> Vec<f32> {
    let mut partials: Vec<Partial> = Vec::new();
    let mut random = Random(0xB0A7_1234);
    for index in 0..160u32 {
        let hz = on_grid(140.0 + f64::from(index) * 34.0 + random.next() * 30.0);
        let phase = random.next();
        let cycles = 1 + (random.next() * 4.0) as u32;
        let offset = random.next() as f32;
        let level = move |time: f32| {
            let h = hz as f32;
            let air = 1.0 / (1.0 + (h / 2_600.0).powi(2));
            air * (0.5 + 0.5 * turns(cycles, offset, time))
        };
        partials.push((hz, phase, Box::new(level)));
    }
    normalised(additive(partials))
}

/// An organ: drawbars on the harmonics an organ pulls, with a slow wobble in
/// each as a rotary speaker gives.
fn organ() -> Vec<f32> {
    const DRAWBARS: [(f64, f32); 8] = [
        (0.5, 0.6),
        (1.0, 1.0),
        (2.0, 0.8),
        (3.0, 0.55),
        (4.0, 0.45),
        (5.0, 0.25),
        (6.0, 0.3),
        (8.0, 0.2),
    ];
    let mut partials: Vec<Partial> = Vec::new();
    let mut random = Random(0x0A6A_4EED);
    for (index, (harmonic, weight)) in DRAWBARS.into_iter().enumerate() {
        for side in [0.0f64, 1.0] {
            let hz = on_grid(f64::from(BASE_HZ) * harmonic + side * 0.5);
            let phase = random.next();
            let cycles = 3 + (index as u32 % 3);
            let level = move |time: f32| {
                weight * 0.5 * (0.8 + 0.2 * turns(cycles, side as f32 * 0.25, time))
            };
            partials.push((hz, phase, Box::new(level)));
        }
    }
    normalised(additive(partials))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_source_is_finite_in_range_and_loops_without_a_seam() {
        for (index, source) in sources().iter().enumerate() {
            let samples = &source.padded[1..=LENGTH];
            assert!(samples.iter().all(|s| s.is_finite()), "source {index}");
            let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(peak > 0.1 && peak <= 0.951, "source {index}: {peak}");
            // The step across the seam is as small as any step inside.
            let seam = (samples[0] - samples[LENGTH - 1]).abs();
            let inside = samples
                .windows(2)
                .map(|pair| (pair[1] - pair[0]).abs())
                .fold(0.0f32, f32::max);
            assert!(seam <= inside * 1.01 + 1e-4, "source {index}: {seam}");
        }
    }

    #[test]
    fn reading_at_a_whole_position_gives_the_sample_and_wraps() {
        let source = &sources()[source::STRINGS];
        for position in [0usize, 1, 500, LENGTH - 1] {
            let read = source.read(position as f64);
            assert!((read - source.padded[position + 1]).abs() < 1e-6);
        }
        let inside = source.read(1234.25);
        assert!((source.read(1234.25 + LENGTH as f64) - inside).abs() < 1e-4);
        assert!((source.read(1234.25 - LENGTH as f64) - inside).abs() < 1e-4);
    }

    #[test]
    fn the_overview_spans_the_loop_in_columns() {
        for source in sources() {
            assert_eq!(source.overview().len(), OVERVIEW);
            assert!(source.overview().iter().all(|(low, high)| low <= high));
        }
    }

    #[test]
    fn the_pitched_sources_sound_at_the_base_pitch() {
        // The choir's loudest partial lies near a harmonic of the base.
        let samples = &sources()[source::ORGAN].padded[1..=LENGTH];
        let rate = SOURCE_RATE;
        let mut best = (0.0f32, 0.0f32);
        for hz in (50..400).step_by(10) {
            let w = std::f32::consts::TAU * hz as f32 / rate;
            let (mut re, mut im) = (0.0f32, 0.0f32);
            for (i, s) in samples.iter().take(24_000).enumerate() {
                re += s * (w * i as f32).cos();
                im += s * (w * i as f32).sin();
            }
            let level = re * re + im * im;
            if level > best.1 {
                best = (hz as f32, level);
            }
        }
        assert!((best.0 - BASE_HZ).abs() <= 10.0, "{best:?}");
    }
}
