//! Effect identities, parameter metadata and native diagnostic snapshots.

use serde::{Deserialize, Serialize};

use crate::id::EffectId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EffectType {
    Gain,
    Filter,
    Delay,
    Reverb,
    Drive,
    Bitcrush,
    Compressor,
    AutoPan,
    Gate,
    Phaser,
    Eq,
    Echo,
    Saturator,
    Limiter,
    MultibandDynamics,
    Chorus,
    Flanger,
    StereoWidener,
    /// A four-band stereo imager: the width of each band set apart.
    Imager,
    PitchShifter,
    RingModulator,
    FrequencyShifter,
    Tape,
    Exciter,
    Microshift,
    Duck,
    Maximizer,
    /// A carrier played through the bands of the signal.
    Vocoder,
    /// Listens to the signal and names the key it is in; leaves it as it is.
    KeyFinder,
    /// A speaker cabinet and its microphone, by impulse response.
    Cabinet,
    /// A space's impulse response, played by convolution.
    Convolution,
    /// The level rising and falling with an LFO.
    Tremolo,
    /// A voice's sibilants turned down while they are loud.
    DeEsser,
    /// A hit's attack and sustain made louder or quieter apart.
    TransientShaper,
    /// A record's tracing, crackle, wow and age.
    Vinyl,
    /// An analyser: measures the signal and leaves it as it is.
    Spyglass,
    /// Parallel chains of other effects: see [`crate::rack`].
    Rack,
    /// Up to 24 bands, each bell, shelf, cut or notch, on one channel or the
    /// other, fixed or dynamic.
    ParametricEq,
    /// A patch of modules wired by the user: see [`crate::grid`].
    Grid,
}

impl EffectType {
    pub fn name(self) -> &'static str {
        match self {
            EffectType::Gain => "Gain",
            EffectType::Filter => "Filter",
            EffectType::Delay => "Delay",
            EffectType::Echo => "Echo",
            EffectType::Reverb => "Reverb",
            EffectType::Drive => "Drive",
            EffectType::Saturator => "Saturator",
            EffectType::Bitcrush => "Bitcrush",
            EffectType::Compressor => "Compressor",
            EffectType::Limiter => "Limiter",
            EffectType::AutoPan => "Auto-Pan",
            EffectType::Gate => "Gate",
            EffectType::Phaser => "Phaser",
            EffectType::Eq => "EQ",
            EffectType::MultibandDynamics => "Multiband Dynamics",
            EffectType::Chorus => "Chorus",
            EffectType::Flanger => "Flanger",
            EffectType::StereoWidener => "Stereo Widener",
            EffectType::Imager => "Imager",
            EffectType::PitchShifter => "Pitch Shifter",
            EffectType::RingModulator => "Ring Modulator",
            EffectType::FrequencyShifter => "Frequency Shifter",
            EffectType::Tape => "Tape",
            EffectType::Exciter => "Exciter",
            EffectType::Microshift => "Microshift",
            EffectType::Duck => "Duck",
            EffectType::Maximizer => "Maximizer",
            EffectType::Vocoder => "Vocoder",
            EffectType::KeyFinder => "Key Finder",
            EffectType::Cabinet => "Cabinet",
            EffectType::Convolution => "Convolution Reverb",
            EffectType::Tremolo => "Tremolo",
            EffectType::DeEsser => "DeEsser",
            EffectType::TransientShaper => "Transient Shaper",
            EffectType::Vinyl => "Vinyl",
            EffectType::Spyglass => "Spyglass",
            EffectType::Rack => "Effect Rack",
            EffectType::ParametricEq => "Parametric EQ",
            EffectType::Grid => "Grid FX",
        }
    }

    pub fn all() -> &'static [EffectType] {
        &[
            EffectType::Gain,
            EffectType::Filter,
            EffectType::Eq,
            EffectType::ParametricEq,
            EffectType::Compressor,
            EffectType::Limiter,
            EffectType::Maximizer,
            EffectType::Gate,
            EffectType::DeEsser,
            EffectType::TransientShaper,
            EffectType::Drive,
            EffectType::Saturator,
            EffectType::Bitcrush,
            EffectType::Delay,
            EffectType::Echo,
            EffectType::Reverb,
            EffectType::Convolution,
            EffectType::Phaser,
            EffectType::AutoPan,
            EffectType::Tremolo,
            EffectType::MultibandDynamics,
            EffectType::Chorus,
            EffectType::Flanger,
            EffectType::StereoWidener,
            EffectType::Imager,
            EffectType::PitchShifter,
            EffectType::RingModulator,
            EffectType::FrequencyShifter,
            EffectType::Tape,
            EffectType::Exciter,
            EffectType::Microshift,
            EffectType::Duck,
            EffectType::Vocoder,
            EffectType::Cabinet,
            EffectType::Vinyl,
            EffectType::Spyglass,
            EffectType::KeyFinder,
            EffectType::Rack,
            EffectType::Grid,
        ]
    }
}

/// Output amplitude cannot identify these decisions when a detector is external or Mix is dry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum GatePhase {
    #[default]
    Closed = 1,
    Hold = 2,
    Open = 4,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GateMeter {
    pub phase: GatePhase,
    pub envelope_db: f32,
    pub peak_envelope_db: f32,
    pub open_threshold_db: f32,
    pub close_threshold_db: f32,
    pub hold_remaining_ms: f32,
    /// Presence bits retain short decisions between observation windows, not sample-resolution segments.
    pub phases_seen: u8,
}

impl Default for GateMeter {
    fn default() -> Self {
        Self {
            phase: GatePhase::Closed,
            envelope_db: -120.0,
            peak_envelope_db: -120.0,
            open_threshold_db: -40.0,
            close_threshold_db: -40.0,
            hold_remaining_ms: 0.0,
            phases_seen: 0,
        }
    }
}

/// Third-octave bands an analyser reports, 20 Hz to 20 kHz.
pub const ANALYZER_BANDS: usize = 31;
/// The lowest level an analyser reports.
pub const ANALYZER_FLOOR_DB: f32 = -120.0;

/// What an analyser measured of the signal passing through it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnalyzerMeter {
    pub momentary_lufs: f32,
    pub short_term_lufs: f32,
    pub integrated_lufs: f32,
    /// Largest sample since the measures started, in dBFS.
    pub peak_db: f32,
    /// How much louder the right side is than the left.
    pub balance_db: f32,
    /// From -1, the sides in opposition, to 1, the same signal.
    pub correlation: f32,
    /// The level of each band, a full-scale sine reading 0 dB.
    pub bands_db: [f32; ANALYZER_BANDS],
}

/// Slices a drawn input is cut into.
pub const SCOPE_SLICES: usize = 96;

/// The input a device shaping it over time has lately heard, laid out along
/// the span it shapes: a cycle of the song or a triggered envelope.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScopeMeter {
    /// The peak of each slice, 255 being full scale or more.
    pub peaks: [u8; SCOPE_SLICES],
    /// The slice being written.
    pub head: u8,
}

/// Bands an imager splits the signal into, each with its own spectrum.
pub const BAND_SPECTRUM_BANDS: usize = 4;
/// Log-spaced bins of a band's spectrum, from [`BAND_SPECTRUM_LOW_HZ`] to
/// [`BAND_SPECTRUM_HIGH_HZ`].
pub const BAND_SPECTRUM_BINS: usize = 96;
pub const BAND_SPECTRUM_LOW_HZ: f32 = 20.0;
pub const BAND_SPECTRUM_HIGH_HZ: f32 = 20_000.0;
/// The level a bin of 0 reads, in dB; 255 is 0 dBFS.
pub const BAND_SPECTRUM_FLOOR_DB: f32 = -90.0;

/// The lower edge, in hertz, of bin `index` of a band spectrum; the edge of
/// bin `BAND_SPECTRUM_BINS` is the upper end.
pub fn band_spectrum_edge(index: usize) -> f32 {
    let fraction = index.min(BAND_SPECTRUM_BINS) as f32 / BAND_SPECTRUM_BINS as f32;
    BAND_SPECTRUM_LOW_HZ * (BAND_SPECTRUM_HIGH_HZ / BAND_SPECTRUM_LOW_HZ).powf(fraction)
}

/// The spectrum of each band of an imager after the effect, one byte a bin:
/// 0 is [`BAND_SPECTRUM_FLOOR_DB`] or less, 255 is full scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BandSpectraMeter {
    pub levels: [[u8; BAND_SPECTRUM_BINS]; BAND_SPECTRUM_BANDS],
}

impl BandSpectraMeter {
    pub const SILENT: Self = Self {
        levels: [[0; BAND_SPECTRUM_BINS]; BAND_SPECTRUM_BANDS],
    };
}

/// What a key finder has heard: the weight of each pitch class (C first),
/// how well each of the 24 keys fits it (the 12 majors, then the 12 minors,
/// each from C), and the best fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyMeter {
    /// 255 is the strongest pitch class heard.
    pub chroma: [u8; 12],
    /// 0 is no fit, 255 a perfect one.
    pub scores: [u8; 24],
    /// Index into `scores` of the key found, or [`KeyMeter::NO_KEY`].
    pub key: u8,
    /// How far the key found stands over the next best one: 0 to 255.
    pub confidence: u8,
    /// The tuning the key was read under, in cents from A = 440 Hz (found in
    /// the sound under Auto Tune, otherwise the one set). 0 with no key.
    pub tuning_cents: i8,
}

impl KeyMeter {
    pub const NO_KEY: u8 = 255;
    pub const SILENT: Self = Self {
        chroma: [0; 12],
        scores: [0; 24],
        key: Self::NO_KEY,
        confidence: 0,
        tuning_cents: 0,
    };

    /// The tonic of the key found, 0 for C to 11 for B, and whether it is
    /// minor.
    pub fn tonic_and_mode(self) -> Option<(usize, bool)> {
        (usize::from(self.key) < 24).then(|| (usize::from(self.key) % 12, self.key >= 12))
    }
}

/// Attenuation is positive dB from the wet gain computer before makeup/mix.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DynamicsMeter {
    pub current_reduction_db: [f32; 2],
    pub peak_reduction_db: [f32; 2],
    /// Linear post-filter detector peaks accumulated since the last drain.
    pub detector_peak: [f32; 2],
    /// Per-band peak reduction for multiband devices (low, mid, high);
    /// zero on every band for single-band dynamics.
    pub band_reduction_db: [f32; 3],
    pub gate: Option<GateMeter>,
}

#[derive(Debug, Clone, Copy)]
pub struct ParamDescriptor {
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub unit: &'static str,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EffectInfo {
    pub id: EffectId,
    pub effect_type: EffectType,
    pub bypass: bool,
    pub params: Vec<f32>,
    /// Present when this chain slot is a third-party plugin rather
    /// than a built-in effect. `effect_type`/`params` are ignored for
    /// plugin slots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<PluginDeviceInfo>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sidechains: Vec<crate::routing::SidechainAssignment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inactive_sidechains: Vec<crate::routing::ExternalInputId>,
    /// The chains of an [`EffectType::Rack`] slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rack: Option<crate::rack::RackState>,
    /// The patch of an [`EffectType::Grid`] slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<crate::grid::GridPatch>,
}

/// A device card shown folded to a narrow strip: an effect of a channel's
/// chain, or with no effect the channel's instrument, or its MIDI effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FoldedDevice {
    pub track_id: crate::id::TrackId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect_id: Option<crate::id::EffectId>,
    /// The MIDI Effects card ahead of the instrument.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub midi: bool,
    /// The Modulators card at the end of the chain.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub modulators: bool,
}

impl FoldedDevice {
    pub fn effect(track_id: crate::id::TrackId, effect_id: crate::id::EffectId) -> Self {
        Self {
            track_id,
            effect_id: Some(effect_id),
            midi: false,
            modulators: false,
        }
    }

    pub fn instrument(track_id: crate::id::TrackId) -> Self {
        Self {
            track_id,
            effect_id: None,
            midi: false,
            modulators: false,
        }
    }

    pub fn midi_effects(track_id: crate::id::TrackId) -> Self {
        Self {
            track_id,
            effect_id: None,
            midi: true,
            modulators: false,
        }
    }

    pub fn modulators(track_id: crate::id::TrackId) -> Self {
        Self {
            track_id,
            effect_id: None,
            midi: false,
            modulators: true,
        }
    }
}

/// Identity and state of a third-party plugin device, as persisted in
/// a project file. `format` is "clap" or "vst3"; `state_b64` is the
/// plugin's opaque state blob (CLAP state ext / VST3 IComponent
/// getState), base64-encoded for JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginDeviceInfo {
    pub format: String,
    pub uid: String,
    pub path: std::path::PathBuf,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_b64: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_type_name() {
        assert_eq!(EffectType::Gain.name(), "Gain");
        assert_eq!(EffectType::Filter.name(), "Filter");
        assert_eq!(EffectType::Delay.name(), "Delay");
        assert_eq!(EffectType::Reverb.name(), "Reverb");
    }

    #[test]
    fn effect_type_all() {
        let all = EffectType::all();
        assert_eq!(all.len(), 39);
    }

    #[test]
    fn effect_info_serde_roundtrip() {
        let info = EffectInfo {
            grid: None,
            rack: None,
            id: EffectId::new(),
            effect_type: EffectType::Delay,
            bypass: false,
            params: vec![500.0, 0.5, 0.3],
            plugin: None,
            inactive_sidechains: Default::default(),
            sidechains: Vec::new(),
        };
        let json = serde_json::to_string(&info).unwrap();
        let loaded: EffectInfo = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded.effect_type, EffectType::Delay);
        assert_eq!(loaded.params.len(), 3);
        assert!(!loaded.bypass);
    }
    #[test]
    fn sidechain_route_roundtrips_and_legacy_effects_default_disconnected() {
        use crate::{
            id::TrackId,
            routing::{ExternalInputId, SidechainAssignment, SourceTap},
        };
        let legacy = serde_json::json!({"id":EffectId::new(), "effect_type":"Compressor", "bypass":false, "params":[]});
        let mut effect: EffectInfo = serde_json::from_value(legacy).unwrap();
        assert!(effect.sidechains.is_empty());
        effect.sidechains.push(SidechainAssignment {
            input_id: ExternalInputId(7),
            input_name: "Detector".into(),
            source: TrackId::new(),
            source_name: "Ghost kick".into(),
            tap: SourceTap::AfterEffects,
        });
        let loaded: EffectInfo =
            serde_json::from_str(&serde_json::to_string(&effect).unwrap()).unwrap();
        assert_eq!(loaded.sidechains, effect.sidechains);
    }
}
