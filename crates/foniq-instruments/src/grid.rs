//! Grid: an instrument the user wires out of modules (see
//! [`foniq_core::grid`]), each voice running the whole patch, as Bitwig's
//! Poly Grid. Around the patch the device has its own pitch, glide and
//! pitch envelope; an LFO is a module of the patch.

use foniq_core::effect::ParamDescriptor;
use foniq_core::grid::{split_amount_param, split_module_param, GridPatch};
use foniq_core::grid_voice::{GridInput, GridProgram, GridVoice};
use foniq_core::midi::InstrumentKind;

use crate::pitch_bend::PitchBend;
use crate::velocity::Velocity;
use crate::Instrument;

pub const VOICES: usize = 8;
/// Time a voice takes to come in and to leave, so neither clicks.
const FADE_SECONDS: f32 = 0.004;
/// How long a released voice must stay this quiet before its echoes are over:
/// longer than the longest Delay, between whose repeats it is silent.
const TAIL_QUIET_SECONDS: f32 = 1.05;
const TAIL_FLOOR: f32 = 1.0e-4;
/// A tail kept going by full feedback is cut here.
const TAIL_MOST_SECONDS: f32 = 20.0;
/// Headroom for the voices added together.
const VOICE_LEVEL: f32 = 0.5;

pub mod param {
    pub const VOLUME: usize = 0;
    /// Transposition in semitones.
    pub const PITCH: usize = 1;
    /// Fine tuning in cents.
    pub const FINE: usize = 2;
    /// Time to slide from the last note played.
    pub const GLIDE: usize = 3;
    /// How much a soft key plays softer.
    pub const VELOCITY: usize = 4;
    /// Where a note starts, in semitones from its key.
    pub const ENV_PITCH: usize = 5;
    pub const ENV_DECAY: usize = 6;
    pub const COUNT: usize = 7;
}

const fn control(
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

/// The defaults leave a patch as it sounds on its own, so a project saved
/// with the volume alone plays unchanged.
pub static GRID_SYNTH_PARAMS: &[ParamDescriptor] = &[
    control("Volume", 0.0, 2.0, 1.0, ""),
    control("Pitch", -36.0, 36.0, 0.0, "st"),
    control("Fine", -100.0, 100.0, 0.0, "ct"),
    control("Glide", 0.0, 2_000.0, 0.0, "ms"),
    control("Velocity", 0.0, 1.0, 1.0, ""),
    control("Env Pitch", -48.0, 48.0, 0.0, "st"),
    control("Env Decay", 1.0, 2_000.0, 80.0, "ms"),
];

struct Voice {
    voice: GridVoice,
    pitch: u8,
    velocity: Velocity,
    gate: bool,
    active: bool,
    fade: f32,
    /// When it started, to steal the oldest.
    age: u64,
    /// Semitones left to glide to the key, and covered each frame.
    glide: f32,
    glide_step: f32,
    /// The pitch envelope, 1 at the note's start.
    envelope: f32,
    /// Frames since the envelopes were done, and how many in a row of them
    /// were quiet.
    tail: u32,
    quiet: u32,
}

pub struct GridSynth {
    program: GridProgram,
    voices: Vec<Voice>,
    params: [f32; param::COUNT],
    sample_rate: f32,
    /// The key played last, which a glide starts from.
    last_key: Option<u8>,
    bend: PitchBend,
    fade_step: f32,
    started: u64,
}

impl GridSynth {
    pub fn new(sample_rate: f32) -> Self {
        Self::with_patch(&GridPatch::instrument(), sample_rate)
    }

    pub fn with_patch(patch: &GridPatch, sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 1_000.0 {
            sample_rate
        } else {
            48_000.0
        };
        let program = GridProgram::new(patch);
        let voices = (0..VOICES)
            .map(|_| Voice {
                voice: GridVoice::new(&program, sample_rate),
                pitch: 0,
                velocity: Velocity::default(),
                gate: false,
                active: false,
                fade: 0.0,
                age: 0,
                glide: 0.0,
                glide_step: 0.0,
                envelope: 0.0,
                tail: 0,
                quiet: 0,
            })
            .collect();
        Self {
            program,
            voices,
            params: std::array::from_fn(|index| GRID_SYNTH_PARAMS[index].default),
            sample_rate,
            last_key: None,
            bend: PitchBend::new(sample_rate),
            fade_step: 1.0 / (FADE_SECONDS * sample_rate),
            started: 0,
        }
    }

    /// The voice for a new note: the one already on its key, a free one, or
    /// the oldest.
    fn voice_for(&self, pitch: u8) -> usize {
        let same = self
            .voices
            .iter()
            .position(|voice| voice.active && voice.pitch == pitch);
        let free = || self.voices.iter().position(|voice| !voice.active);
        let oldest = || {
            self.voices
                .iter()
                .enumerate()
                .min_by_key(|(_, voice)| (voice.gate, voice.age))
                .map_or(0, |(index, _)| index)
        };
        same.or_else(free).unwrap_or_else(oldest)
    }
}

impl Instrument for GridSynth {
    fn instrument_kind(&self) -> InstrumentKind {
        InstrumentKind::Grid
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        GRID_SYNTH_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        if let Some((id, module_param)) = split_amount_param(index) {
            return self.program.set_amount(id, module_param, value);
        }
        if let Some((id, module_param)) = split_module_param(index) {
            return self.program.set_param(id, module_param, value);
        }
        let Some(descriptor) = GRID_SYNTH_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let value = value.clamp(descriptor.min, descriptor.max);
        self.params[index] = value;
        true
    }

    fn get_param(&self, index: usize) -> f32 {
        if let Some((id, module_param)) = split_amount_param(index) {
            return self.program.amount(id, module_param).unwrap_or(0.0);
        }
        match split_module_param(index) {
            Some((id, module_param)) => self.program.param(id, module_param).unwrap_or(0.0),
            None => self.params.get(index).copied().unwrap_or(0.0),
        }
    }

    fn note_on(&mut self, pitch: u8, velocity: u8) {
        if velocity == 0 {
            self.note_off(pitch);
            return;
        }
        let index = self.voice_for(pitch);
        self.started += 1;
        let frames = self.params[param::GLIDE] * 0.001 * self.sample_rate;
        let glide = match self.last_key.replace(pitch) {
            Some(last) if frames >= 1.0 => f32::from(last) - f32::from(pitch),
            _ => 0.0,
        };
        let voice = &mut self.voices[index];
        if !voice.active {
            voice.voice.reset();
            voice.fade = 0.0;
        } else {
            voice.voice.restart();
        }
        voice.pitch = pitch;
        voice.velocity.strike(velocity, voice.active);
        voice.gate = true;
        voice.active = true;
        voice.age = self.started;
        voice.glide = glide;
        voice.glide_step = glide.abs() / frames.max(1.0);
        voice.envelope = 1.0;
        voice.tail = 0;
        voice.quiet = 0;
    }

    fn note_off(&mut self, pitch: u8) {
        for voice in &mut self.voices {
            if voice.active && voice.pitch == pitch {
                voice.gate = false;
            }
        }
    }

    fn set_pitch_bend(&mut self, semitones: f32) {
        self.bend.set(semitones);
    }

    fn set_modulation(&mut self, amount: f32) {
        self.bend.set_modulation(amount);
    }

    fn render(&mut self, buffer: &mut [f32], channels: usize) {
        if !self.voices.iter().any(|voice| voice.active) {
            self.bend.snap();
            return;
        }
        let p = self.params;
        let transpose = p[param::PITCH] + p[param::FINE] / 100.0;
        // Down to a hundredth of where it started by the decay time.
        let decay = (-4.6 / (p[param::ENV_DECAY] * 0.001 * self.sample_rate).max(1.0)).exp();
        let volume = p[param::VOLUME];
        let rings = self.program.echoes_ring_out();
        let quiet_frames = (TAIL_QUIET_SECONDS * self.sample_rate) as u32;
        let tail_frames = (TAIL_MOST_SECONDS * self.sample_rate) as u32;
        for frame in buffer.chunks_exact_mut(channels.max(1)) {
            let mut mixed = [0.0f32; 2];
            let bend = self.bend.tick();
            for voice in self.voices.iter_mut().filter(|voice| voice.active) {
                let semitones = f32::from(voice.pitch) - 60.0
                    + transpose
                    + bend
                    + voice.glide
                    + p[param::ENV_PITCH] * voice.envelope;
                voice.envelope *= decay;
                // A released envelope must not linger in denormals.
                if voice.envelope < 1.0e-6 {
                    voice.envelope = 0.0;
                }
                voice.glide = if voice.glide.abs() <= voice.glide_step {
                    0.0
                } else {
                    voice.glide - voice.glide_step.copysign(voice.glide)
                };
                let velocity = voice.velocity.tick(self.sample_rate);
                let input = GridInput {
                    audio: [0.0; 2],
                    pitch: semitones / 12.0,
                    gate: voice.gate,
                    velocity,
                };
                let heard = voice.voice.tick(&self.program, &input);
                // Released, every envelope done and no echo left: fade out
                // and free.
                let mut leaving = !voice.gate && voice.voice.envelopes_idle(&self.program);
                if leaving && rings {
                    let quiet = heard.iter().all(|side| side.abs() < TAIL_FLOOR);
                    voice.quiet = if quiet { voice.quiet + 1 } else { 0 };
                    voice.tail = voice.tail.saturating_add(1);
                    leaving = voice.quiet >= quiet_frames || voice.tail >= tail_frames;
                }
                voice.fade = if leaving {
                    voice.fade - self.fade_step
                } else {
                    (voice.fade + self.fade_step).min(1.0)
                };
                if voice.fade <= 0.0 {
                    voice.active = false;
                    continue;
                }
                let touch = 1.0 - p[param::VELOCITY] * (1.0 - velocity);
                let level = voice.fade * VOICE_LEVEL * touch;
                mixed[0] += heard[0] * level;
                mixed[1] += heard[1] * level;
            }
            let [left, right] = [mixed[0] * volume, mixed[1] * volume];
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

    fn reset(&mut self) {
        for voice in &mut self.voices {
            voice.voice.reset();
            voice.gate = false;
            voice.active = false;
            voice.fade = 0.0;
        }
        self.bend = PitchBend::new(self.sample_rate);
        self.last_key = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(synth: &mut GridSynth, frames: usize) -> f32 {
        let mut buffer = vec![0.0; frames * 2];
        synth.render(&mut buffer, 2);
        buffer.iter().fold(0.0, |peak, s| peak.max(s.abs()))
    }

    #[test]
    fn a_key_sounds_and_falls_silent_once_released() {
        let mut synth = GridSynth::new(8_000.0);
        assert_eq!(heard(&mut synth, 100), 0.0);
        synth.note_on(60, 100);
        assert!(heard(&mut synth, 800) > 0.02);
        synth.note_off(60);
        heard(&mut synth, 4_000);
        assert_eq!(heard(&mut synth, 100), 0.0);
    }

    #[test]
    fn more_keys_than_voices_steal_the_oldest() {
        let mut synth = GridSynth::new(8_000.0);
        for pitch in 40..40 + VOICES as u8 + 3 {
            synth.note_on(pitch, 100);
        }
        assert_eq!(synth.voices.iter().filter(|v| v.active).count(), VOICES);
        assert!(synth.voices.iter().all(|v| v.pitch >= 43));
    }

    #[test]
    fn a_module_parameter_is_set_while_playing() {
        let mut synth = GridSynth::new(8_000.0);
        let output = foniq_core::grid::module_param(0, 0);
        assert!(synth.set_param(output, 0.0));
        synth.note_on(60, 100);
        assert_eq!(heard(&mut synth, 400), 0.0);
    }

    fn render(synth: &mut GridSynth, frames: usize) -> Vec<f32> {
        let mut buffer = vec![0.0; frames];
        synth.render(&mut buffer, 1);
        buffer
    }

    fn played(settings: &[(usize, f32)], keys: &[u8]) -> Vec<f32> {
        let mut synth = GridSynth::new(8_000.0);
        for &(index, value) in settings {
            assert!(synth.set_param(index, value));
        }
        for &key in keys {
            synth.note_on(key, 100);
            render(&mut synth, 200);
            synth.note_off(key);
            render(&mut synth, 4_000);
        }
        synth.note_on(72, 100);
        render(&mut synth, 400)
    }

    #[test]
    fn transposing_an_octave_plays_the_key_above() {
        let mut low = GridSynth::new(8_000.0);
        low.set_param(param::PITCH, 12.0);
        low.note_on(60, 100);
        let mut high = GridSynth::new(8_000.0);
        high.note_on(72, 100);
        assert_eq!(render(&mut low, 400), render(&mut high, 400));
    }

    #[test]
    fn glide_and_the_pitch_envelope_change_what_is_heard() {
        let plain = played(&[], &[48]);
        for setting in [(param::GLIDE, 500.0), (param::ENV_PITCH, 24.0)] {
            assert_ne!(played(&[setting], &[48]), plain, "{setting:?}");
        }
        // Nothing to glide from on the first note.
        assert_eq!(played(&[(param::GLIDE, 500.0)], &[]), played(&[], &[]));
    }

    #[test]
    fn the_modulation_wheel_is_heard_as_a_vibrato() {
        let mut moved = GridSynth::new(8_000.0);
        moved.set_modulation(1.0);
        moved.note_on(60, 100);
        let mut still = GridSynth::new(8_000.0);
        still.note_on(60, 100);
        assert_ne!(render(&mut moved, 2_000), render(&mut still, 2_000));
    }

    #[test]
    fn every_control_at_its_extremes_stays_finite() {
        for pick in [|d: &ParamDescriptor| d.min, |d: &ParamDescriptor| d.max] {
            let settings: Vec<_> = GRID_SYNTH_PARAMS.iter().map(pick).enumerate().collect();
            assert!(played(&settings, &[0, 127]).iter().all(|s| s.is_finite()));
        }
    }

    /// An oscillator into an enveloped amp into a delay; `gated` is whether
    /// the envelope is wired.
    fn echoing(gated: bool) -> GridSynth {
        use foniq_core::grid::ModuleKind;
        let mut patch = GridPatch::instrument();
        let amp = patch
            .modules
            .iter()
            .find(|m| m.kind == ModuleKind::Amp)
            .unwrap()
            .id;
        let delay = patch.add(ModuleKind::Delay, 500.0, 40.0).unwrap();
        patch.set_param(delay, 0, 500.0);
        patch.connect(amp, 0, delay, 0);
        patch.connect(delay, 0, 0, 0);
        if !gated {
            patch.disconnect(amp, 1);
        }
        GridSynth::with_patch(&patch, 8_000.0)
    }

    #[test]
    fn an_echo_goes_on_after_the_note_and_then_frees_the_voice() {
        let mut synth = echoing(true);
        synth.note_on(60, 100);
        render(&mut synth, 800);
        synth.note_off(60);
        // Past the release, the first repeat is still to come.
        render(&mut synth, 2_000);
        assert!(render(&mut synth, 2_000).iter().any(|s| s.abs() > 0.01));
        render(&mut synth, 8_000 * 20);
        assert!(synth.voices.iter().all(|v| !v.active));
    }

    #[test]
    fn a_sound_no_envelope_stops_is_still_cut_at_release() {
        let mut synth = echoing(false);
        synth.note_on(60, 100);
        render(&mut synth, 800);
        synth.note_off(60);
        render(&mut synth, 4_000);
        assert!(synth.voices.iter().all(|v| !v.active));
    }

    #[test]
    fn a_stolen_voice_attacks_again() {
        // An envelope that falls to nothing, as a pluck or a bell.
        let mut patch = GridPatch::instrument();
        let envelope = patch
            .modules
            .iter()
            .find(|m| m.kind == foniq_core::grid::ModuleKind::Envelope)
            .unwrap()
            .id;
        patch.set_param(envelope, 1, 50.0);
        patch.set_param(envelope, 2, 0.0);
        let mut synth = GridSynth::with_patch(&patch, 8_000.0);
        for pitch in 40..40 + VOICES as u8 {
            synth.note_on(pitch, 100);
        }
        render(&mut synth, 4_000);
        assert!(render(&mut synth, 200).iter().all(|s| s.abs() < 1.0e-3));
        synth.note_on(80, 100);
        assert!(render(&mut synth, 200).iter().any(|s| s.abs() > 0.02));
    }
}
