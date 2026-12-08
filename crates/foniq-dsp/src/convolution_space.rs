//! The spaces the Convolution Reverb plays: each impulse response is built
//! from a room's early reflections and a tail of noise dying away, faster in
//! the highs than in the lows, so no file is needed and every project opens
//! with the same sound. The engine builds them a piece at a time; a plot
//! builds the same response whole with [`impulse_response`].

use crate::convolution::param;
use crate::rbj::Biquad;

/// The spaces, in the order of [`param::SPACE`].
pub const SPACES: [&str; 8] = [
    "Room",
    "Studio",
    "Chamber",
    "Hall",
    "Cathedral",
    "Plate",
    "Spring",
    "Tunnel",
];

/// The longest response, in seconds and in frames whatever the rate.
pub const MAX_SECONDS: f32 = 5.0;
pub(crate) const MAX_FRAMES_CAP: usize = 480_000;
/// The most early reflections a space has.
const MAX_REFLECTIONS: usize = 40;
/// The longest comb a space rings with, in seconds, at the largest Size.
const MAX_COMB_SECONDS: f32 = 0.2;

/// What makes each space sound as it does.
struct Space {
    /// Seconds the tail takes to fall 60 dB in the lows.
    decay: f32,
    reflections: usize,
    /// Seconds over which the early reflections arrive.
    early: f32,
    /// How much sooner the highs die than the lows.
    damping: f32,
    /// Where the tail's top falls away, in Hz.
    bright: f32,
    /// Where its bottom is cut, in Hz.
    low_cut: f32,
    /// A comb the tail rings through: its delay in seconds and feedback.
    comb: Option<(f32, f32)>,
}

const TABLE: [Space; 8] = [
    Space {
        decay: 0.55,
        reflections: 14,
        early: 0.018,
        damping: 0.55,
        bright: 9_000.0,
        low_cut: 60.0,
        comb: None,
    },
    Space {
        decay: 0.9,
        reflections: 18,
        early: 0.025,
        damping: 0.5,
        bright: 11_000.0,
        low_cut: 50.0,
        comb: None,
    },
    Space {
        decay: 1.5,
        reflections: 22,
        early: 0.035,
        damping: 0.6,
        bright: 9_000.0,
        low_cut: 80.0,
        comb: None,
    },
    Space {
        decay: 2.4,
        reflections: 28,
        early: 0.055,
        damping: 0.5,
        bright: 7_500.0,
        low_cut: 40.0,
        comb: None,
    },
    Space {
        decay: 4.5,
        reflections: 32,
        early: 0.09,
        damping: 0.4,
        bright: 6_000.0,
        low_cut: 30.0,
        comb: None,
    },
    Space {
        decay: 1.8,
        reflections: 0,
        early: 0.002,
        damping: 0.75,
        bright: 14_000.0,
        low_cut: 120.0,
        comb: None,
    },
    Space {
        decay: 2.2,
        reflections: 0,
        early: 0.004,
        damping: 0.55,
        bright: 5_000.0,
        low_cut: 150.0,
        comb: Some((0.033, 0.55)),
    },
    Space {
        decay: 3.0,
        reflections: 10,
        early: 0.12,
        damping: 0.45,
        bright: 5_000.0,
        low_cut: 60.0,
        comb: Some((0.07, 0.5)),
    },
];

/// The longest response at `rate`, in frames.
pub(crate) fn max_frames(rate: f32) -> usize {
    ((MAX_SECONDS * rate) as usize).clamp(4_096, MAX_FRAMES_CAP)
}

/// A space set by the device's parameters, at one rate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Shape {
    pub(crate) space: usize,
    pub(crate) decay: f32,
    pub(crate) early: f32,
    pub(crate) damping: f32,
    pub(crate) bright: f32,
    pub(crate) low_cut: f32,
    pub(crate) comb: Option<(f32, f32)>,
    pub(crate) reflections: usize,
    /// Seconds where the early reflections hand over to the tail.
    pub(crate) split: f32,
    pub(crate) early_gain: f32,
    pub(crate) tail_gain: f32,
    pub(crate) reverse: bool,
    /// Its length, in frames.
    pub(crate) length: usize,
}

impl Shape {
    pub(crate) fn of(params: &[f32], rate: f32) -> Self {
        let value = |index: usize| {
            params
                .get(index)
                .copied()
                .filter(|v| v.is_finite())
                .unwrap_or(crate::convolution::CONVOLUTION_PARAMS[index].default)
        };
        let space_index = (value(param::SPACE).round().max(0.0) as usize).min(TABLE.len() - 1);
        let space = &TABLE[space_index];
        let size = value(param::SIZE).clamp(0.0, 1.0);
        let time = value(param::TIME).clamp(0.25, 4.0);
        let decay = space.decay * time * (0.75 + 0.5 * size);
        let early = space.early * (0.4 + 1.2 * size);
        let comb = space.comb.map(|(delay, feedback)| {
            ((delay * (0.6 + 0.8 * size)).min(MAX_COMB_SECONDS), feedback)
        });
        // A comb's ringing lengthens the tail by its own decay.
        let ring = comb.map_or(0.0, |(delay, feedback)| {
            -3.0 * delay / f32::log10(feedback.max(0.01))
        });
        let seconds = (decay * 1.15 + early + ring).min(MAX_SECONDS);
        let length = ((seconds * rate) as usize).clamp(256, max_frames(rate));
        let mix = value(param::ER_TAIL_MIX).clamp(0.0, 1.0);
        Self {
            space: space_index,
            decay,
            early,
            damping: space.damping,
            bright: space.bright,
            low_cut: space.low_cut,
            comb,
            reflections: space.reflections.min(MAX_REFLECTIONS),
            split: value(param::ER_TAIL_SPLIT).clamp(1.0, 500.0) / 1_000.0,
            early_gain: (2.0 * (1.0 - mix)).min(1.0),
            tail_gain: (2.0 * mix).min(1.0),
            reverse: value(param::REVERSE) >= 0.5,
            length,
        }
    }
}

/// A random number from -1 to 1, by xorshift: the same each build.
fn noise(state: &mut u32) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    (x as f32 / u32::MAX as f32) * 2.0 - 1.0
}

/// One channel's response, made a piece at a time without allocating.
pub(crate) struct Voice {
    shape: Option<Shape>,
    rate: f32,
    seed: u32,
    frame: usize,
    /// The one-pole that parts the lows from the highs.
    low: f32,
    split_coefficient: f32,
    bright: [Biquad; 2],
    cut: Biquad,
    early_low: f32,
    early_coefficient: f32,
    reflections: [(usize, f32); MAX_REFLECTIONS],
    tail_scale: f32,
    comb: Vec<f32>,
    comb_length: usize,
    comb_feedback: f32,
    comb_at: usize,
}

impl Voice {
    pub(crate) fn new(rate: f32) -> Self {
        Self {
            shape: None,
            rate,
            seed: 1,
            frame: 0,
            low: 0.0,
            split_coefficient: 0.0,
            bright: [Biquad::default(); 2],
            cut: Biquad::default(),
            early_low: 0.0,
            early_coefficient: 0.0,
            reflections: [(usize::MAX, 0.0); MAX_REFLECTIONS],
            tail_scale: 0.0,
            comb: vec![0.0; (MAX_COMB_SECONDS * rate) as usize + 2],
            comb_length: 1,
            comb_feedback: 0.0,
            comb_at: 0,
        }
    }

    /// Starts `channel`'s response for `shape` from its first frame.
    pub(crate) fn start(&mut self, shape: Shape, channel: usize) {
        let rate = self.rate;
        self.shape = Some(shape);
        self.frame = 0;
        self.seed =
            0x9E37_79B9 ^ ((shape.space as u32 + 1) * 7_919) ^ ((channel as u32 + 1) * 104_729);
        self.low = 0.0;
        self.split_coefficient = (-std::f32::consts::TAU * 1_500.0 / rate).exp();
        for filter in &mut self.bright {
            filter.clear();
            filter.lowpass(shape.bright, 0.7, rate);
        }
        self.cut.clear();
        self.cut.highpass(shape.low_cut, 0.7, rate);
        self.early_low = 0.0;
        self.early_coefficient = (-std::f32::consts::TAU * (shape.bright * 1.4) / rate).exp();
        self.reflections = [(usize::MAX, 0.0); MAX_REFLECTIONS];
        let count = shape.reflections.max(1) as f32;
        let mut seed = self.seed ^ 0x5bd1_e995;
        for (index, slot) in self
            .reflections
            .iter_mut()
            .take(shape.reflections)
            .enumerate()
        {
            let place =
                ((index as f32 + 0.5 + 0.8 * noise(&mut seed) * 0.5) / count).clamp(0.0, 1.0);
            let at = (shape.early * place.powf(0.8) * rate) as usize;
            let sign = if noise(&mut seed) >= 0.0 { 1.0 } else { -1.0 };
            let level = 0.9 * (1.0 - 0.6 * index as f32 / count) / count.sqrt();
            *slot = (at, sign * level);
        }
        // The tail's energy comes out near a third whatever its decay.
        self.tail_scale = (13.8 / (rate * shape.decay.max(0.05))).sqrt() * 1.6;
        self.comb_length = shape.comb.map_or(1, |(delay, _)| {
            ((delay * rate) as usize).clamp(1, self.comb.len())
        });
        self.comb_feedback = shape.comb.map_or(0.0, |(_, feedback)| feedback);
        self.comb[..self.comb_length].fill(0.0);
        self.comb_at = 0;
    }

    /// The next frames of the response, as built before any reversal or
    /// normalisation; returns their energy.
    pub(crate) fn fill(&mut self, out: &mut [f32]) -> f64 {
        let Some(shape) = self.shape else {
            out.fill(0.0);
            return 0.0;
        };
        let rate = self.rate;
        let fall = -6.907_755 / (shape.decay.max(0.01) * rate);
        let fall_high = fall / shape.damping.max(0.05);
        let onset = (shape.early / 3.0).max(0.000_5) * rate;
        let fade_from = shape.length - shape.length / 10;
        let mut energy = 0.0f64;
        for slot in out.iter_mut() {
            let frame = self.frame;
            self.frame += 1;
            if frame >= shape.length {
                *slot = 0.0;
                continue;
            }
            let t = frame as f32;
            let white = noise(&mut self.seed);
            self.low = white + self.split_coefficient * (self.low - white);
            let high = white - self.low;
            let build = 1.0 - (-t / onset).exp();
            let mut tail = (self.low * (fall * t).exp() + high * (fall_high * t).exp())
                * build
                * self.tail_scale;
            if shape.comb.is_some() {
                let echo = self.comb[self.comb_at];
                let ring = tail + self.comb_feedback * echo;
                self.comb[self.comb_at] = ring;
                self.comb_at = (self.comb_at + 1) % self.comb_length;
                tail = ring * (1.0 - self.comb_feedback);
            }
            let mut early = 0.0;
            for &(at, level) in self.reflections.iter().take(shape.reflections) {
                if at == frame {
                    early += level;
                }
            }
            self.early_low = early + self.early_coefficient * (self.early_low - early);
            let darker = self.bright[0].process(tail);
            let mut sample = self.cut.process(self.bright[1].process(darker));
            sample += self.early_low;
            // Early reflections on one side of the split, tail on the other,
            // crossed over three milliseconds.
            let seconds = t / rate;
            let across = ((seconds - shape.split) / 0.006 + 0.5).clamp(0.0, 1.0);
            sample *= shape.early_gain * (1.0 - across) + shape.tail_gain * across;
            if frame >= fade_from {
                sample *= (shape.length - frame) as f32 / (shape.length - fade_from).max(1) as f32;
            }
            energy += f64::from(sample) * f64::from(sample);
            *slot = sample;
        }
        energy
    }
}

/// The gain that sets a response of `energy` (both channels averaged) to a
/// level the wet signal can stand beside the dry one at.
pub(crate) fn normalising_gain(energy: f64) -> f32 {
    if energy > 1e-12 {
        (0.5 / energy).sqrt() as f32
    } else {
        0.0
    }
}

/// The left channel's response for the parameters, normalised and turned
/// as the device plays it, at `rate`: for plots.
pub fn impulse_response(params: &[f32], rate: f32) -> Vec<f32> {
    let rate = if rate.is_finite() && rate >= 1_000.0 {
        rate
    } else {
        8_000.0
    };
    let shape = Shape::of(params, rate);
    let mut energy = 0.0;
    let mut left = vec![0.0; shape.length];
    let mut right = vec![0.0; shape.length];
    let mut voice = Voice::new(rate);
    voice.start(shape, 0);
    energy += voice.fill(&mut left);
    voice.start(shape, 1);
    energy += voice.fill(&mut right);
    let gain = normalising_gain(energy / 2.0);
    for sample in &mut left {
        *sample *= gain;
    }
    if shape.reverse {
        left.reverse();
    }
    left
}

/// The seconds the tail's lows take to fall 60 dB, for the parameters.
pub fn decay_seconds(params: &[f32]) -> f32 {
    Shape::of(params, 1_000.0).decay
}

/// The response's length for the parameters, in seconds.
pub fn response_seconds(params: &[f32]) -> f32 {
    Shape::of(params, 1_000.0).length as f32 / 1_000.0
}
