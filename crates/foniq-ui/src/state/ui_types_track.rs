//! The project track as the interface sees it.

use super::*;

/// A project-wide track/channel as represented in the UI.
///
/// Musical timeline content deliberately does not live here. Arrange (and,
/// later, each Perform Section) associates its own [`TrackTimelineContent`]
/// with this track's stable [`TrackId`].
#[derive(Debug, Clone)]
pub struct ProjectTrack {
    pub id: TrackId,
    pub name: String,
    pub gain: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub audio_input_route: AudioInputRoute,
    pub input_monitoring: InputMonitoring,
    /// Another track whose played notes this MIDI track also plays.
    pub midi_from: Option<foniq_core::midi_from::MidiFrom>,
    pub swing_offset: Option<foniq_core::perform::SwingOffset>,
    /// Track Delay in milliseconds (0 = off); see `TrackInfo::track_delay_ms`.
    pub track_delay_ms: f32,
    /// Hardware port and channel this track's notes are also sent to.
    pub midi_output: Option<foniq_core::track::TrackMidiOutput>,
    pub peak_l: f32,
    pub peak_r: f32,
    pub effects: Vec<UiEffect>,
    /// Post-fader send amounts into buses: `(bus id, 0..1)`.
    pub sends: Vec<(TrackId, f32)>,
    /// Buses this track sends to before its fader and pan.
    pub pre_fader_sends: Vec<TrackId>,
    /// The group this track mixes into instead of the master.
    pub output: Option<TrackId>,
    /// This bus is a group of tracks rather than a return.
    pub is_group: bool,
    /// A group shown folded: its members are hidden in Arrange.
    pub folded: bool,
    /// The audio clip standing for this track while it is frozen.
    pub frozen_clip: Option<ClipId>,
    /// The MIDI effects ahead of the instrument.
    pub midi_effects: foniq_core::midi_effects::MidiEffects,
    /// The channel's modulators and what they move.
    pub modulators: Vec<foniq_core::modulation::Modulator>,
    pub kind: TrackKind,
    pub color_index: u8,
    pub has_instrument: bool,
    pub instrument_kind: Option<InstrumentKind>,
    pub sample_name: Option<String>,
    pub sample_source: Option<MediaSourceRef>,
    /// Decoded audio for the sampler, kept UI-side so offline bounce can
    /// re-seed a fresh sampler instance.
    pub sample_audio: Option<Arc<DecodedAudio>>,
    /// The zones of a multisample Sampler, in the order the engine holds
    /// them.
    pub sample_zones: Vec<UiSampleZone>,
    /// Saved zones whose file was missing at load, saved back as they were.
    /// They go with the track's zones: cleared and undone together.
    pub missing_zones: Vec<foniq_core::track::SamplerZoneInfo>,
    /// Slice cuts placed by hand; `None` while the slice controls place them.
    pub sample_cuts: Option<Vec<f32>>,
    pub instrument_params: Vec<f32>,
    /// The patch of a Grid instrument.
    pub grid: Option<foniq_core::grid::GridPatch>,
    pub drum_rack_pads: Vec<UiDrumPad>,
    pub selected_drum_pad: usize,
    /// Display name for external plugin instruments (e.g. "Dexed", "Surge XT").
    pub plugin_instrument_name: Option<String>,
    /// Persistent identity of the plugin instrument, if any.
    pub plugin_instrument_ref: Option<foniq_core::effect::PluginDeviceInfo>,
    /// Parameters of the plugin instrument (leaked 'static by the
    /// wrapper); empty for built-in instruments.
    pub plugin_instrument_descriptors: &'static [foniq_core::effect::ParamDescriptor],
    /// Whether the plugin instrument has a native GUI.
    pub has_plugin_instrument_gui: bool,
    pub instrument_latency_samples: Option<u32>,
}

/// Compatibility name used by older view-only modules. It resolves to the
/// project-owned channel model and cannot carry Arrange Timeline Content.
pub type UiTrack = ProjectTrack;

impl ProjectTrack {
    pub fn has_device_room(&self) -> bool {
        self.effects.len() < foniq_engine::mixer::DEVICE_CHAIN_CAPACITY
    }

    pub fn is_playable_midi_target(&self) -> bool {
        self.kind.is_midi() && self.has_instrument
    }

    pub fn new(id: TrackId, name: String, color_index: u8) -> Self {
        Self {
            grid: None,
            id,
            name,
            gain: 1.0,
            pan: 0.5,
            mute: false,
            solo: false,
            audio_input_route: AudioInputRoute::default(),
            input_monitoring: InputMonitoring::default(),
            midi_from: None,
            swing_offset: None,
            track_delay_ms: 0.0,
            midi_output: None,
            peak_l: 0.0,
            peak_r: 0.0,
            effects: Vec::new(),
            sends: Vec::new(),
            pre_fader_sends: Vec::new(),
            output: None,
            is_group: false,
            folded: false,
            frozen_clip: None,
            midi_effects: Default::default(),
            modulators: Vec::new(),
            kind: TrackKind::Audio,
            color_index,
            has_instrument: false,
            instrument_kind: None,
            sample_name: None,
            sample_source: None,
            sample_audio: None,
            sample_zones: Vec::new(),
            missing_zones: Vec::new(),
            sample_cuts: None,
            instrument_params: Vec::new(),
            drum_rack_pads: default_drum_rack_pads(),
            selected_drum_pad: 0,
            plugin_instrument_name: None,
            plugin_instrument_ref: None,
            plugin_instrument_descriptors: &[],
            has_plugin_instrument_gui: false,
            instrument_latency_samples: None,
        }
    }

    pub fn new_instrument(id: TrackId, name: String, kind: TrackKind, color_index: u8) -> Self {
        let (has_instrument, instrument_kind) = match kind {
            TrackKind::Instrument(ik) => (true, Some(ik)),
            _ => (false, None),
        };
        Self {
            grid: None,
            id,
            name,
            gain: 1.0,
            pan: 0.5,
            mute: false,
            solo: false,
            audio_input_route: AudioInputRoute::default(),
            input_monitoring: InputMonitoring::default(),
            midi_from: None,
            swing_offset: None,
            track_delay_ms: 0.0,
            midi_output: None,
            peak_l: 0.0,
            peak_r: 0.0,
            effects: Vec::new(),
            sends: Vec::new(),
            pre_fader_sends: Vec::new(),
            output: None,
            is_group: false,
            folded: false,
            frozen_clip: None,
            midi_effects: Default::default(),
            modulators: Vec::new(),
            kind,
            color_index,
            has_instrument,
            instrument_kind,
            sample_name: None,
            sample_source: None,
            sample_audio: None,
            sample_zones: Vec::new(),
            missing_zones: Vec::new(),
            sample_cuts: None,
            instrument_params: Vec::new(),
            drum_rack_pads: default_drum_rack_pads(),
            selected_drum_pad: 0,
            plugin_instrument_name: None,
            plugin_instrument_ref: None,
            plugin_instrument_descriptors: &[],
            has_plugin_instrument_gui: false,
            instrument_latency_samples: has_instrument.then_some(0),
        }
    }
}
