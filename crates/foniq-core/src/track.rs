use std::path::PathBuf;

use crate::clip_stretch::ClipStretch;
use serde::{Deserialize, Serialize};

use crate::clip_timeline::FrameClipTimeline;
use crate::effect::EffectInfo;
use crate::id::{ClipId, TrackId};
use crate::midi::{InstrumentKind, TrackKind};
use crate::perform::SwingOffset;
use crate::time::frames_at_rate;
use crate::transient::TransientMarkers;
use crate::warp_marker::WarpMarkers;

mod fades;
pub mod gain_envelope;
pub use fades::{ClipFades, FadeCurve};
pub use gain_envelope::{EnvelopePoint, GainEnvelope};

/// Persisted hardware-input channel selection for an Audio Project Track.
/// Channel indexes are zero-based internally and presented as one-based labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum AudioInputRoute {
    Mono {
        channel: u16,
    },
    Stereo {
        left: u16,
    },
    /// Live post-device/post-fader output of one MIDI/instrument Project Track.
    Resample {
        track_id: TrackId,
    },
}

impl Default for AudioInputRoute {
    fn default() -> Self {
        Self::Mono { channel: 0 }
    }
}

impl std::fmt::Display for AudioInputRoute {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Mono { channel } => write!(formatter, "IN {}", channel + 1),
            Self::Stereo { left } => write!(formatter, "IN {}/{}", left + 1, left + 2),
            Self::Resample { .. } => formatter.write_str("RESAMPLE"),
        }
    }
}

impl AudioInputRoute {
    pub fn resample_source(self) -> Option<TrackId> {
        match self {
            Self::Resample { track_id } => Some(track_id),
            Self::Mono { .. } | Self::Stereo { .. } => None,
        }
    }

    pub fn is_hardware(self) -> bool {
        self.resample_source().is_none()
    }
}

/// Explicit input-monitoring behaviour for an Audio Project Track.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputMonitoring {
    #[default]
    Off,
    Auto,
    On,
}

/// Nondestructive gain applied by one Audio Clip before its Project Track.
///
/// Keeping the range in a value object prevents project files and editor
/// messages from creating gains the Inspector cannot represent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(transparent)]
pub struct ClipGainDb(f32);

impl ClipGainDb {
    pub const MIN: f32 = -70.0;
    pub const MAX: f32 = 24.0;

    pub fn new(db: f32) -> Option<Self> {
        db.is_finite().then(|| Self(db.clamp(Self::MIN, Self::MAX)))
    }

    pub const fn db(self) -> f32 {
        self.0
    }

    pub fn linear(self) -> f32 {
        10.0_f32.powf(self.0 / 20.0)
    }

    pub fn is_neutral(value: &Self) -> bool {
        value.0 == 0.0
    }
}

impl<'de> Deserialize<'de> for ClipGainDb {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let db = f32::deserialize(deserializer)?;
        Self::new(db).ok_or_else(|| serde::de::Error::custom("clip gain must be finite"))
    }
}

/// Nondestructive, duration-preserving Audio Clip pitch offset.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct ClipTranspose(i8);

impl ClipTranspose {
    pub const MIN: i8 = -48;
    pub const MAX: i8 = 48;

    pub fn new(semitones: i8) -> Self {
        Self(semitones.clamp(Self::MIN, Self::MAX))
    }

    pub const fn semitones(self) -> i8 {
        self.0
    }

    pub const fn is_neutral(value: &Self) -> bool {
        value.0 == 0
    }
}

impl<'de> Deserialize<'de> for ClipTranspose {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let semitones = i8::deserialize(deserializer)?;
        Ok(Self::new(semitones))
    }
}

impl InputMonitoring {
    pub const ALL: [Self; 3] = [Self::Off, Self::Auto, Self::On];
}

impl std::fmt::Display for InputMonitoring {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Off => "OFF",
            Self::Auto => "AUTO",
            Self::On => "ON",
        })
    }
}

/// Credential-free identity retained after external media becomes project-owned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Hash)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MediaProvenance {
    Local {
        source_path: PathBuf,
    },
    Remote {
        provider: String,
        connection_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        connection_name: Option<String>,
        source_id: String,
        source_path: String,
        revision: Option<String>,
    },
}

impl MediaProvenance {
    pub fn display_label(&self) -> String {
        match self {
            Self::Local { source_path } => source_path.display().to_string(),
            Self::Remote {
                connection_id,
                connection_name,
                source_path,
                ..
            } => format!(
                "{} · {source_path}",
                connection_name.as_deref().unwrap_or(connection_id)
            ),
        }
    }
}

/// Canonical reference to media outside the project file.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MediaSourceRef {
    LocalFile {
        path: PathBuf,
    },
    /// Project-owned bytes copied to a staging area before the first save.
    /// This reference must never survive in a committed project document.
    StagedProjectMedia {
        id: String,
        file_name: String,
        staging_path: PathBuf,
        source_path: PathBuf,
    },
    /// Remote bytes copied out of disposable Media Cache into managed staging.
    /// Provider identity is descriptive provenance, never a playback path.
    StagedRemoteProjectMedia {
        id: String,
        file_name: String,
        staging_path: PathBuf,
        provenance: Box<MediaProvenance>,
    },
    /// Playback-critical media embedded in a Project Format V1 container.
    ProjectMedia {
        id: String,
        file_name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        provenance: Option<Box<MediaProvenance>>,
    },
    DropboxFile {
        path_lower: String,
        display_path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rev: Option<String>,
    },
}

impl MediaSourceRef {
    pub fn display_name(&self) -> String {
        match self {
            MediaSourceRef::LocalFile { path } => path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string()),
            MediaSourceRef::StagedProjectMedia { file_name, .. }
            | MediaSourceRef::StagedRemoteProjectMedia { file_name, .. }
            | MediaSourceRef::ProjectMedia { file_name, .. } => file_name.clone(),
            MediaSourceRef::DropboxFile { display_path, .. } => PathBuf::from(display_path)
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| display_path.clone()),
        }
    }

    pub fn provenance(&self) -> Option<&MediaProvenance> {
        match self {
            Self::StagedProjectMedia { .. } => None,
            Self::StagedRemoteProjectMedia { provenance, .. } => Some(provenance.as_ref()),
            Self::ProjectMedia { provenance, .. } => provenance.as_deref(),
            Self::LocalFile { .. } | Self::DropboxFile { .. } => None,
        }
    }
}

/// The rack stores four banks while the UI exposes one 4x4 bank at a time.
pub const DRUM_RACK_BANK_SIZE: usize = 16;
pub const DRUM_RACK_BANK_COUNT: usize = 4;
pub const DRUM_RACK_PAD_COUNT: usize = DRUM_RACK_BANK_SIZE * DRUM_RACK_BANK_COUNT;
pub const DRUM_RACK_BASE_NOTE: u8 = 36;
pub const DRUM_PAD_DEFAULT_FADE_MS: f32 = 3.0;

fn default_drum_pad_fade_ms() -> f32 {
    DRUM_PAD_DEFAULT_FADE_MS
}

pub const fn drum_rack_pad_pitch(pad_index: usize) -> Option<u8> {
    if pad_index < DRUM_RACK_PAD_COUNT {
        Some(DRUM_RACK_BASE_NOTE + pad_index as u8)
    } else {
        None
    }
}

pub const fn drum_rack_pad_index(pitch: u8) -> Option<usize> {
    if pitch >= DRUM_RACK_BASE_NOTE && pitch < DRUM_RACK_BASE_NOTE + DRUM_RACK_PAD_COUNT as u8 {
        Some((pitch - DRUM_RACK_BASE_NOTE) as usize)
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrumPadState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub source: Option<MediaSourceRef>,
    pub gain: f32,
    pub pan: f32,
    pub start: f32,
    pub end: f32,
    /// The pad's attack, in milliseconds.
    #[serde(default = "default_drum_pad_fade_ms")]
    pub fade_in_ms: f32,
    /// The pad's release, in milliseconds, which a one-shot also fades out
    /// over at its end.
    #[serde(default = "default_drum_pad_fade_ms")]
    pub fade_out_ms: f32,
    pub coarse_tune: i8,
    pub fine_tune: f32,
    pub one_shot: bool,
    pub choke_group: Option<u8>,
    /// The pad's Sampler controls, by index. Pads saved before each pad was
    /// a Sampler have none; their gain through one-shot fields stand in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<f32>,
}

impl Default for DrumPadState {
    fn default() -> Self {
        Self {
            name: None,
            source: None,
            gain: 1.0,
            pan: 0.0,
            start: 0.0,
            end: 1.0,
            fade_in_ms: DRUM_PAD_DEFAULT_FADE_MS,
            fade_out_ms: DRUM_PAD_DEFAULT_FADE_MS,
            coarse_tune: 0,
            fine_tune: 0.0,
            one_shot: true,
            choke_group: None,
            params: Vec::new(),
        }
    }
}

/// One zone of a multisample Sampler as the project holds it: a sample and
/// the keys and velocities it plays on, tuned from its root.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SamplerZoneInfo {
    pub source: MediaSourceRef,
    pub root: u8,
    pub key_low: u8,
    pub key_high: u8,
    pub velocity_low: u8,
    pub velocity_high: u8,
}

/// Persisted state for native instruments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InstrumentStateInfo {
    SubtractiveSynth {
        params: Vec<f32>,
    },
    WavetableSynth {
        params: Vec<f32>,
    },
    FmSynth {
        params: Vec<f32>,
    },
    PluckedString {
        params: Vec<f32>,
    },
    AnalogDrums {
        params: Vec<f32>,
    },
    Mallets {
        params: Vec<f32>,
    },
    HybridSynth {
        params: Vec<f32>,
        /// The wavetable file imported onto the oscillator.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        table: Option<MediaSourceRef>,
    },
    GranularSynth {
        params: Vec<f32>,
    },
    Grid {
        params: Vec<f32>,
        patch: crate::grid::GridPatch,
    },
    Sampler {
        params: Vec<f32>,
        source: Option<MediaSourceRef>,
        /// The zones of a multisample, beside the main sample.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        zones: Vec<SamplerZoneInfo>,
        /// Slice cuts placed by hand, as shares of the sample; `None` cuts
        /// where the slice controls say.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cuts: Option<Vec<f32>>,
    },
    DrumRack {
        pads: Vec<DrumPadState>,
    },
}

/// The longest Track Delay, in milliseconds.
pub const MAX_TRACK_DELAY_MS: f32 = 100.0;

/// A Track Delay as the engine and the files may hold it: finite and within
/// `0..=MAX_TRACK_DELAY_MS`.
pub fn clamp_track_delay_ms(milliseconds: f32) -> f32 {
    if milliseconds.is_finite() {
        milliseconds.clamp(0.0, MAX_TRACK_DELAY_MS)
    } else {
        0.0
    }
}

/// Where a Track's notes go on hardware: one of the project's MIDI output
/// ports, on one MIDI channel. The port is a slot of the list the project
/// keeps (`foniq_engine::midi_out::MIDI_OUT_SLOTS`), not a device name, so the
/// project still opens on a machine where the device has another name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackMidiOutput {
    pub slot: u8,
    /// 0 to 15, shown as 1 to 16.
    pub channel: u8,
}

impl TrackMidiOutput {
    pub const SLOTS: u8 = 8;

    /// A slot and channel in range; anything outside is brought back in.
    pub fn new(slot: u8, channel: u8) -> Self {
        Self {
            slot: slot.min(Self::SLOTS - 1),
            channel: channel.min(15),
        }
    }
}

fn is_no_delay(milliseconds: &f32) -> bool {
    *milliseconds == 0.0
}

impl TrackInfo {
    /// The files the channel's Grid Samplers play, in its instrument and its
    /// effects.
    pub fn grid_samples(&self) -> impl Iterator<Item = &crate::grid::GridSample> {
        let instrument = match &self.native_instrument {
            Some(InstrumentStateInfo::Grid { patch, .. }) => Some(&patch.samples),
            _ => None,
        };
        let effects = self
            .effects
            .iter()
            .filter_map(|effect| effect.grid.as_ref());
        instrument
            .into_iter()
            .flatten()
            .chain(effects.flat_map(|patch| &patch.samples))
    }

    /// [`Self::grid_samples`], to be changed.
    pub fn grid_samples_mut(&mut self) -> impl Iterator<Item = &mut crate::grid::GridSample> {
        let instrument = match &mut self.native_instrument {
            Some(InstrumentStateInfo::Grid { patch, .. }) => Some(&mut patch.samples),
            _ => None,
        };
        let effects = self
            .effects
            .iter_mut()
            .filter_map(|effect| effect.grid.as_mut());
        instrument
            .into_iter()
            .flatten()
            .chain(effects.flat_map(|patch| &mut patch.samples))
    }
}

/// Serializable track metadata shared between engine and UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackInfo {
    pub id: TrackId,
    pub name: String,
    pub gain: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    /// Hardware Audio Input routing. Meaningful only for Audio Tracks.
    #[serde(default)]
    pub audio_input_route: AudioInputRoute,
    /// Hardware input monitoring. Track arm itself remains runtime state.
    #[serde(default)]
    pub input_monitoring: InputMonitoring,
    /// Optional adjustment combined with the Project Swing amount for
    /// generated events on this Project Track.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swing_offset: Option<SwingOffset>,
    /// Track Delay in milliseconds: the whole track sounds this much later,
    /// sends included, and the delay is not compensated. 0 = off.
    #[serde(default, skip_serializing_if = "is_no_delay")]
    pub track_delay_ms: f32,
    /// The hardware port and channel this Track's notes are also sent to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi_output: Option<TrackMidiOutput>,
    #[serde(default)]
    pub effects: Vec<EffectInfo>,
    #[serde(default)]
    pub kind: TrackKind,
    #[serde(default)]
    pub color_index: u8,
    #[serde(default)]
    pub instrument: Option<InstrumentKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_instrument: Option<InstrumentStateInfo>,
    /// Third-party plugin instrument on this track, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin_instrument: Option<crate::effect::PluginDeviceInfo>,
    /// Automation lanes on this track.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub automation: Vec<crate::automation::AutomationLane>,
    /// Post-fader send amounts into buses: `(bus id, 0..1)`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sends: Vec<(TrackId, f32)>,
    /// Buses whose send is taken before the fader and pan.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pre_fader_sends: Vec<TrackId>,
    /// The group this track mixes into instead of the master.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<TrackId>,
    /// This bus is a group of tracks rather than a return.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_group: bool,
    /// A group shown folded: its members are hidden in Arrange.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub folded: bool,
    /// The audio clip standing for this track while it is frozen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frozen_clip: Option<ClipId>,
    /// The MIDI effects ahead of the instrument.
    #[serde(
        default,
        skip_serializing_if = "crate::midi_effects::MidiEffects::is_neutral"
    )]
    pub midi_effects: crate::midi_effects::MidiEffects,
    /// Another track whose played notes this MIDI track also plays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi_from: Option<crate::midi_from::MidiFrom>,
    /// The track's modulators and what they move.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modulators: Vec<crate::modulation::Modulator>,
}

impl TrackInfo {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: TrackId::new(),
            name: name.into(),
            gain: crate::constants::DEFAULT_TRACK_GAIN,
            pan: crate::constants::DEFAULT_TRACK_PAN,
            mute: false,
            solo: false,
            audio_input_route: AudioInputRoute::default(),
            input_monitoring: InputMonitoring::default(),
            swing_offset: None,
            track_delay_ms: 0.0,
            midi_output: None,
            effects: Vec::new(),
            kind: TrackKind::default(),
            color_index: 0,
            instrument: None,
            native_instrument: None,
            plugin_instrument: None,
            automation: Vec::new(),
            sends: Vec::new(),
            pre_fader_sends: Vec::new(),
            output: None,
            is_group: false,
            folded: false,
            frozen_clip: None,
            midi_effects: Default::default(),
            midi_from: None,
            modulators: Vec::new(),
        }
    }
}

/// Direction in which an Audio Clip traverses its resolved visible playback.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipPlaybackDirection {
    #[default]
    Forward,
    Reverse,
}

impl ClipPlaybackDirection {
    pub const fn toggled(self) -> Self {
        match self {
            Self::Forward => Self::Reverse,
            Self::Reverse => Self::Forward,
        }
    }

    pub const fn map_clip_frame(self, clip_frame: u64, duration: u64) -> u64 {
        match self {
            Self::Forward => clip_frame,
            Self::Reverse => duration.saturating_sub(1).saturating_sub(clip_frame),
        }
    }

    pub const fn is_forward(value: &Self) -> bool {
        matches!(value, Self::Forward)
    }
}

/// Serializable clip metadata shared between engine and UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipInfo {
    pub id: ClipId,
    pub track_id: TrackId,
    pub name: String,
    /// Position on the timeline in samples.
    pub position: u64,
    /// Offset into the source audio in samples.
    pub source_offset: u64,
    /// Initial playback position inside the source window. Older projects
    /// omit it and inherit `source_offset` when loaded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_marker: Option<u64>,
    /// Duration in samples.
    pub duration: u64,
    /// Canonical external media source reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<MediaSourceRef>,
    /// Legacy local path kept for backward compatibility with older projects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_path: Option<PathBuf>,
    #[serde(default)]
    pub loop_enabled: bool,
    #[serde(default)]
    pub loop_start: u64,
    #[serde(default)]
    pub loop_end: u64,
    /// Nondestructive per-Clip gain before the Project Track channel strip.
    #[serde(default, skip_serializing_if = "ClipGainDb::is_neutral")]
    pub gain_db: ClipGainDb,
    /// Fade lengths at the visible Clip edges.
    #[serde(default, skip_serializing_if = "ClipFades::is_neutral")]
    pub fades: ClipFades,
    /// A gain envelope drawn along the Clip, with curved segments.
    #[serde(default, skip_serializing_if = "GainEnvelope::is_neutral")]
    pub gain_envelope: GainEnvelope,
    /// Nondestructive traversal direction over the resolved Clip playback.
    #[serde(default, skip_serializing_if = "ClipPlaybackDirection::is_forward")]
    pub playback_direction: ClipPlaybackDirection,
    /// Source-frame Transient Markers used by later Warp and Slice operations.
    #[serde(default, skip_serializing_if = "TransientMarkers::is_neutral")]
    pub transient_markers: TransientMarkers,
    /// Piecewise source-to-Clip timing map. Empty means identity timing.
    #[serde(default, skip_serializing_if = "WarpMarkers::is_neutral")]
    pub warp_markers: WarpMarkers,
    /// Duration-preserving pitch offset in semitones.
    #[serde(default, skip_serializing_if = "ClipTranspose::is_neutral")]
    pub transpose: ClipTranspose,
    /// Pitch-preserving length change, over the natural or warped length.
    #[serde(default, skip_serializing_if = "ClipStretch::is_default")]
    pub stretch: ClipStretch,
    /// Nominal BPM of the underlying sample, set either by BPM
    /// detection or manually. Drives warp ratio calculations and is
    /// independent of the project tempo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_bpm: Option<f64>,
    /// Whether the clip's audio has been time-stretched to fit the
    /// project tempo.
    #[serde(default, skip_serializing_if = "skip_if_false")]
    pub warped: bool,
    /// Project BPM the current warped audio was stretched to. Used to
    /// flag staleness when the project tempo changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warped_to_bpm: Option<f64>,
    /// Per-clip color override from the clip's context menu; `None` falls
    /// back to the track's color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_index: Option<u8>,
    /// The take lane holding this Clip. A take is kept, not played.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub take_lane: Option<u32>,
    /// Switched off by the user: the clip stays in the project and plays
    /// nothing.
    #[serde(default, skip_serializing_if = "skip_if_false")]
    pub muted: bool,
}

fn skip_if_false(b: &bool) -> bool {
    !b
}

impl ClipInfo {
    /// The end position of this clip on the timeline (position + duration).
    pub fn end_position(&self) -> u64 {
        self.position.saturating_add(self.duration)
    }

    /// Resolve the persisted Start marker into the playable source window.
    /// Legacy projects begin at Source In, matching pre-marker playback.
    pub fn resolved_start_marker(&self, source_frames: u64) -> u64 {
        let source_end = self
            .source_offset
            .saturating_add(self.duration)
            .min(source_frames);
        FrameClipTimeline::new(
            self.start_marker.unwrap_or(self.source_offset),
            self.loop_start,
            self.loop_end,
            self.duration,
            self.loop_enabled,
        )
        .clamp_start(
            self.start_marker.unwrap_or(self.source_offset),
            self.source_offset,
            source_end,
        )
    }

    pub fn resolved_source(&self) -> Option<&MediaSourceRef> {
        self.source.as_ref()
    }

    /// Re-count every frame this clip holds for audio running at `to_rate`
    /// instead of `from_rate`, so it plays the same sound at the same time.
    pub fn convert_sample_rate(&mut self, from_rate: u32, to_rate: u32) {
        if from_rate == to_rate || from_rate == 0 || to_rate == 0 {
            return;
        }
        let at = |frames| frames_at_rate(frames, from_rate, to_rate);
        let ratio = f64::from(to_rate) / f64::from(from_rate);
        let old_duration = self.duration;
        self.position = at(self.position);
        self.source_offset = at(self.source_offset);
        self.start_marker = self.start_marker.map(at);
        self.duration = at(self.duration);
        self.loop_start = at(self.loop_start);
        self.loop_end = at(self.loop_end);
        self.fades = self.fades.scaled(old_duration, self.duration);
        self.transient_markers.scale_source_frames(ratio, u64::MAX);
        let warp_timeline_end = at(self.warp_markers.timeline_end(0));
        self.warp_markers
            .scale_frames(ratio, ratio, u64::MAX, warp_timeline_end);
    }
}

#[cfg(test)]
#[path = "track_tests.rs"]
mod tests;
