//! The spectral half of the Parametric EQ: the bands set to Spectral are
//! applied to the signal's spectrum, window by window, so they change its
//! level without changing its phase (a linear-phase EQ). The overlapped
//! windows delay the whole signal by [`LATENCY`] samples, which the effect
//! reports so the engine lines the other tracks up with it.

use std::sync::Arc;

use rustfft::num_complex::Complex32;
use rustfft::Fft;

pub const FFT_SIZE: usize = 2048;
const HOP: usize = FFT_SIZE / 4;
const BINS: usize = FFT_SIZE / 2 + 1;
/// Channels past the first two are only delayed, to stay in line.
const EXTRA_LANES: usize = 6;

/// The delay the windows add, in samples.
pub const LATENCY: u32 = FFT_SIZE as u32;

/// What each lane of the spectrum is multiplied by, per bin.
pub struct Curves {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    pub mid: Vec<f32>,
    pub side: Vec<f32>,
}

impl Curves {
    pub fn flat() -> Self {
        Self {
            left: vec![1.0; BINS],
            right: vec![1.0; BINS],
            mid: vec![1.0; BINS],
            side: vec![1.0; BINS],
        }
    }

    pub fn reset(&mut self) {
        for curve in [
            &mut self.left,
            &mut self.right,
            &mut self.mid,
            &mut self.side,
        ] {
            curve.fill(1.0);
        }
    }

    /// Multiplies the lanes a band hears by `gain` at `bin`: 0 stereo,
    /// 1 left, 2 right, 3 mid, 4 side.
    pub fn apply(&mut self, channel: usize, bin: usize, gain: f32) {
        if bin >= BINS || !gain.is_finite() {
            return;
        }
        match channel {
            1 => self.left[bin] *= gain,
            2 => self.right[bin] *= gain,
            3 => self.mid[bin] *= gain,
            4 => self.side[bin] *= gain,
            _ => {
                self.left[bin] *= gain;
                self.right[bin] *= gain;
            }
        }
    }

    fn mid_side(&self) -> bool {
        self.mid.iter().chain(&self.side).any(|gain| *gain != 1.0)
    }
}

pub struct Spectral {
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    input: [Vec<f32>; 2],
    output: [Vec<f32>; 2],
    extra: Vec<Vec<f32>>,
    write: usize,
    since_hop: usize,
    left: Vec<Complex32>,
    right: Vec<Complex32>,
    scratch: Vec<Complex32>,
    pub curves: Curves,
}

impl Spectral {
    pub fn new() -> Self {
        let mut planner = rustfft::FftPlanner::<f32>::new();
        let forward = planner.plan_fft_forward(FFT_SIZE);
        let inverse = planner.plan_fft_inverse(FFT_SIZE);
        let scratch_len = forward
            .get_inplace_scratch_len()
            .max(inverse.get_inplace_scratch_len());
        // The square root of a periodic Hann window, for analysis and for
        // synthesis: four overlapped windows then sum to a constant.
        let window = (0..FFT_SIZE)
            .map(|i| {
                let hann = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT_SIZE as f32).cos();
                hann.sqrt()
            })
            .collect();
        Self {
            forward,
            inverse,
            window,
            input: [vec![0.0; FFT_SIZE], vec![0.0; FFT_SIZE]],
            output: [vec![0.0; FFT_SIZE], vec![0.0; FFT_SIZE]],
            extra: vec![vec![0.0; FFT_SIZE]; EXTRA_LANES],
            write: 0,
            since_hop: 0,
            left: vec![Complex32::new(0.0, 0.0); FFT_SIZE],
            right: vec![Complex32::new(0.0, 0.0); FFT_SIZE],
            scratch: vec![Complex32::new(0.0, 0.0); scratch_len],
            curves: Curves::flat(),
        }
    }

    pub fn reset(&mut self) {
        for lane in self
            .input
            .iter_mut()
            .chain(self.output.iter_mut())
            .chain(self.extra.iter_mut())
        {
            lane.fill(0.0);
        }
        self.write = 0;
        self.since_hop = 0;
    }

    pub fn process(&mut self, buffer: &mut [f32], channels: usize) {
        if channels == 0 {
            return;
        }
        for frame in buffer.chunks_exact_mut(channels) {
            let at = self.write;
            let stereo = channels >= 2;
            self.input[0][at] = frame[0];
            self.input[1][at] = if stereo { frame[1] } else { 0.0 };
            frame[0] = std::mem::take(&mut self.output[0][at]);
            if stereo {
                frame[1] = std::mem::take(&mut self.output[1][at]);
            } else {
                self.output[1][at] = 0.0;
            }
            for (lane, sample) in self.extra.iter_mut().zip(frame.iter_mut().skip(2)) {
                std::mem::swap(&mut lane[at], sample);
            }
            self.write = (at + 1) % FFT_SIZE;
            self.since_hop += 1;
            if self.since_hop == HOP {
                self.since_hop = 0;
                self.run_window(stereo);
            }
        }
    }

    fn run_window(&mut self, stereo: bool) {
        let start = self.write;
        for i in 0..FFT_SIZE {
            let at = (start + i) % FFT_SIZE;
            self.left[i] = Complex32::new(self.input[0][at] * self.window[i], 0.0);
            self.right[i] = Complex32::new(self.input[1][at] * self.window[i], 0.0);
        }
        self.forward
            .process_with_scratch(&mut self.left, &mut self.scratch);
        if stereo {
            self.forward
                .process_with_scratch(&mut self.right, &mut self.scratch);
        }
        let mid_side = stereo && self.curves.mid_side();
        for k in 0..FFT_SIZE {
            let bin = if k <= FFT_SIZE / 2 { k } else { FFT_SIZE - k };
            let mut l = self.left[k] * self.curves.left[bin];
            if !stereo {
                self.left[k] = l * self.curves.mid[bin];
                continue;
            }
            let mut r = self.right[k] * self.curves.right[bin];
            if mid_side {
                let m = (l + r) * 0.5 * self.curves.mid[bin];
                let s = (l - r) * 0.5 * self.curves.side[bin];
                l = m + s;
                r = m - s;
            }
            self.left[k] = l;
            self.right[k] = r;
        }
        // Four windows overlap at each sample and their squares sum to 2.
        let scale = 0.5 / FFT_SIZE as f32;
        self.inverse
            .process_with_scratch(&mut self.left, &mut self.scratch);
        if stereo {
            self.inverse
                .process_with_scratch(&mut self.right, &mut self.scratch);
        }
        for i in 0..FFT_SIZE {
            let at = (start + i) % FFT_SIZE;
            self.output[0][at] += self.left[i].re * self.window[i] * scale;
            if stereo {
                self.output[1][at] += self.right[i].re * self.window[i] * scale;
            }
        }
    }
}

impl Default for Spectral {
    fn default() -> Self {
        Self::new()
    }
}

/// The frequency of `bin` at `rate`.
pub fn bin_hz(bin: usize, rate: f32) -> f32 {
    (bin as f32 * rate / FFT_SIZE as f32).max(1.0)
}

pub const BIN_COUNT: usize = BINS;

#[cfg(test)]
mod tests {
    use super::*;

    fn run(spectral: &mut Spectral, input: &[f32], channels: usize) -> Vec<f32> {
        let mut out = input.to_vec();
        for block in out.chunks_mut(256 * channels) {
            spectral.process(block, channels);
        }
        out
    }

    #[test]
    fn a_flat_curve_only_delays_the_signal_by_the_latency() {
        let mut spectral = Spectral::new();
        let input: Vec<f32> = (0..FFT_SIZE * 6)
            .map(|n| (n as f32 * 0.05).sin() * 0.5)
            .collect();
        let output = run(&mut spectral, &input, 1);
        let delay = LATENCY as usize;
        for n in (delay + FFT_SIZE)..(input.len() - 1) {
            assert!(
                (output[n] - input[n - delay]).abs() < 1e-3,
                "{n}: {} vs {}",
                output[n],
                input[n - delay]
            );
        }
    }

    #[test]
    fn a_curve_scales_a_tone_at_its_bin_without_a_phase_shift() {
        let mut spectral = Spectral::new();
        let bin = 64;
        for neighbour in bin - 3..=bin + 3 {
            spectral.curves.apply(0, neighbour, 0.5);
        }
        let hz = bin_hz(bin, 48_000.0);
        let input: Vec<f32> = (0..FFT_SIZE * 8)
            .flat_map(|n| {
                let v = (std::f32::consts::TAU * hz * n as f32 / 48_000.0).sin();
                [v, v]
            })
            .collect();
        let output = run(&mut spectral, &input, 2);
        let delay = LATENCY as usize;
        for n in (delay + FFT_SIZE * 2)..(input.len() / 2 - 1) {
            let wanted = input[(n - delay) * 2] * 0.5;
            assert!((output[n * 2] - wanted).abs() < 0.02, "{n}");
        }
    }

    #[test]
    fn the_sides_alone_can_be_taken_out() {
        let mut spectral = Spectral::new();
        for bin in 0..BINS {
            spectral.curves.apply(4, bin, 0.0);
        }
        let input: Vec<f32> = (0..FFT_SIZE * 8)
            .flat_map(|n| {
                let v = (n as f32 * 0.03).sin();
                [v, -v]
            })
            .collect();
        let output = run(&mut spectral, &input, 2);
        let tail = &output[FFT_SIZE * 8..];
        assert!(tail.iter().all(|v| v.abs() < 1e-3), "a pure side stays");
    }

    #[test]
    fn extra_channels_are_delayed_to_stay_in_line() {
        let mut spectral = Spectral::new();
        let channels = 4;
        let mut input = vec![0.0f32; FFT_SIZE * 4 * channels];
        input[2] = 1.0;
        let output = run(&mut spectral, &input, channels);
        let delay = LATENCY as usize;
        assert_eq!(output[delay * channels + 2], 1.0);
    }
}
