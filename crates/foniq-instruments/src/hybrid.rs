//! Hybrid Synth: a modular polyphonic synthesizer in the manner of Bitwig's
//! Polymer. One oscillator module (Classic, Swarm, Pulsar, Sines or
//! Wavetable), each with a Shape and a Timbre, a sub and noise, then one
//! filter module (Ladder, SVF, Comb, Vowel or none) with its own envelope,
//! and an amplitude envelope that runs as an ADSR, an AD or an AR.

use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::effect::ParamDescriptor;
use foniq_core::midi::InstrumentKind;

pub use crate::hybrid_voice::{envelope_mode, filter, oscillator};
use crate::hybrid_voice::{Controls, EnvelopeTimes, Voice};
use crate::pitch_bend::PitchBend;
use crate::wavetables::{TableRef, Wavetable};
use crate::InstrumentMediaOwners;

/// The most voices a note can take.
pub const MAX_VOICES: usize = 16;

pub mod param {
    pub const OSCILLATOR: usize = 0;
    pub const SHAPE: usize = 1;
    pub const TIMBRE: usize = 2;
    pub const OCTAVE: usize = 3;
    pub const TUNE: usize = 4;
    pub const SUB: usize = 5;
    pub const NOISE: usize = 6;
    pub const FILTER: usize = 7;
    pub const CUTOFF: usize = 8;
    pub const RESONANCE: usize = 9;
    pub const CHARACTER: usize = 10;
    pub const KEY_TRACK: usize = 11;
    pub const FILTER_ENV: usize = 12;
    pub const F_ATTACK: usize = 13;
    pub const F_DECAY: usize = 14;
    pub const F_SUSTAIN: usize = 15;
    pub const F_RELEASE: usize = 16;
    pub const ENV_MODE: usize = 17;
    pub const ATTACK: usize = 18;
    pub const DECAY: usize = 19;
    pub const SUSTAIN: usize = 20;
    pub const RELEASE: usize = 21;
    pub const GLIDE: usize = 22;
    pub const VOICES: usize = 23;
    pub const VOICE_MODE: usize = 24;
    pub const VELOCITY: usize = 25;
    pub const VOLUME_DB: usize = 26;
    /// The wavetable: 0 lets Timbre choose among the first ones, then each
    /// factory table, then the one imported.
    pub const TABLE: usize = 27;
    pub const COUNT: usize = 28;
}

/// How notes take voices.
pub mod voice_mode {
    pub const POLY: usize = 0;
    /// One voice; every note starts its envelopes again.
    pub const MONO: usize = 1;
    /// One voice; a note played over a held one only moves the pitch.
    pub const LEGATO: usize = 2;
    pub const NAMES: [&str; 3] = ["Poly", "Mono", "Legato"];
}

/// The most octaves the filter envelope moves the cutoff, either way.
pub const FILTER_ENV_OCTAVES: f32 = 4.0;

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

pub static HYBRID_PARAMS: &[ParamDescriptor] = &[
    knob("Oscillator", 0.0, 4.0, 0.0, ""),
    knob("Shape", 0.0, 1.0, 0.67, ""),
    knob("Timbre", 0.0, 1.0, 0.0, ""),
    knob("Octave", -3.0, 3.0, 0.0, ""),
    knob("Tune", -12.0, 12.0, 0.0, "st"),
    knob("Sub", 0.0, 1.0, 0.0, ""),
    knob("Noise", 0.0, 1.0, 0.0, ""),
    knob("Filter", 0.0, 4.0, 0.0, ""),
    knob("Cutoff", 20.0, 20_000.0, 2_000.0, "Hz"),
    knob("Resonance", 0.0, 1.0, 0.2, ""),
    knob("Character", 0.0, 1.0, 0.2, ""),
    knob("Key Track", 0.0, 1.0, 0.5, ""),
    knob(
        "Filter Env",
        -FILTER_ENV_OCTAVES,
        FILTER_ENV_OCTAVES,
        1.2,
        "oct",
    ),
    knob("F Attack", 0.001, 10.0, 0.005, "s"),
    knob("F Decay", 0.005, 10.0, 0.4, "s"),
    knob("F Sustain", 0.0, 1.0, 0.3, ""),
    knob("F Release", 0.005, 10.0, 0.3, "s"),
    knob("Env Mode", 0.0, 2.0, 0.0, ""),
    knob("Attack", 0.001, 10.0, 0.005, "s"),
    knob("Decay", 0.005, 10.0, 0.3, "s"),
    knob("Sustain", 0.0, 1.0, 0.8, ""),
    knob("Release", 0.005, 10.0, 0.25, "s"),
    knob("Glide", 0.0, 2.0, 0.0, "s"),
    knob("Voices", 1.0, MAX_VOICES as f32, 8.0, ""),
    knob("Voice Mode", 0.0, 2.0, 0.0, ""),
    knob("Velocity", 0.0, 1.0, 0.7, ""),
    knob("Volume", -60.0, 6.0, -8.0, "dB"),
    knob("Table", 0.0, IMPORTED_TABLE as f32, 0.0, ""),
];

/// `param::TABLE` when it names the imported wavetable.
pub const IMPORTED_TABLE: usize = crate::wavetables::table::COUNT + 1;

/// The wavetable `choice` (`param::TABLE`) and `timbre` ask for. `imported`
/// holds the samples of the user's table; without them the first stands in.
pub fn table_of(choice: f32, timbre: f32, imported: Option<&[f32]>) -> TableRef<'_> {
    let tables = crate::wavetables::tables();
    let choice = choice.round().max(0.0) as usize;
    if choice == IMPORTED_TABLE {
        return imported
            .and_then(TableRef::new)
            .unwrap_or_else(|| tables[0].view());
    }
    let index = match choice.checked_sub(1) {
        Some(index) => index,
        None => {
            let last = crate::wavetables::table::CLASSIC - 1;
            (timbre.clamp(0.0, 1.0) * last as f32).round() as usize
        }
    };
    tables[index.min(tables.len() - 1)].view()
}

/// The samples an instrument plays `audio` from, as a wavetable file is
/// read. `None` when it makes no table. Not for the audio thread.
pub fn table_audio(audio: &DecodedAudio) -> Option<DecodedAudio> {
    let table = Wavetable::from_cycles(audio.channels.first()?)?;
    Some(DecodedAudio {
        // The empty second channel marks a prepared table: a file of 256
        // frames is exactly as long.
        channels: vec![table.samples().to_vec(), Vec::new()],
        sample_rate: audio.sample_rate,
    })
}

/// Whether `audio` is what `table_audio` makes, rather than a file's.
pub fn is_table_audio(audio: &DecodedAudio) -> bool {
    matches!(audio.channels.as_slice(), [table, mark]
        if mark.is_empty() && TableRef::new(table).is_some())
}

fn samples_of(audio: &Option<Arc<DecodedAudio>>) -> Option<&[f32]> {
    audio.as_ref()?.channels.first().map(Vec::as_slice)
}

/// The parameters held to whole numbers.
pub fn is_whole(index: usize) -> bool {
    matches!(
        index,
        param::OSCILLATOR
            | param::OCTAVE
            | param::FILTER
            | param::ENV_MODE
            | param::VOICES
            | param::VOICE_MODE
            | param::TABLE
    )
}

/// How fast the volume follows an edit.
const SMOOTHING_SECONDS: f32 = 0.005;
/// Levels the voices down so a default chord stays clear of clipping.
const OUTPUT_GAIN: f32 = 0.5;

fn value(params: &[f32], index: usize) -> f32 {
    params
        .get(index)
        .copied()
        .filter(|value| value.is_finite())
        .unwrap_or(HYBRID_PARAMS[index].default)
}

/// One cycle of the oscillator `params` choose at `phase` (0 to 1), for
/// drawing: a low note, so nothing is left out for Nyquist.
pub fn oscillator_preview(params: &[f32], phase: f32) -> f32 {
    use crate::hybrid_voice::{classic, pulsar, sines};
    let shape = value(params, param::SHAPE);
    let timbre = value(params, param::TIMBRE);
    let phase = phase.rem_euclid(1.0);
    let dt = 1.0 / 2048.0;
    match value(params, param::OSCILLATOR).round() as usize {
        // The centre saw; the display draws the detuned ones around it.
        oscillator::SWARM => 2.0 * phase - 1.0,
        oscillator::PULSAR => pulsar(phase, dt, shape, timbre),
        oscillator::SINES => sines(phase, dt, shape, timbre),
        // An imported table is drawn from its own samples by the display.
        oscillator::WAVETABLE => {
            table_of(value(params, param::TABLE), timbre, None).read(shape, phase, 0)
        }
        _ => classic(phase, dt, shape, timbre),
    }
}

/// The Swarm's saws as multiples of the note, for a Shape: the same
/// spread the voices play.
pub fn swarm_ratios(shape: f32) -> [f32; crate::hybrid_voice::SWARM] {
    let spread = 0.7 * shape.clamp(0.0, 1.0).powi(2);
    crate::hybrid_voice::SWARM_PLACES.map(|place| (place * spread / 12.0).exp2())
}

/// The filter's gain in dB at `hz` for `params`, before key tracking and
/// the envelope, for drawing.
pub fn filter_response(params: &[f32], hz: f32, sample_rate: f32) -> f32 {
    use std::f32::consts::TAU;
    let cutoff = value(params, param::CUTOFF).clamp(20.0, sample_rate * 0.45);
    let resonance = value(params, param::RESONANCE).clamp(0.0, 1.0);
    let character = value(params, param::CHARACTER).clamp(0.0, 1.0);
    let hz = hz.clamp(1.0, sample_rate * 0.5);
    let db = |magnitude: f32| 20.0 * magnitude.max(1e-6).log10();
    // A two-pole section's low, band and high magnitudes at hz.
    let two_pole = |centre: f32, q: f32| {
        let x = hz / centre;
        let denominator = ((1.0 - x * x).powi(2) + (x / q).powi(2)).sqrt();
        (
            1.0 / denominator,
            (x / q) / denominator,
            x * x / denominator,
        )
    };
    match value(params, param::FILTER).round() as usize {
        filter::LADDER => {
            // Four one-pole stages in a loop of gain k.
            let k = 3.9 * resonance;
            let (re, im) = (1.0f32, hz / cutoff);
            // (1 + jx)^4 + k.
            let (mut pr, mut pi) = (1.0f32, 0.0f32);
            for _ in 0..4 {
                (pr, pi) = (pr * re - pi * im, pr * im + pi * re);
            }
            let magnitude = (1.0 + 0.5 * k) / ((pr + k).powi(2) + pi * pi).sqrt();
            db(magnitude)
        }
        filter::SVF => {
            let q = 0.5 + 19.5 * resonance * resonance;
            let (low, band, high) = two_pole(cutoff, q);
            let morph = character * 2.0;
            let magnitude = if morph <= 1.0 {
                low + morph * (band - low)
            } else {
                band + (morph - 1.0) * (high - band)
            };
            db(magnitude)
        }
        filter::COMB => {
            let feedback = 0.97 * resonance;
            let damping = 0.9 * character;
            let w = TAU * hz / sample_rate;
            let delay = sample_rate / cutoff.max(crate::hybrid_voice::COMB_LOWEST_HZ);
            // The damping's one-pole low-pass in the loop.
            let a = 1.0 - damping;
            let (lr, li) = {
                let (cr, ci) = (1.0 - damping * w.cos(), damping * w.sin());
                let norm = cr * cr + ci * ci;
                (a * cr / norm, -a * ci / norm)
            };
            let phase = w * delay;
            let (zr, zi) = (phase.cos(), -phase.sin());
            let (fr, fi) = (
                feedback * (lr * zr - li * zi),
                feedback * (lr * zi + li * zr),
            );
            let magnitude = (1.0 - 0.6 * feedback) / ((1.0 - fr).powi(2) + fi * fi).sqrt();
            db(magnitude)
        }
        filter::VOWEL => {
            let formants = crate::hybrid_voice::vowel_formants(character, cutoff, sample_rate);
            let q = 4.0 + 16.0 * resonance;
            let mut magnitude = 0.0;
            for (index, centre) in formants.iter().enumerate() {
                magnitude += two_pole(*centre, q).1 * crate::hybrid_voice::VOWEL_GAINS[index];
            }
            db(magnitude)
        }
        _ => 0.0,
    }
}

pub struct HybridSynth {
    voices: Vec<Voice>,
    sample_rate: f32,
    params: [f32; param::COUNT],
    controls: Controls,
    volume: f32,
    gain: f32,
    smoothing: f32,
    /// Resonance and Character as heard, gliding to their knobs.
    tone: [f32; 2],
    started: bool,
    age: u64,
    bend: PitchBend,
    /// The last note played, where a polyphonic glide starts from.
    last: Option<u8>,
    /// The keys held in Mono and Legato, oldest first, and how many.
    held: [u8; MAX_VOICES],
    held_count: usize,
    /// The velocity of the note the single voice plays.
    mono_velocity: u8,
    /// The imported wavetable, every level of it, and its name.
    imported: Option<Arc<DecodedAudio>>,
    imported_name: Option<String>,
}

impl HybridSynth {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        // Built here, off the audio thread, before any note reads them.
        let _ = crate::wavetables::tables();
        let params: [f32; param::COUNT] = std::array::from_fn(|index| HYBRID_PARAMS[index].default);
        let mut synth = Self {
            voices: (0..MAX_VOICES).map(|_| Voice::new(sample_rate)).collect(),
            sample_rate,
            volume: params[param::VOLUME_DB],
            gain: 10f32.powf(params[param::VOLUME_DB] / 20.0),
            controls: Self::controls_for(&params, sample_rate),
            params,
            smoothing: 1.0 - (-1.0 / (SMOOTHING_SECONDS * sample_rate)).exp(),
            tone: [params[param::RESONANCE], params[param::CHARACTER]],
            started: false,
            age: 0,
            bend: PitchBend::new(sample_rate),
            last: None,
            held: [0; MAX_VOICES],
            held_count: 0,
            mono_velocity: 100,
            imported: None,
            imported_name: None,
        };
        synth.refresh();
        synth
    }

    fn controls_for(params: &[f32; param::COUNT], sample_rate: f32) -> Controls {
        let glide = params[param::GLIDE];
        Controls {
            sample_rate,
            oscillator: params[param::OSCILLATOR] as usize,
            shape: params[param::SHAPE],
            timbre: params[param::TIMBRE],
            transpose: 12.0 * params[param::OCTAVE] + params[param::TUNE],
            sub: params[param::SUB],
            noise: params[param::NOISE] * 0.6,
            filter: params[param::FILTER] as usize,
            cutoff: params[param::CUTOFF],
            resonance: params[param::RESONANCE],
            character: params[param::CHARACTER],
            key_track: params[param::KEY_TRACK],
            filter_env: params[param::FILTER_ENV],
            velocity: params[param::VELOCITY],
            // Gliding three time constants in `glide` seconds.
            glide_coefficient: if glide > 0.0 {
                1.0 - (-3.0 / (glide * sample_rate)).exp()
            } else {
                1.0
            },
            amp_times: EnvelopeTimes::new(
                params[param::ENV_MODE] as usize,
                [
                    params[param::ATTACK],
                    params[param::DECAY],
                    params[param::SUSTAIN],
                    params[param::RELEASE],
                ],
                sample_rate,
            ),
            filter_times: EnvelopeTimes::new(
                envelope_mode::ADSR,
                [
                    params[param::F_ATTACK],
                    params[param::F_DECAY],
                    params[param::F_SUSTAIN],
                    params[param::F_RELEASE],
                ],
                sample_rate,
            ),
        }
    }

    fn refresh(&mut self) {
        self.controls = Self::controls_for(&self.params, self.sample_rate);
    }

    pub fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = HYBRID_PARAMS.get(index) else {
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
        if index == param::VOICE_MODE && value != self.params[index] {
            // Moving between one voice and many lets every key go.
            self.held_count = 0;
            for voice in &mut self.voices {
                voice.release(&self.controls);
            }
        }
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

    fn mode(&self) -> usize {
        self.params[param::VOICE_MODE] as usize
    }

    fn gliding(&self) -> bool {
        self.params[param::GLIDE] > 0.0
    }

    pub fn note_on(&mut self, pitch: u8, velocity: u8) {
        if velocity == 0 {
            self.note_off(pitch);
            return;
        }
        let pitch = pitch.min(127);
        self.age += 1;
        // Nothing sounds to be stepped: take the knobs as they stand.
        if !self.voices.iter().any(Voice::active) {
            self.tone = [self.controls.resonance, self.controls.character];
        }
        if self.mode() == voice_mode::POLY {
            let count = (self.params[param::VOICES] as usize).clamp(1, MAX_VOICES);
            let index = crate::poly::choose(&self.voices[..count], pitch);
            let sounding = self.voices.iter().any(Voice::active);
            let from = self
                .last
                .filter(|_| self.gliding() && sounding)
                .map(f32::from);
            self.voices[index].start(pitch, velocity, self.age, from, true);
        } else {
            self.hold(pitch);
            self.mono_velocity = velocity;
            let voice = &self.voices[0];
            let playing = voice.active() && !voice.released();
            let from = (self.gliding() && voice.active()).then(|| voice.sounding());
            let retrigger = self.mode() == voice_mode::MONO || !playing;
            self.voices[0].start(pitch, velocity, self.age, from, retrigger);
        }
        self.last = Some(pitch);
    }

    fn hold(&mut self, pitch: u8) {
        self.let_go(pitch);
        if self.held_count == MAX_VOICES {
            self.held.copy_within(1.., 0);
            self.held_count -= 1;
        }
        self.held[self.held_count] = pitch;
        self.held_count += 1;
    }

    fn let_go(&mut self, pitch: u8) {
        if let Some(at) = self.held[..self.held_count]
            .iter()
            .position(|&key| key == pitch)
        {
            self.held.copy_within(at + 1..self.held_count, at);
            self.held_count -= 1;
        }
    }

    pub fn note_off(&mut self, pitch: u8) {
        if self.mode() == voice_mode::POLY {
            for voice in &mut self.voices {
                if voice.active() && !voice.released() && voice.pitch == pitch {
                    voice.release(&self.controls);
                }
            }
            return;
        }
        self.let_go(pitch);
        if self.voices[0].pitch != pitch || self.voices[0].released() {
            return;
        }
        match self.held_count.checked_sub(1).map(|top| self.held[top]) {
            // Back to the key still held, without starting the envelopes.
            Some(previous) => {
                let from = self.gliding().then(|| self.voices[0].sounding());
                self.voices[0].start(previous, self.mono_velocity, self.age, from, false);
            }
            None => self.voices[0].release(&self.controls),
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
        let mut controls = self.controls;
        controls.transpose += self.bend.tick();
        let targets = [controls.resonance, controls.character];
        for (now, target) in self.tone.iter_mut().zip(targets) {
            *now += (target - *now) * self.smoothing;
        }
        [controls.resonance, controls.character] = self.tone;
        let table = table_of(
            self.params[param::TABLE],
            controls.timbre,
            samples_of(&self.imported),
        );
        let mut sum = [0.0f32; 2];
        for voice in self.voices.iter_mut().filter(|voice| voice.active()) {
            let [left, right] = voice.generate(&controls, table);
            sum[0] += left;
            sum[1] += right;
        }
        let gain = self.gain * OUTPUT_GAIN;
        [sum[0] * gain, sum[1] * gain]
    }

    fn rest(&mut self) {
        if self.started {
            self.volume = self.params[param::VOLUME_DB];
            self.gain = 10f32.powf(self.volume / 20.0);
        }
        self.bend.snap();
        self.tone = [self.controls.resonance, self.controls.character];
    }

    pub fn render(&mut self, buffer: &mut [f32], channels: usize) {
        if !self.voices.iter().any(Voice::active) {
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
        self.held_count = 0;
        self.last = None;
        self.volume = self.params[param::VOLUME_DB];
        self.gain = 10f32.powf(self.volume / 20.0);
    }
}

impl crate::Instrument for HybridSynth {
    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate as u32)
    }

    fn instrument_kind(&self) -> InstrumentKind {
        InstrumentKind::HybridSynth
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        HYBRID_PARAMS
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

    fn load_sample(&mut self, sample: Arc<DecodedAudio>, name: String) -> InstrumentMediaOwners {
        // Only a prepared table plays; anything else goes back unused.
        if !is_table_audio(&sample) {
            return InstrumentMediaOwners::incoming(sample, name);
        }
        InstrumentMediaOwners {
            sample: self.imported.replace(sample),
            name: self.imported_name.replace(name),
        }
    }

    fn set_modulation(&mut self, amount: f32) {
        self.bend.set_modulation(amount);
    }

    fn set_pitch_bend(&mut self, semitones: f32) {
        self.bend.set(semitones);
        if !self.voices.iter().any(Voice::active) {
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
#[path = "hybrid_tests.rs"]
mod tests;
