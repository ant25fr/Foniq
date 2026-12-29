//! Controls that glide to their knobs, so turning one while the effect plays
//! does not step the signal.

/// The time constant of a glide, in seconds: there in about 20 ms.
const SECONDS: f32 = 0.005;

use crate::butterworth_filter::ButterworthFilter;

pub(crate) struct Glide<const N: usize> {
    /// Where the controls are, or `None` before the first frame, which takes
    /// the knobs as they stand.
    now: Option<[f32; N]>,
    step: f32,
}

impl<const N: usize> Glide<N> {
    pub(crate) fn new(sample_rate: f32) -> Self {
        Self {
            now: None,
            step: 1.0 - (-1.0 / (SECONDS * sample_rate.max(1.0))).exp(),
        }
    }

    /// One frame nearer `targets`.
    pub(crate) fn frame(&mut self, targets: [f32; N]) -> [f32; N] {
        let now = self.now.get_or_insert(targets);
        for (value, target) in now.iter_mut().zip(targets) {
            *value += (target - *value) * self.step;
        }
        *now
    }

    /// Takes the knobs as they stand: nothing sounds to be stepped.
    pub(crate) fn jump(&mut self, targets: [f32; N]) {
        self.now = Some(targets);
    }

    pub(crate) fn reset(&mut self) {
        self.now = None;
    }
}

/// Frames between two tunings of a moving filter.
const TUNE_FRAMES: u8 = 16;

/// A frequency gliding to its knob by ratios, retuned every few frames.
pub(crate) struct Sweep {
    /// Where it is, or `None` before the first frame.
    now: Option<f32>,
    since: u8,
    step: f32,
}

impl Sweep {
    pub(crate) fn new(sample_rate: f32) -> Self {
        let frames = f32::from(TUNE_FRAMES);
        Self {
            now: None,
            since: 0,
            step: 1.0 - (-frames / (SECONDS * sample_rate.max(1.0))).exp(),
        }
    }

    /// One frame toward `target` hertz: the frequency to retune to, if any.
    pub(crate) fn frame(&mut self, target: f32) -> Option<f32> {
        let Some(now) = self.now else {
            self.now = Some(target);
            return Some(target);
        };
        if now == target {
            return None;
        }
        self.since = self.since.wrapping_add(1);
        if self.since < TUNE_FRAMES {
            return None;
        }
        self.since = 0;
        let mut next = now * (target / now).powf(self.step);
        if !next.is_finite() || (next / target - 1.0).abs() < 1e-3 {
            next = target;
        }
        self.now = Some(next);
        Some(next)
    }

    pub(crate) fn reset(&mut self) {
        self.now = None;
    }
}

/// A high- or low-pass a knob moves or takes out while it plays: its
/// frequency glides, and it fades in and out of the path.
pub(crate) struct GlidingCut {
    filter: ButterworthFilter,
    high: bool,
    sample_rate: f32,
    sweep: Sweep,
    /// How much of the filter is heard, `None` before the first frame.
    amount: Option<f32>,
    step: f32,
}

impl GlidingCut {
    pub(crate) fn new(sample_rate: f32, high: bool) -> Self {
        Self {
            filter: ButterworthFilter::EMPTY,
            high,
            sample_rate,
            sweep: Sweep::new(sample_rate),
            amount: None,
            step: 1.0 - (-1.0 / (SECONDS * sample_rate.max(1.0))).exp(),
        }
    }

    /// One frame toward the knob's frequency, or `None` for no filter.
    pub(crate) fn frame(&mut self, target: Option<f32>) {
        let wanted = if target.is_some() { 1.0 } else { 0.0 };
        let amount = self.amount.get_or_insert(wanted);
        // Coming into use, it starts from silence where the knob stands.
        if *amount == 0.0 && wanted > 0.0 {
            self.filter.reset();
            self.sweep.reset();
        }
        *amount += (wanted - *amount) * self.step;
        if (wanted - *amount).abs() < 1e-4 {
            *amount = wanted;
        }
        if let Some(hz) = target.and_then(|target| self.sweep.frame(target)) {
            self.filter.configure(self.sample_rate, hz, self.high);
        }
    }

    pub(crate) fn process(&mut self, input: f32, channel: usize) -> f32 {
        match self.amount {
            Some(amount) if amount > 0.0 => {
                input + (self.filter.process(input, channel) - input) * amount
            }
            _ => input,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.filter.reset();
        self.sweep.reset();
        self.amount = None;
    }
}
