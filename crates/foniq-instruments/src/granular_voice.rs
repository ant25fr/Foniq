//! One voice of the Granular Synth: a cloud of short grains, each reading a
//! piece of the chosen source at the speed of the note, through a window,
//! into a filter and the amplitude envelope.
//!
//! Every random choice comes from a generator seeded by the note, so a
//! render repeats exactly.

use crate::envelope::{Envelope, Times};
use crate::granular_source::{sources, BASE_HZ, LENGTH, SOURCE_RATE};
use crate::synth_filter::{Coefficients, Svf};
use crate::velocity::Velocity;

/// Grains one voice keeps sounding; a new grain past it takes the oldest's
/// place.
pub const MAX_GRAINS: usize = 112;
/// Points in a grain's window table, one more than its steps.
pub const WINDOW_POINTS: usize = 129;
/// Samples between two updates of a voice's filter coefficients.
const CONTROL_PERIOD: u32 = 8;
/// How far Spray scatters a grain either side of Position, as a share of
/// the source.
pub const SPRAY_RANGE: f32 = 0.25;
/// How fast Scan moves Position at full, in sources per second.
pub const SCAN_RATE: f32 = 0.5;
/// The grains' start times wander this much around their even spacing.
const TIMING_WANDER: f32 = 0.6;

/// The filter's modes.
pub mod filter_type {
    pub const LOW: usize = 0;
    pub const BAND: usize = 1;
    pub const HIGH: usize = 2;
    pub const OFF: usize = 3;
    pub const NAMES: [&str; 4] = ["Low", "Band", "High", "Off"];
}

/// A grain's window at `x` through the grain (0 to 1): it rises to its peak
/// at `skew` and falls after it, on raised-cosine slopes. `flat` widens the
/// top: the slopes then take a smaller share each side of the peak and the
/// window holds full level between them.
pub fn window(skew: f32, flat: f32, x: f32) -> f32 {
    let skew = skew.clamp(0.02, 0.98);
    let share = 1.0 - 0.9 * flat.clamp(0.0, 1.0);
    let x = x.clamp(0.0, 1.0);
    let (distance, span) = if x < skew {
        (x, skew)
    } else {
        (1.0 - x, 1.0 - skew)
    };
    let along = (distance / (span * share)).clamp(0.0, 1.0);
    let sine = (along * std::f32::consts::FRAC_PI_2).sin();
    sine * sine
}

/// Everything a voice reads from the settings, worked out when one changes.
#[derive(Clone)]
pub struct Controls {
    pub sample_rate: f32,
    pub source: usize,
    pub position: f32,
    pub scan: f32,
    pub spray: f32,
    pub reverse: f32,
    /// Grain length in samples, and the samples between grains.
    pub length: f32,
    pub interval: f32,
    pub window: [f32; WINDOW_POINTS],
    /// Each grain's pitch wanders up to this many semitones either way.
    pub jitter: f32,
    pub spread: f32,
    /// Octave and tune together, in semitones.
    pub transpose: f32,
    pub filter: usize,
    pub cutoff: f32,
    pub resonance: f32,
    pub filter_env: f32,
    pub velocity: f32,
    /// Keeps the grains' sum level as more of them overlap.
    pub grain_gain: f32,
    pub amp_times: Times,
    pub filter_times: Times,
}

impl Controls {
    pub fn window_at(&self, x: f32) -> f32 {
        let place = x.clamp(0.0, 1.0) * (WINDOW_POINTS - 1) as f32;
        let index = (place as usize).min(WINDOW_POINTS - 2);
        let between = place - index as f32;
        self.window[index] + (self.window[index + 1] - self.window[index]) * between
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Grain {
    /// Where it reads in the source, in samples, and how many per output
    /// sample (negative for a grain played backwards).
    position: f64,
    step: f64,
    age: u32,
    length: u32,
    gains: [f32; 2],
}

impl Grain {
    fn active(&self) -> bool {
        self.age < self.length
    }
}

pub struct Voice {
    sample_rate: f32,
    pitch: u8,
    velocity: Velocity,
    age_stamp: u64,
    amp: Envelope,
    filter_envelope: Envelope,
    filters: [Svf; 2],
    coefficients: Coefficients,
    updates_in: u32,
    grains: [Grain; MAX_GRAINS],
    /// Samples until the next grain starts.
    timer: f32,
    /// How far Scan has carried Position, as a share of the source.
    scanned: f32,
    random: u32,
}

impl Voice {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            pitch: 0,
            velocity: Velocity::default(),
            age_stamp: 0,
            amp: Envelope::default(),
            filter_envelope: Envelope::default(),
            filters: [Svf::default(); 2],
            coefficients: Coefficients::new(sample_rate, 1_000.0, 1.0),
            updates_in: 0,
            grains: [Grain::default(); MAX_GRAINS],
            timer: 0.0,
            scanned: 0.0,
            random: 1,
        }
    }

    pub fn clear(&mut self) {
        self.amp = Envelope::default();
        self.filter_envelope = Envelope::default();
        self.filters = [Svf::default(); 2];
        for grain in &mut self.grains {
            grain.age = grain.length;
        }
    }

    pub fn active(&self) -> bool {
        self.amp.active()
    }

    pub fn released(&self) -> bool {
        self.amp.released()
    }

    pub fn pitch(&self) -> u8 {
        self.pitch
    }

    /// Where each sounding grain reads, as a share of the source, with how
    /// loud its window and the envelope leave it. Called on the audio
    /// thread: nothing is allocated.
    pub fn heads(&self, c: &Controls, mut head: impl FnMut(f32, f32)) {
        let level = self.amp.level();
        for grain in self.grains.iter().filter(|grain| grain.active()) {
            let at = (grain.position / LENGTH as f64).rem_euclid(1.0);
            let x = grain.age as f32 / grain.length as f32;
            head(at as f32, level * c.window_at(x));
        }
    }

    pub fn start(&mut self, pitch: u8, velocity: u8, age: u64) {
        let retrigger = !self.active();
        self.pitch = pitch;
        self.velocity.strike(velocity, !retrigger);
        self.age_stamp = age;
        self.amp.trigger();
        self.filter_envelope.trigger();
        if retrigger {
            self.timer = 0.0;
            self.scanned = 0.0;
            self.updates_in = 0;
            self.filters = [Svf::default(); 2];
            self.random = 0x9E37_79B9 ^ (age as u32).wrapping_mul(0x85EB_CA6B) ^ u32::from(pitch);
            if self.random == 0 {
                self.random = 1;
            }
        }
    }

    pub fn release(&mut self) {
        self.amp.release();
        self.filter_envelope.release();
    }

    /// A number from 0 up to but not including 1.
    fn next(&mut self) -> f32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 17;
        self.random ^= self.random << 5;
        (self.random >> 8) as f32 / (1u32 << 24) as f32
    }

    /// Starts a grain where Position, Scan and Spray say.
    fn spawn(&mut self, c: &Controls) {
        let scatter = (self.next() * 2.0 - 1.0) * c.spray * SPRAY_RANGE;
        let centre = (c.position + self.scanned + scatter).rem_euclid(1.0);
        let wander = (self.next() * 2.0 - 1.0) * c.jitter;
        let backwards = self.next() < c.reverse;
        let pan = (self.next() * 2.0 - 1.0) * c.spread;
        let pitch = f32::from(self.pitch) + c.transpose + wander;
        let hz = 440.0 * ((pitch - 69.0) / 12.0).exp2();
        let speed = f64::from(hz / BASE_HZ * SOURCE_RATE / c.sample_rate);
        let step = if backwards { -speed } else { speed };
        let length = c.length.max(16.0);
        // Centred on the place, whichever way it runs.
        let start = f64::from(centre) * LENGTH as f64 - 0.5 * f64::from(length) * step;
        let angle = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
        let grain = Grain {
            position: start,
            step,
            age: 0,
            length: length as u32,
            gains: [
                angle.cos() * std::f32::consts::SQRT_2 * c.grain_gain,
                angle.sin() * std::f32::consts::SQRT_2 * c.grain_gain,
            ],
        };
        let slot = self
            .grains
            .iter()
            .position(|grain| !grain.active())
            .unwrap_or_else(|| {
                (0..MAX_GRAINS)
                    .max_by_key(|&index| self.grains[index].age)
                    .unwrap_or(0)
            });
        self.grains[slot] = grain;
    }

    /// The next stereo sample; `bend` is the pitch ratio of the wheel and the
    /// vibrato, applied to grains already sounding.
    pub fn generate(&mut self, c: &Controls, bend: f32) -> [f32; 2] {
        let level = self.amp.tick(&c.amp_times);
        let filter_level = self.filter_envelope.tick(&c.filter_times);
        if !self.amp.active() {
            for grain in &mut self.grains {
                grain.age = grain.length;
            }
            return [0.0, 0.0];
        }
        self.scanned = (self.scanned + c.scan * SCAN_RATE / c.sample_rate).rem_euclid(1.0);
        self.timer -= 1.0;
        while self.timer <= 0.0 {
            self.spawn(c);
            let wander = 1.0 + TIMING_WANDER * (self.next() * 2.0 - 1.0);
            self.timer += (c.interval * wander).max(1.0);
        }
        let source = &sources()[c.source.min(sources().len() - 1)];
        let mut sum = [0.0f32; 2];
        for grain in self.grains.iter_mut().filter(|grain| grain.active()) {
            let x = grain.age as f32 / grain.length as f32;
            let shaped = source.read(grain.position) * c.window_at(x);
            sum[0] += shaped * grain.gains[0];
            sum[1] += shaped * grain.gains[1];
            grain.position += grain.step * f64::from(bend);
            grain.age += 1;
        }
        let velocity = self.velocity.tick(self.sample_rate);
        let gain = level * (1.0 - c.velocity + c.velocity * velocity);
        if c.filter == filter_type::OFF {
            return [sum[0] * gain, sum[1] * gain];
        }
        if self.updates_in == 0 {
            let octaves = c.filter_env * filter_level;
            let cutoff = (c.cutoff * octaves.exp2()).clamp(20.0, self.sample_rate * 0.45);
            self.coefficients = Coefficients::new(
                self.sample_rate,
                cutoff,
                crate::granular::resonance_q(c.resonance),
            );
            self.updates_in = CONTROL_PERIOD;
        }
        self.updates_in -= 1;
        let mut out = [0.0f32; 2];
        for side in 0..2 {
            let filtered = self.filters[side].process(sum[side], self.coefficients);
            out[side] = gain
                * match c.filter {
                    filter_type::BAND => filtered.band,
                    filter_type::HIGH => filtered.high,
                    _ => filtered.low,
                };
        }
        out
    }
}

impl crate::poly::PolyVoice for Voice {
    fn pitch(&self) -> u8 {
        self.pitch
    }
    fn age(&self) -> u64 {
        self.age_stamp
    }
    fn active(&self) -> bool {
        self.active()
    }
    fn released(&self) -> bool {
        self.released()
    }
}
