//! Arrange messages, cross-domain actions, and read-only update context.

use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::track::{ClipTranspose, MediaSourceRef};

use super::audio_join::{AudioJoinRequest, PreparedAudioJoin};
use crate::state::{
    ArrangementSelection, AudioClipInspectorField, AudioClipRotaryField, ClipDragStep, TrackPlace,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioSliceMarkers {
    Transients,
    Warp,
}

#[derive(Debug, Clone)]
pub struct ClipTransposeRenderRequest {
    pub track_id: TrackId,
    pub clip_id: ClipId,
    pub source_audio: Arc<DecodedAudio>,
    pub target_frames: usize,
    pub transpose: ClipTranspose,
    pub stretch: foniq_core::clip_stretch::ClipStretch,
    pub expected_warped: bool,
    /// Audio buffer the clip still held when this render was requested.
    pub expected_audio: Arc<DecodedAudio>,
    /// Geometry the render was calculated from. `None` means geometry is not
    /// replaced by this render and therefore does not make the result stale.
    pub expected_geometry: Option<ClipRenderedGeometry>,
    pub geometry: Option<ClipRenderedGeometry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipRenderedGeometry {
    pub source_offset: u64,
    pub start_marker: u64,
    pub duration: u64,
    pub loop_start: u64,
    pub loop_end: u64,
}

impl PartialEq for ClipTransposeRenderRequest {
    fn eq(&self, other: &Self) -> bool {
        self.track_id == other.track_id
            && self.clip_id == other.clip_id
            && self.target_frames == other.target_frames
            && self.transpose == other.transpose
            && self.stretch == other.stretch
            && self.expected_warped == other.expected_warped
            && Arc::ptr_eq(&self.expected_audio, &other.expected_audio)
            && self.expected_geometry == other.expected_geometry
            && self.geometry == other.geometry
            && Arc::ptr_eq(&self.source_audio, &other.source_audio)
    }
}

/// Messages the arrangement domain handles (track tranche).
#[derive(Debug, Clone)]
pub enum ArrangementMsg {
    AddTrack,
    AddMidiTrack,
    AddInstrumentTrack,
    /// Add an audio or MIDI track just below this one, in its group.
    InsertTrack {
        after: TrackId,
        midi: bool,
    },
    RequestRemoveTrack(TrackId),
    CancelRemoveTrack,
    ConfirmRemoveTrack(TrackId),
    /// Delete immediately without opening the optional confirmation UI.
    RemoveTrack(TrackId),
    SelectTrack(TrackId),
    /// Adds the channel to the mixer's selected set, or takes it out.
    ToggleChannelSelection(TrackId),
    /// Selects every channel from the last one clicked to this one.
    SelectChannelRange(TrackId),
    SelectAllChannels,
    RenameTrack(TrackId, String),
    RenameClip(TrackId, ClipId, String),
    MoveTrackUp(TrackId),
    MoveTrackDown(TrackId),
    MoveSelectedTrackUp,
    MoveSelectedTrackDown,
    SetTrackGain(TrackId, f32),
    SetTrackPan(TrackId, f32),
    /// Track Delay in milliseconds (0 = off); tracks only.
    SetTrackDelay(TrackId, f32),
    SetTrackMute(TrackId),
    SetTrackSolo(TrackId),
    /// Add a return bus (mixer-only channel).
    AddBus,
    /// Put the selected tracks into a new group.
    GroupSelectedTracks,
    /// Move the other selected tracks and groups into this group.
    AddSelectionToGroup(TrackId),
    /// Move the selected tracks and groups out of their group, one level up.
    RemoveSelectionFromGroup,
    /// Move the selected tracks and groups out of every group.
    MoveSelectionToTopLevel,
    /// Move the selected tracks and groups to a place in the track list.
    MoveSelectionTo(TrackPlace),
    ToggleGroupFold(TrackId),
    /// The MIDI effects ahead of a track's instrument.
    SetMidiEffects(TrackId, foniq_core::midi_effects::MidiEffects),
    /// One knob of the Velocity or Humanize effect, from its knob.
    SetMidiEffectField(TrackId, MidiEffectField, f32),
    /// Dissolve the selected group, or the selected track's group.
    UngroupSelected,
    /// Remove a bus and every send pointing at it.
    RemoveBus(TrackId),
    /// Set a track's post-fader send amount into a bus.
    /// Take a track's send to a bus before or after its fader.
    ToggleSendPreFader {
        track_id: TrackId,
        bus_id: TrackId,
    },
    SetSend {
        track_id: TrackId,
        bus_id: TrackId,
        amount: f32,
    },
    EngineTrackMeter {
        track_id: TrackId,
        peak_l: f32,
        peak_r: f32,
    },
    // ── Clip tranche ──
    RemoveClip(TrackId, ClipId),
    SelectArrangementClip {
        selection: ArrangementSelection,
        shift_held: bool,
    },
    ResizeAudioClip {
        track_id: TrackId,
        clip_id: ClipId,
        new_duration: u64,
    },
    SetAudioClipFade {
        track_id: TrackId,
        clip_id: ClipId,
        edge: crate::state::AudioClipFadeEdge,
        frames: u64,
    },
    SetClipGainEnvelope {
        track_id: TrackId,
        clip_id: ClipId,
        envelope: foniq_core::track::GainEnvelope,
    },
    SetAudioClipFadeCurve {
        track_id: TrackId,
        clip_id: ClipId,
        edge: crate::state::AudioClipFadeEdge,
        curve: foniq_core::track::FadeCurve,
    },
    SetAudioClipCrossfadeCurve {
        track_id: TrackId,
        outgoing_id: ClipId,
        incoming_id: ClipId,
        curve: foniq_core::track::FadeCurve,
    },
    ToggleClipLoop(TrackId, ClipId),
    ToggleClipReverse(TrackId, ClipId),
    SelectTransientMarker {
        track_id: TrackId,
        clip_id: ClipId,
        source_frame: Option<u64>,
    },
    AddTransientMarker {
        track_id: TrackId,
        clip_id: ClipId,
        source_frame: u64,
    },
    MoveTransientMarker {
        track_id: TrackId,
        clip_id: ClipId,
        from: u64,
        to: u64,
    },
    RemoveTransientMarker {
        track_id: TrackId,
        clip_id: ClipId,
        source_frame: u64,
    },
    ReplaceDetectedTransientMarkers {
        track_id: TrackId,
        clip_id: ClipId,
        source_frames: Vec<u64>,
    },
    SelectWarpMarker {
        track_id: TrackId,
        clip_id: ClipId,
        source_frame: Option<u64>,
    },
    AddWarpMarker {
        track_id: TrackId,
        clip_id: ClipId,
        source_frame: u64,
        timeline_frame: u64,
    },
    MoveWarpMarker {
        track_id: TrackId,
        clip_id: ClipId,
        source_frame: u64,
        timeline_frame: u64,
    },
    RemoveWarpMarker {
        track_id: TrackId,
        clip_id: ClipId,
        source_frame: u64,
    },
    SetClipLoopRegion {
        track_id: TrackId,
        clip_id: ClipId,
        loop_start: u64,
        loop_end: u64,
    },
    SetClipStartMarker {
        track_id: TrackId,
        clip_id: ClipId,
        start_marker: u64,
    },
    SetTimeSelection {
        start_beats: f64,
        end_beats: f64,
        track_id: Option<TrackId>,
    },
    /// Select every clip on every track of this timeline.
    SelectAllClips,
    SetTimeSelectionActive(bool),
    /// Live rubber-band update. `track_ids` are the lanes the box spans,
    /// resolved by the widget from real row geometry. Carries the time
    /// selection too, so one drag event stays one message.
    MarqueeSelect {
        anchor_track: TrackId,
        start_beats: f64,
        end_beats: f64,
        top_y: f32,
        bottom_y: f32,
        track_ids: Vec<TrackId>,
        additive: bool,
    },
    /// Rubber-band drag finished: drop the box, keep the selection.
    EndMarqueeSelect,
    SetSelectionAsLoop,
    DeleteSelectedClip,
    DuplicateSelectedClip,
    /// Show or hide the takes under a track.
    ToggleTakeLanes(TrackId),
    /// Put what a take holds between two sample positions into the comp.
    CompFromTake {
        track_id: TrackId,
        lane: u32,
        start: u64,
        end: u64,
    },
    /// Swap each selected Clip for the next or previous take's.
    CycleTake {
        forward: bool,
    },
    DeleteTakeLane(TrackId, u32),
    /// Name a take lane; an empty or unchanged name keeps the old one.
    RenameTakeLane(TrackId, u32, String),
    /// Listen to one take in place of its track, or stop listening.
    AuditionTake(TrackId, u32),
    /// Keep a track's selected Clips as a new take.
    SelectionToTakeLane(TrackId),
    CopySelectedClips,
    CutSelectedClips,
    PasteClips,
    ToggleSelectedClipLoop,
    /// Switch the selected clips off, or back on when they all are off.
    ToggleSelectedClipMute,
    /// Cut the selected clips' start, or end, back to the playhead; a clip
    /// the playhead is not inside keeps its length.
    TrimSelectedToPlayhead {
        end: bool,
    },
    ResizeSelectedClips {
        anchor: ArrangementSelection,
        new_duration_beats: f64,
    },
    /// Drag of `anchor`'s left edge: every selected Clip's start moves by
    /// the same offset while its content keeps its Arrangement time.
    TrimSelectedClipsStart {
        anchor: ArrangementSelection,
        new_start_beats: f64,
    },
    /// Drag of `anchor`: the whole selection follows it by the same time
    /// offset and lane offset. The anchor is named by Clip id alone because
    /// the drag keeps going after it has changed lanes.
    MoveSelectedClips {
        anchor: ClipId,
        new_position_beats: f64,
        target_track: TrackId,
    },
    /// One pointer step of a Clip drag: `edit` changes the Clips and every
    /// lane draws `step` until the drag drops or is cancelled.
    DragClips {
        step: ClipDragStep,
        edit: Box<ArrangementMsg>,
    },
    /// A drag of `anchor` (a move or either edge) was released: the Clips
    /// it carried overwrite what they landed on. Overwriting waits for the
    /// release so the drag can pass over other Clips without cutting them.
    DropClips {
        anchor: ClipId,
    },
    DuplicateNoteClip(TrackId, ClipId),
    SplitAudioClip {
        track_id: TrackId,
        clip_id: ClipId,
        split_position: u64,
    },
    SliceAudioClipAtMarkers {
        track_id: TrackId,
        clip_id: ClipId,
        markers: AudioSliceMarkers,
    },
    RequestSliceAudioClipToDrumRack {
        track_id: TrackId,
        clip_id: ClipId,
    },
    SliceAudioClipToDrumRack {
        track_id: TrackId,
        clip_id: ClipId,
        markers: AudioSliceMarkers,
        source: MediaSourceRef,
        audio: Arc<DecodedAudio>,
    },
    /// Replaces the requested Clips with their prepared, staged join.
    ApplyAudioJoin {
        request: AudioJoinRequest,
        prepared: PreparedAudioJoin,
    },
    SplitNoteClip {
        track_id: TrackId,
        clip_id: ClipId,
        split_beat: f64,
    },
    SplitSelectedAtPlayhead,
    JoinSelectedClips,
    CrossfadeSelectedAudioClips,
    /// Replace selected clips with the portions where their track's captured
    /// Track Mute automation is off.
    TrimSelectedByTrackMutes,
    DeleteClipsInRegion {
        start_beats: f64,
        end_beats: f64,
        track_id: Option<TrackId>,
    },
    SplitClipsAtRegion {
        start_beats: f64,
        end_beats: f64,
        track_id: Option<TrackId>,
    },
    CreateClipFromSelection,
    CreateNoteClipFromSelection(TrackId),
    /// A double-click on an empty lane: a new pattern starting at that beat.
    CreateNoteClipAt {
        track_id: TrackId,
        position_beats: f64,
    },
    /// Recolors one note clip (pattern) from its context menu; `None` falls
    /// back to the track's color.
    SetNoteClipColor {
        track_id: TrackId,
        clip_id: ClipId,
        color_index: Option<u8>,
    },
    /// Recolors one audio clip from its context menu; `None` falls back to
    /// the track's color.
    SetAudioClipColor {
        track_id: TrackId,
        clip_id: ClipId,
        color_index: Option<u8>,
    },
    /// Recolors a whole track from its header's context menu.
    SetTrackColor {
        track_id: TrackId,
        color_index: u8,
    },
    AudioClipInspectorInputChanged {
        clip_id: ClipId,
        field: AudioClipInspectorField,
        text: String,
    },
    DiscardAudioClipInspectorEdit {
        clip_id: ClipId,
        field: AudioClipInspectorField,
    },
    SubmitAudioClipInspectorField {
        track_id: TrackId,
        clip_id: ClipId,
        field: AudioClipInspectorField,
    },
    SetAudioClipRotaryValue {
        track_id: TrackId,
        clip_id: ClipId,
        field: AudioClipRotaryField,
        value: f32,
    },
    /// Update a rotary readout and schedule one Transpose commit after wheel
    /// input settles. Gain never uses this path because it is real-time safe.
    PreviewAudioClipRotaryValue {
        track_id: TrackId,
        clip_id: ClipId,
        field: AudioClipRotaryField,
        value: f32,
    },
    SetClipNominalBpm {
        track_id: TrackId,
        clip_id: ClipId,
        bpm: f64,
    },
    /// Make the Clip longer or shorter, keeping its pitch.
    SetClipStretch {
        track_id: TrackId,
        clip_id: ClipId,
        stretch: foniq_core::clip_stretch::ClipStretch,
    },
    ClearClipWarp {
        track_id: TrackId,
        clip_id: ClipId,
    },
}

impl ArrangementMsg {
    pub(crate) const fn requires_multiple_slot_parts(&self) -> bool {
        matches!(
            self,
            Self::SplitAudioClip { .. }
                | Self::SliceAudioClipAtMarkers { .. }
                | Self::RequestSliceAudioClipToDrumRack { .. }
                | Self::SliceAudioClipToDrumRack { .. }
                | Self::ApplyAudioJoin { .. }
                | Self::SplitNoteClip { .. }
                | Self::SplitSelectedAtPlayhead
                | Self::JoinSelectedClips
                | Self::CrossfadeSelectedAudioClips
                | Self::TrimSelectedByTrackMutes
                | Self::DeleteClipsInRegion { .. }
                | Self::SplitClipsAtRegion { .. }
                | Self::CreateClipFromSelection
                | Self::CreateNoteClipFromSelection(_)
                | Self::CreateNoteClipAt { .. }
        )
    }

    pub(crate) fn is_timeline_editor_message(&self) -> bool {
        matches!(
            self,
            Self::RenameClip(..)
                | Self::RemoveClip(..)
                | Self::SelectArrangementClip { .. }
                | Self::ResizeAudioClip { .. }
                | Self::SetAudioClipFade { .. }
                | Self::SetAudioClipFadeCurve { .. }
                | Self::SetClipGainEnvelope { .. }
                | Self::SetAudioClipCrossfadeCurve { .. }
                | Self::MoveSelectedClips { .. }
                | Self::DragClips { .. }
                | Self::DropClips { .. }
                | Self::ToggleClipLoop(..)
                | Self::ToggleClipReverse(..)
                | Self::SelectTransientMarker { .. }
                | Self::AddTransientMarker { .. }
                | Self::MoveTransientMarker { .. }
                | Self::RemoveTransientMarker { .. }
                | Self::ReplaceDetectedTransientMarkers { .. }
                | Self::SelectWarpMarker { .. }
                | Self::AddWarpMarker { .. }
                | Self::MoveWarpMarker { .. }
                | Self::RemoveWarpMarker { .. }
                | Self::SetClipLoopRegion { .. }
                | Self::SetClipStartMarker { .. }
                | Self::SetTimeSelection { .. }
                | Self::SelectAllClips
                | Self::SetTimeSelectionActive(_)
                | Self::MarqueeSelect { .. }
                | Self::EndMarqueeSelect
                | Self::SetSelectionAsLoop
                | Self::DeleteSelectedClip
                | Self::DuplicateSelectedClip
                | Self::ToggleTakeLanes(_)
                | Self::CompFromTake { .. }
                | Self::CycleTake { .. }
                | Self::DeleteTakeLane(..)
                | Self::RenameTakeLane(..)
                | Self::AuditionTake(..)
                | Self::SelectionToTakeLane(_)
                | Self::CopySelectedClips
                | Self::CutSelectedClips
                | Self::PasteClips
                | Self::ToggleSelectedClipLoop
                | Self::ToggleSelectedClipMute
                | Self::TrimSelectedToPlayhead { .. }
                | Self::ResizeSelectedClips { .. }
                | Self::TrimSelectedClipsStart { .. }
                | Self::DuplicateNoteClip(..)
                | Self::SplitAudioClip { .. }
                | Self::SliceAudioClipAtMarkers { .. }
                | Self::RequestSliceAudioClipToDrumRack { .. }
                | Self::SliceAudioClipToDrumRack { .. }
                | Self::ApplyAudioJoin { .. }
                | Self::SplitNoteClip { .. }
                | Self::SplitSelectedAtPlayhead
                | Self::JoinSelectedClips
                | Self::CrossfadeSelectedAudioClips
                | Self::TrimSelectedByTrackMutes
                | Self::DeleteClipsInRegion { .. }
                | Self::SplitClipsAtRegion { .. }
                | Self::CreateClipFromSelection
                | Self::CreateNoteClipFromSelection(_)
                | Self::CreateNoteClipAt { .. }
                | Self::SetNoteClipColor { .. }
                | Self::SetAudioClipColor { .. }
                | Self::SetTrackColor { .. }
                | Self::AudioClipInspectorInputChanged { .. }
                | Self::DiscardAudioClipInspectorEdit { .. }
                | Self::SubmitAudioClipInspectorField { .. }
                | Self::SetAudioClipRotaryValue { .. }
                | Self::PreviewAudioClipRotaryValue { .. }
                | Self::SetClipNominalBpm { .. }
                | Self::ClearClipWarp { .. }
                | Self::SetClipStretch { .. }
        )
    }

    /// Whether this message edits the project (drives the dirty flag).
    pub fn marks_dirty(&self) -> bool {
        !matches!(
            self,
            ArrangementMsg::SelectTrack(_)
                | ArrangementMsg::RequestRemoveTrack(_)
                | ArrangementMsg::CancelRemoveTrack
                | ArrangementMsg::EngineTrackMeter { .. }
                | ArrangementMsg::SelectArrangementClip { .. }
                | ArrangementMsg::SetTimeSelection { .. }
                | ArrangementMsg::SelectAllClips
                | ArrangementMsg::ToggleTakeLanes(_)
                | ArrangementMsg::AuditionTake(..)
                | ArrangementMsg::SetTimeSelectionActive(_)
                | ArrangementMsg::MarqueeSelect { .. }
                | ArrangementMsg::EndMarqueeSelect
                | ArrangementMsg::SetSelectionAsLoop
                | ArrangementMsg::CopySelectedClips
                | ArrangementMsg::AudioClipInspectorInputChanged { .. }
                | ArrangementMsg::DiscardAudioClipInspectorEdit { .. }
                | ArrangementMsg::PreviewAudioClipRotaryValue { .. }
                | ArrangementMsg::SelectTransientMarker { .. }
                | ArrangementMsg::SelectWarpMarker { .. }
                | ArrangementMsg::RequestSliceAudioClipToDrumRack { .. }
        )
    }

    pub(crate) const fn is_clipboard_message(&self) -> bool {
        matches!(
            self,
            Self::CopySelectedClips | Self::CutSelectedClips | Self::PasteClips
        )
    }

    pub(crate) const fn is_clipboard_project_edit(&self) -> bool {
        matches!(self, Self::CutSelectedClips | Self::PasteClips)
    }

    /// Edits whose domain result decides whether canonical state changed.
    /// The app must defer its snapshot and dirty flag until after `update`.
    pub(crate) const fn defers_project_edit(&self) -> bool {
        self.is_clipboard_project_edit()
            || matches!(
                self,
                Self::DuplicateSelectedClip
                    | Self::RenameTakeLane(..)
                    | Self::CompFromTake { .. }
                    | Self::CycleTake { .. }
                    | Self::DeleteTakeLane(..)
                    | Self::SelectionToTakeLane(_)
                    | Self::MoveSelectedClips { .. }
                    | Self::DragClips { .. }
                    | Self::DropClips { .. }
                    | Self::ResizeSelectedClips { .. }
                    | Self::TrimSelectedClipsStart { .. }
                    | Self::ToggleSelectedClipMute
                    | Self::TrimSelectedToPlayhead { .. }
                    | Self::SplitSelectedAtPlayhead
                    | Self::JoinSelectedClips
                    | Self::SubmitAudioClipInspectorField { .. }
                    | Self::SetClipStretch { .. }
                    | Self::SetAudioClipFade { .. }
                    | Self::SetAudioClipRotaryValue { .. }
                    | Self::SetAudioClipFadeCurve { .. }
                    | Self::SetClipGainEnvelope { .. }
                    | Self::SetAudioClipCrossfadeCurve { .. }
                    | Self::AddTransientMarker { .. }
                    | Self::MoveTransientMarker { .. }
                    | Self::RemoveTransientMarker { .. }
                    | Self::ReplaceDetectedTransientMarkers { .. }
                    | Self::AddWarpMarker { .. }
                    | Self::MoveWarpMarker { .. }
                    | Self::RemoveWarpMarker { .. }
                    | Self::SliceAudioClipAtMarkers { .. }
                    | Self::SliceAudioClipToDrumRack { .. }
                    | Self::ApplyAudioJoin { .. }
            )
    }
}

/// Cross-domain effects requested by an arrangement update.
#[derive(Debug, Default, PartialEq)]
pub struct ArrangementAction {
    /// All plugin GUI windows and raw pointers of this track must go
    /// (the track's devices are being destroyed).
    pub close_track_guis: Option<TrackId>,
    /// Remove this shared identity from every Section timeline too.
    pub remove_track_from_sections: Option<TrackId>,
    /// Seed one newly-created Project Track and its Arrange content through
    /// the canonical replay path after all project stores have been updated.
    pub replay_project_track: Option<TrackId>,
    /// A track the user added, which takes the level set in Settings.
    pub added_track: Option<TrackId>,
    /// Status bar text.
    pub status: Option<String>,
    /// Selecting a clip focuses the detail panel's Clip tab.
    pub focus_clip_tab: bool,
    /// A time selection was promoted to the transport loop region.
    pub loop_from_selection: Option<(f64, f64)>,
    /// A drag moved a clip near the view edge; auto-scroll to it.
    pub scroll_to_beat: Option<f64>,
    /// The project content changed outside the undo-snapshot path.
    pub mark_dirty: bool,
    /// Duration-preserving pitch render requested by a committed Transpose.
    pub transpose_render: Option<ClipTransposeRenderRequest>,
    /// Transpose wheel preview to commit after input has settled.
    pub transpose_debounce: Option<(TrackId, ClipId, i8, u64)>,
    /// A changed source tempo must immediately rebuild an already-warped Clip
    /// against the current Project tempo.
    pub warp_refresh: Option<(TrackId, ClipId)>,
    /// Audio Clips whose join must be rendered and staged in the background.
    pub join_audio: Option<AudioJoinRequest>,
}

/// Read-only cross-domain facts for arrangement updates.
#[derive(Debug, Clone, Copy, Default)]
pub struct ArrangementCtx {
    /// Samples per beat at the current tempo (clip drag snapping).
    pub samples_per_beat: f64,
    /// Playhead position in samples (split-at-playhead).
    pub playhead_samples: u64,
    /// Playhead position in beats.
    pub playhead_beats: f64,
    /// The project's signatures, for bar readouts.
    pub meter: foniq_core::meter::MeterMap,
}

/// A knob of the MIDI effects card's Velocity and Humanize sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiEffectField {
    Drive,
    Low,
    High,
    Random,
    Timing,
    Spread,
}

impl MidiEffectField {
    /// Least, most and default value, as the effect's own ranges.
    pub fn range(self) -> (f32, f32, f32) {
        match self {
            Self::Drive => (-100.0, 100.0, 0.0),
            Self::Low => (1.0, 127.0, 1.0),
            Self::High => (1.0, 127.0, 127.0),
            Self::Random => (0.0, 64.0, 0.0),
            Self::Timing => (0.0, 60.0, 0.0),
            Self::Spread => (0.0, 40.0, 0.0),
        }
    }

    pub fn value(self, effects: &foniq_core::midi_effects::MidiEffects) -> f32 {
        match self {
            Self::Drive => f32::from(effects.velocity.drive),
            Self::Low => f32::from(effects.velocity.low),
            Self::High => f32::from(effects.velocity.high),
            Self::Random => f32::from(effects.velocity.random),
            Self::Timing => f32::from(effects.humanize.timing_ms),
            Self::Spread => f32::from(effects.humanize.velocity),
        }
    }

    /// `effects` with this field at `value`, rounded and kept in range. A
    /// value that is not a number changes nothing.
    pub fn set(
        self,
        mut effects: foniq_core::midi_effects::MidiEffects,
        value: f32,
    ) -> foniq_core::midi_effects::MidiEffects {
        if !value.is_finite() {
            return effects;
        }
        let (min, max, _) = self.range();
        let value = value.round().clamp(min, max);
        match self {
            Self::Drive => effects.velocity.drive = value as i8,
            Self::Low => effects.velocity.low = value as u8,
            Self::High => effects.velocity.high = value as u8,
            Self::Random => effects.velocity.random = value as u8,
            Self::Timing => effects.humanize.timing_ms = value as u8,
            Self::Spread => effects.humanize.velocity = value as u8,
        }
        effects
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Drive => "Curve",
            Self::Low => "Low",
            Self::High => "High",
            Self::Random => "Random",
            Self::Timing => "Timing",
            Self::Spread => "Force",
        }
    }

    /// The value as the card prints it under the knob.
    pub fn value_text(self, value: f32) -> String {
        match self {
            Self::Timing => format!("{value:.0} ms"),
            Self::Drive if value > 0.0 => format!("+{value:.0}"),
            _ => format!("{value:.0}"),
        }
    }
}
