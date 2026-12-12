//! Biquad coefficients shared by EQ audio and its complex response.
//!
//! Peaking, shelf (slope 1) and pass formulas follow Robert Bristow-Johnson's
//! Audio EQ Cookbook: <https://www.w3.org/TR/audio-eq-cookbook/>.

use std::f64::consts::TAU;

#[derive(Clone, Copy)]
pub(super) struct Coefficients {
    b: [f64; 3],
    a: [f64; 2],
}

impl Coefficients {
    pub const IDENTITY: Self = Self {
        b: [1.0, 0.0, 0.0],
        a: [0.0; 2],
    };

    fn normalized(b: [f64; 3], a: [f64; 3]) -> Self {
        Self {
            b: b.map(|value| value / a[0]),
            a: [a[1] / a[0], a[2] / a[0]],
        }
    }

    pub fn response(self, omega: f64) -> Complex {
        let (sin, cos) = omega.sin_cos();
        let (sin2, cos2) = (2.0 * omega).sin_cos();
        let nr = self.b[0] + self.b[1] * cos + self.b[2] * cos2;
        let ni = -self.b[1] * sin - self.b[2] * sin2;
        let dr = 1.0 + self.a[0] * cos + self.a[1] * cos2;
        let di = -self.a[0] * sin - self.a[1] * sin2;
        let denominator = dr * dr + di * di;
        Complex(
            (nr * dr + ni * di) / denominator,
            (ni * dr - nr * di) / denominator,
        )
    }
}

#[derive(Clone, Copy)]
pub(super) struct Complex(pub f64, pub f64);

impl Complex {
    pub const ONE: Self = Self(1.0, 0.0);

    pub fn blend(self, other: Self, weight: f32) -> Self {
        Self(
            self.0 + (other.0 - self.0) * weight as f64,
            self.1 + (other.1 - self.1) * weight as f64,
        )
    }

    pub fn times(self, other: Self) -> Self {
        Self(
            self.0 * other.0 - self.1 * other.1,
            self.0 * other.1 + self.1 * other.0,
        )
    }

    pub fn scaled(self, amount: f32) -> Self {
        Self(self.0 * amount as f64, self.1 * amount as f64)
    }

    pub fn plus(self, other: Self) -> Self {
        Self(self.0 + other.0, self.1 + other.1)
    }

    pub fn magnitude(self) -> f64 {
        self.0.hypot(self.1)
    }
}

fn angle(rate: f32, frequency: f32) -> f64 {
    TAU * frequency.clamp((rate * 0.001).min(1.0), rate * 0.49) as f64 / rate as f64
}

pub(super) fn peaking(rate: f32, frequency: f32, q: f32, gain_db: f32) -> Coefficients {
    let (sin, cos) = angle(rate, frequency).sin_cos();
    let a = 10.0_f64.powf(gain_db as f64 / 40.0);
    let alpha = sin / (2.0 * q as f64);
    Coefficients::normalized(
        [1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a],
        [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a],
    )
}

pub(super) fn shelf(rate: f32, frequency: f32, gain_db: f32, high: bool) -> Coefficients {
    let (sin, cos) = angle(rate, frequency).sin_cos();
    let a = 10.0_f64.powf(gain_db as f64 / 40.0);
    let k = (2.0 * a).sqrt() * sin;
    let sign = if high { 1.0 } else { -1.0 };
    Coefficients::normalized(
        [
            a * (a + 1.0 + sign * (a - 1.0) * cos + k),
            -sign * 2.0 * a * (a - 1.0 + sign * (a + 1.0) * cos),
            a * (a + 1.0 + sign * (a - 1.0) * cos - k),
        ],
        [
            a + 1.0 - sign * (a - 1.0) * cos + k,
            sign * 2.0 * (a - 1.0 - sign * (a + 1.0) * cos),
            a + 1.0 - sign * (a - 1.0) * cos - k,
        ],
    )
}

#[derive(Clone, Copy)]
pub(super) enum Pass {
    Low,
    High,
    Band,
}

pub(super) fn pass(rate: f32, frequency: f32, q: f32, kind: Pass) -> Coefficients {
    let (sin, cos) = angle(rate, frequency).sin_cos();
    let alpha = sin / (2.0 * q as f64);
    let b = match kind {
        Pass::Low => [(1.0 - cos) * 0.5, 1.0 - cos, (1.0 - cos) * 0.5],
        Pass::High => [(1.0 + cos) * 0.5, -(1.0 + cos), (1.0 + cos) * 0.5],
        Pass::Band => [alpha, 0.0, -alpha],
    };
    Coefficients::normalized(b, [1.0 + alpha, -2.0 * cos, 1.0 - alpha])
}

/// A filter memory below this, 240 dB under full scale, has died away.
const QUIET: f64 = 1e-12;

#[derive(Clone, Copy)]
pub(super) struct Biquad {
    pub coefficients: Coefficients,
    /// Last two inputs, then last two outputs, each holding both channels
    /// side by side so one instruction can serve the pair.
    state: [[f64; 2]; 4],
}

impl Biquad {
    pub const IDENTITY: Self = Self {
        coefficients: Coefficients::IDENTITY,
        state: [[0.0; 2]; 4],
    };

    /// Filters one frame of the first `N` channels, `N` being one or two.
    #[inline]
    pub fn process<const N: usize>(&mut self, frame: [f32; N]) -> [f32; N] {
        let [mut x1, mut x2, mut y1, mut y2] = self.state;
        let c = self.coefficients;
        let mut output = [0.0; N];
        for channel in 0..N {
            let x = f64::from(frame[channel]);
            let y = c.b[0] * x + c.b[1] * x1[channel] + c.b[2] * x2[channel]
                - c.a[0] * y1[channel]
                - c.a[1] * y2[channel];
            // One bad sample from upstream would otherwise stay in the filter.
            if y.is_finite() {
                x2[channel] = x1[channel];
                x1[channel] = x;
                y2[channel] = y1[channel];
                y1[channel] = y;
                output[channel] = y as f32;
            } else {
                (x1[channel], x2[channel], y1[channel], y2[channel]) = (0.0, 0.0, 0.0, 0.0);
            }
        }
        self.state = [x1, x2, y1, y2];
        output
    }

    pub fn reset(&mut self) {
        self.state = [[0.0; 2]; 4];
    }

    /// Clears a memory that has died away and says whether it had. Silence
    /// then leaves the filter silent.
    pub fn settle(&mut self) -> bool {
        let quiet = self.state.iter().flatten().all(|value| value.abs() < QUIET);
        if quiet {
            self.reset();
        }
        quiet
    }
}
