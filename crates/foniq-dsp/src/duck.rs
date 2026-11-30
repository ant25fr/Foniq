//! Duck: lowers the signal along a drawn recovery curve, either on every beat
//! of the song or each time a sidechain signal crosses a threshold.

use foniq_core::audio_context::DeviceAudioContext;
use foniq_core::effect::{EffectType, ParamDescriptor, ScopeMeter, SCOPE_SLICES};
use foniq_core::routing::{ExternalInputBlock, ExternalInputDescriptor, ExternalInputId};

use crate::effect::AudioEffect;
use crate::quiet::Quiet;

pub mod param {
    pub const TRIGGER: usize = 0;
    pub const RATE: usize = 1;
    pub const CURVE: usize = 2;
    pub const AMOUNT: usize = 3;
    pub const LENGTH: usize = 4;
    pub const ATTACK: usize = 5;
    pub const HOLD: usize = 6;
    pub const RELEASE: usize = 7;
    pub const THRESHOLD: usize = 8;
    pub const BAND: usize = 9;
    pub const CROSSOVER: usize = 10;
    pub const COUNT: usize = 11;
}

/// The values of [`param::TRIGGER`].
pub mod trigger {
    pub const SYNC: usize = 0;
    pub const SIDECHAIN: usize = 1;
}

/// The values of [`param::BAND`].
pub mod band {
    pub const FULL: usize = 0;
    pub const LOW: usize = 1;
}

/// Length of each [`param::RATE`] choice, in quarter-note beats.
pub const RATE_BEATS: [f64; 5] = [4.0, 2.0, 1.0, 0.5, 0.25];
pub const RATE_NAMES: [&str; 5] = ["1 bar", "1/2", "1/4", "1/8", "1/16"];
pub const CURVE_NAMES: [&str; 6] = ["Round", "Punch", "Smooth", "Late", "Linear", "Gate"];

const SIDECHAIN: ExternalInputId = ExternalInputId(0);
const CHANNELS: usize = 2;
/// Silence after which a triggered dip, at its longest, is over.
const REST_SECONDS: f32 = 3.0;
/// Frames of a rest played out in the gain, many times its glide.
const WALKED_FRAMES: usize = 256;
/// The detector's fall, short enough to hear two kicks a sixteenth apart.
const DETECTOR_SECONDS: f32 = 0.01;
/// How far under the threshold the detector must fall to fire again.
const REARM_DB: f32 = 6.0;
/// Glide of the applied gain, over jumps of the song position.
const GLIDE_SECONDS: f32 = 0.0003;

const fn knob(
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

pub static DUCK_PARAMS: &[ParamDescriptor] = &[
    knob("Trigger", 0.0, 1.0, 0.0, ""),
    knob("Rate", 0.0, 4.0, 2.0, ""),
    knob("Curve", 0.0, 5.0, 0.0, ""),
    knob("Amount", 0.0, 1.0, 0.8, ""),
    knob("Length", 0.1, 1.0, 0.75, ""),
    knob("Attack", 0.0, 50.0, 3.0, "ms"),
    knob("Hold", 0.0, 500.0, 30.0, "ms"),
    knob("Release", 10.0, 1_500.0, 200.0, "ms"),
    knob("Threshold", -60.0, 0.0, -24.0, "dB"),
    knob("Band", 0.0, 1.0, 0.0, ""),
    knob("Crossover", 40.0, 500.0, 150.0, "Hz"),
];

const DISCRETE: [usize; 4] = [param::TRIGGER, param::RATE, param::CURVE, param::BAND];

fn empty_scope() -> ScopeMeter {
    ScopeMeter {
        peaks: [0; SCOPE_SLICES],
        head: 0,
    }
}

/// How far the level has come back, from 0 (fully ducked) to 1, a share
/// `progress` of the way through the recovery.
pub fn recovery(curve: usize, progress: f32) -> f32 {
    let t = progress.clamp(0.0, 1.0);
    match curve {
        // Quick off the floor, easing into full level.
        0 => 1.0 - (1.0 - t) * (1.0 - t),
        1 => 1.0 - (1.0 - t).powi(4),
        2 => t * t * (3.0 - 2.0 * t),
        3 => t * t * t,
        4 => t,
        // Shut until the last tenth.
        _ => ((t - 0.9) * 10.0).max(0.0),
    }
}

/// The recovery, `phase` of the way through a synced cycle that lasts
/// `cycle_seconds`: down over the attack, then back along the curve.
pub fn cycle_recovery(
    curve: usize,
    phase: f32,
    length: f32,
    attack_seconds: f32,
    cycle_seconds: f32,
) -> f32 {
    let elapsed = phase * cycle_seconds;
    // An attack longer than the dip would never reach the floor.
    let span = (length * cycle_seconds).max(1e-6);
    let attack = attack_seconds.min(span * 0.5);
    if elapsed < attack {
        1.0 - elapsed / attack
    } else {
        recovery(curve, (elapsed - attack) / (span - attack))
    }
}

/// A Butterworth high-pass (a state-variable filter).
#[derive(Debug, Clone, Copy, Default)]
struct HighPass {
    band: f32,
    low: f32,
}

impl HighPass {
    /// `g` is the tangent of half the cutoff in radians per sample.
    fn highpass(&mut self, input: f32, g: f32) -> f32 {
        let damping = std::f32::consts::SQRT_2;
        let high = (input - (damping + g) * self.band - self.low) / (1.0 + damping * g + g * g);
        let band = g * high + self.band;
        let low = g * band + self.low;
        self.band = g * high + band;
        self.low = g * band + low;
        for state in [&mut self.band, &mut self.low] {
            if state.abs() < 1e-20 {
                *state = 0.0;
            }
        }
        high
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Stage {
    Idle,
    Attack,
    Hold(u32),
    Release(f32),
}

pub struct DuckEffect {
    params: [f32; param::COUNT],
    inputs: [ExternalInputDescriptor; 1],
    sample_rate: f32,
    /// The song position of the next frame, in beats, while it plays.
    beat: f64,
    bpm: f64,
    playing: bool,
    envelope: f32,
    armed: bool,
    stage: Stage,
    /// The triggered envelope's recovery.
    level: f32,
    gain: f32,
    split: [HighPass; CHANNELS],
    quiet: Quiet,
    scope: ScopeMeter,
    /// Frames since the sidechain last fired.
    since_hit: u64,
}

impl DuckEffect {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 1.0 {
            sample_rate
        } else {
            48_000.0
        };
        Self {
            params: std::array::from_fn(|index| DUCK_PARAMS[index].default),
            inputs: [ExternalInputDescriptor {
                id: SIDECHAIN,
                name: "Sidechain".into(),
                channels: 2,
            }],
            sample_rate,
            beat: 0.0,
            bpm: 120.0,
            playing: false,
            envelope: 0.0,
            armed: true,
            stage: Stage::Idle,
            level: 1.0,
            gain: 1.0,
            split: Default::default(),
            quiet: Quiet::default(),
            scope: empty_scope(),
            since_hit: u64::MAX,
        }
    }

    fn choice(&self, index: usize) -> usize {
        self.params[index].round().max(0.0) as usize
    }

    /// Writes `peak` in the slice a share `position` of the way across.
    fn watch(&mut self, position: f32, peak: f32) {
        let slice = ((position * SCOPE_SLICES as f32) as usize).min(SCOPE_SLICES - 1);
        let level = (peak.min(1.0) * 255.0).round() as u8;
        if usize::from(self.scope.head) == slice {
            self.scope.peaks[slice] = self.scope.peaks[slice].max(level);
        } else {
            // A slice entered again starts its measure over.
            self.scope.head = slice as u8;
            self.scope.peaks[slice] = level;
        }
    }

    /// Places this frame's input along the plot: on the synced cycle, or
    /// along the envelope a hit started.
    fn watch_frame(&mut self, by_signal: bool, beat: f64, peak: f32) {
        if by_signal {
            let span = (self.params[param::ATTACK]
                + self.params[param::HOLD]
                + self.params[param::RELEASE])
                * 0.001
                * self.sample_rate;
            if (self.since_hit as f64) < f64::from(span) {
                self.watch(self.since_hit as f32 / span, peak);
            }
            self.since_hit = self.since_hit.saturating_add(1);
        } else if self.playing {
            let cycle = RATE_BEATS[self.choice(param::RATE).min(RATE_BEATS.len() - 1)];
            self.watch((beat / cycle).rem_euclid(1.0) as f32, peak);
        }
    }

    /// Share of the way to its target the gain goes each frame.
    fn glide(&self) -> f32 {
        1.0 - (-1.0 / (GLIDE_SECONDS * self.sample_rate)).exp()
    }

    fn frames(&self, index: usize) -> f32 {
        (self.params[index] * 0.001 * self.sample_rate).max(1.0)
    }

    /// Moves the triggered envelope one frame on, with `peak` at the detector.
    fn triggered(&mut self, peak: f32, fall: f32) -> f32 {
        self.envelope = peak.max(self.envelope * fall);
        let threshold = 10f32.powf(self.params[param::THRESHOLD] / 20.0);
        let above = self.envelope >= threshold;
        if above && self.armed {
            self.armed = false;
            self.stage = Stage::Attack;
            self.since_hit = 0;
        } else if self.envelope < threshold * 10f32.powf(-REARM_DB / 20.0) {
            self.armed = true;
        }
        let hold = (self.params[param::HOLD] * 0.001 * self.sample_rate) as u32;
        match self.stage {
            Stage::Idle => self.level = 1.0,
            Stage::Attack => {
                self.level = (self.level - 1.0 / self.frames(param::ATTACK)).max(0.0);
                if self.level <= 0.0 {
                    self.stage = Stage::Hold(hold);
                }
            }
            Stage::Hold(left) => {
                self.level = 0.0;
                self.stage = if above {
                    Stage::Hold(hold)
                } else if left > 0 {
                    Stage::Hold(left - 1)
                } else {
                    Stage::Release(0.0)
                };
            }
            Stage::Release(progress) => {
                let progress = progress + 1.0 / self.frames(param::RELEASE);
                self.level = recovery(self.choice(param::CURVE), progress);
                self.stage = if progress >= 1.0 {
                    Stage::Idle
                } else {
                    Stage::Release(progress)
                };
            }
        }
        self.level
    }

    /// Follows the song over `frames` of rest and leaves the gain where the
    /// last of them would.
    fn rest(&mut self, frames: usize) {
        self.scope = empty_scope();
        self.since_hit = u64::MAX;
        self.split = Default::default();
        self.envelope = 0.0;
        self.armed = true;
        self.stage = Stage::Idle;
        self.level = 1.0;
        // The last frames are walked, so the glide arrives where it would.
        let walked = frames.min(WALKED_FRAMES);
        let by_signal = self.choice(param::TRIGGER) == trigger::SIDECHAIN;
        if self.playing && !by_signal {
            self.beat += (frames - walked) as f64 * self.bpm / 60.0 / f64::from(self.sample_rate);
        }
        let amount = self.params[param::AMOUNT];
        let glide = self.glide();
        for _ in 0..walked {
            let level = if by_signal { 1.0 } else { self.synced() };
            let target = 1.0 - amount * (1.0 - level);
            self.gain += (target - self.gain) * glide;
        }
    }

    /// The synced envelope at the current song position, which it advances.
    fn synced(&mut self) -> f32 {
        if !self.playing {
            return 1.0;
        }
        let cycle = RATE_BEATS[self.choice(param::RATE).min(RATE_BEATS.len() - 1)];
        let phase = (self.beat / cycle).rem_euclid(1.0) as f32;
        self.beat += self.bpm / 60.0 / f64::from(self.sample_rate);
        cycle_recovery(
            self.choice(param::CURVE),
            phase,
            self.params[param::LENGTH],
            self.params[param::ATTACK] * 0.001,
            (cycle * 60.0 / self.bpm) as f32,
        )
    }
}

impl AudioEffect for DuckEffect {
    fn supports_level_meter(&self) -> bool {
        true
    }

    fn take_scope(&mut self) -> Option<ScopeMeter> {
        Some(self.scope)
    }

    fn external_inputs(&self) -> &[ExternalInputDescriptor] {
        &self.inputs
    }

    fn set_audio_context(&mut self, context: DeviceAudioContext) {
        if context.bpm.is_finite() && context.bpm > 0.0 {
            self.bpm = context.bpm;
        }
        self.playing = context.playing && context.sample_rate > 0;
        if self.playing {
            self.beat =
                context.musical_sample as f64 / f64::from(context.sample_rate) * self.bpm / 60.0;
        }
    }

    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate as u32)
    }

    fn effect_type(&self) -> EffectType {
        EffectType::Duck
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        DUCK_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = DUCK_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let value = value.clamp(descriptor.min, descriptor.max);
        let value = if DISCRETE.contains(&index) {
            value.round()
        } else {
            value
        };
        if index == param::TRIGGER && value != self.params[index] {
            self.stage = Stage::Idle;
            self.level = 1.0;
            self.armed = true;
        }
        if self.params[index] != value {
            self.quiet.wake();
        }
        self.params[index] = value;
        true
    }

    fn get_param(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    fn process(&mut self, buffer: &mut [f32], channels: usize) {
        self.process_with_inputs(buffer, channels, &[]);
    }

    fn process_with_inputs(
        &mut self,
        buffer: &mut [f32],
        channels: usize,
        inputs: &[ExternalInputBlock<'_>],
    ) {
        if channels == 0 {
            return;
        }
        // Without a sidechain the signal triggers itself.
        let sidechain = inputs
            .iter()
            .find(|input| input.id == SIDECHAIN && input.connected && input.channels > 0);
        let heard_nothing =
            Quiet::silence(buffer) && sidechain.is_none_or(|input| Quiet::silence(input.samples));
        if self
            .quiet
            .rests(heard_nothing, REST_SECONDS, self.sample_rate)
        {
            self.rest(buffer.len() / channels);
            return;
        }
        let fall = (-1.0 / (DETECTOR_SECONDS * self.sample_rate)).exp();
        let glide = self.glide();
        let split = (std::f32::consts::PI
            * (self.params[param::CROSSOVER] / self.sample_rate).min(0.45))
        .tan();
        let low_only = self.choice(param::BAND) == band::LOW;
        let by_signal = self.choice(param::TRIGGER) == trigger::SIDECHAIN;
        let amount = self.params[param::AMOUNT];
        let finite = |sample: f32| if sample.is_finite() { sample } else { 0.0 };
        for (index, frame) in buffer.chunks_exact_mut(channels).enumerate() {
            let beat = self.beat;
            let heard = frame
                .iter()
                .fold(0.0, |top: f32, s| top.max(finite(*s).abs()));
            let level = if by_signal {
                let peak = match sidechain {
                    Some(input) => input
                        .samples
                        .chunks_exact(input.channels)
                        .nth(index)
                        .map_or(0.0, |frame| {
                            frame
                                .iter()
                                .fold(0.0, |top: f32, s| top.max(finite(*s).abs()))
                        }),
                    None => frame
                        .iter()
                        .fold(0.0, |top: f32, s| top.max(finite(*s).abs())),
                };
                self.triggered(peak, fall)
            } else {
                self.synced()
            };
            self.watch_frame(by_signal, beat, heard);
            let target = 1.0 - amount * (1.0 - level);
            self.gain += (target - self.gain) * glide;
            for (channel, sample) in frame.iter_mut().enumerate() {
                let dry = finite(*sample);
                // The split runs even on the full band, so switching to the
                // low band does not start it from silence.
                let high = self
                    .split
                    .get_mut(channel)
                    .map_or(0.0, |filter| filter.highpass(dry, split));
                // Everything, or only what the high-pass would take away.
                let ducked = if low_only && channel < CHANNELS {
                    dry - high
                } else {
                    dry
                };
                // At unity this is the input itself, whatever the split.
                *sample = dry - ducked * (1.0 - self.gain);
            }
        }
        self.quiet.note(heard_nothing, buffer, channels);
    }

    fn reset(&mut self) {
        self.quiet.wake();
        self.scope = empty_scope();
        self.since_hit = u64::MAX;
        self.envelope = 0.0;
        self.armed = true;
        self.stage = Stage::Idle;
        self.level = 1.0;
        self.gain = 1.0;
        self.split = Default::default();
        self.beat = 0.0;
        self.playing = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    fn context(sample: u64, playing: bool) -> DeviceAudioContext {
        DeviceAudioContext {
            musical_sample: sample,
            continuous_sample: sample,
            sample_rate: 48_000,
            bpm: 120.0,
            playing,
        }
    }

    /// Two beats of a constant signal at 120 BPM, one channel.
    fn synced(fx: &mut DuckEffect) -> Vec<f32> {
        fx.set_audio_context(context(0, true));
        let mut buffer = vec![1.0; 48_000];
        fx.process(&mut buffer, 1);
        buffer
    }

    #[test]
    fn every_curve_rises_from_nothing_to_full() {
        for curve in 0..CURVE_NAMES.len() {
            assert_eq!(recovery(curve, 0.0), 0.0);
            assert!((recovery(curve, 1.0) - 1.0).abs() < 1e-6, "{curve}");
            for step in 1..=100 {
                let (a, b) = ((step - 1) as f32 / 100.0, step as f32 / 100.0);
                assert!(recovery(curve, b) >= recovery(curve, a), "{curve}");
            }
        }
    }

    #[test]
    fn synced_it_dips_on_every_beat_and_comes_back() {
        let mut fx = DuckEffect::new(RATE);
        fx.set_param(param::AMOUNT, 1.0);
        let output = synced(&mut fx);
        // A beat is 24000 frames: the floor follows the 3 ms attack.
        for beat in [0, 24_000] {
            assert!(output[beat + 200] < 0.02, "{}", output[beat + 200]);
            assert!(output[beat + 20_000] > 0.99);
        }
        // No step bigger than the attack's own slope.
        assert!(output.windows(2).all(|w| (w[1] - w[0]).abs() < 0.02));
    }

    #[test]
    fn synced_it_follows_the_song_position_and_rests_when_stopped() {
        let mut fx = DuckEffect::new(RATE);
        fx.set_param(param::AMOUNT, 1.0);
        fx.set_audio_context(context(12_000, true));
        let mut middle = vec![1.0; 64];
        fx.process(&mut middle, 1);
        let expected = cycle_recovery(0, 0.5, 0.75, 0.003, 0.5);
        assert!((middle[63] - expected).abs() < 0.05, "{}", middle[63]);

        fx.reset();
        fx.set_audio_context(context(0, false));
        let mut stopped = vec![0.5; 256];
        fx.process(&mut stopped, 1);
        assert!(stopped.iter().all(|s| (*s - 0.5).abs() < 1e-6));
    }

    #[test]
    fn a_sidechain_hit_ducks_then_releases() {
        let mut fx = DuckEffect::new(RATE);
        fx.set_param(param::TRIGGER, trigger::SIDECHAIN as f32);
        fx.set_param(param::AMOUNT, 1.0);
        let mut key = vec![0.0; 48_000 * 2];
        for sample in &mut key[9_600..10_560] {
            *sample = 0.8;
        }
        let mut buffer = vec![0.5; 48_000 * 2];
        fx.process_with_inputs(
            &mut buffer,
            2,
            &[ExternalInputBlock {
                id: SIDECHAIN,
                samples: &key,
                channels: 2,
                connected: true,
            }],
        );
        let left = |frame: usize| buffer[frame * 2];
        assert!((left(4_000) - 0.5).abs() < 1e-6, "before the hit");
        assert!(left(5_200) < 0.01, "{}", left(5_200));
        assert!((left(30_000) - 0.5).abs() < 0.001, "{}", left(30_000));
    }

    #[test]
    fn the_low_band_leaves_a_high_tone_nearly_alone() {
        let run = |hz: f32| {
            let mut fx = DuckEffect::new(RATE);
            fx.set_param(param::AMOUNT, 1.0);
            fx.set_param(param::BAND, band::LOW as f32);
            fx.set_param(param::CURVE, 5.0);
            fx.set_param(param::LENGTH, 1.0);
            fx.set_audio_context(context(0, true));
            let mut buffer: Vec<f32> = (0..12_000)
                .map(|i| (i as f32 * std::f32::consts::TAU * hz / RATE).sin())
                .collect();
            fx.process(&mut buffer, 1);
            buffer[6_000..].iter().fold(0.0_f32, |m, s| m.max(s.abs()))
        };
        assert!(run(40.0) < 0.15, "{}", run(40.0));
        assert!(run(5_000.0) > 0.95, "{}", run(5_000.0));
    }

    #[test]
    fn the_scope_lays_the_input_along_the_cycle() {
        let mut fx = DuckEffect::new(RATE);
        fx.set_audio_context(context(0, true));
        // A beat at 120 BPM, loud for its first quarter only.
        let mut buffer = vec![0.0; 24_000];
        buffer[..6_000].fill(0.5);
        buffer[100] = f32::NAN;
        fx.process(&mut buffer, 1);
        let scope = fx.take_scope().unwrap();
        assert_eq!(usize::from(scope.head), SCOPE_SLICES - 1);
        assert!(scope.peaks[..23].iter().all(|&peak| peak == 128));
        assert!(scope.peaks[25..].iter().all(|&peak| peak == 0));
    }

    #[test]
    fn the_scope_starts_with_each_hit_of_the_sidechain() {
        let mut fx = DuckEffect::new(RATE);
        fx.set_param(param::TRIGGER, trigger::SIDECHAIN as f32);
        let mut quiet = vec![0.01; 4_800];
        fx.process(&mut quiet, 1);
        assert_eq!(fx.take_scope().unwrap(), empty_scope(), "no hit yet");
        let mut hit = vec![0.8; 480];
        fx.process(&mut hit, 1);
        let scope = fx.take_scope().unwrap();
        assert!(scope.peaks[0] > 200, "{scope:?}");
        assert!(usize::from(scope.head) < 8);
    }

    #[test]
    fn nothing_but_finite_samples_leaves() {
        let mut fx = DuckEffect::new(RATE);
        fx.set_audio_context(context(0, true));
        let mut buffer = vec![f32::NAN, f32::INFINITY, 1.0, -1.0, 0.0, 0.0];
        fx.process(&mut buffer, 6);
        assert!(buffer.iter().all(|s| s.is_finite()));
    }
}
