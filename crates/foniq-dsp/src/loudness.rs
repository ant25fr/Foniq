//! Loudness of a mix after ITU-R BS.1770-4: the K-weighted power over the
//! last 400 ms (momentary), the last 3 s (short-term) and, gated, over all
//! that was measured (integrated). Everything is held in fixed storage, so
//! the audio thread can run it.
//!
//! The first two channels are measured, each at unit weight. The integrated
//! figure keeps the 400 ms blocks as a histogram of [`BIN_LU`] steps, so a
//! session of any length costs the same. The loudness range, after EBU Tech
//! 3342, keeps the short-term figures the same way, and the true peak is the
//! highest level reached between samples.

use crate::true_peak::TruePeak;

/// What a reading says where there is nothing to measure.
pub const SILENCE_LUFS: f32 = f32::NEG_INFINITY;

/// Blocks under this are left out of the integrated figure.
const ABSOLUTE_GATE: f64 = -70.0;
/// And those this far under the mean of the rest.
const RELATIVE_GATE: f64 = -10.0;
const BIN_LU: f64 = 0.1;
/// Short-term figures this far under the mean of the rest are left out of the
/// range, which spans these shares of what remains.
const RANGE_GATE: f64 = -20.0;
const RANGE_FROM: f64 = 0.10;
const RANGE_TO: f64 = 0.95;
/// From the absolute gate up to +10 LUFS.
const BINS: usize = 800;
/// Steps of 100 ms: four make a momentary block, thirty a short-term one.
const MOMENTARY_STEPS: usize = 4;
const SHORT_STEPS: usize = 30;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loudness {
    pub momentary: f32,
    pub short_term: f32,
    pub integrated: f32,
    /// How far the short-term loudness ranges, in LU; `None` until 3 s of
    /// the programme were heard.
    pub range: Option<f32>,
    /// The highest level reached between samples, in dBTP.
    pub true_peak: f32,
}

impl Default for Loudness {
    fn default() -> Self {
        Self {
            momentary: SILENCE_LUFS,
            short_term: SILENCE_LUFS,
            integrated: SILENCE_LUFS,
            range: None,
            true_peak: SILENCE_LUFS,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    state: [[f64; 2]; 2],
}

impl Biquad {
    fn run(&mut self, channel: usize, input: f64) -> f64 {
        let state = &mut self.state[channel];
        let output = self.b[0] * input + state[0];
        state[0] = self.b[1] * input - self.a[0] * output + state[1];
        state[1] = self.b[2] * input - self.a[1] * output;
        output
    }
}

/// The two stages of the K weighting at `rate`: the head's high shelf, then
/// the low cut.
fn k_weighting(rate: f64) -> [Biquad; 2] {
    let shelf = {
        let k = (std::f64::consts::PI * 1_681.974_450_955_533 / rate).tan();
        let q = 0.707_175_236_955_419_6;
        let high = 10f64.powf(3.999_843_853_973_347 / 20.0);
        let band = high.powf(0.499_666_774_154_541_6);
        let a0 = 1.0 + k / q + k * k;
        Biquad {
            b: [
                (high + band * k / q + k * k) / a0,
                2.0 * (k * k - high) / a0,
                (high - band * k / q + k * k) / a0,
            ],
            a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
            ..Default::default()
        }
    };
    let cut = {
        let k = (std::f64::consts::PI * 38.135_470_876_024_44 / rate).tan();
        let q = 0.500_327_037_323_877_3;
        let a0 = 1.0 + k / q + k * k;
        Biquad {
            b: [1.0, -2.0, 1.0],
            a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
            ..Default::default()
        }
    };
    [shelf, cut]
}

fn lufs(power: f64) -> f64 {
    if power > 0.0 {
        -0.691 + 10.0 * power.log10()
    } else {
        f64::NEG_INFINITY
    }
}

pub struct LoudnessMeter {
    stages: [Biquad; 2],
    /// Frames in one 100 ms step.
    step: usize,
    filled: usize,
    energy: f64,
    /// Mean power of the last steps, in a ring.
    steps: [f64; SHORT_STEPS],
    written: u64,
    /// Steps measured towards the integrated figure without a pause.
    run: usize,
    counts: [u32; BINS],
    powers: [f64; BINS],
    /// The short-term figures, counted and summed like the blocks.
    short_counts: [u32; BINS],
    short_powers: [f64; BINS],
    oversampled: TruePeak,
    /// The highest of its levels, linear.
    peak: f32,
    reading: Loudness,
}

impl LoudnessMeter {
    pub fn new(sample_rate: u32) -> Self {
        let mut meter = Self {
            stages: [Biquad::default(); 2],
            step: 1,
            filled: 0,
            energy: 0.0,
            steps: [0.0; SHORT_STEPS],
            written: 0,
            run: 0,
            counts: [0; BINS],
            powers: [0.0; BINS],
            short_counts: [0; BINS],
            short_powers: [0.0; BINS],
            oversampled: TruePeak::new(),
            peak: 0.0,
            reading: Loudness::default(),
        };
        meter.set_sample_rate(sample_rate);
        meter
    }

    /// Starts again at another rate.
    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let rate = f64::from(sample_rate.max(1_000));
        self.stages = k_weighting(rate);
        self.step = (rate / 10.0).round() as usize;
        self.reset();
    }

    pub fn reset(&mut self) {
        for stage in &mut self.stages {
            stage.state = [[0.0; 2]; 2];
        }
        self.filled = 0;
        self.energy = 0.0;
        self.steps = [0.0; SHORT_STEPS];
        self.written = 0;
        self.run = 0;
        self.counts = [0; BINS];
        self.powers = [0.0; BINS];
        self.short_counts = [0; BINS];
        self.short_powers = [0.0; BINS];
        self.oversampled.reset();
        self.peak = 0.0;
        self.reading = Loudness::default();
    }

    pub fn reading(&self) -> Loudness {
        self.reading
    }

    /// Measures interleaved audio, counting it towards the integrated figure
    /// when `integrate`. True when the reading changed.
    pub fn process(&mut self, buffer: &[f32], channels: usize, integrate: bool) -> bool {
        if channels == 0 {
            return false;
        }
        if !integrate {
            self.run = 0;
        }
        let mut changed = false;
        for frame in buffer.chunks_exact(channels) {
            for (channel, &sample) in frame.iter().take(2).enumerate() {
                let sample = if sample.is_finite() {
                    f64::from(sample)
                } else {
                    0.0
                };
                let shelved = self.stages[0].run(channel, sample);
                let weighted = self.stages[1].run(channel, shelved);
                self.energy += weighted * weighted;
            }
            let between = self.oversampled.next(&frame[..frame.len().min(2)]);
            if integrate {
                self.peak = self.peak.max(between);
            }
            self.filled += 1;
            if self.filled == self.step {
                self.close_step(integrate);
                changed = true;
            }
        }
        changed
    }

    fn mean_of_last(&self, count: usize) -> Option<f64> {
        (self.written >= count as u64).then(|| {
            (1..=count as u64)
                .map(|back| self.steps[((self.written - back) % SHORT_STEPS as u64) as usize])
                .sum::<f64>()
                / count as f64
        })
    }

    fn close_step(&mut self, integrate: bool) {
        let slot = (self.written % SHORT_STEPS as u64) as usize;
        self.steps[slot] = self.energy / self.step as f64;
        self.written += 1;
        self.energy = 0.0;
        self.filled = 0;
        let momentary = self.mean_of_last(MOMENTARY_STEPS);
        if integrate {
            self.run = (self.run + 1).min(SHORT_STEPS);
        }
        // A block counts once all of it was measured for the whole.
        if let Some(power) = momentary.filter(|_| self.run >= MOMENTARY_STEPS) {
            let loudness = lufs(power);
            if loudness > ABSOLUTE_GATE {
                let bin = (((loudness - ABSOLUTE_GATE) / BIN_LU) as usize).min(BINS - 1);
                self.counts[bin] = self.counts[bin].saturating_add(1);
                self.powers[bin] += power;
                self.reading.integrated = self.integrated() as f32;
            }
        }
        self.reading.momentary = momentary.map_or(SILENCE_LUFS, |power| lufs(power) as f32);
        let short = self.mean_of_last(SHORT_STEPS);
        if let Some(power) = short.filter(|_| self.run >= SHORT_STEPS) {
            let loudness = lufs(power);
            if loudness > ABSOLUTE_GATE {
                let bin = (((loudness - ABSOLUTE_GATE) / BIN_LU) as usize).min(BINS - 1);
                self.short_counts[bin] = self.short_counts[bin].saturating_add(1);
                self.short_powers[bin] += power;
                self.reading.range = self.range().map(|range| range as f32);
            }
        }
        self.reading.short_term = short.map_or(SILENCE_LUFS, |power| lufs(power) as f32);
        self.reading.true_peak = if self.peak > 0.0 {
            20.0 * self.peak.log10()
        } else {
            SILENCE_LUFS
        };
    }

    /// The span of the short-term figures between [`RANGE_FROM`] and
    /// [`RANGE_TO`] of those above the gate.
    fn range(&self) -> Option<f64> {
        let heard: u64 = self.short_counts.iter().map(|&n| u64::from(n)).sum();
        if heard == 0 {
            return None;
        }
        let mean = self.short_powers.iter().sum::<f64>() / heard as f64;
        let gate = lufs(mean) + RANGE_GATE;
        let first = (((gate - ABSOLUTE_GATE) / BIN_LU).max(0.0) as usize).min(BINS - 1);
        let kept: u64 = self.short_counts[first..]
            .iter()
            .map(|&n| u64::from(n))
            .sum();
        let at = |share: f64| {
            let rank = (share * kept.saturating_sub(1) as f64).round() as u64;
            let mut passed = 0;
            self.short_counts[first..]
                .iter()
                .position(|&n| {
                    passed += u64::from(n);
                    passed > rank
                })
                .map_or(0.0, |bin| bin as f64 * BIN_LU)
        };
        (kept > 0).then(|| at(RANGE_TO) - at(RANGE_FROM))
    }

    fn integrated(&self) -> f64 {
        let mean_from = |first: usize| {
            let count: u64 = self.counts[first..].iter().map(|&n| u64::from(n)).sum();
            (count > 0).then(|| self.powers[first..].iter().sum::<f64>() / count as f64)
        };
        let Some(ungated) = mean_from(0) else {
            return f64::NEG_INFINITY;
        };
        let gate = lufs(ungated) + RELATIVE_GATE;
        let first = (((gate - ABSOLUTE_GATE) / BIN_LU).max(0.0) as usize).min(BINS - 1);
        mean_from(first).map_or(f64::NEG_INFINITY, lufs)
    }
}

#[cfg(test)]
#[path = "loudness_tests.rs"]
mod tests;
