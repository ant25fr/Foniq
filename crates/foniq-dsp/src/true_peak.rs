//! The peak between samples, after ITU-R BS.1770-4 annex 2: the signal read
//! at four times its rate through a short windowed sinc.

/// Points read between one sample and the next, itself included.
const PHASES: usize = 4;
/// Samples each point is made of.
const TAPS: usize = 12;
const CHANNELS: usize = 2;

pub(crate) struct TruePeak {
    kernel: [[f32; TAPS]; PHASES],
    /// The last samples of each channel, written twice so that any run of
    /// [`TAPS`] is in one piece.
    history: [[f32; TAPS * 2]; CHANNELS],
    at: usize,
}

impl TruePeak {
    pub(crate) fn new() -> Self {
        let kernel = std::array::from_fn(|phase| {
            // The point lies `phase` quarters past the middle sample.
            let offset = (TAPS / 2) as f64 - 1.0 + phase as f64 / PHASES as f64;
            let mut taps: [f64; TAPS] = std::array::from_fn(|tap| {
                let x = tap as f64 - offset;
                let sinc = if x.abs() < 1e-9 {
                    1.0
                } else {
                    (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x)
                };
                // A Hann window over the taps.
                let along = (x / (TAPS as f64 / 2.0)).clamp(-1.0, 1.0);
                sinc * 0.5 * (1.0 + (std::f64::consts::PI * along).cos())
            });
            let sum: f64 = taps.iter().sum();
            taps.iter_mut().for_each(|tap| *tap /= sum);
            taps.map(|tap| tap as f32)
        });
        Self {
            kernel,
            history: [[0.0; TAPS * 2]; CHANNELS],
            at: 0,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.history = [[0.0; TAPS * 2]; CHANNELS];
        self.at = 0;
    }

    /// Takes one frame and gives the largest level reached around it.
    pub(crate) fn next(&mut self, frame: &[f32]) -> f32 {
        let mut peak = 0.0_f32;
        for (history, &sample) in self.history.iter_mut().zip(frame) {
            let sample = if sample.is_finite() { sample } else { 0.0 };
            history[self.at] = sample;
            history[self.at + TAPS] = sample;
            let run = &history[self.at + 1..self.at + 1 + TAPS];
            for taps in &self.kernel {
                let point: f32 = taps.iter().zip(run).map(|(tap, s)| tap * s).sum();
                peak = peak.max(point.abs());
            }
            peak = peak.max(sample.abs());
        }
        self.at = (self.at + 1) % TAPS;
        peak
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak_of(signal: impl Iterator<Item = f32>) -> f32 {
        let mut meter = TruePeak::new();
        signal.fold(0.0, |top: f32, s| top.max(meter.next(&[s, s])))
    }

    #[test]
    fn a_peak_between_samples_is_found() {
        // A quarter of the rate, sampled 45 degrees off its crests: every
        // sample reads 0.707 of the level the wave reaches.
        let signal = (0..4_000)
            .map(|i| (std::f32::consts::FRAC_PI_2 * i as f32 + std::f32::consts::FRAC_PI_4).sin());
        let peak = 20.0 * peak_of(signal).log10();
        // BS.1770's own tolerance for such tones is +0.2 / -0.4 dB.
        assert!((-0.4..0.2).contains(&peak), "{peak}");
    }

    #[test]
    fn a_slow_tone_reads_its_own_level() {
        let signal = (0..4_000).map(|i| 0.5 * (i as f32 * 0.05).sin());
        assert!((peak_of(signal) - 0.5).abs() < 0.003);
        assert_eq!(peak_of([f32::NAN; 20].into_iter()), 0.0);
    }
}
