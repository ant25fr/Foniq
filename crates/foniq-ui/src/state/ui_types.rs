//! UI-side data types for tracks, clips, devices, and grids.

use super::default_drum_rack_pads;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::clip_timeline::{BeatClipTimeline, FrameClipTimeline};
use foniq_core::effect::{EffectType, ParamDescriptor};
use foniq_core::id::{ClipId, EffectId, TrackId};
use foniq_core::meter::MeterMap;
use foniq_core::midi::{InstrumentKind, MidiNote, TrackKind, NOTE_CONTENT_END_BEATS};
use foniq_core::track::{
    AudioInputRoute, ClipFades, ClipGainDb, ClipPlaybackDirection, ClipTranspose, DrumPadState,
    InputMonitoring, MediaSourceRef,
};
use foniq_core::transient::TransientMarkers;
use foniq_core::warp_marker::WarpMarkers;

/// A clip as represented in the UI.
#[derive(Debug, Clone)]
pub struct UiClip {
    pub id: ClipId,
    pub name: String,
    pub audio: Arc<DecodedAudio>,
    pub source: MediaSourceRef,
    /// Position on the timeline in samples.
    pub position: u64,
    /// Offset into the source audio in samples.
    pub source_offset: u64,
    /// Initial playback position. This may differ from `loop_start`, allowing
    /// an intro or pickup to play once before the loop repeats.
    pub start_marker: u64,
    /// Duration in samples.
    pub duration: u64,
    // Looping
    pub loop_enabled: bool,
    pub loop_start: u64,
    pub loop_end: u64,
    pub gain_db: ClipGainDb,
    pub fades: ClipFades,
    pub gain_envelope: foniq_core::track::GainEnvelope,
    pub playback_direction: ClipPlaybackDirection,
    pub transient_markers: TransientMarkers,
    pub warp_markers: WarpMarkers,
    pub transpose: ClipTranspose,
    /// Pitch-preserving length change; see [`ClipStretch`].
    pub stretch: foniq_core::clip_stretch::ClipStretch,
    /// Nominal BPM of the underlying sample. `None` until detected or
    /// entered manually.
    pub original_bpm: Option<f64>,
    /// Whether `audio` has been time-stretched to fit the project
    /// tempo.
    pub warped: bool,
    /// Project BPM the current warped audio was stretched to. Used to
    /// flag staleness in the timeline when the project tempo changes.
    pub warped_to_bpm: Option<f64>,
    /// Per-clip color override from the clip's context menu; `None` falls
    /// back to the track's color.
    pub color_index: Option<u8>,
    /// Switched off: the clip stays on the timeline and plays nothing.
    pub muted: bool,
    /// Un-warped source audio, retained so the UI can re-warp to a new
    /// project BPM or clear the warp without re-decoding. Populated on
    /// import or on first warp. Not persisted: on reload the UI
    /// re-decodes from the source and re-warps.
    pub original_audio: Option<Arc<DecodedAudio>>,
}

/// Decoded audio compares by buffer identity: comparing samples would scan
/// whole recordings, and every edit that changes audio installs a new buffer.
impl PartialEq for UiClip {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            id,
            name,
            audio,
            source,
            position,
            source_offset,
            start_marker,
            duration,
            loop_enabled,
            loop_start,
            loop_end,
            gain_db,
            fades,
            gain_envelope,
            playback_direction,
            transient_markers,
            warp_markers,
            transpose,
            original_bpm,
            warped,
            warped_to_bpm,
            color_index,
            muted,
            original_audio,
            stretch,
        } = self;
        *id == other.id
            && Arc::ptr_eq(audio, &other.audio)
            && *position == other.position
            && *source_offset == other.source_offset
            && *start_marker == other.start_marker
            && *duration == other.duration
            && *loop_enabled == other.loop_enabled
            && *loop_start == other.loop_start
            && *loop_end == other.loop_end
            && *gain_db == other.gain_db
            && *fades == other.fades
            && *gain_envelope == other.gain_envelope
            && *playback_direction == other.playback_direction
            && *warp_markers == other.warp_markers
            && *name == other.name
            && *source == other.source
            && *transient_markers == other.transient_markers
            && *transpose == other.transpose
            && *stretch == other.stretch
            && *original_bpm == other.original_bpm
            && *warped == other.warped
            && *warped_to_bpm == other.warped_to_bpm
            && *color_index == other.color_index
            && *muted == other.muted
            && same_audio(original_audio, &other.original_audio)
    }
}

pub(super) fn same_audio(
    left: &Option<Arc<DecodedAudio>>,
    right: &Option<Arc<DecodedAudio>>,
) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => Arc::ptr_eq(left, right),
        (left, right) => left.is_none() && right.is_none(),
    }
}

/// Where a Clip sits on its lane, in beats.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipSpan {
    pub start_beats: f64,
    pub length_beats: f64,
}

impl ClipSpan {
    pub fn end_beats(self) -> f64 {
        self.start_beats + self.length_beats
    }
}

impl UiClip {
    pub fn span(&self, samples_per_beat: f64) -> ClipSpan {
        ClipSpan {
            start_beats: self.position as f64 / samples_per_beat,
            length_beats: self.duration as f64 / samples_per_beat,
        }
    }

    pub(crate) fn source_end(&self) -> u64 {
        self.warp_markers.source_end(
            self.source_offset
                .saturating_add(self.duration)
                .min(self.audio.num_frames() as u64),
        )
    }

    /// The length `requested` may actually take, as an unlooped Clip stops
    /// where its sample runs out.
    pub(crate) fn playable_duration(&self, requested: u64) -> u64 {
        if self.loop_enabled {
            return requested;
        }
        let frames = self.audio.num_frames() as u64;
        let longest = (self.warp_timeline_end() + frames.saturating_sub(self.source_end()))
            .saturating_sub(self.start_marker.saturating_sub(self.source_offset));
        requested.min(longest)
    }

    /// Change the length to `requested`, or as near as the sample allows,
    /// moving the right edge.
    pub(crate) fn resize(&mut self, requested: u64) {
        let new_duration = self.playable_duration(requested);
        let old_mapping_end = self.warp_timeline_end();
        let new_mapping_end =
            new_duration.min((self.audio.num_frames() as u64).saturating_sub(self.source_offset));
        self.warp_markers = self.warp_markers.resized_timeline(
            old_mapping_end,
            new_mapping_end,
            self.source_offset,
            self.audio.num_frames() as u64,
        );
        // The envelope keeps its place on the sound: a shorter Clip cuts it,
        // a longer one holds its last level.
        if self.duration > 0 && new_duration != self.duration {
            self.gain_envelope = self
                .gain_envelope
                .segment(0.0, (new_duration as f64 / self.duration as f64) as f32);
        }
        self.duration = new_duration;
        self.clamp_fades_to_clip();
        self.clamp_start_to_source();
        if self.loop_enabled {
            self.clamp_loop_to_warp_map();
        }
        self.transient_markers
            .retain_source_range(self.source_offset, self.source_end());
    }

    pub(crate) fn warp_timeline_end(&self) -> u64 {
        let identity_end = self
            .duration
            .min((self.audio.num_frames() as u64).saturating_sub(self.source_offset));
        self.warp_markers.timeline_end(identity_end)
    }

    pub(crate) fn timeline(&self) -> FrameClipTimeline {
        FrameClipTimeline::new(
            self.start_marker,
            self.loop_start,
            self.loop_end,
            self.duration,
            self.loop_enabled,
        )
    }

    /// Only a loop lets the start marker sit past the clip end, so the
    /// marker returns to the clip start with the region it was bounded by.
    pub(crate) fn reset_loop_region_to_clip(&mut self) {
        let end = self.source_offset.saturating_add(self.duration);
        if self.start_marker >= end {
            self.start_marker = self.source_offset;
        }
        self.loop_start = self.start_marker;
        self.loop_end = end;
    }

    /// The loop region outlives its loop being off, as Ableton keeps a clip's
    /// loop brace, so turning it back on loops the same region.
    pub(crate) fn set_loop_enabled(&mut self, enabled: bool) {
        self.loop_enabled = enabled;
        if enabled && !self.accepts_loop_region(self.loop_start, self.loop_end) {
            self.reset_loop_region_to_clip();
        }
    }

    pub(crate) fn loop_content_start(&self) -> u64 {
        FrameClipTimeline::loop_content_start(self.source_offset, &self.warp_markers)
    }

    pub(crate) fn loop_content_end(&self) -> u64 {
        FrameClipTimeline::loop_content_end(
            self.source_offset,
            self.audio.num_frames() as u64,
            &self.warp_markers,
        )
    }

    /// The frames the audio editor spans: from where the loop may begin to
    /// the furthest it may reach, or to the clip's end where an unlooped
    /// clip runs on into silence.
    pub(crate) fn editor_frames(&self) -> (u64, u64) {
        let reach = self.loop_content_end();
        let end = if self.loop_enabled {
            reach
        } else {
            reach.max(self.source_offset.saturating_add(self.duration))
        };
        (self.loop_content_start(), end)
    }

    /// Resizing a warped clip resizes its Warp Marker map, which can cut the
    /// loop. A map also anchors the loop's start to the clip's window: a
    /// region reaching before it would replay the window's start at every
    /// turn and refuse to be dragged.
    pub(crate) fn clamp_loop_to_warp_map(&mut self) {
        if self.warp_markers.is_empty() {
            return;
        }
        self.loop_end = self.loop_end.min(self.loop_content_end());
        let content_start = self.loop_content_start();
        if self.loop_end <= self.loop_start.max(content_start) || self.start_marker >= self.loop_end
        {
            self.reset_loop_region_to_clip();
        } else {
            self.loop_start = self.loop_start.max(content_start);
        }
    }

    pub(crate) fn clamp_start_to_source(&mut self) {
        let source_end = self
            .source_offset
            .saturating_add(self.duration)
            .min(self.audio.num_frames() as u64);
        self.start_marker =
            self.timeline()
                .clamp_start(self.start_marker, self.source_offset, source_end);
    }

    pub(crate) fn set_start_marker(&mut self, start_marker: u64) -> bool {
        let source_end = self
            .source_offset
            .saturating_add(self.duration)
            .min(self.audio.num_frames() as u64);
        let valid = self
            .timeline()
            .accepts_start(start_marker, self.source_offset, source_end);
        if !valid || start_marker == self.start_marker {
            return false;
        }
        self.start_marker = start_marker;
        true
    }

    fn accepts_loop_region(&self, start: u64, end: u64) -> bool {
        start >= self.loop_content_start()
            && start < end
            && end <= self.loop_content_end()
            && self.start_marker < end
    }

    pub(crate) fn set_loop_region(&mut self, start: u64, end: u64) -> bool {
        if !self.accepts_loop_region(start, end) || (start, end) == (self.loop_start, self.loop_end)
        {
            return false;
        }
        self.loop_start = start;
        self.loop_end = end;
        true
    }

    /// A loop region may reach past the clip end, so new source bounds only
    /// pull its start up to the source start; a region that still does not
    /// fit becomes the clip's.
    pub(crate) fn fit_loop_region_to_source(&mut self) {
        let start = self.loop_start.max(self.source_offset);
        if self.accepts_loop_region(start, self.loop_end) {
            self.loop_start = start;
        } else {
            self.reset_loop_region_to_clip();
        }
    }

    pub(crate) fn clamp_fades_to_clip(&mut self) {
        self.fades = self.fades.clamped_to(self.duration);
    }

    #[cfg(test)]
    pub(crate) fn source_frame_at(&self, clip_frame: u64) -> u64 {
        self.source_frame_position_at(clip_frame).round() as u64
    }

    pub(crate) fn source_frame_position_at(&self, clip_frame: u64) -> f64 {
        let timeline_frame = self.timeline().source_at(
            self.playback_direction
                .map_clip_frame(clip_frame, self.duration),
        );
        if self.warp_markers.is_empty() {
            return timeline_frame as f64;
        }
        self.warp_markers.source_at_timeline(
            timeline_frame.saturating_sub(self.source_offset) as f64,
            self.source_offset,
            self.warp_timeline_end(),
        )
    }

    pub(crate) fn has_same_audible_geometry(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.audio, &other.audio)
            && self.duration == other.duration
            && self.source_offset == other.source_offset
            && self.start_marker == other.start_marker
            && self.loop_enabled == other.loop_enabled
            && self.loop_start == other.loop_start
            && self.loop_end == other.loop_end
            && self.gain_db == other.gain_db
            && self.fades == other.fades
            && self.playback_direction == other.playback_direction
            && self.warp_markers == other.warp_markers
            && self.transpose == other.transpose
            && self.warped == other.warped
            && self.warped_to_bpm == other.warped_to_bpm
    }

    pub(crate) fn timeline_frame_at_source(&self, source_frame: u64) -> u64 {
        self.warp_markers
            .timeline_at_source(source_frame as f64, self.source_offset, self.source_end())
            .round() as u64
    }

    pub(crate) fn warp_geometry_for_fragment(
        &self,
        local_start: u64,
        duration: u64,
    ) -> (u64, u64, WarpMarkers) {
        let phase = match self.playback_direction {
            ClipPlaybackDirection::Forward => local_start,
            ClipPlaybackDirection::Reverse => self
                .duration
                .saturating_sub(local_start)
                .saturating_sub(duration),
        };
        let timeline_start = self.timeline().source_at(phase);
        if self.warp_markers.is_empty() {
            return (timeline_start, timeline_start, WarpMarkers::default());
        }
        if self.timeline().is_looping() {
            return (
                self.source_offset,
                timeline_start,
                self.warp_markers.clone(),
            );
        }
        let (source_offset, markers) = self.warp_markers.for_fragment(
            timeline_start.saturating_sub(self.source_offset),
            duration,
            self.source_offset,
            self.warp_timeline_end(),
        );
        (source_offset, source_offset, markers)
    }
}

/// Editable numeric fields in Audio Clip Inspector V1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioClipInspectorField {
    Gain,
    FadeIn,
    FadeOut,
    SourceBpm,
    SourceStart,
    SourceEnd,
    Start,
    LoopStart,
    LoopEnd,
    Transpose,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioClipFadeEdge {
    In,
    Out,
}

/// Inspector fields that can be controlled by a rotary widget.
///
/// Keeping this narrower than [`AudioClipInspectorField`] makes it impossible
/// for a knob to emit a source or loop-bound edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioClipRotaryField {
    Gain,
    Transpose,
    /// A fade's length, as a knob position: see [`fade_frames_at`].
    ///
    /// [`fade_frames_at`]: Self::fade_frames_at
    FadeIn,
    FadeOut,
}

impl AudioClipRotaryField {
    pub const fn inspector_field(self) -> AudioClipInspectorField {
        match self {
            Self::Gain => AudioClipInspectorField::Gain,
            Self::Transpose => AudioClipInspectorField::Transpose,
            Self::FadeIn => AudioClipInspectorField::FadeIn,
            Self::FadeOut => AudioClipInspectorField::FadeOut,
        }
    }

    /// The fade length at a knob position, 0..1, of a Clip of `duration`
    /// frames. Cubed, so short fades have most of the travel.
    pub fn fade_frames_at(position: f32, duration: u64) -> u64 {
        (f64::from(position.clamp(0.0, 1.0)).powi(3) * duration as f64).round() as u64
    }

    /// The knob position showing a fade of `frames`.
    pub fn fade_position(frames: u64, duration: u64) -> f32 {
        if duration == 0 {
            return 0.0;
        }
        (frames as f64 / duration as f64).clamp(0.0, 1.0).cbrt() as f32
    }
}

/// A zone of a multisample Sampler as the interface holds it.
#[derive(Debug, Clone)]
pub struct UiSampleZone {
    pub name: String,
    pub source: MediaSourceRef,
    pub audio: Arc<DecodedAudio>,
    pub spec: foniq_instruments::sampler_zones::SampleZoneSpec,
}

impl UiSampleZone {
    pub fn to_info(&self) -> foniq_core::track::SamplerZoneInfo {
        foniq_core::track::SamplerZoneInfo {
            source: self.source.clone(),
            root: self.spec.root,
            key_low: self.spec.key_low,
            key_high: self.spec.key_high,
            velocity_low: self.spec.velocity_low,
            velocity_high: self.spec.velocity_high,
        }
    }

    pub fn spec_of(
        info: &foniq_core::track::SamplerZoneInfo,
    ) -> foniq_instruments::sampler_zones::SampleZoneSpec {
        foniq_instruments::sampler_zones::SampleZoneSpec {
            root: info.root,
            key_low: info.key_low,
            key_high: info.key_high,
            velocity_low: info.velocity_low,
            velocity_high: info.velocity_high,
        }
        .clamped()
    }
}

#[derive(Debug, Clone)]
pub struct UiDrumPad {
    pub name: Option<String>,
    pub source: Option<MediaSourceRef>,
    /// Decoded audio kept on the UI side so offline bounce can re-seed a
    /// drum rack without a round-trip through the audio thread.
    pub audio: Option<Arc<DecodedAudio>>,
    pub choke_group: Option<u8>,
    /// The pad's Sampler values, all of them.
    pub params: Vec<f32>,
}

impl Default for UiDrumPad {
    fn default() -> Self {
        Self::from_state(&DrumPadState::default())
    }
}

impl UiDrumPad {
    /// The pad's Sampler values, first worked out from the ones it was
    /// saved with when it has fewer than the Sampler now has.
    pub fn sampler_params_mut(&mut self) -> &mut Vec<f32> {
        if self.params.len() < foniq_instruments::sampler::param::COUNT {
            self.params = foniq_instruments::drum_rack::pad_params(&self.to_state()).to_vec();
        }
        &mut self.params
    }

    /// Whether the pad names a sample, even one that has not decoded.
    pub fn holds_sample(&self) -> bool {
        self.source.is_some() || self.audio.is_some()
    }

    pub fn param(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or_else(|| {
            foniq_instruments::sampler::SAMPLER_PARAMS
                .get(index)
                .map_or(0.0, |descriptor| descriptor.default)
        })
    }

    pub fn to_state(&self) -> DrumPadState {
        DrumPadState {
            name: self.name.clone(),
            source: self.source.clone(),
            choke_group: self.choke_group,
            params: self.params.clone(),
            ..DrumPadState::default()
        }
    }

    /// A pad as saved, its older settings translated to Sampler values.
    pub fn from_state(state: &DrumPadState) -> Self {
        Self {
            name: state
                .name
                .clone()
                .or_else(|| state.source.as_ref().map(MediaSourceRef::display_name)),
            source: state.source.clone(),
            audio: None,
            choke_group: state.choke_group,
            params: foniq_instruments::drum_rack::pad_params(state).to_vec(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SampleBrowserEntry {
    pub source: MediaSourceRef,
    pub name: String,
    pub root_path: PathBuf,
    pub relative_path: PathBuf,
    pub format: String,
    /// Derived only after the shared decoder validates/materializes the source.
    pub duration_seconds: Option<f64>,
    pub channels: Option<usize>,
    pub sample_rate: Option<u32>,
    pub file_size: Option<u64>,
    pub modified: Option<SystemTime>,
    pub search_text: String,
}

/// A read-only folder record in the Local Catalog. Roots remain configuration;
/// these records only describe Source Storage for navigation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SampleBrowserFolder {
    pub path: PathBuf,
    pub root_path: PathBuf,
    pub relative_path: PathBuf,
    pub name: String,
    pub search_text: String,
}

/// An effect instance as represented in the UI.
#[derive(Debug, Clone)]
pub struct UiEffect {
    /// A live owner whose main-thread restart failed remains a guarded node.
    pub reconfiguration_failed: bool,
    pub latency_samples: Option<u32>,
    pub id: EffectId,
    pub effect_type: EffectType,
    pub bypass: bool,
    pub params: Vec<f32>,
    pub descriptors: &'static [ParamDescriptor],
    /// Display name override for external plugins.
    pub plugin_name: Option<String>,
    /// Whether this effect has a native plugin GUI available.
    pub has_plugin_gui: bool,
    /// Persistent identity of the plugin backing this slot, if any.
    pub plugin_ref: Option<foniq_core::effect::PluginDeviceInfo>,
    pub sidechains: Vec<foniq_core::routing::SidechainAssignment>,
    pub inactive_sidechains: Vec<foniq_core::routing::ExternalInputId>,
    pub external_inputs: Vec<foniq_core::routing::ExternalInputDescriptor>,
    /// The chains of an Effect Rack.
    pub rack: Option<foniq_core::rack::RackState>,
    /// The patch of a Grid FX.
    pub grid: Option<foniq_core::grid::GridPatch>,
}

impl UiEffect {
    /// The patch a saved Grid slot plays: its own, or a fresh one for a
    /// file that holds none. `None` for any other device.
    pub fn loaded_grid(
        info: &foniq_core::effect::EffectInfo,
    ) -> Option<foniq_core::grid::GridPatch> {
        (info.effect_type == foniq_core::effect::EffectType::Grid).then(|| {
            info.grid
                .as_ref()
                .map_or_else(foniq_core::grid::GridPatch::effect, |patch| {
                    patch.sanitized()
                })
        })
    }

    pub fn unavailable_plugin(info: &foniq_core::effect::EffectInfo) -> Self {
        Self {
            reconfiguration_failed: false,
            latency_samples: None,
            id: info.id,
            effect_type: info.effect_type,
            bypass: info.bypass,
            params: info.params.clone(),
            descriptors: &[],
            plugin_name: info.plugin.as_ref().map(|plugin| plugin.name.clone()),
            has_plugin_gui: false,
            plugin_ref: info.plugin.clone(),
            rack: info.rack.clone(),
            grid: Self::loaded_grid(info),
            inactive_sidechains: info.inactive_sidechains.clone(),
            sidechains: info.sidechains.clone(),
            external_inputs: Vec::new(),
        }
    }
}

/// A note clip (MIDI pattern) as represented in the UI.
#[derive(Debug, Clone, PartialEq)]
pub struct UiNoteClip {
    pub id: ClipId,
    pub name: String,
    pub position_beats: f64,
    pub duration_beats: f64,
    pub notes: Vec<MidiNote>,
    /// The wheels and aftertouch played with the notes, in beat order.
    pub controllers: Vec<foniq_core::midi_expression::ControllerEvent>,
    pub selected_notes: HashSet<usize>,
    pub start_marker_beats: f64,
    // Looping
    pub loop_enabled: bool,
    pub loop_start_beats: f64,
    pub loop_end_beats: f64,
    pub groove_grid: foniq_core::perform::GrooveGrid,
    /// A color of its own in the timeline; `None` uses the track's color.
    pub color_index: Option<u8>,
    /// Scale mode of this clip.
    pub scale: Option<foniq_core::scale::Scale>,
    /// Switched off: the clip stays on the timeline and plays nothing.
    pub muted: bool,
}

impl UiNoteClip {
    pub fn span(&self) -> ClipSpan {
        ClipSpan {
            start_beats: self.position_beats,
            length_beats: self.duration_beats,
        }
    }

    pub(crate) fn timeline(&self) -> BeatClipTimeline {
        BeatClipTimeline::new(
            self.start_marker_beats,
            self.loop_start_beats,
            self.loop_end_beats,
            self.duration_beats,
            self.loop_enabled,
        )
    }

    /// See `UiClip::reset_loop_region_to_clip`.
    pub(crate) fn reset_loop_region_to_clip(&mut self) {
        if self.start_marker_beats >= self.duration_beats {
            self.start_marker_beats = 0.0;
        }
        self.loop_start_beats = self.start_marker_beats;
        self.loop_end_beats = self.duration_beats;
    }

    /// See `UiClip::set_loop_enabled`.
    pub(crate) fn set_loop_enabled(&mut self, enabled: bool) {
        self.loop_enabled = enabled;
        if enabled && !self.accepts_loop_region(self.loop_start_beats, self.loop_end_beats) {
            self.reset_loop_region_to_clip();
        }
    }

    /// Change the length to `duration_beats`, moving the right edge.
    pub(crate) fn resize(&mut self, duration_beats: f64) {
        self.duration_beats = duration_beats;
        self.clamp_start_to_content();
    }

    pub(crate) fn clamp_start_to_content(&mut self) {
        self.start_marker_beats =
            self.timeline()
                .clamp_start(self.start_marker_beats, 0.0, NOTE_CONTENT_END_BEATS);
    }

    /// The content beat this Clip plays at Arrangement `beat`; off the
    /// Clip it plays nothing.
    pub(crate) fn content_beat_at(&self, beat: f64) -> Option<f64> {
        let into_clip = beat - self.position_beats;
        (0.0..self.duration_beats)
            .contains(&into_clip)
            .then(|| self.timeline().source_at(into_clip))
    }

    /// Content beats a clip editor shows, from beat 0 to where the Clip
    /// stops playing.
    pub(crate) fn editor_beats(&self) -> f64 {
        if self.timeline().is_looping() {
            self.duration_beats
        } else {
            self.start_marker_beats + self.duration_beats
        }
    }

    pub(crate) fn set_start_marker(&mut self, start_marker_beats: f64) -> bool {
        let valid = self
            .timeline()
            .accepts_start(start_marker_beats, 0.0, NOTE_CONTENT_END_BEATS);
        if !valid || start_marker_beats == self.start_marker_beats {
            return false;
        }
        self.start_marker_beats = start_marker_beats;
        true
    }

    fn accepts_loop_region(&self, start: f64, end: f64) -> bool {
        start.is_finite()
            && end.is_finite()
            && start >= 0.0
            && start < end
            && end <= NOTE_CONTENT_END_BEATS
            && self.start_marker_beats < end
    }

    pub(crate) fn set_loop_region(&mut self, start: f64, end: f64) -> bool {
        if !self.accepts_loop_region(start, end)
            || (start, end) == (self.loop_start_beats, self.loop_end_beats)
        {
            return false;
        }
        self.loop_start_beats = start;
        self.loop_end_beats = end;
        true
    }

    /// Timeline-local occurrences of one source note onset, including repeats.
    pub(crate) fn note_occurrences(&self, source_beat: f64) -> Vec<f64> {
        self.timeline().occurrences_of(source_beat).collect()
    }
}

#[cfg(test)]
impl UiClip {
    /// Saved media for test Clips whose audio never reaches a file.
    pub(crate) fn test_source() -> MediaSourceRef {
        MediaSourceRef::LocalFile {
            path: "test.wav".into(),
        }
    }

    /// A silent, unlooped audio Clip `duration` frames long at `position`,
    /// for tests to fill in the fields they care about.
    pub(crate) fn test_clip(position: u64, duration: u64) -> Self {
        Self {
            gain_envelope: Default::default(),
            muted: false,
            stretch: Default::default(),
            color_index: None,
            id: ClipId::new(),
            name: "Audio".into(),
            audio: Arc::new(DecodedAudio {
                channels: vec![vec![0.0; duration as usize]],
                sample_rate: 48_000,
            }),
            source: Self::test_source(),
            position,
            source_offset: 0,
            start_marker: 0,
            duration,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            gain_db: Default::default(),
            fades: Default::default(),
            playback_direction: Default::default(),
            transient_markers: Default::default(),
            warp_markers: Default::default(),
            transpose: Default::default(),
            original_bpm: None,
            warped: false,
            warped_to_bpm: None,
            original_audio: None,
        }
    }
}

#[cfg(test)]
impl UiNoteClip {
    /// An empty, unlooped note Clip `duration_beats` long at
    /// `position_beats`, for tests to fill in the fields they care about.
    pub(crate) fn test_clip(position_beats: f64, duration_beats: f64) -> Self {
        Self {
            controllers: Default::default(),
            muted: false,
            id: ClipId::new(),
            name: "MIDI".into(),
            position_beats,
            duration_beats,
            notes: Vec::new(),
            selected_notes: Default::default(),
            start_marker_beats: 0.0,
            loop_enabled: false,
            loop_start_beats: 0.0,
            loop_end_beats: duration_beats,
            groove_grid: Default::default(),
            color_index: None,
            scale: None,
        }
    }
}

#[derive(Debug, Clone)]
// A clipboard holds a handful of entries: boxing the larger one buys nothing.
#[allow(clippy::large_enum_variant)]
pub enum ClipboardClip {
    Audio {
        track_id: TrackId,
        track_offset: usize,
        position_beats: f64,
        clip: UiClip,
    },
    Note {
        track_id: TrackId,
        track_offset: usize,
        position_beats: f64,
        clip: UiNoteClip,
    },
}

#[derive(Debug, Clone, Default)]
pub struct ClipClipboard {
    pub clips: Vec<ClipboardClip>,
}

/// Arrange-owned musical content for one shared Project Track.
///
/// This type contains only timeline-editable state. Channel identity,
/// devices, routing, sends, and mixer state stay on [`ProjectTrack`]. Runtime
/// meters and device-media caches therefore cannot leak into timeline clones.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TrackTimelineContent {
    pub clips: Vec<UiClip>,
    pub note_clips: Vec<UiNoteClip>,
    pub automation: Vec<foniq_core::automation::AutomationLane>,
    /// Takes kept under the track; `clips` is the comp that plays.
    pub take_lanes: Vec<TakeLane>,
}

impl TrackTimelineContent {
    /// The Audio Clip `id`, in the comp or on a take lane.
    pub fn audio_clip(&self, id: ClipId) -> Option<&UiClip> {
        self.clips
            .iter()
            .chain(self.take_lanes.iter().flat_map(|lane| &lane.clips))
            .find(|clip| clip.id == id)
    }

    /// [`Self::audio_clip`], to change it.
    pub fn audio_clip_mut(&mut self, id: ClipId) -> Option<&mut UiClip> {
        self.clips
            .iter_mut()
            .chain(self.take_lanes.iter_mut().flat_map(|lane| &mut lane.clips))
            .find(|clip| clip.id == id)
    }
}

/// One take lane of a track.
#[derive(Debug, Clone, PartialEq)]
pub struct TakeLane {
    pub id: u32,
    pub name: String,
    pub clips: Vec<UiClip>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArrangementSelection {
    AudioClip { track_id: TrackId, clip_id: ClipId },
    NoteClip { track_id: TrackId, clip_id: ClipId },
}

impl ArrangementSelection {
    pub const fn track_id(self) -> TrackId {
        match self {
            Self::AudioClip { track_id, .. } | Self::NoteClip { track_id, .. } => track_id,
        }
    }

    pub const fn clip_id(self) -> ClipId {
        match self {
            Self::AudioClip { clip_id, .. } | Self::NoteClip { clip_id, .. } => clip_id,
        }
    }

    pub const fn is_note_clip(self) -> bool {
        matches!(self, Self::NoteClip { .. })
    }
}

/// Drawable geometry for a rubber-band being dragged across a timeline.
///
/// `top_y` / `bottom_y` are measured from the top of the first track row,
/// so every lane can draw its own slice of the same box regardless of
/// where it sits in the column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArrangementMarqueeRect {
    pub start_beats: f64,
    pub end_beats: f64,
    pub top_y: f32,
    pub bottom_y: f32,
}

/// Domain state for an in-flight additive selection gesture.
#[derive(Debug, Clone, PartialEq)]
pub struct ArrangementMarquee {
    pub rect: ArrangementMarqueeRect,
    /// Clip selection as it stood when the gesture began. A shift-drag
    /// unions the covered clips onto this rather than replacing it, so
    /// shrinking the box gives back what it never covered.
    pub base: std::collections::HashSet<ArrangementSelection>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Workspace {
    Arrange,
    Perform,
    Mix,
}

/// What sits under the Arrange timeline: the detail card (clip editor or
/// rack), the mixing console, or nothing, so the sequencer takes the height.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ArrangeLowerPane {
    #[default]
    Detail,
    Mixer,
    Hidden,
}

impl ArrangeLowerPane {
    /// The pane a press on `pane`'s button leaves: it shows that one, or
    /// hides it when it is already shown.
    pub fn toggled(self, pane: Self) -> Self {
        if self == pane {
            Self::Hidden
        } else {
            pane
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailPanelTab {
    Clip,
    Devices,
    /// The step sequencer over the selected note clip.
    Steps,
    /// Mix's stage of every channel by pan and level.
    VisualMix,
}

#[path = "ui_types_track.rs"]
mod track;
pub use track::*;

#[path = "ui_types_grid.rs"]
mod grid;
pub use grid::*;
