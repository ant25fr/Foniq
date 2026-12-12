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

    /// A notch: everything but the band at `frequency`.
    pub(crate) fn notch(&mut self, frequency: f32, q: f32, sample_rate: f32) {
        let (sin, cos) = omega(frequency, sample_rate);
        let alpha = sin / (2.0 * q.max(0.05));
        self.set(
            [1.0, -2.0 * cos, 1.0],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        );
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

    /// A shelf under `frequency`, slope one.
    pub(crate) fn low_shelf(&mut self, frequency: f32, gain_db: f32, sample_rate: f32) {
        let (sin, cos) = omega(frequency, sample_rate);
        let a = 10f32.powf(gain_db / 40.0);
        let lift = 2.0 * a.sqrt() * sin / std::f32::consts::SQRT_2;
        self.set(
            [
                a * ((a + 1.0) - (a - 1.0) * cos + lift),
                2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
                a * ((a + 1.0) - (a - 1.0) * cos - lift),
            ],
            [
                (a + 1.0) + (a - 1.0) * cos + lift,
                -2.0 * ((a - 1.0) + (a + 1.0) * cos),
                (a + 1.0) + (a - 1.0) * cos - lift,
            ],
        );
    }

    /// A shelf over `frequency`, slope one.
    pub(crate) fn high_shelf(&mut self, frequency: f32, gain_db: f32, sample_rate: f32) {
        let (sin, cos) = omega(frequency, sample_rate);
        let a = 10f32.powf(gain_db / 40.0);
        let lift = 2.0 * a.sqrt() * sin / std::f32::consts::SQRT_2;
        self.set(
            [
                a * ((a + 1.0) + (a - 1.0) * cos + lift),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
                a * ((a + 1.0) + (a - 1.0) * cos - lift),
            ],
            [
                (a + 1.0) - (a - 1.0) * cos + lift,
                2.0 * ((a - 1.0) - (a + 1.0) * cos),
                (a + 1.0) - (a - 1.0) * cos - lift,
            ],
        );
    }

    /// The section's response at `frequency`, real and imaginary.
    pub(crate) fn response_at(&self, frequency: f32, sample_rate: f32) -> (f32, f32) {
        let w = std::f32::consts::TAU * (frequency / sample_rate).clamp(0.0, 0.5);
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let (nr, ni) = (
            self.b[0] + self.b[1] * c1 + self.b[2] * c2,
            -(self.b[1] * s1 + self.b[2] * s2),
        );
        let (dr, di) = (
            1.0 + self.a[0] * c1 + self.a[1] * c2,
            -(self.a[0] * s1 + self.a[1] * s2),
        );
        let norm = (dr * dr + di * di).max(1e-20);
        ((nr * dr + ni * di) / norm, (ni * dr - nr * di) / norm)
    }

    /// The section's gain at `frequency`, as a plot draws it.
    pub(crate) fn magnitude_at(&self, frequency: f32, sample_rate: f32) -> f32 {
        let (re, im) = self.response_at(frequency, sample_rate);
        (re * re + im * im).sqrt()
    }

    pub(crate) fn clear(&mut self) {
        self.x = [0.0; 2];
        self.y = [0.0; 2];
    }

    pub(crate) fn process(&mut self, input: f32) -> f32 {
        let output = self.b[0] * input + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        // One bad sample from upstream would otherwise stay in the filter.
        if !output.is_finite() {
            self.clear();
            return 0.0;
        }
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
