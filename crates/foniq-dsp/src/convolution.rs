//! Convolution Reverb: the signal played through a space's impulse response,
//! as Cubase's REVerence does, with its Pre-Delay, Time, Size, ER/Tail split
//! and mix, Reverse, and a three-band EQ on the wet signal.
//!
//! The convolution has no latency. The response's first 64 frames run
//! directly; the rest up to 2 048 frames by 64-frame FFT partitions done at
//! each block's end; the tail by 1 024-frame partitions, each block's sum
//! spread over the block before it is heard, so no callback carries it all.
//!
//! A new response is built a piece at a time beside the one playing, then
//! crossfaded in over one long block: turning a knob never stalls the audio
//! thread and never clicks. Nothing here allocates once the effect exists.

use std::sync::Arc;

use foniq_core::effect::{EffectType, ParamDescriptor};
use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

use crate::convolution_space::{max_frames, normalising_gain, Shape, Voice};
use crate::effect::AudioEffect;
use crate::quiet::Quiet;
use crate::rbj::Biquad;

pub use crate::convolution_space::{
    decay_seconds, impulse_response, response_seconds, MAX_SECONDS, SPACES,
};

pub mod param {
    pub const SPACE: usize = 0;
    pub const TIME: usize = 1;
    pub const SIZE: usize = 2;
    pub const PRE_DELAY: usize = 3;
    pub const ER_TAIL_SPLIT: usize = 4;
    pub const ER_TAIL_MIX: usize = 5;
    pub const REVERSE: usize = 6;
    pub const WIDTH: usize = 7;
    pub const LOW_FREQ: usize = 8;
    pub const LOW_GAIN: usize = 9;
    pub const MID_FREQ: usize = 10;
    pub const MID_GAIN: usize = 11;
    pub const HIGH_FREQ: usize = 12;
    pub const HIGH_GAIN: usize = 13;
    pub const MIX: usize = 14;
    pub const OUTPUT: usize = 15;
    pub const COUNT: usize = 16;
}

const fn descriptor(
    name: &'static str,
    min: f32,
    max: f32,
    default: f32,
    unit: &'static str,
) -> ParamDescriptor {
    ParamDescriptor {
        name,
        min,
        max,
        default,
        unit,
    }
}

pub static CONVOLUTION_PARAMS: &[ParamDescriptor] = &[
    descriptor("Space", 0.0, (SPACES.len() - 1) as f32, 3.0, ""),
    descriptor("Time", 0.25, 4.0, 1.0, "x"),
    descriptor("Size", 0.0, 1.0, 0.5, ""),
    descriptor("Pre-Delay", 0.0, 250.0, 10.0, "ms"),
    descriptor("ER Tail Split", 1.0, 200.0, 60.0, "ms"),
    descriptor("ER/Tail Mix", 0.0, 1.0, 0.5, ""),
    descriptor("Reverse", 0.0, 1.0, 0.0, ""),
    descriptor("Width", 0.0, 2.0, 1.0, "x"),
    descriptor("Low Freq", 20.0, 500.0, 200.0, "Hz"),
    descriptor("Low Gain", -24.0, 24.0, 0.0, "dB"),
    descriptor("Mid Freq", 100.0, 10_000.0, 1_000.0, "Hz"),
    descriptor("Mid Gain", -12.0, 12.0, 0.0, "dB"),
    descriptor("High Freq", 5_000.0, 20_000.0, 10_000.0, "Hz"),
    descriptor("High Gain", -24.0, 24.0, 0.0, "dB"),
    descriptor("Mix", 0.0, 1.0, 0.3, ""),
    descriptor("Output", -24.0, 12.0, 0.0, "dB"),
];

/// Frames of the response run directly, and the short partitions' size.
const HEAD: usize = 64;
/// Where the long partitions take over, in frames.
const LONG_FROM: usize = 2_048;
/// The long partitions' size.
const LONG: usize = 1_024;
/// Short partitions between the head and the long ones.
const SHORT_PARTS: usize = (LONG_FROM - HEAD) / HEAD;
const SHORT_BINS: usize = HEAD + 1;
const LONG_BINS: usize = LONG + 1;
/// Short blocks in one long block: the long sum is spread over them.
const STEPS: usize = LONG / HEAD;
/// Frames of a new response made per short block, and long partitions
/// transformed.
const BUILD_FRAMES: usize = 4_096;
const BUILD_PARTS: usize = 4;
const CHANNELS: usize = 2;
const Q_MID: f32 = 0.9;

/// One response, ready to play: its head reversed, its partitions'
/// spectra scaled for the inverse transform.
struct Kernel {
    head: [[f32; HEAD]; CHANNELS],
    short: Vec<Complex32>,
    long: Vec<Complex32>,
    /// Long partitions in use.
    parts: usize,
    /// Frames, for how long the device keeps ringing.
    length: usize,
}

impl Kernel {
    fn new(max_parts: usize) -> Self {
        Self {
            head: [[0.0; HEAD]; CHANNELS],
            short: vec![Complex32::default(); CHANNELS * SHORT_PARTS * SHORT_BINS],
            long: vec![Complex32::default(); CHANNELS * max_parts * LONG_BINS],
            parts: 0,
            length: 0,
        }
    }
}

/// Where a new response's building stands.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Build {
    Idle,
    /// Making its frames; `at` made so far.
    Making {
        at: usize,
    },
    /// Transforming it; the short part first, then long partition `part`.
    Transforming {
        short_done: bool,
        part: usize,
    },
    /// Built in the free kernel, waiting for a long block to start.
    Ready,
}

/// How the playing kernels stand.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Swap {
    Steady,
    /// The new kernel's long sum is being made beside the old one's.
    Armed {
        new: usize,
    },
    /// Over this long block the old kernel fades out and the new one in.
    Fading {
        old: usize,
        frame: usize,
    },
}

pub struct ConvolutionEffect {
    params: [f32; param::COUNT],
    rate: f32,
    max_parts: usize,
    kernels: [Kernel; 2],
    active: usize,
    swap: Swap,
    build: Build,
    /// Settings changed since the building kernel started.
    dirty: bool,
    shape: Shape,
    voices: [Voice; CHANNELS],
    made: [Vec<f32>; CHANNELS],
    energy: f64,
    gain: f32,
    // Input, after the pre-delay.
    pre: [Vec<f32>; CHANNELS],
    pre_at: usize,
    head_history: [[f32; 2 * HEAD]; CHANNELS],
    head_at: usize,
    short_now: [[f32; HEAD]; CHANNELS],
    short_before: [[f32; HEAD]; CHANNELS],
    long_now: [Vec<f32>; CHANNELS],
    long_before: [Vec<f32>; CHANNELS],
    short_spectra: Vec<Complex32>,
    short_newest: usize,
    long_spectra: Vec<Complex32>,
    long_newest: usize,
    // Outputs, by kernel and channel.
    short_out: [[[f32; HEAD]; CHANNELS]; 2],
    long_out: [[Vec<f32>; CHANNELS]; 2],
    long_next: [[Vec<f32>; CHANNELS]; 2],
    long_sum: [[Vec<Complex32>; CHANNELS]; 2],
    frame_in_short: usize,
    step: usize,
    short_fft: (Arc<dyn Fft<f32>>, Arc<dyn Fft<f32>>),
    long_fft: (Arc<dyn Fft<f32>>, Arc<dyn Fft<f32>>),
    short_buffer: Vec<Complex32>,
    long_buffer: Vec<Complex32>,
    scratch: Vec<Complex32>,
    eq: [[Biquad; 3]; CHANNELS],
    eq_dirty: bool,
    smoothed: [f32; 3],
    quiet: Quiet,
}

impl ConvolutionEffect {
    pub fn new(sample_rate: f32) -> Self {
        let rate = if sample_rate.is_finite() && sample_rate >= 1_000.0 {
            sample_rate.min(768_000.0)
        } else {
            48_000.0
        };
        let max_parts = max_frames(rate)
            .saturating_sub(LONG_FROM)
            .div_ceil(LONG)
            .max(1);
        let mut planner = FftPlanner::<f32>::new();
        let short_fft = (
            planner.plan_fft_forward(2 * HEAD),
            planner.plan_fft_inverse(2 * HEAD),
        );
        let long_fft = (
            planner.plan_fft_forward(2 * LONG),
            planner.plan_fft_inverse(2 * LONG),
        );
        let scratch_len = [&short_fft.0, &short_fft.1, &long_fft.0, &long_fft.1]
            .iter()
            .map(|fft| fft.get_inplace_scratch_len())
            .max()
            .unwrap_or(0);
        let params = std::array::from_fn(|index| CONVOLUTION_PARAMS[index].default);
        let shape = Shape::of(&params, rate);
        let pre_len = (0.25 * rate) as usize + 2;
        let mut effect = Self {
            params,
            rate,
            max_parts,
            kernels: [Kernel::new(max_parts), Kernel::new(max_parts)],
            active: 0,
            swap: Swap::Steady,
            build: Build::Idle,
            dirty: true,
            shape,
            voices: [Voice::new(rate), Voice::new(rate)],
            made: [vec![0.0; max_frames(rate)], vec![0.0; max_frames(rate)]],
            energy: 0.0,
            gain: 0.0,
            pre: [vec![0.0; pre_len], vec![0.0; pre_len]],
            pre_at: 0,
            head_history: [[0.0; 2 * HEAD]; CHANNELS],
            head_at: 0,
            short_now: [[0.0; HEAD]; CHANNELS],
            short_before: [[0.0; HEAD]; CHANNELS],
            long_now: [vec![0.0; LONG], vec![0.0; LONG]],
            long_before: [vec![0.0; LONG], vec![0.0; LONG]],
            short_spectra: vec![Complex32::default(); CHANNELS * SHORT_PARTS * SHORT_BINS],
            short_newest: 0,
            long_spectra: vec![Complex32::default(); CHANNELS * max_parts * LONG_BINS],
            long_newest: 0,
            short_out: [[[0.0; HEAD]; CHANNELS]; 2],
            long_out: std::array::from_fn(|_| [vec![0.0; LONG], vec![0.0; LONG]]),
            long_next: std::array::from_fn(|_| [vec![0.0; LONG], vec![0.0; LONG]]),
            long_sum: std::array::from_fn(|_| {
                [
                    vec![Complex32::default(); LONG_BINS],
                    vec![Complex32::default(); LONG_BINS],
                ]
            }),
            frame_in_short: 0,
            step: 0,
            short_fft,
            long_fft,
            short_buffer: vec![Complex32::default(); 2 * HEAD],
            long_buffer: vec![Complex32::default(); 2 * LONG],
            scratch: vec![Complex32::default(); scratch_len],
            eq: [[Biquad::default(); 3]; CHANNELS],
            eq_dirty: true,
            smoothed: [0.0; 3],
            quiet: Quiet::default(),
        };
        // The first response is built whole before the device is heard.
        effect.start_build();
        while effect.build != Build::Ready {
            effect.build_step(usize::MAX);
        }
        effect.active = 1 - effect.active;
        effect.build = Build::Idle;
        effect.smoothed = effect.targets();
        effect
    }

    /// The kernel a new response is built in.
    fn free(&self) -> usize {
        1 - self.active
    }

    fn start_build(&mut self) {
        self.shape = Shape::of(&self.params, self.rate);
        for (channel, voice) in self.voices.iter_mut().enumerate() {
            voice.start(self.shape, channel);
        }
        self.energy = 0.0;
        self.dirty = false;
        self.build = Build::Making { at: 0 };
    }

    /// One piece of the building: `budget` times [`BUILD_FRAMES`] frames
    /// made, or [`BUILD_PARTS`] partitions transformed.
    fn build_step(&mut self, budget: usize) {
        let length = self.shape.length;
        match self.build {
            Build::Idle | Build::Ready => {}
            Build::Making { at } => {
                let end = length.min(at.saturating_add(BUILD_FRAMES.saturating_mul(budget)));
                for channel in 0..CHANNELS {
                    self.energy += self.voices[channel].fill(&mut self.made[channel][at..end]);
                }
                self.build = if end >= length {
                    self.gain = normalising_gain(self.energy / CHANNELS as f64);
                    Build::Transforming {
                        short_done: false,
                        part: 0,
                    }
                } else {
                    Build::Making { at: end }
                };
            }
            Build::Transforming {
                short_done: false, ..
            } => {
                self.transform_short();
                self.build = Build::Transforming {
                    short_done: true,
                    part: 0,
                };
            }
            Build::Transforming { part, .. } => {
                let parts = length
                    .saturating_sub(LONG_FROM)
                    .div_ceil(LONG)
                    .min(self.max_parts);
                let end = parts.min(part.saturating_add(BUILD_PARTS.saturating_mul(budget)));
                for index in part..end {
                    self.transform_long(index);
                }
                if end >= parts {
                    let free = self.free();
                    self.kernels[free].parts = parts;
                    self.kernels[free].length = length;
                    self.build = Build::Ready;
                } else {
                    self.build = Build::Transforming {
                        short_done: true,
                        part: end,
                    };
                }
            }
        }
    }

    /// Frame `index` of the response as it plays: turned, normalised.
    fn tap(&self, channel: usize, index: usize) -> f32 {
        let length = self.shape.length;
        if index >= length {
            return 0.0;
        }
        let at = if self.shape.reverse {
            length - 1 - index
        } else {
            index
        };
        self.made[channel][at] * self.gain
    }

    fn transform_short(&mut self) {
        let free = self.free();
        let scale = 1.0 / (2 * HEAD) as f32;
        for channel in 0..CHANNELS {
            let mut head = [0.0; HEAD];
            for (index, slot) in head.iter_mut().enumerate() {
                *slot = self.tap(channel, HEAD - 1 - index);
            }
            self.kernels[free].head[channel] = head;
            for part in 0..SHORT_PARTS {
                for index in 0..2 * HEAD {
                    let value = if index < HEAD {
                        self.tap(channel, HEAD + part * HEAD + index) * scale
                    } else {
                        0.0
                    };
                    self.short_buffer[index] = Complex32::new(value, 0.0);
                }
                self.short_fft
                    .0
                    .process_with_scratch(&mut self.short_buffer, &mut self.scratch);
                let from = (channel * SHORT_PARTS + part) * SHORT_BINS;
                self.kernels[free].short[from..from + SHORT_BINS]
                    .copy_from_slice(&self.short_buffer[..SHORT_BINS]);
            }
        }
    }

    fn transform_long(&mut self, part: usize) {
        let free = self.free();
        let scale = 1.0 / (2 * LONG) as f32;
        for channel in 0..CHANNELS {
            for index in 0..2 * LONG {
                let value = if index < LONG {
                    self.tap(channel, LONG_FROM + part * LONG + index) * scale
                } else {
                    0.0
                };
                self.long_buffer[index] = Complex32::new(value, 0.0);
            }
            self.long_fft
                .0
                .process_with_scratch(&mut self.long_buffer, &mut self.scratch);
            let from = (channel * self.max_parts + part) * LONG_BINS;
            self.kernels[free].long[from..from + LONG_BINS]
                .copy_from_slice(&self.long_buffer[..LONG_BINS]);
        }
    }

    /// Whether kernel `kernel` is heard, or about to be, in the coming
    /// short block.
    fn short_kernels(&self) -> [Option<usize>; 2] {
        match self.swap {
            Swap::Steady => [Some(self.active), None],
            Swap::Armed { new } => [Some(self.active), Some(new)],
            Swap::Fading { old, .. } => [Some(self.active), Some(old)],
        }
    }

    /// A short block ended: its spectrum joins the others, and the next
    /// block's short partitions are summed.
    fn short_block_ended(&mut self, channels: usize) {
        self.short_newest = (self.short_newest + 1) % SHORT_PARTS;
        for channel in 0..channels {
            for index in 0..HEAD {
                self.short_buffer[index] = Complex32::new(self.short_before[channel][index], 0.0);
                self.short_buffer[HEAD + index] =
                    Complex32::new(self.short_now[channel][index], 0.0);
            }
            self.short_before[channel] = self.short_now[channel];
            self.short_fft
                .0
                .process_with_scratch(&mut self.short_buffer, &mut self.scratch);
            let from = (channel * SHORT_PARTS + self.short_newest) * SHORT_BINS;
            self.short_spectra[from..from + SHORT_BINS]
                .copy_from_slice(&self.short_buffer[..SHORT_BINS]);
            for kernel in self.short_kernels().into_iter().flatten() {
                let mut sum = [Complex32::default(); SHORT_BINS];
                for part in 0..SHORT_PARTS {
                    let slot = (self.short_newest + SHORT_PARTS - part) % SHORT_PARTS;
                    let input = &self.short_spectra[(channel * SHORT_PARTS + slot) * SHORT_BINS..]
                        [..SHORT_BINS];
                    let taps = &self.kernels[kernel].short
                        [(channel * SHORT_PARTS + part) * SHORT_BINS..][..SHORT_BINS];
                    for ((acc, x), h) in sum.iter_mut().zip(input).zip(taps) {
                        *acc += x * h;
                    }
                }
                mirror(&sum, &mut self.short_buffer);
                self.short_fft
                    .1
                    .process_with_scratch(&mut self.short_buffer, &mut self.scratch);
                for (out, value) in self.short_out[kernel][channel]
                    .iter_mut()
                    .zip(&self.short_buffer[HEAD..])
                {
                    *out = value.re;
                }
            }
        }
        self.long_step(channels);
    }

    /// One step of the long sum for the next long block, by the kernels
    /// heard in it; the last step turns the sum back into samples.
    fn long_step(&mut self, channels: usize) {
        let step = self.step;
        let kernels = match self.swap {
            Swap::Armed { new } => [Some(self.active), Some(new)],
            _ => [Some(self.active), None],
        };
        for kernel in kernels.into_iter().flatten() {
            let parts = self.kernels[kernel].parts;
            let (from, to) = (step * parts / STEPS, (step + 1) * parts / STEPS);
            for channel in 0..channels {
                let sum = &mut self.long_sum[kernel][channel];
                for part in from..to {
                    let slot = (self.long_newest + self.max_parts - part) % self.max_parts;
                    let input = &self.long_spectra[(channel * self.max_parts + slot) * LONG_BINS..]
                        [..LONG_BINS];
                    let taps = &self.kernels[kernel].long
                        [(channel * self.max_parts + part) * LONG_BINS..][..LONG_BINS];
                    for ((acc, x), h) in sum.iter_mut().zip(input).zip(taps) {
                        *acc += x * h;
                    }
                }
                if step + 1 == STEPS {
                    mirror(sum, &mut self.long_buffer);
                    self.long_fft
                        .1
                        .process_with_scratch(&mut self.long_buffer, &mut self.scratch);
                    for (out, value) in self.long_next[kernel][channel]
                        .iter_mut()
                        .zip(&self.long_buffer[LONG..])
                    {
                        *out = value.re;
                    }
                }
            }
        }
        self.step += 1;
        if self.step == STEPS {
            self.step = 0;
            self.long_block_ended(channels);
        }
    }

    /// A long block ended: kernels swap, the block's spectrum joins the
    /// others, and the next sum starts.
    fn long_block_ended(&mut self, channels: usize) {
        self.swap = match self.swap {
            Swap::Fading { .. } => Swap::Steady,
            Swap::Armed { new } => {
                let old = self.active;
                self.active = new;
                Swap::Fading { old, frame: 0 }
            }
            Swap::Steady => Swap::Steady,
        };
        if self.swap == Swap::Steady && self.build == Build::Ready && !self.dirty {
            self.swap = Swap::Armed { new: self.free() };
            self.build = Build::Idle;
        }
        for kernel in 0..2 {
            std::mem::swap(&mut self.long_out[kernel], &mut self.long_next[kernel]);
            for sum in &mut self.long_sum[kernel] {
                sum.fill(Complex32::default());
            }
        }
        self.long_newest = (self.long_newest + 1) % self.max_parts;
        for channel in 0..channels {
            for index in 0..LONG {
                self.long_buffer[index] = Complex32::new(self.long_before[channel][index], 0.0);
                self.long_buffer[LONG + index] = Complex32::new(self.long_now[channel][index], 0.0);
            }
            std::mem::swap(&mut self.long_before[channel], &mut self.long_now[channel]);
            self.long_fft
                .0
                .process_with_scratch(&mut self.long_buffer, &mut self.scratch);
            let from = (channel * self.max_parts + self.long_newest) * LONG_BINS;
            self.long_spectra[from..from + LONG_BINS]
                .copy_from_slice(&self.long_buffer[..LONG_BINS]);
        }
    }

    /// The wet sample of `channel` by `kernel`, `newest` being the input's
    /// latest frames, oldest first.
    fn wet(&self, kernel: usize, channel: usize, newest: &[f32]) -> f32 {
        let head: f32 = newest
            .iter()
            .zip(&self.kernels[kernel].head[channel])
            .map(|(x, h)| x * h)
            .sum();
        let in_long = self.step * HEAD + self.frame_in_short;
        head + self.short_out[kernel][channel][self.frame_in_short]
            + self.long_out[kernel][channel][in_long]
    }

    fn targets(&self) -> [f32; 3] {
        [
            self.params[param::MIX],
            10f32.powf(self.params[param::OUTPUT] / 20.0),
            self.params[param::WIDTH],
        ]
    }

    fn update_eq(&mut self) {
        let p = &self.params;
        for bands in &mut self.eq {
            bands[0].low_shelf(p[param::LOW_FREQ], p[param::LOW_GAIN], self.rate);
            bands[1].peaking(p[param::MID_FREQ], Q_MID, p[param::MID_GAIN], self.rate);
            bands[2].high_shelf(p[param::HIGH_FREQ], p[param::HIGH_GAIN], self.rate);
        }
        self.eq_dirty = false;
    }
}

/// The full spectrum of a real signal from its lower half.
fn mirror(half: &[Complex32], full: &mut [Complex32]) {
    let n = full.len();
    full[..half.len()].copy_from_slice(half);
    for bin in 1..n / 2 {
        full[n - bin] = half[bin].conj();
    }
}

/// The EQ's response at `hz`, in dB, as the device sets it: for its plot.
pub fn eq_response_db(params: &[f32], hz: f32) -> f32 {
    let rate = 48_000.0;
    let value = |index: usize| {
        params
            .get(index)
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or(CONVOLUTION_PARAMS[index].default)
    };
    let mut bands = [Biquad::default(); 3];
    bands[0].low_shelf(value(param::LOW_FREQ), value(param::LOW_GAIN), rate);
    bands[1].peaking(value(param::MID_FREQ), Q_MID, value(param::MID_GAIN), rate);
    bands[2].high_shelf(value(param::HIGH_FREQ), value(param::HIGH_GAIN), rate);
    let gain: f32 = bands
        .iter()
        .map(|band| band.magnitude_at(hz, rate))
        .product();
    20.0 * gain.max(1e-6).log10()
}

impl AudioEffect for ConvolutionEffect {
    fn supports_level_meter(&self) -> bool {
        true
    }

    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.rate as u32)
    }

    fn rest_after_seconds(&self) -> f32 {
        MAX_SECONDS + 0.5
    }

    fn effect_type(&self) -> EffectType {
        EffectType::Convolution
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        CONVOLUTION_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = CONVOLUTION_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let value = value.clamp(descriptor.min, descriptor.max);
        if self.params[index] != value {
            self.params[index] = value;
            if matches!(
                index,
                param::SPACE
                    | param::TIME
                    | param::SIZE
                    | param::ER_TAIL_SPLIT
                    | param::ER_TAIL_MIX
                    | param::REVERSE
            ) && Shape::of(&self.params, self.rate) != self.shape
            {
                self.dirty = true;
            }
            self.eq_dirty |= (param::LOW_FREQ..=param::HIGH_GAIN).contains(&index);
            self.quiet.wake();
        }
        true
    }

    fn get_param(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    fn process(&mut self, buffer: &mut [f32], channels: usize) {
        if channels == 0 {
            return;
        }
        let heard_nothing = Quiet::silence(buffer);
        let hold = self.kernels[self.active].length as f32 / self.rate + 0.4;
        let settled = self.build == Build::Idle && self.swap == Swap::Steady && !self.dirty;
        if settled && self.quiet.rests(heard_nothing, hold, self.rate) {
            return;
        }
        if self.eq_dirty {
            self.update_eq();
        }
        let used = channels.min(CHANNELS);
        let pre_len = self.pre[0].len();
        let delay =
            ((self.params[param::PRE_DELAY] / 1_000.0 * self.rate) as usize).min(pre_len - 1);
        let targets = self.targets();
        let smoothing = 1.0 - (-1.0 / (0.02 * self.rate)).exp();
        for frame in buffer.chunks_exact_mut(channels) {
            for (now, target) in self.smoothed.iter_mut().zip(targets) {
                *now += (target - *now) * smoothing;
                // Close enough that a step no longer moves it in f32.
                if (target - *now).abs() < 1e-4 {
                    *now = target;
                }
            }
            let [mix, output, width] = self.smoothed;
            let mut dry = [0.0f32; CHANNELS];
            let mut wet = [0.0f32; CHANNELS];
            for channel in 0..used {
                let sample = frame[channel];
                dry[channel] = if sample.is_finite() {
                    sample.clamp(-1.0e6, 1.0e6)
                } else {
                    0.0
                };
                let line = &mut self.pre[channel];
                line[self.pre_at] = dry[channel];
                let input = line[(self.pre_at + pre_len - delay) % pre_len];
                let history = &mut self.head_history[channel];
                history[self.head_at] = input;
                history[self.head_at + HEAD] = input;
                self.short_now[channel][self.frame_in_short] = input;
                self.long_now[channel][self.step * HEAD + self.frame_in_short] = input;
            }
            for (channel, slot) in wet.iter_mut().enumerate().take(used) {
                let newest = &self.head_history[channel][self.head_at + 1..self.head_at + 1 + HEAD];
                let mut value = self.wet(self.active, channel, newest);
                if let Swap::Fading { old, frame } = self.swap {
                    let fade = frame as f32 / LONG as f32;
                    value = value * fade + self.wet(old, channel, newest) * (1.0 - fade);
                }
                let [low, mid, high] = &mut self.eq[channel];
                *slot = high.process(mid.process(low.process(value)));
            }
            if used == CHANNELS {
                let middle = 0.5 * (wet[0] + wet[1]);
                let side = 0.5 * (wet[0] - wet[1]) * width;
                wet = [middle + side, middle - side];
            }
            for channel in 0..used {
                let value = (dry[channel] * (1.0 - mix) + wet[channel] * mix) * output;
                frame[channel] = if value.is_finite() { value } else { 0.0 };
            }
            if let Swap::Fading { old, frame } = self.swap {
                self.swap = Swap::Fading {
                    old,
                    frame: (frame + 1).min(LONG),
                };
            }
            self.pre_at = (self.pre_at + 1) % pre_len;
            self.head_at = (self.head_at + 1) % HEAD;
            self.frame_in_short += 1;
            if self.frame_in_short == HEAD {
                self.frame_in_short = 0;
                self.short_block_ended(used);
                // A setting moved: the response being built, if any, is
                // started over for it.
                if self.dirty && self.swap == Swap::Steady {
                    self.start_build();
                }
                self.build_step(1);
            }
        }
        self.quiet.note(heard_nothing, buffer, channels);
    }

    fn settle(&mut self) {
        if self.dirty {
            self.start_build();
            while self.build != Build::Ready {
                self.build_step(usize::MAX);
            }
            self.active = self.free();
            self.build = Build::Idle;
            self.swap = Swap::Steady;
        }
        self.smoothed = self.targets();
    }

    fn reset(&mut self) {
        self.quiet.wake();
        for line in &mut self.pre {
            line.fill(0.0);
        }
        self.head_history = [[0.0; 2 * HEAD]; CHANNELS];
        self.short_now = [[0.0; HEAD]; CHANNELS];
        self.short_before = [[0.0; HEAD]; CHANNELS];
        for block in self.long_now.iter_mut().chain(&mut self.long_before) {
            block.fill(0.0);
        }
        self.short_spectra.fill(Complex32::default());
        self.long_spectra.fill(Complex32::default());
        self.short_out = [[[0.0; HEAD]; CHANNELS]; 2];
        for kernel in 0..2 {
            for channel in 0..CHANNELS {
                self.long_out[kernel][channel].fill(0.0);
                self.long_next[kernel][channel].fill(0.0);
                self.long_sum[kernel][channel].fill(Complex32::default());
            }
        }
        for bands in &mut self.eq {
            for band in bands {
                band.clear();
            }
        }
    }
}

#[cfg(test)]
#[path = "convolution_tests.rs"]
mod tests;
