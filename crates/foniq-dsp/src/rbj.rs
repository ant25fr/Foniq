//! Second-order filters from Robert Bristow-Johnson's cookbook, for the
//! devices that need a few fixed bands and no response of their own.

/// One second-order section, direct form I, normalised by `a0`.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

/// Angular frequency and its sine and cosine, kept under Nyquist.
fn omega(frequency: f32, sample_rate: f32) -> (f32, f32) {
    let w = std::f32::consts::TAU * (frequency / sample_rate).clamp(1e-5, 0.49);
    (w.sin(), w.cos())
}

impl Biquad {
    fn set(&mut self, b: [f32; 3], a: [f32; 3]) {
        self.b = [b[0] / a[0], b[1] / a[0], b[2] / a[0]];
        self.a = [a[1] / a[0], a[2] / a[0]];
    }

    /// A band-pass whose peak gain is one.
    pub(crate) fn bandpass(&mut self, frequency: f32, q: f32, sample_rate: f32) {
        let (sin, cos) = omega(frequency, sample_rate);
        let alpha = sin / (2.0 * q.max(0.05));
        self.set([alpha, 0.0, -alpha], [1.0 + alpha, -2.0 * cos, 1.0 - alpha]);
    }

    pub(crate) fn lowpass(&mut self, frequency: f32, q: f32, sample_rate: f32) {
        let (sin, cos) = omega(frequency, sample_rate);
        let alpha = sin / (2.0 * q.max(0.05));
        let b = (1.0 - cos) / 2.0;
        self.set([b, 1.0 - cos, b], [1.0 + alpha, -2.0 * cos, 1.0 - alpha]);
    }

    pub(crate) fn highpass(&mut self, frequency: f32, q: f32, sample_rate: f32) {
        let (sin, cos) = omega(frequency, sample_rate);
        let alpha = sin / (2.0 * q.max(0.05));
        let b = (1.0 + cos) / 2.0;
        self.set([b, -(1.0 + cos), b], [1.0 + alpha, -2.0 * cos, 1.0 - alpha]);
    }

    pub(crate) fn peaking(&mut self, frequency: f32, q: f32, gain_db: f32, sample_rate: f32) {
        let (sin, cos) = omega(frequency, sample_rate);
        let alpha = sin / (2.0 * q.max(0.05));
        let a = 10f32.powf(gain_db / 40.0);
        self.set(
            [1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a],
            [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a],
        );
    }

    pub(crate) fn clear(&mut self) {
        self.x = [0.0; 2];
        self.y = [0.0; 2];
    }

    pub(crate) fn process(&mut self, input: f32) -> f32 {
        let output = self.b[0] * input + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        self.x = [input, self.x[0]];
        // A tail this small is silence; denormal numbers would be slow.
        let output = if output.abs() < 1e-20 { 0.0 } else { output };
        self.y = [output, self.y[0]];
        output
    }
}

/// The level of `samples` at `frequency`, for tests and normalising.
pub(crate) fn level_at(samples: &[f32], frequency: f32, sample_rate: f32) -> f32 {
    let w = std::f64::consts::TAU * f64::from(frequency) / f64::from(sample_rate);
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (index, sample) in samples.iter().enumerate() {
        re += f64::from(*sample) * (w * index as f64).cos();
        im += f64::from(*sample) * (w * index as f64).sin();
    }
    (re * re + im * im).sqrt() as f32
}
