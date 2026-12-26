//! The Granular Synth: a cloud of short grains cut from a looping source,
//! in the manner of the granular pads of hardware and software samplers.
//! Position says where in the source the grains are cut, Scan moves that
//! place along as a note is held and Spray scatters it; Size, Density and the
//! window shape the grains; every grain plays the note's pitch, with a little
//! wander and a place in the stereo field of its own. A filter with its own
//! envelope and an amplitude envelope close the voice.
//!
//! Granular synthesis after Curtis Roads, "Microsound" (MIT Press, 2001), and
//! Iannis Xenakis's "Formalized Music" (1971).

use foniq_core::effect::ParamDescriptor;
use foniq_core::midi::InstrumentKind;

use crate::envelope::Times;
pub use crate::granular_source::{source, Source, LENGTH, OVERVIEW};
pub use crate::granular_voice::{filter_type, window, SCAN_RATE, SPRAY_RANGE};
use crate::granular_voice::{Controls, Voice, WINDOW_POINTS};
use crate::pitch_bend::PitchBend;
use crate::sampler_slices::{Playheads, MAX_PLAYHEADS};

/// The most voices a note can take.
pub const MAX_VOICES: usize = 8;
/// The most octaves the filter envelope moves the cutoff, either way.
pub const FILTER_ENV_OCTAVES: f32 = 4.0;
/// How far each grain's pitch may wander at full Jitter, in cents.
pub const MAX_JITTER_CENTS: f32 = 600.0;

pub mod param {
    pub const SOURCE: usize = 0;
    pub const POSITION: usize = 1;
    pub const SCAN: usize = 2;
    pub const SPRAY: usize = 3;
    pub const REVERSE: usize = 4;
    pub const SIZE: usize = 5;
    pub const DENSITY: usize = 6;
    /// Where in the grain its window peaks.
    pub const SKEW: usize = 7;
    /// How wide the window's top is held.
    pub const WINDOW: usize = 8;
    pub const JITTER: usize = 9;
    pub const SPREAD: usize = 10;
    pub const OCTAVE: usize = 11;
    pub const TUNE: usize = 12;
    pub const FILTER_TYPE: usize = 13;
    pub const CUTOFF: usize = 14;
    pub const RESONANCE: usize = 15;
    pub const FILTER_ENV: usize = 16;
    pub const F_ATTACK: usize = 17;
    pub const F_DECAY: usize = 18;
    pub const F_SUSTAIN: usize = 19;
    pub const F_RELEASE: usize = 20;
    pub const ATTACK: usize = 21;
    pub const DECAY: usize = 22;
    pub const SUSTAIN: usize = 23;
    pub const RELEASE: usize = 24;
    pub const VOICES: usize = 25;
    pub const VELOCITY: usize = 26;
    pub const VOLUME_DB: usize = 27;
    pub const COUNT: usize = 28;
}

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

pub static GRANULAR_PARAMS: &[ParamDescriptor] = &[
    knob("Source", 0.0, (source::COUNT - 1) as f32, 0.0, ""),
    knob("Position", 0.0, 1.0, 0.3, ""),
    knob("Scan", -1.0, 1.0, 0.0, ""),
    knob("Spray", 0.0, 1.0, 0.15, ""),
    knob("Reverse", 0.0, 1.0, 0.0, ""),
    knob("Size", 5.0, 500.0, 120.0, "ms"),
    knob("Density", 1.0, 200.0, 40.0, "/s"),
    knob("Skew", 0.0, 1.0, 0.5, ""),
    knob("Window", 0.0, 1.0, 0.0, ""),
    knob("Jitter", 0.0, MAX_JITTER_CENTS, 6.0, "ct"),
    knob("Spread", 0.0, 1.0, 0.6, ""),
    knob("Octave", -3.0, 3.0, 0.0, ""),
    knob("Tune", -12.0, 12.0, 0.0, "st"),
    knob("Filter", 0.0, 3.0, 0.0, ""),
    knob("Cutoff", 20.0, 20_000.0, 6_000.0, "Hz"),
    knob("Resonance", 0.0, 1.0, 0.15, ""),
    knob(
        "Filter Env",
        -FILTER_ENV_OCTAVES,
        FILTER_ENV_OCTAVES,
        0.0,
        "oct",
    ),
    knob("F Attack", 0.001, 10.0, 0.4, "s"),
    knob("F Decay", 0.005, 10.0, 1.0, "s"),
    knob("F Sustain", 0.0, 1.0, 0.6, ""),
    knob("F Release", 0.005, 10.0, 0.8, "s"),
    knob("Attack", 0.001, 10.0, 0.35, "s"),
    knob("Decay", 0.005, 10.0, 0.8, "s"),
    knob("Sustain", 0.0, 1.0, 0.85, ""),
    knob("Release", 0.005, 10.0, 0.9, "s"),
    knob("Voices", 1.0, MAX_VOICES as f32, MAX_VOICES as f32, ""),
    knob("Velocity", 0.0, 1.0, 0.5, ""),
    knob("Volume", -60.0, 6.0, -10.0, "dB"),
];

/// The parameters held to whole numbers.
pub fn is_whole(index: usize) -> bool {
    matches!(
        index,
        param::SOURCE | param::OCTAVE | param::FILTER_TYPE | param::VOICES
    )
}

/// How fast the volume follows an edit.
const SMOOTHING_SECONDS: f32 = 0.005;

fn value(params: &[f32], index: usize) -> f32 {
    params
        .get(index)
        .copied()
        .filter(|value| value.is_finite())
        .unwrap_or(GRANULAR_PARAMS[index].default)
}

/// The filter's Q for Resonance 0 to 1, from Butterworth to ringing.
pub fn resonance_q(resonance: f32) -> f32 {
    std::f32::consts::FRAC_1_SQRT_2 * 14f32.powf(resonance.clamp(0.0, 1.0))
}

/// The filter's gain in dB at `hz` for `params`, before the envelope, for
/// drawing: the magnitude of the state-variable filter the voices run.
pub fn filter_response(params: &[f32], hz: f32, sample_rate: f32) -> f32 {
    let mode = value(params, param::FILTER_TYPE).round() as usize;
    if mode == filter_type::OFF {
        return 0.0;
    }
    let cutoff = value(params, param::CUTOFF).clamp(20.0, sample_rate * 0.45);
    let q = resonance_q(value(params, param::RESONANCE));
    let x = hz.clamp(1.0, sample_rate * 0.5) / cutoff;
    let denominator = ((1.0 - x * x).powi(2) + (x / q).powi(2)).sqrt();
    let magnitude = match mode {
        filter_type::BAND => (x / q) / denominator,
        filter_type::HIGH => x * x / denominator,
        _ => 1.0 / denominator,
    };
    20.0 * magnitude.max(1e-6).log10()
}

/// How many grains sound at once on average for a Size in milliseconds and a
/// Density in grains a second.
pub fn overlap(size_ms: f32, density: f32) -> f32 {
    size_ms * 0.001 * density
}

/// A source's overview for drawing, or the first's for a number out of range.
pub fn source_overview(source: usize) -> &'static [(f32, f32)] {
    let sources = crate::granular_source::sources();
    sources[source.min(sources.len() - 1)].overview()
}

pub struct GranularSynth {
    voices: Vec<Voice>,
    sample_rate: f32,
    params: [f32; param::COUNT],
    controls: Controls,
    volume: f32,
    gain: f32,
    smoothing: f32,
    started: bool,
    age: u64,
    bend: PitchBend,
}

impl GranularSynth {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        // Built here, off the audio thread, before any note reads them.
        let _ = crate::granular_source::sources();
        let params: [f32; param::COUNT] =
            std::array::from_fn(|index| GRANULAR_PARAMS[index].default);
        Self {
            voices: (0..MAX_VOICES).map(|_| Voice::new(sample_rate)).collect(),
            sample_rate,
            volume: params[param::VOLUME_DB],
            gain: 10f32.powf(params[param::VOLUME_DB] / 20.0),
            controls: Self::controls_for(&params, sample_rate),
            params,
            smoothing: 1.0 - (-1.0 / (SMOOTHING_SECONDS * sample_rate)).exp(),
            started: false,
            age: 0,
            bend: PitchBend::new(sample_rate),
        }
    }

    fn controls_for(params: &[f32; param::COUNT], sample_rate: f32) -> Controls {
        let size = params[param::SIZE] * 0.001 * sample_rate;
        let interval = sample_rate / params[param::DENSITY].max(1.0);
        let skew = params[param::SKEW];
        let flat = params[param::WINDOW];
        let mut table = [0.0f32; WINDOW_POINTS];
        for (index, entry) in table.iter_mut().enumerate() {
            *entry = window(skew, flat, index as f32 / (WINDOW_POINTS - 1) as f32);
        }
        // The window's area, as a share of the grain, sets how much each
        // grain weighs; grains of random phase add in power.
        let area = table.iter().map(|w| w * w).sum::<f32>() / WINDOW_POINTS as f32;
        let concurrent = (size / interval).max(1.0) * area.max(0.05);
        Controls {
            sample_rate,
            source: params[param::SOURCE] as usize,
            position: params[param::POSITION],
            scan: params[param::SCAN],
            spray: params[param::SPRAY],
            reverse: params[param::REVERSE],
            length: size,
            interval,
            window: table,
            jitter: params[param::JITTER] / 100.0,
            spread: params[param::SPREAD],
            transpose: 12.0 * params[param::OCTAVE] + params[param::TUNE],
            filter: params[param::FILTER_TYPE] as usize,
            cutoff: params[param::CUTOFF],
            resonance: params[param::RESONANCE],
            filter_env: params[param::FILTER_ENV],
            velocity: params[param::VELOCITY],
            grain_gain: 1.0 / concurrent.sqrt(),
            amp_times: Times::new(
                params[param::ATTACK],
                params[param::DECAY],
                params[param::SUSTAIN],
                params[param::RELEASE],
                sample_rate,
            ),
            filter_times: Times::new(
                params[param::F_ATTACK],
                params[param::F_DECAY],
                params[param::F_SUSTAIN],
                params[param::F_RELEASE],
                sample_rate,
            ),
        }
    }

    fn refresh(&mut self) {
        self.controls = Self::controls_for(&self.params, self.sample_rate);
    }

    pub fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = GRANULAR_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let value = if is_whole(index) {
            value.round()
        } else {
            value
        }
        .clamp(descriptor.min, descriptor.max);
        self.params[index] = value;
        self.refresh();
        if index == param::VOLUME_DB && !self.started {
            self.volume = value;
            self.gain = 10f32.powf(value / 20.0);
        }
        true
    }

    pub fn get_param(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    pub fn note_on(&mut self, pitch: u8, velocity: u8) {
        if velocity == 0 {
            self.note_off(pitch);
            return;
        }
        let pitch = pitch.min(127);
        self.age += 1;
        let count = (self.params[param::VOICES] as usize).clamp(1, MAX_VOICES);
        let index = crate::poly::choose(&self.voices[..count], pitch);
        self.voices[index].start(pitch, velocity, self.age);
    }

    pub fn note_off(&mut self, pitch: u8) {
        for voice in &mut self.voices {
            if voice.active() && !voice.released() && voice.pitch() == pitch {
                voice.release();
            }
        }
    }

    fn sample(&mut self) -> [f32; 2] {
        self.started = true;
        let target = self.params[param::VOLUME_DB];
        if self.volume != target {
            self.volume += (target - self.volume) * self.smoothing;
            if (target - self.volume).abs() < 1e-4 {
                self.volume = target;
            }
            self.gain = 10f32.powf(self.volume / 20.0);
        }
        let bend = (self.bend.tick() / 12.0).exp2();
        let mut sum = [0.0f32; 2];
        for voice in self.voices.iter_mut().filter(|voice| voice.active()) {
            let [left, right] = voice.generate(&self.controls, bend);
            sum[0] += left;
            sum[1] += right;
        }
        [sum[0] * self.gain, sum[1] * self.gain]
    }

    fn rest(&mut self) {
        if self.started {
            self.volume = self.params[param::VOLUME_DB];
            self.gain = 10f32.powf(self.volume / 20.0);
        }
        self.bend.snap();
    }

    fn any_active(&self) -> bool {
        self.voices.iter().any(Voice::active)
    }

    pub fn render(&mut self, buffer: &mut [f32], channels: usize) {
        if !self.any_active() {
            self.rest();
            return;
        }
        for frame in buffer.chunks_exact_mut(channels.max(1)) {
            let [left, right] = self.sample();
            match frame {
                [mono] => *mono += 0.5 * (left + right),
                [first, second, rest @ ..] => {
                    *first += left;
                    *second += right;
                    for channel in rest {
                        *channel += 0.5 * (left + right);
                    }
                }
                [] => {}
            }
        }
    }

    pub fn reset(&mut self) {
        for voice in &mut self.voices {
            voice.clear();
        }
        // The notes' random choices start over too, so a restart sounds as the
        // first start does.
        self.age = 0;
        self.volume = self.params[param::VOLUME_DB];
        self.gain = 10f32.powf(self.volume / 20.0);
    }
}

impl crate::Instrument for GranularSynth {
    /// The grains sounding now; the ones past the display's room are left
    /// out, shared between the voices.
    fn playheads(&self) -> Option<Playheads> {
        let mut heads = Playheads::default();
        let sounding = self.voices.iter().filter(|voice| voice.active()).count();
        let each = MAX_PLAYHEADS / sounding.max(1);
        for voice in self.voices.iter().filter(|voice| voice.active()) {
            let mut room = each;
            voice.heads(&self.controls, |at, level| {
                if room > 0 {
                    room -= 1;
                    heads.push(at, level);
                }
            });
        }
        Some(heads)
    }

    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate as u32)
    }

    fn instrument_kind(&self) -> InstrumentKind {
        InstrumentKind::GranularSynth
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        GRANULAR_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        self.set_param(index, value)
    }

    fn get_param(&self, index: usize) -> f32 {
        self.get_param(index)
    }

    fn note_on(&mut self, pitch: u8, velocity: u8) {
        self.note_on(pitch, velocity);
    }

    fn note_off(&mut self, pitch: u8) {
        self.note_off(pitch);
    }

    fn set_modulation(&mut self, amount: f32) {
        self.bend.set_modulation(amount);
    }

    fn set_pitch_bend(&mut self, semitones: f32) {
        self.bend.set(semitones);
        if !self.any_active() {
            self.bend.snap();
        }
    }

    fn render(&mut self, buffer: &mut [f32], channels: usize) {
        self.render(buffer, channels);
    }

    fn reset(&mut self) {
        self.reset();
    }
}

#[cfg(test)]
#[path = "granular_tests.rs"]
mod tests;
