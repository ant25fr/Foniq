//! The Grid: modules wired into an instrument or an effect, as in Bitwig's
//! Grid. This is the patch, as saved and edited; [`crate::grid_voice`] plays
//! it.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::audio_buffer::DecodedAudio;
use crate::effect::ParamDescriptor;
use crate::track::MediaSourceRef;
use crate::wavetables::TABLE_NAMES;

pub const MAX_MODULES: usize = 64;
pub const MODULE_PARAMS: usize = 4;
pub const MAX_INPUTS: usize = 4;
pub const MAX_OUTPUTS: usize = 3;

/// A module's parameters are addressed above the device's own.
const INNER_BASE: usize = 1_000;

/// The device parameter index that sets `param` of module `id`.
pub fn module_param(id: u8, param: usize) -> usize {
    INNER_BASE + usize::from(id) * MODULE_PARAMS + param
}

/// The module and parameter a device parameter index addresses.
pub fn split_module_param(index: usize) -> Option<(u8, usize)> {
    let offset = index.checked_sub(INNER_BASE)?;
    let id = u8::try_from(offset / MODULE_PARAMS).ok()?;
    Some((id, offset % MODULE_PARAMS))
}

/// A modulation's depth is addressed above the modules' parameters.
const AMOUNT_BASE: usize = 3_000;

/// The device parameter index that sets how far the modulation of `param` of
/// module `id` swings it.
pub fn amount_param(id: u8, param: usize) -> usize {
    AMOUNT_BASE + usize::from(id) * MODULE_PARAMS + param
}

/// The module and parameter whose depth a device parameter index addresses.
pub fn split_amount_param(index: usize) -> Option<(u8, usize)> {
    let offset = index.checked_sub(AMOUNT_BASE)?;
    let id = u8::try_from(offset / MODULE_PARAMS).ok()?;
    Some((id, offset % MODULE_PARAMS))
}

/// The depth a new modulation of a knob starts with: heard at once, without
/// throwing the parameter from end to end.
const KNOB_AMOUNT: f32 = 0.25;

pub const WAVE_NAMES: [&str; 4] = ["Sine", "Saw", "Square", "Triangle"];
pub const FILTER_NAMES: [&str; 3] = ["Low-pass", "Band-pass", "High-pass"];
pub const MATH_NAMES: [&str; 4] = ["A + B", "A - B", "A x B", "Max"];
pub const PLAY_NAMES: [&str; 3] = ["One Shot", "Loop", "Reverse"];
/// The points a Sampler's screen traces its sample with.
const PEAKS: usize = 96;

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

const OSCILLATOR: [ParamDescriptor; 4] = [
    knob("Shape", 0.0, 3.0, 1.0, ""),
    knob("Coarse", -48.0, 48.0, 0.0, "st"),
    knob("Fine", -100.0, 100.0, 0.0, "ct"),
    knob("Level", 0.0, 1.0, 0.5, ""),
];
const NOISE: [ParamDescriptor; 1] = [knob("Level", 0.0, 1.0, 0.3, "")];
const FILTER: [ParamDescriptor; 4] = [
    knob("Type", 0.0, 2.0, 0.0, ""),
    knob("Cutoff", 20.0, 18_000.0, 2_000.0, "Hz"),
    knob("Reso", 0.0, 1.0, 0.2, ""),
    knob("Mod", -6.0, 6.0, 0.0, "oct"),
];
const AMP: [ParamDescriptor; 1] = [knob("Gain", 0.0, 2.0, 1.0, "")];
const MIXER: [ParamDescriptor; 4] = [
    knob("A", 0.0, 2.0, 1.0, ""),
    knob("B", 0.0, 2.0, 1.0, ""),
    knob("C", 0.0, 2.0, 1.0, ""),
    knob("D", 0.0, 2.0, 1.0, ""),
];
const SHAPER: [ParamDescriptor; 2] = [
    knob("Drive", 1.0, 20.0, 3.0, ""),
    knob("Level", 0.0, 1.0, 1.0, ""),
];
const DELAY: [ParamDescriptor; 3] = [
    knob("Time", 1.0, 1_000.0, 250.0, "ms"),
    knob("Feedback", 0.0, 0.95, 0.35, ""),
    knob("Mix", 0.0, 1.0, 0.35, ""),
];
const ENVELOPE: [ParamDescriptor; 4] = [
    knob("Attack", 0.5, 5_000.0, 5.0, "ms"),
    knob("Decay", 1.0, 5_000.0, 200.0, "ms"),
    knob("Sustain", 0.0, 1.0, 0.7, ""),
    knob("Release", 1.0, 5_000.0, 150.0, "ms"),
];
const LFO: [ParamDescriptor; 4] = [
    knob("Rate", 0.01, 40.0, 2.0, "Hz"),
    knob("Shape", 0.0, 3.0, 0.0, ""),
    knob("Depth", 0.0, 1.0, 1.0, ""),
    knob("Offset", -1.0, 1.0, 0.0, ""),
];
const MATH: [ParamDescriptor; 2] = [
    knob("Mode", 0.0, 3.0, 2.0, ""),
    knob("B", -10.0, 10.0, 1.0, ""),
];
const STEPS: [ParamDescriptor; 4] = [
    knob("1", -24.0, 24.0, 0.0, "st"),
    knob("2", -24.0, 24.0, 12.0, "st"),
    knob("3", -24.0, 24.0, 7.0, "st"),
    knob("4", -24.0, 24.0, 3.0, "st"),
];
const CLOCK: [ParamDescriptor; 2] = [
    knob("Rate", 0.1, 40.0, 4.0, "Hz"),
    knob("Width", 0.05, 0.95, 0.5, ""),
];
const RANDOM: [ParamDescriptor; 2] = [
    knob("Amount", 0.0, 1.0, 1.0, ""),
    knob("Smooth", 0.0, 1.0, 0.0, ""),
];
const SLEW: [ParamDescriptor; 2] = [
    knob("Rise", 0.5, 5_000.0, 50.0, "ms"),
    knob("Fall", 0.5, 5_000.0, 50.0, "ms"),
];
const FOLDER: [ParamDescriptor; 3] = [
    knob("Fold", 1.0, 10.0, 2.0, ""),
    knob("Bias", -1.0, 1.0, 0.0, ""),
    knob("Level", 0.0, 1.0, 1.0, ""),
];
const CRUSHER: [ParamDescriptor; 3] = [
    knob("Bits", 1.0, 16.0, 8.0, ""),
    knob("Hold", 1.0, 64.0, 1.0, "fr"),
    knob("Mix", 0.0, 1.0, 1.0, ""),
];
const PAN: [ParamDescriptor; 2] = [
    knob("Pan", -1.0, 1.0, 0.0, ""),
    knob("Mod", -1.0, 1.0, 1.0, ""),
];
const WIDTH: [ParamDescriptor; 2] = [
    knob("Width", 0.0, 2.0, 1.0, ""),
    knob("Level", 0.0, 2.0, 1.0, ""),
];
const OUTPUT: [ParamDescriptor; 1] = [knob("Level", 0.0, 2.0, 1.0, "")];
const WAVETABLE: [ParamDescriptor; 4] = [
    knob("Table", 0.0, (TABLE_NAMES.len() - 1) as f32, 0.0, ""),
    knob("Position", 0.0, 1.0, 0.33, ""),
    knob("Coarse", -48.0, 48.0, 0.0, "st"),
    knob("Level", 0.0, 1.0, 0.5, ""),
];
const SAMPLER: [ParamDescriptor; 4] = [
    knob("Mode", 0.0, 2.0, 0.0, ""),
    knob("Start", 0.0, 1.0, 0.0, ""),
    knob("Tune", -48.0, 48.0, 0.0, "st"),
    knob("Level", 0.0, 2.0, 1.0, ""),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModuleKind {
    /// The note played: its pitch, gate and velocity.
    NoteIn,
    Oscillator,
    Noise,
    /// What an effect hears.
    AudioIn,
    Filter,
    Amp,
    Mixer,
    Shaper,
    Delay,
    Envelope,
    Lfo,
    Math,
    /// Four pitches played in turn, one more at each clock.
    Steps,
    /// A pulse train: the clock that moves Steps and Random.
    Clock,
    /// A new random value at each rise of its clock (sample and hold).
    Random,
    /// Follows its input at a limited speed: glide for any signal.
    Slew,
    /// Folds the wave back on itself when it is pushed.
    Folder,
    /// Fewer bits and a held sample rate.
    Crusher,
    /// Places a stereo signal between the two sides.
    Pan,
    /// What the device plays. A patch has exactly one.
    Output,
    /// Single-cycle frames that Position morphs through.
    Wavetable,
    /// A sample from a file, played at the pitch asked of it.
    Sampler,
    /// An envelope reduced to its four knobs.
    Adsr,
    /// Takes a stereo signal apart: left, right and their middle.
    Split,
    /// Puts two signals on the left and right sides.
    Merge,
    /// Narrows a stereo signal to mono or widens it (mid/side).
    Width,
}

/// The families the Grid offers its modules by, each a drop-down of the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleFamily {
    Input,
    Source,
    Filter,
    Level,
    Effect,
    Modulator,
    Utility,
}

impl ModuleFamily {
    pub const ALL: [Self; 7] = [
        Self::Input,
        Self::Source,
        Self::Filter,
        Self::Level,
        Self::Effect,
        Self::Modulator,
        Self::Utility,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Input => "Input",
            Self::Source => "Source",
            Self::Filter => "Filter",
            Self::Level => "Level",
            Self::Effect => "Effect",
            Self::Modulator => "Modulator",
            Self::Utility => "Utility",
        }
    }

    /// The modules of the family, in the order its list shows them.
    pub const fn kinds(self) -> &'static [ModuleKind] {
        match self {
            Self::Input => &[ModuleKind::NoteIn, ModuleKind::AudioIn],
            Self::Source => &[
                ModuleKind::Oscillator,
                ModuleKind::Wavetable,
                ModuleKind::Sampler,
                ModuleKind::Noise,
            ],
            Self::Filter => &[ModuleKind::Filter],
            Self::Level => &[ModuleKind::Amp, ModuleKind::Mixer],
            Self::Effect => &[
                ModuleKind::Shaper,
                ModuleKind::Delay,
                ModuleKind::Folder,
                ModuleKind::Crusher,
            ],
            Self::Modulator => &[
                ModuleKind::Envelope,
                ModuleKind::Adsr,
                ModuleKind::Lfo,
                ModuleKind::Steps,
                ModuleKind::Clock,
                ModuleKind::Random,
            ],
            Self::Utility => &[
                ModuleKind::Math,
                ModuleKind::Slew,
                ModuleKind::Pan,
                ModuleKind::Split,
                ModuleKind::Merge,
                ModuleKind::Width,
            ],
        }
    }
}

impl ModuleKind {
    /// The kinds a user may add, in the order they are offered.
    pub const ADDABLE: [Self; 25] = [
        Self::NoteIn,
        Self::AudioIn,
        Self::Oscillator,
        Self::Wavetable,
        Self::Sampler,
        Self::Noise,
        Self::Filter,
        Self::Amp,
        Self::Mixer,
        Self::Shaper,
        Self::Delay,
        Self::Envelope,
        Self::Lfo,
        Self::Math,
        Self::Steps,
        Self::Clock,
        Self::Random,
        Self::Slew,
        Self::Folder,
        Self::Crusher,
        Self::Pan,
        Self::Adsr,
        Self::Split,
        Self::Merge,
        Self::Width,
    ];

    /// The family whose list offers this module; the Output is in none.
    pub fn family(self) -> Option<ModuleFamily> {
        ModuleFamily::ALL
            .into_iter()
            .find(|family| family.kinds().contains(&self))
    }

    /// Whether the module shapes a level from the gate, as an envelope.
    pub const fn is_envelope(self) -> bool {
        matches!(self, Self::Envelope | Self::Adsr)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::NoteIn => "Note In",
            Self::Oscillator => "Oscillator",
            Self::Noise => "Noise",
            Self::AudioIn => "Audio In",
            Self::Filter => "Filter",
            Self::Amp => "Amp",
            Self::Mixer => "Mixer",
            Self::Shaper => "Shaper",
            Self::Delay => "Delay",
            Self::Envelope => "Envelope",
            Self::Lfo => "LFO",
            Self::Math => "Math",
            Self::Steps => "Steps",
            Self::Clock => "Clock",
            Self::Random => "Random",
            Self::Slew => "Slew",
            Self::Folder => "Folder",
            Self::Crusher => "Crusher",
            Self::Pan => "Pan",
            Self::Output => "Output",
            Self::Wavetable => "Wavetable",
            Self::Sampler => "Sampler",
            Self::Adsr => "ADSR",
            Self::Split => "Split",
            Self::Merge => "Merge",
            Self::Width => "Width",
        }
    }

    pub const fn inputs(self) -> &'static [&'static str] {
        match self {
            Self::Oscillator => &["Pitch", "Phase"],
            Self::Wavetable => &["Pitch", "Phase", "Position"],
            Self::Sampler => &["Pitch", "Gate"],
            Self::Filter => &["In", "Mod"],
            Self::Amp => &["In", "Mod"],
            Self::Mixer => &["A", "B", "C", "D"],
            Self::Shaper | Self::Delay | Self::Output => &["In"],
            Self::Slew | Self::Folder | Self::Crusher | Self::Width => &["In"],
            Self::Random => &["Clock"],
            Self::Pan => &["In", "Mod"],
            Self::Envelope | Self::Adsr => &["Gate"],
            Self::Split => &["In"],
            Self::Merge => &["Left", "Right"],
            Self::Math => &["A", "B"],
            Self::Steps => &["Clock"],
            Self::NoteIn | Self::Noise | Self::AudioIn | Self::Lfo | Self::Clock => &[],
        }
    }

    pub const fn outputs(self) -> &'static [&'static str] {
        match self {
            Self::NoteIn => &["Pitch", "Gate", "Velocity"],
            Self::Output => &[],
            Self::Split => &["Left", "Right", "Mid"],
            _ => &["Out"],
        }
    }

    pub const fn params(self) -> &'static [ParamDescriptor] {
        match self {
            Self::Oscillator => &OSCILLATOR,
            Self::Noise => &NOISE,
            Self::Filter => &FILTER,
            Self::Amp => &AMP,
            Self::Mixer => &MIXER,
            Self::Shaper => &SHAPER,
            Self::Delay => &DELAY,
            Self::Envelope | Self::Adsr => &ENVELOPE,
            Self::Lfo => &LFO,
            Self::Math => &MATH,
            Self::Steps => &STEPS,
            Self::Clock => &CLOCK,
            Self::Random => &RANDOM,
            Self::Slew => &SLEW,
            Self::Folder => &FOLDER,
            Self::Crusher => &CRUSHER,
            Self::Pan => &PAN,
            Self::Output => &OUTPUT,
            Self::Width => &WIDTH,
            Self::Wavetable => &WAVETABLE,
            Self::Sampler => &SAMPLER,
            Self::NoteIn | Self::AudioIn | Self::Split | Self::Merge => &[],
        }
    }

    /// The names a choice parameter reads as.
    pub const fn choices(self, param: usize) -> Option<&'static [&'static str]> {
        match (self, param) {
            (Self::Oscillator, 0) | (Self::Lfo, 1) => Some(&WAVE_NAMES),
            (Self::Filter, 0) => Some(&FILTER_NAMES),
            (Self::Math, 0) => Some(&MATH_NAMES),
            (Self::Wavetable, 0) => Some(&TABLE_NAMES),
            (Self::Sampler, 0) => Some(&PLAY_NAMES),
            _ => None,
        }
    }

    /// Whether a parameter moves by ratio, as frequencies and times do.
    pub fn is_ratio(self, param: usize) -> bool {
        self.params()
            .get(param)
            .is_some_and(|d| d.min > 0.0 && d.max / d.min >= 100.0)
    }

    /// `base` moved by `swing` of the parameter's whole range: a signal times
    /// its modulation's depth. A frequency or a time swings by ratio. Runs on
    /// the audio thread.
    pub fn modulated(self, param: usize, base: f32, swing: f32) -> f32 {
        let Some(d) = self.params().get(param) else {
            return base;
        };
        let value = if self.is_ratio(param) {
            base * (d.max / d.min).powf(swing)
        } else {
            base + swing * (d.max - d.min)
        };
        // Past the end, however far, is the end.
        self.accepted(param, value.clamp(d.min, d.max))
            .unwrap_or(base)
    }

    fn defaults(self) -> [f32; MODULE_PARAMS] {
        std::array::from_fn(|index| self.params().get(index).map_or(0.0, |d| d.default))
    }

    /// `value` as `param` may hold it.
    pub fn accepted(self, param: usize, value: f32) -> Option<f32> {
        let descriptor = self.params().get(param)?;
        if !value.is_finite() {
            return None;
        }
        let value = value.clamp(descriptor.min, descriptor.max);
        Some(if self.choices(param).is_some() {
            value.round()
        } else {
            value
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Module {
    pub id: u8,
    pub kind: ModuleKind,
    /// Where the editor draws it.
    pub x: f32,
    pub y: f32,
    pub params: [f32; MODULE_PARAMS],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cable {
    pub from: u8,
    pub output: u8,
    pub to: u8,
    pub input: u8,
}

/// An output wired onto a parameter, which it moves around where its knob is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Modulation {
    pub from: u8,
    pub output: u8,
    pub to: u8,
    pub param: u8,
    /// The share of the parameter's range a full signal moves it, -1 to 1.
    pub amount: f32,
}

impl Modulation {
    fn wiring(&self) -> (u8, u8, u8, u8) {
        (self.from, self.output, self.to, self.param)
    }
}

/// A sample decoded for a Sampler module, with the outline its screen draws.
#[derive(Clone)]
pub struct SampleAudio {
    pub audio: Arc<DecodedAudio>,
    /// The loudest sample of each stretch of the file, 0 to 1.
    pub peaks: Arc<[f32]>,
}

impl SampleAudio {
    pub fn new(audio: Arc<DecodedAudio>) -> Self {
        let frames = audio.num_frames();
        let peaks = (0..PEAKS)
            .map(|step| {
                let from = step * frames / PEAKS;
                let to = ((step + 1) * frames / PEAKS).max(from + 1);
                audio
                    .channels
                    .iter()
                    .filter_map(|channel| channel.get(from..to.min(channel.len())))
                    .flatten()
                    .fold(0.0f32, |peak, sample| peak.max(sample.abs()))
                    .min(1.0)
            })
            .collect();
        Self { audio, peaks }
    }
}

/// The file a Sampler module plays. Only the file is saved; the sound is
/// decoded again as the project opens.
#[derive(Clone, Serialize, Deserialize)]
pub struct GridSample {
    pub module: u8,
    pub source: MediaSourceRef,
    /// `None` when the file could not be read: the module stays silent.
    #[serde(skip)]
    pub audio: Option<SampleAudio>,
}

impl PartialEq for GridSample {
    fn eq(&self, other: &Self) -> bool {
        let sound = |sample: &Self| sample.audio.as_ref().map(|a| Arc::as_ptr(&a.audio));
        self.module == other.module && self.source == other.source && sound(self) == sound(other)
    }
}

// Not derived: the decoded samples would be printed.
impl std::fmt::Debug for GridSample {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GridSample")
            .field("module", &self.module)
            .field("source", &self.source)
            .field("decoded", &self.audio.is_some())
            .finish()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GridPatch {
    pub modules: Vec<Module>,
    pub cables: Vec<Cable>,
    /// The outputs wired onto parameters.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mods: Vec<Modulation>,
    /// What the Sampler modules play.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub samples: Vec<GridSample>,
}

impl GridPatch {
    fn empty_with_output(x: f32, y: f32) -> Self {
        let mut patch = Self::default();
        patch.add(ModuleKind::Output, x, y);
        patch
    }

    /// A new instrument: an oscillator through a filter, shaped by an
    /// envelope.
    pub fn instrument() -> Self {
        let mut patch = Self::empty_with_output(660.0, 40.0);
        let ids = (
            patch.add(ModuleKind::Oscillator, 20.0, 40.0),
            patch.add(ModuleKind::Filter, 180.0, 40.0),
            patch.add(ModuleKind::Amp, 340.0, 40.0),
            patch.add(ModuleKind::Envelope, 180.0, 230.0),
        );
        if let (Some(osc), Some(filter), Some(amp), Some(env)) = ids {
            patch.connect(osc, 0, filter, 0);
            patch.connect(filter, 0, amp, 0);
            patch.connect(env, 0, amp, 1);
            patch.connect(amp, 0, 0, 0);
        }
        patch
    }

    /// A new effect: what comes in goes out.
    pub fn effect() -> Self {
        let mut patch = Self::empty_with_output(360.0, 40.0);
        if let Some(input) = patch.add(ModuleKind::AudioIn, 20.0, 40.0) {
            patch.connect(input, 0, 0, 0);
        }
        patch
    }

    /// Starting points offered by the editor.
    pub fn examples(instrument: bool) -> Vec<(&'static str, Self)> {
        if instrument {
            vec![
                ("Init", Self::instrument()),
                ("FM Bell", Self::fm_bell()),
                ("Sequence", Self::sequence()),
                ("Wind", Self::wind()),
            ]
        } else {
            vec![
                ("Init", Self::effect()),
                ("Auto Filter", Self::auto_filter()),
                ("Drive Echo", Self::drive_echo()),
            ]
        }
    }

    fn fm_bell() -> Self {
        let mut patch = Self::empty_with_output(660.0, 40.0);
        let ids = (
            patch.add(ModuleKind::Oscillator, 20.0, 40.0),
            patch.add(ModuleKind::Oscillator, 180.0, 40.0),
            patch.add(ModuleKind::Amp, 340.0, 40.0),
            patch.add(ModuleKind::Envelope, 180.0, 230.0),
        );
        if let (Some(modulator), Some(carrier), Some(amp), Some(env)) = ids {
            patch.set_param(modulator, 0, 0.0);
            patch.set_param(modulator, 1, 19.0);
            patch.set_param(modulator, 3, 0.25);
            patch.set_param(carrier, 0, 0.0);
            patch.set_param(env, 0, 1.0);
            patch.set_param(env, 1, 1_800.0);
            patch.set_param(env, 2, 0.0);
            patch.set_param(env, 3, 900.0);
            patch.connect(modulator, 0, carrier, 1);
            patch.connect(carrier, 0, amp, 0);
            patch.connect(env, 0, amp, 1);
            patch.connect(amp, 0, 0, 0);
        }
        patch
    }

    /// A square LFO clocks four pitches into the instrument's voice.
    fn sequence() -> Self {
        let mut patch = Self::instrument();
        let oscillator = patch
            .modules
            .iter()
            .find(|module| module.kind == ModuleKind::Oscillator)
            .map(|module| module.id);
        // The envelope steps aside for the clock and its steps.
        if let Some(envelope) = patch
            .modules
            .iter_mut()
            .find(|module| module.kind == ModuleKind::Envelope)
        {
            envelope.x = 340.0;
        }
        let ids = (
            oscillator,
            patch.add(ModuleKind::Lfo, 20.0, 230.0),
            patch.add(ModuleKind::Steps, 180.0, 230.0),
        );
        if let (Some(oscillator), Some(clock), Some(steps)) = ids {
            patch.set_param(clock, 0, 8.0);
            patch.set_param(clock, 1, 2.0);
            patch.connect(clock, 0, steps, 0);
            patch.connect(steps, 0, oscillator, 0);
        }
        patch
    }

    /// Noise through a resonant filter that a slow LFO sweeps.
    fn wind() -> Self {
        let mut patch = Self::empty_with_output(660.0, 40.0);
        let ids = (
            patch.add(ModuleKind::Noise, 20.0, 40.0),
            patch.add(ModuleKind::Filter, 180.0, 40.0),
            patch.add(ModuleKind::Amp, 340.0, 40.0),
            patch.add(ModuleKind::Lfo, 20.0, 230.0),
            patch.add(ModuleKind::Envelope, 180.0, 230.0),
        );
        if let (Some(noise), Some(filter), Some(amp), Some(lfo), Some(env)) = ids {
            patch.set_param(filter, 0, 1.0);
            patch.set_param(filter, 1, 700.0);
            patch.set_param(filter, 2, 0.85);
            patch.set_param(filter, 3, 1.5);
            patch.set_param(lfo, 0, 0.3);
            patch.set_param(env, 0, 600.0);
            patch.set_param(env, 3, 1_200.0);
            patch.connect(noise, 0, filter, 0);
            patch.connect(lfo, 0, filter, 1);
            patch.connect(filter, 0, amp, 0);
            patch.connect(env, 0, amp, 1);
            patch.connect(amp, 0, 0, 0);
        }
        patch
    }

    fn auto_filter() -> Self {
        let mut patch = Self::empty_with_output(500.0, 40.0);
        let ids = (
            patch.add(ModuleKind::AudioIn, 20.0, 40.0),
            patch.add(ModuleKind::Filter, 200.0, 40.0),
            patch.add(ModuleKind::Lfo, 20.0, 200.0),
        );
        if let (Some(input), Some(filter), Some(lfo)) = ids {
            patch.set_param(filter, 1, 800.0);
            patch.set_param(filter, 2, 0.6);
            patch.set_param(filter, 3, 2.5);
            patch.set_param(lfo, 0, 0.5);
            patch.connect(input, 0, filter, 0);
            patch.connect(lfo, 0, filter, 1);
            patch.connect(filter, 0, 0, 0);
        }
        patch
    }

    fn drive_echo() -> Self {
        let mut patch = Self::empty_with_output(500.0, 40.0);
        let ids = (
            patch.add(ModuleKind::AudioIn, 20.0, 40.0),
            patch.add(ModuleKind::Shaper, 180.0, 40.0),
            patch.add(ModuleKind::Delay, 340.0, 40.0),
        );
        if let (Some(input), Some(shaper), Some(delay)) = ids {
            patch.connect(input, 0, shaper, 0);
            patch.connect(shaper, 0, delay, 0);
            patch.connect(delay, 0, 0, 0);
        }
        patch
    }

    /// Whether `other` has the same modules and cables, wherever they sit and
    /// however they are set.
    pub fn same_wiring(&self, other: &Self) -> bool {
        self.cables == other.cables
            && self.mods.len() == other.mods.len()
            && self
                .mods
                .iter()
                .zip(&other.mods)
                .all(|(a, b)| a.wiring() == b.wiring())
            && self.samples == other.samples
            && self.modules.len() == other.modules.len()
            && self
                .modules
                .iter()
                .zip(&other.modules)
                .all(|(a, b)| a.id == b.id && a.kind == b.kind)
    }

    /// The device parameters `target` sets differently, in a patch wired the
    /// same way.
    pub fn changed_params(&self, target: &Self) -> Vec<(usize, f32)> {
        self.modules
            .iter()
            .zip(&target.modules)
            .flat_map(|(now, then)| {
                (0..MODULE_PARAMS)
                    .filter(|&i| now.params[i] != then.params[i])
                    .map(|i| (module_param(then.id, i), then.params[i]))
            })
            .chain(
                self.mods
                    .iter()
                    .zip(&target.mods)
                    .filter_map(|(now, then)| {
                        let index = amount_param(then.to, usize::from(then.param));
                        (now.amount != then.amount).then_some((index, then.amount))
                    }),
            )
            .collect()
    }

    pub fn module(&self, id: u8) -> Option<&Module> {
        self.modules.iter().find(|module| module.id == id)
    }

    fn module_mut(&mut self, id: u8) -> Option<&mut Module> {
        self.modules.iter_mut().find(|module| module.id == id)
    }

    /// Adds a module; `None` when the patch is full or would get a second
    /// output.
    pub fn add(&mut self, kind: ModuleKind, x: f32, y: f32) -> Option<u8> {
        if self.modules.len() >= MAX_MODULES
            || (kind == ModuleKind::Output && self.modules.iter().any(|module| module.kind == kind))
        {
            return None;
        }
        let id = (0..=u8::MAX).find(|id| self.module(*id).is_none())?;
        self.modules.push(Module {
            id,
            kind,
            x: place(x),
            y: place(y),
            params: kind.defaults(),
        });
        Some(id)
    }

    /// Removes a module and its cables. The output stays.
    pub fn remove(&mut self, id: u8) -> bool {
        if self
            .module(id)
            .is_none_or(|module| module.kind == ModuleKind::Output)
        {
            return false;
        }
        self.modules.retain(|module| module.id != id);
        self.samples.retain(|sample| sample.module != id);
        self.cables
            .retain(|cable| cable.from != id && cable.to != id);
        self.mods.retain(|held| held.from != id && held.to != id);
        true
    }

    pub fn move_to(&mut self, id: u8, x: f32, y: f32) -> bool {
        let (x, y) = (place(x), place(y));
        match self.module_mut(id) {
            Some(module) if (module.x, module.y) != (x, y) => {
                (module.x, module.y) = (x, y);
                true
            }
            _ => false,
        }
    }

    /// Sets a module parameter; whether it changed.
    pub fn set_param(&mut self, id: u8, param: usize, value: f32) -> bool {
        let Some(module) = self.module_mut(id) else {
            return false;
        };
        let Some(value) = module.kind.accepted(param, value) else {
            return false;
        };
        let changed = module.params[param] != value;
        module.params[param] = value;
        changed
    }

    pub fn sample(&self, id: u8) -> Option<&GridSample> {
        self.samples.iter().find(|sample| sample.module == id)
    }

    /// Gives the Sampler `sample.module` its file, in place of the one it had.
    pub fn set_sample(&mut self, sample: GridSample) -> bool {
        let takes = self
            .module(sample.module)
            .is_some_and(|module| module.kind == ModuleKind::Sampler);
        if !takes || self.sample(sample.module) == Some(&sample) {
            return false;
        }
        self.samples.retain(|held| held.module != sample.module);
        self.samples.push(sample);
        true
    }

    pub fn cable_into(&self, to: u8, input: u8) -> Option<Cable> {
        self.cables
            .iter()
            .copied()
            .find(|cable| cable.to == to && cable.input == input)
    }

    /// Whether signal from `from` already reaches `to`.
    fn reaches(&self, from: u8, to: u8) -> bool {
        let mut pending = vec![from];
        let mut seen = Vec::new();
        while let Some(id) = pending.pop() {
            if id == to {
                return true;
            }
            if !seen.contains(&id) {
                seen.push(id);
                pending.extend(
                    self.cables
                        .iter()
                        .filter(|cable| cable.from == id)
                        .map(|cable| cable.to),
                );
                pending.extend(
                    self.mods
                        .iter()
                        .filter(|held| held.from == id)
                        .map(|held| held.to),
                );
            }
        }
        false
    }

    /// Wires an output into an input, in place of what fed it. Refused for
    /// ports that do not exist and for a loop.
    pub fn connect(&mut self, from: u8, output: u8, to: u8, input: u8) -> bool {
        let exists = self
            .module(from)
            .is_some_and(|module| usize::from(output) < module.kind.outputs().len())
            && self
                .module(to)
                .is_some_and(|module| usize::from(input) < module.kind.inputs().len());
        let cable = Cable {
            from,
            output,
            to,
            input,
        };
        if !exists || self.cable_into(to, input) == Some(cable) || self.reaches(to, from) {
            return false;
        }
        self.disconnect(to, input);
        self.cables.push(cable);
        true
    }

    pub fn disconnect(&mut self, to: u8, input: u8) -> bool {
        let before = self.cables.len();
        self.cables
            .retain(|cable| cable.to != to || cable.input != input);
        self.cables.len() != before
    }

    pub fn modulation(&self, to: u8, param: usize) -> Option<Modulation> {
        self.mods
            .iter()
            .copied()
            .find(|held| held.to == to && usize::from(held.param) == param)
    }

    /// Wires an output onto a parameter, in place of what moved it, keeping
    /// the depth already set. Refused for what does not exist and for a loop.
    pub fn modulate(&mut self, from: u8, output: u8, to: u8, param: usize) -> bool {
        let source = self
            .module(from)
            .is_some_and(|module| usize::from(output) < module.kind.outputs().len());
        let Some(kind) = self.module(to).map(|module| module.kind) else {
            return false;
        };
        if !source || param >= kind.params().len() || self.reaches(to, from) {
            return false;
        }
        let before = self.modulation(to, param);
        if before.is_some_and(|held| (held.from, held.output) == (from, output)) {
            return false;
        }
        // A list steps through its choices over its whole range.
        let fresh = if kind.choices(param).is_some() {
            1.0
        } else {
            KNOB_AMOUNT
        };
        self.unmodulate(to, param);
        self.mods.push(Modulation {
            from,
            output,
            to,
            param: param as u8,
            amount: before.map_or(fresh, |held| held.amount),
        });
        true
    }

    pub fn unmodulate(&mut self, to: u8, param: usize) -> bool {
        let before = self.mods.len();
        self.mods
            .retain(|held| held.to != to || usize::from(held.param) != param);
        self.mods.len() != before
    }

    /// Sets how far a modulation swings its parameter; whether it changed.
    pub fn set_amount(&mut self, to: u8, param: usize, amount: f32) -> bool {
        if !amount.is_finite() {
            return false;
        }
        let amount = amount.clamp(-1.0, 1.0);
        let held = self
            .mods
            .iter_mut()
            .find(|held| held.to == to && usize::from(held.param) == param);
        match held {
            Some(held) if held.amount != amount => {
                held.amount = amount;
                true
            }
            _ => false,
        }
    }

    /// Places in `modules`, each after everything that feeds it.
    pub fn order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = Vec::with_capacity(self.modules.len());
        let mut done: Vec<u8> = Vec::with_capacity(self.modules.len());
        while order.len() < self.modules.len() {
            let before = order.len();
            for (index, module) in self.modules.iter().enumerate() {
                let ready = !done.contains(&module.id)
                    && self
                        .cables
                        .iter()
                        .filter(|cable| cable.to == module.id)
                        .all(|cable| done.contains(&cable.from))
                    && self
                        .mods
                        .iter()
                        .filter(|held| held.to == module.id)
                        .all(|held| done.contains(&held.from));
                if ready {
                    order.push(index);
                    done.push(module.id);
                }
            }
            // A loop, which no edit makes: leave the rest out.
            if order.len() == before {
                break;
            }
        }
        order
    }

    /// The patch with what a broken file could hold taken out.
    pub fn sanitized(&self) -> Self {
        let mut clean = Self::default();
        for module in &self.modules {
            let second_output = module.kind == ModuleKind::Output
                && clean.modules.iter().any(|kept| kept.kind == module.kind);
            if clean.modules.len() >= MAX_MODULES
                || second_output
                || clean.module(module.id).is_some()
            {
                continue;
            }
            let defaults = module.kind.defaults();
            clean.modules.push(Module {
                x: place(module.x),
                y: place(module.y),
                params: std::array::from_fn(|index| {
                    module
                        .kind
                        .accepted(index, module.params[index])
                        .unwrap_or(defaults[index])
                }),
                ..*module
            });
        }
        if !clean
            .modules
            .iter()
            .any(|module| module.kind == ModuleKind::Output)
        {
            if clean.modules.len() >= MAX_MODULES {
                clean.modules.pop();
            }
            clean.add(ModuleKind::Output, 360.0, 40.0);
        }
        for cable in &self.cables {
            clean.connect(cable.from, cable.output, cable.to, cable.input);
        }
        for held in &self.mods {
            let param = usize::from(held.param);
            if clean.modulation(held.to, param).is_none()
                && clean.modulate(held.from, held.output, held.to, param)
            {
                clean.set_amount(held.to, param, held.amount);
            }
        }
        for sample in &self.samples {
            if clean.sample(sample.module).is_none() {
                clean.set_sample(sample.clone());
            }
        }
        clean
    }
}

/// A position the editor can show.
fn place(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-4_000.0, 4_000.0)
    } else {
        0.0
    }
}

#[cfg(test)]
#[path = "grid_tests.rs"]
mod tests;
