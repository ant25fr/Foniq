//! The spectrum of each band of a band-splitting device after its effect,
//! for the card's scopes: a windowed FFT of the latest samples of each band's
//! two sides, read as 96 log-spaced bars from 20 Hz to 20 kHz.

use std::sync::Arc;

use foniq_core::effect::{
    band_spectrum_edge, BandSpectraMeter, BAND_SPECTRUM_BANDS, BAND_SPECTRUM_BINS,
    BAND_SPECTRUM_FLOOR_DB,
};
use rustfft::num_complex::Complex;
use rustfft::Fft;

/// Samples each band's spectrum is measured over.
pub(crate) const FFT_SIZE: usize = 2048;
/// Samples between two measures.
const HOP: usize = 1024;
/// Share of the distance to a louder reading the display moves per measure,
/// and to a quieter one.
const RISE: f32 = 0.7;
const FALL: f32 = 0.18;

/// The measure of every band's spectrum: a window of the latest samples of
/// each side, and what was last read.
pub(crate) struct BandAnalysis {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    /// Gain turning a window's bin magnitude into the amplitude of a sine.
    amplitude_scale: f32,
    history: Vec<[[f32; FFT_SIZE]; 2]>,
    write: usize,
    since_measure: usize,
    work: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    power: Vec<f32>,
    /// Bin ranges of the display bins at the sample rate in use.
    reach: Vec<(f32, f32)>,
    /// Smoothed level of each display bin, in dB.
    shown: [[f32; BAND_SPECTRUM_BINS]; BAND_SPECTRUM_BANDS],
}

impl BandAnalysis {
    /// An analysis of `bands` bands, at most [`BAND_SPECTRUM_BANDS`].
    pub(crate) fn new(sample_rate: f32, bands: usize) -> Self {
        let bands = bands.clamp(1, BAND_SPECTRUM_BANDS);
        let fft = rustfft::FftPlanner::<f32>::new().plan_fft_forward(FFT_SIZE);
        let window: Vec<f32> = (0..FFT_SIZE)
            .map(|index| 0.5 - 0.5 * (std::f32::consts::TAU * index as f32 / FFT_SIZE as f32).cos())
            .collect();
        let total: f32 = window.iter().sum();
        let scratch = vec![Complex::new(0.0, 0.0); fft.get_inplace_scratch_len()];
        let mut analysis = Self {
            fft,
            amplitude_scale: 2.0 / total,
            window,
            history: vec![[[0.0; FFT_SIZE]; 2]; bands],
            write: 0,
            since_measure: 0,
            work: vec![Complex::new(0.0, 0.0); FFT_SIZE],
            scratch,
            power: vec![0.0; FFT_SIZE / 2 + 1],
            reach: Vec::new(),
            shown: [[BAND_SPECTRUM_FLOOR_DB; BAND_SPECTRUM_BINS]; BAND_SPECTRUM_BANDS],
        };
        analysis.reach = analysis.display_reach(sample_rate);
        analysis
    }

    /// For each display bin, where it starts and ends among the FFT bins.
    fn display_reach(&self, sample_rate: f32) -> Vec<(f32, f32)> {
        let per_bin = sample_rate / FFT_SIZE as f32;
        (0..BAND_SPECTRUM_BINS)
            .map(|index| {
                (
                    band_spectrum_edge(index) / per_bin,
                    band_spectrum_edge(index + 1) / per_bin,
                )
            })
            .collect()
    }

    pub(crate) fn clear(&mut self) {
        self.history.fill([[0.0; FFT_SIZE]; 2]);
        self.since_measure = 0;
        self.shown = [[BAND_SPECTRUM_FLOOR_DB; BAND_SPECTRUM_BINS]; BAND_SPECTRUM_BANDS];
    }

    /// Takes one frame of every band's two sides.
    pub(crate) fn push(&mut self, frame: &[[f32; 2]]) {
        for (band, sides) in self.history.iter_mut().zip(frame) {
            band[0][self.write] = sides[0];
            band[1][self.write] = sides[1];
        }
        self.write = (self.write + 1) % FFT_SIZE;
        self.since_measure += 1;
        if self.since_measure >= HOP {
            self.since_measure = 0;
            self.measure();
        }
    }

    fn measure(&mut self) {
        let nyquist_bin = (FFT_SIZE / 2) as f32;
        for band in 0..self.history.len() {
            self.power.iter_mut().for_each(|power| *power = 0.0);
            for side in 0..2 {
                let samples = &self.history[band][side];
                for (index, slot) in self.work.iter_mut().enumerate() {
                    let sample = samples[(self.write + index) % FFT_SIZE];
                    *slot = Complex::new(sample * self.window[index], 0.0);
                }
                self.fft
                    .process_with_scratch(&mut self.work, &mut self.scratch);
                for (power, value) in self.power.iter_mut().zip(&self.work) {
                    *power += value.norm_sqr() * 0.5;
                }
            }
            for (bin, &(from, to)) in self.reach.iter().enumerate() {
                let power = if from >= nyquist_bin - 1.0 {
                    0.0
                } else if to - from < 1.0 {
                    // Narrower than a bin: read between its two neighbours.
                    let centre = (0.5 * (from + to)).clamp(0.0, nyquist_bin - 1.0);
                    let below = centre.floor();
                    let share = centre - below;
                    let at = |index: f32| self.power[index as usize];
                    at(below) * (1.0 - share) + at(below + 1.0) * share
                } else {
                    let first = from.ceil().max(1.0) as usize;
                    let last = (to.floor() as usize).min(FFT_SIZE / 2 - 1);
                    self.power[first.min(last)..=last]
                        .iter()
                        .copied()
                        .fold(0.0_f32, f32::max)
                };
                let amplitude = power.sqrt() * self.amplitude_scale;
                let db = if amplitude.is_finite() {
                    (20.0 * amplitude.max(1e-9).log10()).max(BAND_SPECTRUM_FLOOR_DB)
                } else {
                    BAND_SPECTRUM_FLOOR_DB
                };
                let shown = &mut self.shown[band][bin];
                let move_by = if db > *shown { RISE } else { FALL };
                *shown += (db - *shown) * move_by;
            }
        }
    }

    pub(crate) fn meter(&self) -> BandSpectraMeter {
        let mut meter = BandSpectraMeter::SILENT;
        for (levels, shown) in meter.levels.iter_mut().zip(&self.shown) {
            for (level, &db) in levels.iter_mut().zip(shown) {
                let fraction = (db - BAND_SPECTRUM_FLOOR_DB) / -BAND_SPECTRUM_FLOOR_DB;
                *level = (fraction.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
        meter
    }
}
