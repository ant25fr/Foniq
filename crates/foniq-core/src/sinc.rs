//! Windowed-sinc reading of audio between its frames: the interpolation of
//! highest quality, for a Clip played at another speed or pitch.

use std::sync::OnceLock;

/// Frames read around the point: half before it, half after.
pub const SINC_TAPS: usize = 16;
/// Positions between two frames the table holds; between those the two
/// nearest rows are blended.
const PHASES: usize = 512;

type Table = Box<[[f32; SINC_TAPS]]>;

fn bessel_i0(x: f64) -> f64 {
    let (mut term, mut sum) = (1.0_f64, 1.0_f64);
    for k in 1..40 {
        term *= (x / (2.0 * f64::from(k))).powi(2);
        sum += term;
    }
    sum
}

fn build() -> Table {
    const BETA: f64 = 9.0;
    let half = SINC_TAPS as f64 / 2.0;
    let norm = bessel_i0(BETA);
    (0..=PHASES)
        .map(|phase| {
            let t = phase as f64 / PHASES as f64;
            let mut row = [0.0_f32; SINC_TAPS];
            let mut taps = [0.0_f64; SINC_TAPS];
            for (index, tap) in taps.iter_mut().enumerate() {
                // Distance of this frame from the point read.
                let x = index as f64 - (half - 1.0) - t;
                let sinc = if x.abs() < 1e-12 {
                    1.0
                } else {
                    (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x)
                };
                let r = (x / half).clamp(-1.0, 1.0);
                let window = bessel_i0(BETA * (1.0 - r * r).sqrt()) / norm;
                *tap = sinc * window;
            }
            // Each row sums to one: a steady level stays as it is.
            let sum: f64 = taps.iter().sum();
            for (out, tap) in row.iter_mut().zip(taps) {
                *out = (tap / sum) as f32;
            }
            row
        })
        .collect()
}

/// How many times faster than normal a read is still filtered; past it the
/// filter stops widening.
pub const MAX_FILTERED_RATE: f64 = 8.0;
/// Steps of the continuous kernel per frame.
const KERNEL_STEPS: usize = 512;

/// The kernel itself (sinc under a Kaiser window), from 0 to its half width,
/// for reads that low-pass as they go faster than normal.
fn kernel() -> &'static [f32] {
    static KERNEL: OnceLock<Vec<f32>> = OnceLock::new();
    KERNEL.get_or_init(|| {
        const BETA: f64 = 9.0;
        let half = SINC_TAPS as f64 / 2.0;
        let norm = bessel_i0(BETA);
        (0..=(SINC_TAPS / 2) * KERNEL_STEPS + 1)
            .map(|step| {
                let x = step as f64 / KERNEL_STEPS as f64;
                let sinc = if x < 1e-12 {
                    1.0
                } else {
                    (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x)
                };
                let r = (x / half).clamp(-1.0, 1.0);
                (sinc * bessel_i0(BETA * (1.0 - r * r).sqrt()) / norm) as f32
            })
            .collect()
    })
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(build)
}

/// Builds the table now, off the audio thread, so reading never allocates.
pub fn prepare() {
    let _ = table();
    let _ = kernel();
    let _ = fast_kernels();
}

/// How far past either end of the data a read may still find a frame: the
/// signal is extended through the end frame, as far as any window reaches.
const EXTENSION: usize = 64;

fn sample_at(samples: &[f32], index: isize) -> f32 {
    let Some(last_index) = samples.len().checked_sub(1) else {
        return 0.0;
    };
    if index < 0 {
        let first = samples[0];
        let mirrored = samples.get(index.unsigned_abs()).copied().unwrap_or(first);
        2.0 * first - mirrored
    } else if index as usize <= last_index {
        samples[index as usize]
    } else if index as usize - last_index <= EXTENSION {
        // Mirrored through the last frame: a level that is held stays held
        // where the window reaches past the data, and nothing rings.
        let last = samples[last_index];
        let beyond = index as usize - last_index;
        let mirrored = last_index
            .checked_sub(beyond)
            .map_or(last, |at| samples[at]);
        2.0 * last - mirrored
    } else {
        0.0
    }
}

/// The value at `frame` of `samples`, read through [`SINC_TAPS`] frames.
/// A frame past the end of the data is silence; where the window reaches past
/// either end the signal is mirrored through the end frame, so a Clip's start
/// and end neither ring nor bend.
pub fn read(samples: &[f32], frame: f64) -> f32 {
    if !frame.is_finite() || frame < 0.0 {
        return 0.0;
    }
    let floor = frame.floor();
    let t = frame - floor;
    let floor = floor as usize;
    if floor >= samples.len() {
        return 0.0;
    }
    let at = |index: isize| sample_at(samples, index);
    if t < 1e-6 {
        return at(floor as isize);
    }
    let position = t * PHASES as f64;
    let row = (position as usize).min(PHASES - 1);
    let blend = (position - row as f64) as f32;
    let table = table();
    let (low, high) = (&table[row], &table[row + 1]);
    let first = floor as isize - (SINC_TAPS as isize / 2 - 1);
    let mut sum = 0.0;
    for tap in 0..SINC_TAPS {
        let weight = low[tap] + (high[tap] - low[tap]) * blend;
        sum += weight * at(first + tap as isize);
    }
    sum
}

/// Rates the filter is cut for, in steps of an eighth: a read is filtered for
/// the next step up, so it never lets more through than it should. Every step
/// has a whole number of frames either side of the point (eight a rate).
const RATE_STEP: f64 = 0.125;
/// Positions between two frames each cut holds; between those the two nearest
/// rows are blended.
const FAST_PHASES: usize = 256;

/// Every cut of the filter, worked out once: for each rate, `FAST_PHASES + 1`
/// rows of weights, each summing to one. A read then adds and multiplies; it
/// no longer works the kernel out at every frame.
struct Cut {
    /// Frames a read reaches over at this rate.
    count: usize,
    rows: Vec<f32>,
}

fn fast_kernels() -> &'static [Cut] {
    static CUTS: OnceLock<Vec<Cut>> = OnceLock::new();
    CUTS.get_or_init(|| {
        let kernel = kernel();
        let last_step = kernel.len() - 2;
        let levels = ((MAX_FILTERED_RATE - 1.0) / RATE_STEP).round() as usize;
        (1..=levels)
            .map(|level| {
                let rate = 1.0 + level as f64 * RATE_STEP;
                let half = (SINC_TAPS as f64 / 2.0 * rate).round() as isize;
                let count = 2 * half as usize;
                let mut rows = Vec::with_capacity((FAST_PHASES + 1) * count);
                for phase in 0..=FAST_PHASES {
                    let t = phase as f64 / FAST_PHASES as f64;
                    let start = rows.len();
                    for tap in 0..count as isize {
                        // This frame's distance from the point read, which
                        // lies `t` past the frame before the middle.
                        let distance = ((tap - half + 1) as f64 - t).abs() / rate;
                        let position = distance * KERNEL_STEPS as f64;
                        let at = (position as usize).min(last_step);
                        let weight = kernel[at]
                            + (kernel[at + 1] - kernel[at]) * (position - at as f64) as f32;
                        rows.push(weight);
                    }
                    let total: f32 = rows[start..].iter().sum();
                    if total.abs() > 1e-6 {
                        for weight in &mut rows[start..] {
                            *weight /= total;
                        }
                    }
                }
                Cut { count, rows }
            })
            .collect()
    })
}

/// The weights of one filtered read: they depend on where and how fast the
/// source is read, not on the channel, so a stereo Clip works them out once.
#[derive(Debug, Clone, Copy)]
pub struct FilterWindow {
    first: isize,
    count: usize,
    low: &'static [f32],
    high: &'static [f32],
    blend: f32,
}

impl FilterWindow {
    /// The window for `frame` read `rate` frames at a time; `None` at normal
    /// speed or slower (and for a point that is not a frame), where [`read`]
    /// does it. Past normal speed the highs the output cannot hold would fold
    /// back as aliasing: the kernel widens by `rate` to filter them out.
    pub fn new(frame: f64, rate: f64) -> Option<Self> {
        if !rate.is_finite() || rate <= 1.001 || !frame.is_finite() || frame < 0.0 {
            return None;
        }
        let cuts = fast_kernels();
        let level = (((rate.min(MAX_FILTERED_RATE) - 1.0) / RATE_STEP).ceil() as usize).max(1);
        let cut = &cuts[(level - 1).min(cuts.len() - 1)];
        let base = frame.floor();
        let position = (frame - base) * FAST_PHASES as f64;
        let row = (position as usize).min(FAST_PHASES - 1);
        let row_of = |row: usize| &cut.rows[row * cut.count..(row + 1) * cut.count];
        Some(Self {
            first: base as isize - (cut.count as isize / 2 - 1),
            count: cut.count,
            low: row_of(row),
            high: row_of(row + 1),
            blend: (position - row as f64) as f32,
        })
    }

    /// The window laid over `samples`.
    pub fn apply(&self, samples: &[f32]) -> f32 {
        // A point past the data is silence.
        if self.first + (self.count as isize / 2 - 1) >= samples.len() as isize {
            return 0.0;
        }
        let blend = self.blend;
        let weigh = |(low, high): (&f32, &f32), sample: f32| (low + (high - low) * blend) * sample;
        if self.first >= 0 && self.first as usize + self.count <= samples.len() {
            let from = self.first as usize;
            self.low
                .iter()
                .zip(self.high)
                .zip(&samples[from..from + self.count])
                .map(|(weights, sample)| weigh(weights, *sample))
                .sum()
        } else {
            self.low
                .iter()
                .zip(self.high)
                .enumerate()
                .map(|(tap, weights)| weigh(weights, sample_at(samples, self.first + tap as isize)))
                .sum()
        }
    }
}

/// [`read`] for a source stepped through `rate` frames at a time: past normal
/// speed it is low-passed (see [`FilterWindow`]); otherwise it is [`read`].
pub fn read_filtered(samples: &[f32], frame: f64, rate: f64) -> f32 {
    match FilterWindow::new(frame, rate) {
        Some(window) => window.apply(samples),
        None => read(samples, frame),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_sum_to_one_and_whole_frames_are_exact() {
        for row in table().iter() {
            assert!((row.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        }
        let samples = [0.0, 0.5, -0.25, 0.75];
        assert_eq!(read(&samples, 2.0), -0.25);
        assert_eq!(read(&samples, f64::NAN), 0.0);
        assert_eq!(read(&samples, -3.0), 0.0);
    }

    #[test]
    fn a_tone_near_the_top_of_the_band_is_read_far_better_than_linear() {
        // 0.3 of the sample rate: linear interpolation loses much of it.
        let tone: Vec<f32> = (0..256)
            .map(|n| (n as f32 * std::f32::consts::TAU * 0.3).sin())
            .collect();
        let (mut sinc, mut linear) = (0.0_f32, 0.0_f32);
        for step in 0..500 {
            let frame = 40.0 + f64::from(step) * 0.2713;
            let truth = (frame * std::f64::consts::TAU * 0.3).sin() as f32;
            let floor = frame.floor() as usize;
            let mix = (frame - floor as f64) as f32;
            let line = tone[floor] + (tone[floor + 1] - tone[floor]) * mix;
            sinc = sinc.max((read(&tone, frame) - truth).abs());
            linear = linear.max((line - truth).abs());
        }
        assert!(sinc < 0.01, "sinc error {sinc}");
        assert!(sinc < linear / 20.0, "sinc {sinc} linear {linear}");
    }

    #[test]
    fn a_fast_read_filters_out_what_would_fold_back_as_aliasing() {
        // Read at twice the speed, a tone at 0.35 of the sample rate would
        // land at 0.7: past the output's Nyquist, folded to 0.3.
        let tone: Vec<f32> = (0..4096)
            .map(|n| (n as f32 * std::f32::consts::TAU * 0.35).sin())
            .collect();
        let energy = |filtered: bool| {
            (0..1000)
                .map(|n| {
                    let frame = 200.0 + n as f64 * 2.0;
                    let sample = if filtered {
                        read_filtered(&tone, frame, 2.0)
                    } else {
                        read(&tone, frame)
                    };
                    sample * sample
                })
                .sum::<f32>()
                / 1000.0
        };
        let (plain, filtered) = (energy(false), energy(true));
        assert!(plain > 0.2, "the unfiltered read keeps the tone: {plain}");
        assert!(
            filtered < plain / 100.0,
            "filtered {filtered} plain {plain}"
        );
    }

    #[test]
    fn a_fast_read_keeps_what_the_output_can_hold_and_a_slow_one_is_plain() {
        let tone: Vec<f32> = (0..4096)
            .map(|n| (n as f32 * std::f32::consts::TAU * 0.05).sin())
            .collect();
        let mut worst = 0.0_f32;
        for n in 0..500 {
            let frame = 300.0 + n as f64 * 3.0;
            let truth = (frame * std::f64::consts::TAU * 0.05).sin() as f32;
            worst = worst.max((read_filtered(&tone, frame, 3.0) - truth).abs());
        }
        assert!(worst < 0.02, "a low tone is changed by {worst}");
        assert_eq!(read_filtered(&tone, 10.4, 1.0), read(&tone, 10.4));
        assert_eq!(read_filtered(&tone, 10.4, 0.5), read(&tone, 10.4));
        assert_eq!(read_filtered(&tone, f64::NAN, 3.0), 0.0);
        assert_eq!(read_filtered(&tone, 10.4, f64::NAN), read(&tone, 10.4));
    }

    #[test]
    fn a_steady_level_stays_steady_including_at_the_start_and_the_end() {
        let level = [0.5_f32; 64];
        for frame in [0.3, 1.5, 7.9, 30.2, 61.5, 62.9, 63.4] {
            assert!((read(&level, frame) - 0.5).abs() < 1e-4, "at {frame}");
            assert!(
                (read_filtered(&level, frame, 3.0) - 0.5).abs() < 1e-4,
                "filtered at {frame}"
            );
        }
        assert_eq!(read(&level, 64.0), 0.0);
        assert_eq!(read(&level, 500.0), 0.0);
        assert_eq!(read_filtered(&level, 500.0, 3.0), 0.0);
    }
}
