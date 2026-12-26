//! The Wavetable Synth's tables: each a run of single-cycle frames that
//! Position morphs through, kept at a level per octave so each holds only
//! the harmonics that stay under Nyquist where it is played.
//!
//! Every frame is drawn as one cycle at high resolution, taken apart by FFT
//! and rebuilt at each level with the harmonics above that level's limit
//! left out: the mipmapped, band-limited approach of the wavetable chapter
//! in J. Pekonen and V. Valimaki, "The brief history of virtual analog
//! synthesis", Forum Acusticum 2011, and of T. Stilson and J. O. Smith,
//! "Alias-Free Digital Synthesis of Classic Analog Waveforms", ICMC 1996.
//! Formant frames weigh the harmonics by vowel formants after G. E.
//! Peterson and H. L. Barney, "Control Methods Used in a Study of the
//! Vowels", JASA 24(2), 1952.

use std::sync::{Arc, OnceLock};

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

/// Samples in one cycle of a frame.
pub const TABLE_SIZE: usize = 1024;
const _: () = assert!(TABLE_SIZE.is_power_of_two());
/// Frames Position morphs through.
pub const FRAMES: usize = 64;
/// Band-limited copies of each frame, the first with every harmonic a
/// cycle of [`TABLE_SIZE`] holds and each next with half as many.
pub const LEVELS: usize = 8;
const HARMONICS: usize = TABLE_SIZE / 2;
/// The resolution a frame is drawn at before it is taken apart.
const DRAWN: usize = TABLE_SIZE * 8;

pub mod table {
    pub const BASIC_SHAPES: usize = 0;
    pub const HARMONIC: usize = 1;
    pub const FORMANT: usize = 2;
    pub const PULSE: usize = 3;
    pub const SYNC: usize = 4;
    pub const ORGAN: usize = 5;
    pub const RESONANCE: usize = 6;
    pub const COMB: usize = 7;
    pub const FM: usize = 8;
    pub const WAVEFOLD: usize = 9;
    pub const TRAPEZOID: usize = 10;
    pub const STEPS: usize = 11;
    pub const COUNT: usize = 12;
    /// The first tables, which the Hybrid Synth's Timbre spreads over:
    /// adding tables must not change what a saved Timbre plays.
    pub const CLASSIC: usize = 5;
}

/// The tables' names, in the order [`table`] numbers them.
pub const TABLE_NAMES: [&str; table::COUNT] = [
    "Basic Shapes",
    "Harmonic",
    "Formant",
    "Pulse",
    "Sync",
    "Organ",
    "Resonance",
    "Comb",
    "FM",
    "Wavefold",
    "Trapezoid",
    "Steps",
];

/// The samples of a whole table: every frame at every level.
pub const SAMPLES: usize = FRAMES * LEVELS * TABLE_SIZE;
/// The frame a wavetable file holds one after another, as Serum writes them.
const FILE_FRAME: usize = 2048;
/// The most frames read from a file; the rest is left out.
const FILE_FRAMES: usize = 256;
/// A file no longer than this is one cycle, unless it divides into frames.
const ONE_CYCLE: usize = 8192;

/// One table: every frame at every level, one cycle each.
pub struct Wavetable {
    samples: Vec<f32>,
}

impl Wavetable {
    pub fn view(&self) -> TableRef<'_> {
        TableRef {
            samples: &self.samples,
        }
    }

    /// Every sample, to hand to an instrument.
    pub fn samples(&self) -> &[f32] {
        &self.samples
    }

    #[cfg(test)]
    fn cycle(&self, frame: usize, level: usize) -> &[f32] {
        self.view().cycle(frame, level)
    }

    /// A frame with every harmonic, for drawing.
    pub fn frame(&self, frame: usize) -> &[f32] {
        self.view().cycle(frame.min(FRAMES - 1), 0)
    }

    /// The two frames `position` (0 to 1) falls between at `level`, ready
    /// to read at any phase.
    pub fn at(&self, position: f32, level: usize) -> Frames<'_> {
        self.view().at(position, level)
    }

    /// The table at `position` through its frames (0 to 1) and `phase`
    /// through the cycle (0 to 1), from `level`.
    pub fn read(&self, position: f32, phase: f32, level: usize) -> f32 {
        self.view().read(position, phase, level)
    }

    /// The table a wavetable file's samples make: frames of 2048 samples one
    /// after another (or 1024), a short file being a single cycle. `None`
    /// when there is nothing to hear. Allocates and takes time: not for the
    /// audio thread.
    pub fn from_cycles(data: &[f32]) -> Option<Self> {
        let size = if data.len().is_multiple_of(FILE_FRAME) {
            FILE_FRAME
        } else if data.len().is_multiple_of(TABLE_SIZE) {
            TABLE_SIZE
        } else if data.len() <= ONE_CYCLE {
            data.len()
        } else {
            FILE_FRAME
        };
        if size < 2 {
            return None;
        }
        let count = (data.len() / size).min(FILE_FRAMES);
        if count == 0 {
            return None;
        }
        // One sample of the file at `frame`, safe to filter.
        let sample = |frame: usize, at: usize| {
            let value = data[frame * size + at % size];
            if value.is_finite() {
                value.clamp(-8.0, 8.0)
            } else {
                0.0
            }
        };
        if !(0..count * size).any(|n| sample(n / size, n % size).abs() > 1e-6) {
            return None;
        }
        let mut builder = Builder::new();
        for frame in 0..FRAMES {
            // The file's frames spread over the table's, blended between.
            let place = frame as f32 / (FRAMES - 1) as f32 * (count - 1) as f32;
            let first = (place as usize).min(count - 1);
            let second = (first + 1).min(count - 1);
            let between = place - first as f32;
            let cycle = (0..DRAWN)
                .map(|n| {
                    let at = n as f32 / DRAWN as f32 * size as f32;
                    let (index, part) = (at as usize, at.fract());
                    let read = |frame| {
                        let here = sample(frame, index);
                        here + part * (sample(frame, index + 1) - here)
                    };
                    let a = read(first);
                    a + between * (read(second) - a)
                })
                .collect();
            let spectrum = builder.spectrum_of(cycle);
            builder.add(frame, &spectrum);
        }
        Some(Self {
            samples: builder.samples,
        })
    }
}

/// A table's samples, borrowed from whoever holds them.
#[derive(Clone, Copy)]
pub struct TableRef<'a> {
    samples: &'a [f32],
}

impl<'a> TableRef<'a> {
    /// `None` unless `samples` is a whole table.
    pub fn new(samples: &'a [f32]) -> Option<Self> {
        (samples.len() == SAMPLES).then_some(Self { samples })
    }

    fn cycle(self, frame: usize, level: usize) -> &'a [f32] {
        let start = (frame * LEVELS + level) * TABLE_SIZE;
        &self.samples[start..start + TABLE_SIZE]
    }

    pub fn at(self, position: f32, level: usize) -> Frames<'a> {
        let place = position.clamp(0.0, 1.0) * (FRAMES - 1) as f32;
        let first = (place as usize).min(FRAMES - 2);
        let level = level.min(LEVELS - 1);
        Frames {
            first: self.cycle(first, level),
            second: self.cycle(first + 1, level),
            between: place - first as f32,
        }
    }

    pub fn read(self, position: f32, phase: f32, level: usize) -> f32 {
        self.at(position, level).read(phase.rem_euclid(1.0))
    }
}

// Not derived: every sample would be printed.
impl std::fmt::Debug for Wavetable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Wavetable")
    }
}

/// Two neighbouring frames and how far between them a position lies.
pub struct Frames<'a> {
    first: &'a [f32],
    second: &'a [f32],
    between: f32,
}

impl Frames<'_> {
    /// The frames at `phase` through the cycle, from 0 up to 1.
    pub fn read(&self, phase: f32) -> f32 {
        let at = phase * TABLE_SIZE as f32;
        // The table size is a power of two, so masking wraps a phase of
        // exactly 1 back to the cycle's start.
        let index = (at as usize) & (TABLE_SIZE - 1);
        let fraction = at - at.floor();
        let next = (index + 1) & (TABLE_SIZE - 1);
        let sample = |cycle: &[f32]| cycle[index] + fraction * (cycle[next] - cycle[index]);
        let a = sample(self.first);
        if self.between <= 0.0 {
            return a;
        }
        a + self.between * (sample(self.second) - a)
    }
}

/// The level whose harmonics all stay under Nyquist for a cycle advancing
/// `increment` of itself a sample.
pub fn level_for(increment: f64) -> usize {
    let allowed = 0.5 / increment.abs().max(1e-12);
    (0..LEVELS)
        .find(|&level| (HARMONICS >> level) as f64 <= allowed)
        .unwrap_or(LEVELS - 1)
}

/// Every table, built once on first use.
pub fn tables() -> &'static [Wavetable; table::COUNT] {
    static TABLES: OnceLock<[Wavetable; table::COUNT]> = OnceLock::new();
    TABLES.get_or_init(|| std::array::from_fn(build))
}

/// Takes each frame apart and rebuilds it at every level.
struct Builder {
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
    samples: Vec<f32>,
}

impl Builder {
    fn new() -> Self {
        let mut planner = FftPlanner::<f32>::new();
        Self {
            forward: planner.plan_fft_forward(DRAWN),
            inverse: planner.plan_fft_inverse(TABLE_SIZE),
            samples: vec![0.0; SAMPLES],
        }
    }

    /// The spectrum of a cycle drawn `DRAWN` samples long.
    fn spectrum_of(&self, cycle: Vec<f32>) -> Vec<Complex<f32>> {
        let mut spectrum: Vec<Complex<f32>> = cycle
            .into_iter()
            .map(|sample| Complex::new(sample, 0.0))
            .collect();
        self.forward.process(&mut spectrum);
        spectrum
    }

    fn add(&mut self, frame: usize, spectrum: &[Complex<f32>]) {
        let samples = &mut self.samples;
        let mut peak = 0.0f32;
        for level in 0..LEVELS {
            let limit = HARMONICS >> level;
            let mut cycle = vec![Complex::new(0.0, 0.0); TABLE_SIZE];
            for harmonic in 1..=limit.min(HARMONICS - 1) {
                cycle[harmonic] = spectrum[harmonic];
                cycle[TABLE_SIZE - harmonic] = spectrum[DRAWN - harmonic];
            }
            self.inverse.process(&mut cycle);
            let start = (frame * LEVELS + level) * TABLE_SIZE;
            for (sample, value) in samples[start..start + TABLE_SIZE].iter_mut().zip(&cycle) {
                *sample = value.re / DRAWN as f32;
            }
            if level == 0 {
                peak = samples[start..start + TABLE_SIZE]
                    .iter()
                    .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
            }
        }
        // Each frame peaks at one with all its harmonics, so Position
        // morphs timbre rather than level.
        let start = frame * LEVELS * TABLE_SIZE;
        let scale = if peak > 1e-9 { 1.0 / peak } else { 0.0 };
        for sample in &mut samples[start..start + LEVELS * TABLE_SIZE] {
            *sample *= scale;
        }
    }
}

fn build(table: usize) -> Wavetable {
    let mut builder = Builder::new();
    for frame in 0..FRAMES {
        let t = frame as f32 / (FRAMES - 1) as f32;
        let spectrum = match harmonics(table, t) {
            Some(amplitudes) => {
                // A sine of amplitude a puts -ia N/2 in its bin and the
                // conjugate in the mirror bin.
                let mut spectrum = vec![Complex::new(0.0, 0.0); DRAWN];
                for (k, amplitude) in amplitudes.iter().enumerate().skip(1) {
                    spectrum[k] = Complex::new(0.0, -amplitude * DRAWN as f32 / 2.0);
                    spectrum[DRAWN - k] = Complex::new(0.0, amplitude * DRAWN as f32 / 2.0);
                }
                spectrum
            }
            None => builder.spectrum_of(draw(table, t)),
        };
        builder.add(frame, &spectrum);
    }
    Wavetable {
        samples: builder.samples,
    }
}

/// The sine amplitudes, by harmonic from the fundamental at 1, of a table
/// made of its harmonics; `None` for one drawn as a waveform.
fn harmonics(table: usize, t: f32) -> Option<Vec<f32>> {
    match table {
        table::HARMONIC => {
            // From the fundamental alone to a bright, even spread of partials.
            let partials = 1 + (t * 47.0).round() as usize;
            let tilt = 2.0 - 1.2 * t;
            Some(
                (0..=partials)
                    .map(|k| {
                        if k == 0 {
                            0.0
                        } else {
                            1.0 / (k as f32).powf(tilt)
                        }
                    })
                    .collect(),
            )
        }
        table::FORMANT => Some(std::iter::once(0.0).chain(formant_weights(t)).collect()),
        table::ORGAN => Some(organ(t)),
        table::RESONANCE => {
            // A saw with a resonant peak climbing from the fundamental
            // to the 32nd harmonic.
            let peak = (5.0 * t).exp2();
            let width = 0.15 * peak + 0.6;
            Some(partials(96, |k| {
                (1.0 + 6.0 * (-0.5 * ((k - peak) / width).powi(2)).exp()) / k
            }))
        }
        table::COMB => {
            // Notches evenly spaced through the spectrum, closing in.
            let spacing = 0.02 + 0.31 * t;
            Some(partials(64, |k| {
                (std::f32::consts::PI * k * spacing).cos().abs() / k.powf(0.8)
            }))
        }
        _ => None,
    }
}

/// `count` harmonics of `amplitude`, after the empty constant term.
fn partials(count: usize, amplitude: impl Fn(f32) -> f32) -> Vec<f32> {
    std::iter::once(0.0)
        .chain((1..=count).map(|k| amplitude(k as f32)))
        .collect()
}

/// Organ pipes by harmonic, from a lone flute to every drawbar out.
fn organ(t: f32) -> Vec<f32> {
    const BARS: [usize; 9] = [1, 2, 3, 4, 6, 8, 10, 12, 16];
    const STOPS: [[f32; 9]; 4] = [
        [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [1.0, 0.8, 0.6, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [1.0, 0.5, 0.3, 0.7, 0.2, 0.5, 0.0, 0.0, 0.0],
        [1.0, 0.8, 0.7, 0.6, 0.5, 0.5, 0.4, 0.4, 0.5],
    ];
    let place = t * (STOPS.len() - 1) as f32;
    let from = (place as usize).min(STOPS.len() - 2);
    let between = place - from as f32;
    let mut amplitudes = vec![0.0; BARS[BARS.len() - 1] + 1];
    for (bar, &harmonic) in BARS.iter().enumerate() {
        amplitudes[harmonic] =
            STOPS[from][bar] + between * (STOPS[from + 1][bar] - STOPS[from][bar]);
    }
    amplitudes
}

/// One cycle of `table` at `t` through its frames, at the drawing
/// resolution.
fn draw(table: usize, t: f32) -> Vec<f32> {
    let phase = |n: usize| n as f32 / DRAWN as f32;
    let tau = std::f32::consts::TAU;
    match table {
        table::PULSE => {
            let width = 0.5 - 0.47 * t;
            (0..DRAWN)
                .map(|n| if phase(n) < width { 1.0 } else { -1.0 })
                .collect()
        }
        table::SYNC => {
            // A saw reset by a master cycle, its own speed rising.
            let ratio = 1.0 + 7.0 * t;
            (0..DRAWN)
                .map(|n| 2.0 * (phase(n) * ratio).fract() - 1.0)
                .collect()
        }
        // A sine phase-modulated by its octave, ever deeper.
        table::FM => (0..DRAWN)
            .map(|n| (tau * phase(n) + 5.0 * t * (2.0 * tau * phase(n)).sin()).sin())
            .collect(),
        // A sine driven until it folds back on itself.
        table::WAVEFOLD => {
            let drive = (1.0 + 5.0 * t) * std::f32::consts::FRAC_PI_2;
            (0..DRAWN)
                .map(|n| (drive * (tau * phase(n)).sin()).sin())
                .collect()
        }
        // A sine clipped harder and harder, its tops flattening.
        table::TRAPEZOID => (0..DRAWN)
            .map(|n| ((1.0 + 19.0 * t) * (tau * phase(n)).sin()).clamp(-1.0, 1.0))
            .collect(),
        // A sine on fewer and fewer steps.
        table::STEPS => {
            let steps = 1.0 + ((1.0 - t) * 15.0).round();
            (0..DRAWN)
                .map(|n| ((tau * phase(n)).sin() * steps).round() / steps)
                .collect()
        }
        _ => {
            // Sine to triangle to saw to square, a third of the way each.
            let shapes = |p: f32| {
                let sine = (tau * p).sin();
                let triangle = 4.0 * ((p - 0.25).rem_euclid(1.0) - 0.5).abs() - 1.0;
                let saw = 2.0 * (p + 0.5).fract() - 1.0;
                let square = if p < 0.5 { 1.0 } else { -1.0 };
                [sine, triangle, saw, square]
            };
            let place = t * 3.0;
            let from = (place as usize).min(2);
            let between = place - from as f32;
            (0..DRAWN)
                .map(|n| {
                    let shapes = shapes(phase(n));
                    shapes[from] + between * (shapes[from + 1] - shapes[from])
                })
                .collect()
        }
    }
}

/// The first three formants of A, E, I, O and U in Hz, from Peterson and
/// Barney's averages for men's voices.
const VOWELS: [[f32; 3]; 5] = [
    [730.0, 1090.0, 2440.0],
    [530.0, 1840.0, 2480.0],
    [270.0, 2290.0, 3010.0],
    [570.0, 840.0, 2410.0],
    [300.0, 870.0, 2240.0],
];
/// The pitch the formants are placed for; above or below it they move with
/// the note, as a wavetable's do.
const FORMANT_PITCH_HZ: f32 = 110.0;
const FORMANT_HARMONICS: usize = 64;

/// How loud each harmonic is for a vowel `t` of the way from A to U.
fn formant_weights(t: f32) -> [f32; FORMANT_HARMONICS] {
    let place = t * (VOWELS.len() - 1) as f32;
    let from = (place as usize).min(VOWELS.len() - 2);
    let between = place - from as f32;
    let formants: [f32; 3] = std::array::from_fn(|i| {
        VOWELS[from][i] + between * (VOWELS[from + 1][i] - VOWELS[from][i])
    });
    std::array::from_fn(|k| {
        let hz = (k + 1) as f32 * FORMANT_PITCH_HZ;
        let peaks: f32 = formants
            .iter()
            .zip([1.0, 0.6, 0.3])
            .map(|(centre, strength)| {
                let width = 0.12 * centre;
                strength * (-0.5 * ((hz - centre) / width).powi(2)).exp()
            })
            .sum();
        // A gentle tilt keeps the fundamental under the formants.
        (peaks + 0.15 / (k + 1) as f32) / (k + 1) as f32
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The amplitude of harmonic `k` in one cycle.
    fn harmonic(cycle: &[f32], k: usize) -> f32 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (n, sample) in cycle.iter().enumerate() {
            let phase = std::f64::consts::TAU * (k * n) as f64 / cycle.len() as f64;
            re += *sample as f64 * phase.cos();
            im += *sample as f64 * phase.sin();
        }
        (2.0 * (re * re + im * im).sqrt() / cycle.len() as f64) as f32
    }

    #[test]
    fn basic_shapes_starts_on_a_sine_and_ends_on_a_square() {
        let basic = &tables()[table::BASIC_SHAPES];
        let first = basic.frame(0);
        for (n, sample) in first.iter().enumerate() {
            let sine = (std::f32::consts::TAU * n as f32 / TABLE_SIZE as f32).sin();
            assert!((sample - sine).abs() < 1e-3, "{n}: {sample} {sine}");
        }
        let last = basic.frame(FRAMES - 1);
        // A square has odd harmonics only, the third a third of the first.
        let (h1, h2, h3) = (harmonic(last, 1), harmonic(last, 2), harmonic(last, 3));
        assert!(
            h2 < 0.01 * h1 && (h3 / h1 - 1.0 / 3.0).abs() < 0.02,
            "{h1} {h2} {h3}"
        );
    }

    #[test]
    fn each_level_keeps_only_the_harmonics_it_may() {
        for (index, wavetable) in tables().iter().enumerate() {
            for level in [0, 3, LEVELS - 1] {
                let cycle = wavetable.cycle(FRAMES - 1, level);
                let limit = HARMONICS >> level;
                for k in [limit + 1, limit * 2 - 1]
                    .into_iter()
                    .filter(|&k| k < HARMONICS)
                {
                    assert!(
                        harmonic(cycle, k) < 1e-4,
                        "table {index} level {level} harmonic {k}"
                    );
                }
            }
        }
    }

    #[test]
    fn every_frame_peaks_at_one() {
        for wavetable in tables() {
            for frame in [0, FRAMES / 2, FRAMES - 1] {
                let peak = wavetable
                    .frame(frame)
                    .iter()
                    .fold(0.0f32, |p, s| p.max(s.abs()));
                assert!((peak - 1.0).abs() < 1e-3, "{peak}");
            }
        }
    }

    #[test]
    fn the_level_follows_the_pitch() {
        let rate = 48_000.0;
        let at = |hz: f64| level_for(hz / rate);
        // Low notes keep every harmonic; each octave up drops a level.
        assert_eq!(at(40.0), 0);
        assert_eq!(at(440.0) + 1, at(880.0));
        let level = at(440.0);
        let highest = (HARMONICS >> level) as f64 * 440.0;
        assert!(highest <= rate / 2.0, "{highest}");
        assert!(
            highest * 2.0 > rate / 2.0,
            "the level is the richest that fits"
        );
    }

    #[test]
    fn position_morphs_smoothly_between_frames() {
        let basic = &tables()[table::BASIC_SHAPES];
        let step = 1.0 / (FRAMES - 1) as f32;
        let a = basic.read(step, 0.3, 0);
        let b = basic.read(2.0 * step, 0.3, 0);
        let between = basic.read(1.5 * step, 0.3, 0);
        assert!((between - (a + b) / 2.0).abs() < 1e-5);
    }

    #[test]
    fn every_table_is_its_own_and_moves_with_position() {
        let differ = |a: &[f32], b: &[f32]| a.iter().zip(b).any(|(a, b)| (a - b).abs() > 0.05);
        for (index, wavetable) in tables().iter().enumerate() {
            assert!(
                differ(wavetable.frame(0), wavetable.frame(FRAMES - 1)),
                "table {index} does not move"
            );
            for (other, second) in tables().iter().enumerate().skip(index + 1) {
                assert!(
                    differ(wavetable.frame(FRAMES / 2), second.frame(FRAMES / 2)),
                    "tables {index} and {other} sound the same"
                );
            }
        }
    }

    #[test]
    fn formants_move_from_a_to_u() {
        let formant = &tables()[table::FORMANT];
        // A's first formant sits near the seventh harmonic of 110 Hz, U's
        // near the third.
        let a = formant.frame(0);
        let u = formant.frame(FRAMES - 1);
        assert!(harmonic(a, 7) > harmonic(a, 3), "A");
        assert!(harmonic(u, 3) > harmonic(u, 7), "U");
    }
}

#[cfg(test)]
mod file_tests {
    #[test]
    fn seeded_files_give_a_finite_table_or_none() {
        let count = std::env::var("FONIQ_FUZZ_SEEDS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .map_or(12, |seeds| (seeds / 100).max(12));
        for seed in 1..=count {
            let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let mut next = move |below: u64| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state % below
            };
            let length = [0, 1, 7, 2_047, 2_048, 2_049, 4_096, 9_000][next(8) as usize];
            let cycles: Vec<f32> = (0..length)
                .map(|_| match next(40) {
                    0 => f32::NAN,
                    1 => f32::INFINITY,
                    2 => f32::MAX,
                    n => (n as f32 - 20.0) / 20.0,
                })
                .collect();
            if let Some(table) = super::Wavetable::from_cycles(&cycles) {
                assert!(table.samples().iter().all(|s| s.is_finite()), "seed {seed}");
            }
        }
    }

    use super::*;

    fn peak(table: &Wavetable, position: f32) -> f32 {
        (0..256)
            .map(|n| table.read(position, n as f32 / 256.0, 0).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn a_file_of_frames_becomes_a_table_that_morphs_through_them() {
        // A sine, then the same an octave up.
        let data: Vec<f32> = (0..FILE_FRAME * 2)
            .map(|n| {
                let octave = 1.0 + (n / FILE_FRAME) as f32;
                (std::f32::consts::TAU * octave * n as f32 / FILE_FRAME as f32).sin() * 0.5
            })
            .collect();
        let table = Wavetable::from_cycles(&data).unwrap();
        assert!((peak(&table, 0.0) - 1.0).abs() < 0.01);
        assert!((table.read(0.0, 0.25, 0) - 1.0).abs() < 0.01);
        assert!(table.read(1.0, 0.25, 0).abs() < 0.01);
    }

    #[test]
    fn odd_files_make_a_table_or_none_and_never_more() {
        for data in [
            Vec::new(),
            vec![0.5],
            vec![0.0; 4_096],
            vec![f32::NAN; 4_096],
        ] {
            assert!(Wavetable::from_cycles(&data).is_none());
        }
        for length in [2, 3, 600, 1_024, 8_191, 20_000, FILE_FRAME * 300] {
            let data: Vec<f32> = (0..length)
                .map(|n| {
                    if n % 7 == 0 {
                        f32::INFINITY
                    } else {
                        (n % 5) as f32 - 2.0
                    }
                })
                .collect();
            let table = Wavetable::from_cycles(&data).unwrap();
            assert_eq!(table.samples().len(), SAMPLES);
            assert!(table.samples().iter().all(|s| s.is_finite()));
        }
        assert!(TableRef::new(&[0.0; 8]).is_none());
    }
}
