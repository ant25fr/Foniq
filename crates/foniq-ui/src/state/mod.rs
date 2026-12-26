use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod browser_results;
mod browser_state;
mod browser_tags;
mod clip_drag;
mod cpu_load;
mod engine_held;
mod pitch_view;
mod project_tracks;
mod same_channels;
mod snapshot;
pub use project_tracks::{send_would_loop, LauncherColumn, ProjectTracksState, TrackPlace};
mod app_state_impl;
mod transport_state;
mod ui_types;
mod view_types;
pub use pitch_view::{PitchEdit, PitchShown, PitchView};
pub use transport_state::{PlaybackPhase, TransportState};

use crate::widgets::clip_editor_view::StoredClipView;
pub use browser_results::LocalResults;
pub use browser_state::*;
pub use browser_tags::*;
pub use clip_drag::*;
pub use engine_held::EngineHeld;
pub use snapshot::*;
pub use ui_types::*;
pub use view_types::*;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::constants::DEFAULT_BPM;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::track::MediaSourceRef;
use foniq_plugin_host::PluginSettings;

#[cfg(test)]
mod undo_tests;

/// The master bus as a track-shaped UI channel: gain plus an effect
/// chain, no clips or instrument. Lives outside `tracks` so the
/// arrangement never shows it, but `find_track` resolves it, so the
/// mixer strip, device chain, and effect commands all work on it.
pub fn new_master_track() -> ProjectTrack {
    let mut master = ProjectTrack::new(TrackId::MASTER, "Master".to_string(), 0);
    master.pan = 0.5;
    master
}

/// One musical timeline's content, associated with shared Project Tracks by
/// stable identity. Hash-map storage prevents track reordering from moving or
/// cloning timeline content.
/// Whether an editor drag is in flight, and what a trim drag began from.
#[derive(Debug, Clone, Default)]
pub enum EditDrag {
    #[default]
    Idle,
    Active,
    /// Each trim step trims from the content the drag began from, so markers
    /// the edge passes over come back when it returns.
    Trimming(Arc<TimelineContent>),
    /// The same for the right edge of an Audio Clip and its gain envelope.
    /// Apart, so that a left trim never starts from it: a resize by keyboard
    /// leaves it set until the mouse is next released.
    Resizing(Arc<TimelineContent>),
}

impl EditDrag {
    pub fn is_active(&self) -> bool {
        !matches!(self, Self::Idle)
    }

    /// A trim already in flight keeps its origin.
    pub fn mark_active(&mut self) {
        if matches!(self, Self::Idle) {
            *self = Self::Active;
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct TimelineContent {
    pub by_track: HashMap<TrackId, TrackTimelineContent>,
}

impl TimelineContent {
    pub fn get(&self, track_id: TrackId) -> Option<&TrackTimelineContent> {
        self.by_track.get(&track_id)
    }

    pub fn get_mut(&mut self, track_id: TrackId) -> Option<&mut TrackTimelineContent> {
        self.by_track.get_mut(&track_id)
    }

    pub fn ensure(&mut self, track_id: TrackId) -> &mut TrackTimelineContent {
        self.by_track.entry(track_id).or_default()
    }

    pub fn remove(&mut self, track_id: TrackId) -> Option<TrackTimelineContent> {
        self.by_track.remove(&track_id)
    }

    /// Audio and note clips on `tracks`, leaving out content kept for a
    /// track no longer in the list.
    pub fn clip_count(&self, tracks: impl IntoIterator<Item = TrackId>) -> usize {
        tracks
            .into_iter()
            .filter_map(|track_id| self.get(track_id))
            .map(|content| content.clips.len() + content.note_clips.len())
            .sum()
    }
}

/// Backward-compatible name for the project's linear Arrange content.
pub type ArrangementTimeline = TimelineContent;

/// A take lane soloed for listening, and the Clips the engine holds for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakeAudition {
    pub track_id: TrackId,
    pub lane: u32,
    pub clips: Vec<ClipId>,
}

/// Editing state shared by every resolved musical timeline.
#[derive(Debug, Clone)]
pub struct TimelineEditorState {
    pub timeline: Arc<TimelineContent>,
    pub selected_track: Option<TrackId>,
    pub selected_clips: HashSet<ArrangementSelection>,
    pub selected_note_clip: Option<(TrackId, ClipId)>,
    /// Runtime-only Transient Marker focus in the Audio Clip editor.
    pub selected_transient_marker: Option<(TrackId, ClipId, u64)>,
    /// Runtime-only interior Warp Marker focus in the Audio Clip editor.
    pub selected_warp_marker: Option<(TrackId, ClipId, u64)>,
    // Time selection (visible brackets; independent from the loop).
    pub time_selection_active: bool,
    pub selection_start_beats: f64,
    pub selection_end_beats: f64,
    pub time_selection_track: Option<TrackId>,
    /// Live rubber-band, present only while a box drag is in flight.
    /// Every lane draws its own slice of it.
    pub marquee: Option<ArrangementMarquee>,
    /// The Clip drag in flight, present from its first step until it drops
    /// or is cancelled. Every lane draws its preview.
    pub clip_drag: Option<ClipDrag>,
    /// Tracks showing their take lanes.
    pub open_take_lanes: HashSet<TrackId>,
    /// The take being listened to instead of its track.
    pub auditioned_take: Option<TakeAudition>,
    /// The move, resize or trim drag in flight, which drives edge
    /// auto-scroll on ticks.
    pub edit_drag: EditDrag,
    /// In-flight numeric Inspector edits. A missing entry means the control
    /// shows its committed Audio Clip value.
    pub audio_clip_inspector_edits: HashMap<(ClipId, AudioClipInspectorField), String>,
    /// Monotonic per-clip token used to reject superseded Transpose wheel
    /// settle tasks, including gestures that revisit an earlier value.
    pub audio_clip_transpose_debounce: HashMap<ClipId, u64>,
    /// Clips whose new stretch is still rendering: any later render of theirs
    /// has to bring the new length too.
    pub audio_clip_pending_stretch: HashSet<ClipId>,
}

impl TimelineEditorState {
    pub fn discard_orphaned_audio_clip_inspector_edits(&mut self) {
        let existing: HashSet<ClipId> = self
            .timeline
            .by_track
            .values()
            .flat_map(|content| content.clips.iter().map(|clip| clip.id))
            .collect();
        self.audio_clip_inspector_edits
            .retain(|(clip_id, _), _| existing.contains(clip_id));
        self.audio_clip_transpose_debounce
            .retain(|clip_id, _| existing.contains(clip_id));
        if let Some((track_id, clip_id, source_frame)) = self.selected_transient_marker {
            let marker_exists = self
                .timeline
                .by_track
                .get(&track_id)
                .and_then(|content| content.clips.iter().find(|clip| clip.id == clip_id))
                .is_some_and(|clip| clip.transient_markers.contains(source_frame));
            if !marker_exists {
                self.selected_transient_marker = None;
            }
        }
        if let Some((track_id, clip_id, source_frame)) = self.selected_warp_marker {
            let marker_exists = self
                .timeline
                .by_track
                .get(&track_id)
                .and_then(|content| content.clips.iter().find(|clip| clip.id == clip_id))
                .is_some_and(|clip| {
                    clip.warp_markers
                        .interior()
                        .iter()
                        .any(|marker| marker.source_frame() == source_frame)
                });
            if !marker_exists {
                self.selected_warp_marker = None;
            }
        }
    }

    pub fn discard_audio_clip_inspector_edits(&mut self) {
        self.audio_clip_inspector_edits.clear();
        self.audio_clip_transpose_debounce.clear();
        self.selected_transient_marker = None;
        self.selected_warp_marker = None;
    }

    pub fn discard_audio_clip_inspector_edits_for(&mut self, clip_id: ClipId) {
        self.audio_clip_inspector_edits
            .retain(|(draft_clip_id, _), _| *draft_clip_id != clip_id);
        self.audio_clip_transpose_debounce.remove(&clip_id);
    }
}

impl Default for TimelineEditorState {
    fn default() -> Self {
        Self {
            timeline: Arc::new(TimelineContent::default()),
            selected_track: None,
            selected_clips: HashSet::new(),
            selected_note_clip: None,
            selected_transient_marker: None,
            selected_warp_marker: None,
            time_selection_active: false,
            selection_start_beats: 0.0,
            selection_end_beats: 0.0,
            time_selection_track: None,
            marquee: None,
            clip_drag: None,
            open_take_lanes: HashSet::new(),
            auditioned_take: None,
            edit_drag: EditDrag::Idle,
            audio_clip_inspector_edits: HashMap::new(),
            audio_clip_transpose_debounce: HashMap::new(),
            audio_clip_pending_stretch: HashSet::new(),
        }
    }
}

impl std::ops::Deref for TimelineEditorState {
    type Target = TimelineContent;

    fn deref(&self) -> &Self::Target {
        &self.timeline
    }
}

impl std::ops::DerefMut for TimelineEditorState {
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(&mut self.timeline)
    }
}

/// Arrange's thin adapter over the shared Timeline Editor state.
#[derive(Debug, Default)]
pub struct ArrangementState {
    pub(crate) editor: TimelineEditorState,
    pub pending_project_track_deletion: Option<TrackId>,
    /// Mixer channels selected together, in mixer order. A fader, pan,
    /// send, mute or solo moved on one of them moves them all.
    pub selected_channels: Vec<TrackId>,
}
impl std::ops::Deref for ArrangementState {
    type Target = TimelineEditorState;

    fn deref(&self) -> &Self::Target {
        &self.editor
    }
}

impl std::ops::DerefMut for ArrangementState {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.editor
    }
}

/// An adapter-resolved, read-only Timeline Editor target.
#[derive(Debug, Clone, Copy)]
pub struct ResolvedTimeline<'a> {
    pub editor: &'a TimelineEditorState,
}

/// An adapter-resolved, mutable Timeline Editor target.
#[derive(Debug)]
pub struct ResolvedTimelineMut<'a> {
    pub editor: &'a mut TimelineEditorState,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum AudioStreamHealth {
    #[default]
    Running,
    Rebuilding,
    Error(String),
}

impl AudioStreamHealth {
    pub fn description(&self) -> &str {
        match self {
            Self::Running => "Audio stream running",
            Self::Rebuilding => "Rebuilding audio stream",
            Self::Error(cause) => cause,
        }
    }
}

/// The analysis of one Sampler track's sample.
pub struct SamplerSlices {
    /// The sample analysed, held weakly so it can still be dropped.
    pub audio: std::sync::Weak<foniq_core::audio_buffer::DecodedAudio>,
    /// `None` while the analysis runs.
    pub map: Option<foniq_instruments::sampler_slices::SliceMap>,
    /// The note and tempo the sample seems to have.
    pub analysis: foniq_instruments::sampler_detect::SampleAnalysis,
    /// Whether the engine's copy of the sample has this map.
    pub sent: bool,
}

pub struct AppState {
    /// Where each Sampler track's sample has its attacks.
    pub sampler_slices: std::collections::HashMap<TrackId, SamplerSlices>,
    // Transport domain slice (playback, tempo, arrangement loop).
    pub transport: TransportState,

    // Metering (master)
    pub loudness: foniq_dsp::loudness::Loudness,
    pub peak_l: f32,
    pub peak_r: f32,
    /// The output peak the control bar's meter marks.
    pub output_hold: crate::widgets::vu_meter::PeakHold,
    /// Smoothed audio callback work as a percentage of its buffer deadline.
    pub audio_cpu_load_percent: f32,
    /// What that figure is averaged from.
    pub(crate) cpu_load: cpu_load::CpuLoad,
    /// Times the output ran dry, and when it last did.
    pub audio_dropouts: u32,
    pub audio_dropout_at: Option<std::time::Instant>,

    pub status_text: String,
    /// Active project-export completion percentage.
    pub export_progress: Option<u8>,
    pub audio_stream_health: AudioStreamHealth,
    pub view: ViewState,

    pub piano_roll: PianoRollState,

    // Perform domain slice (runtime mode, bank, selection, and focus).
    pub perform: crate::domains::perform::PerformState,

    // Project Track domain slice (shared channels and devices).
    pub project_tracks: Arc<ProjectTracksState>,

    // Arrange-owned timeline content and editor state.
    pub arrangement: ArrangementState,

    // One runtime clipboard shared by Arrange and every Section editor.
    pub clip_clipboard: ClipClipboard,

    /// In-progress manual BPM input text keyed by clip id. Only
    /// populated while the user is actively editing the field in the
    // Device context menu
    pub devices: crate::domains::devices::DevicesState,

    // File menu / Settings
    pub settings_open: bool,
    pub about_open: bool,
    pub welcome: crate::domains::welcome::WelcomeState,
    pub settings_tab: SettingsTab,
    /// Application-scoped hardware state; never serialized into a Project.
    pub audio_settings: crate::domains::audio_settings::AudioSettingsState,
    /// Runtime Audio Input arm, meter, and take buffer; never persisted or undone.
    pub audio_recording: crate::domains::audio_recording::AudioRecordingState,
    /// The armed MIDI track and the take being played into it.
    pub midi_recording: crate::domains::midi_recording::MidiRecordingState,
    pub confirm_project_track_deletion: bool,
    /// When a jump to a cue marker leaves, during playback.
    pub marker_jump: crate::domains::cue_markers::MarkerJump,
    /// Global autosave preference mirrored from [`crate::ui_settings::UiSettings`].
    pub auto_save_enabled: bool,
    /// Arrange scrolls to keep the playhead in view while the song plays,
    /// mirrored from [`crate::ui_settings::UiSettings`].
    pub follow_playhead: bool,
    pub export_format: foniq_core::wav_depth::ExportFormat,
    pub export_bit_depth: foniq_core::wav_depth::WavBitDepth,
    pub export_dither: foniq_core::wav_depth::Dither,
    pub export_mp3_rate: foniq_core::wav_depth::Mp3Rate,
    pub export_artist: String,
    pub loudness_restarts: bool,
    /// Whether independent tracks render on several cores.
    pub multicore: bool,
    /// Whether recorded notes are quantized, and the grid they go to.
    pub record_quantize: bool,
    pub record_grid: crate::domains::midi_recording::RecordGrid,
    pub record_overdub: bool,
    /// Bars counted before an Arrange take starts from stopped; 0 for none.
    pub record_count_in: u8,
    /// The fader level of a track the user adds, in dB (Settings > Project).
    pub new_track_volume_db: f32,
    /// The device cards shown folded, saved with the project. Folding is a
    /// way of looking at a chain, so Undo leaves it alone.
    pub folded_devices: std::collections::HashSet<foniq_core::effect::FoldedDevice>,
    pub midi_timing_offset_ms: i32,
    /// The computer keyboard played as a MIDI keyboard.
    pub computer_keyboard: crate::domains::computer_keyboard::ComputerKeyboard,
    /// Startup release check: preference, throttle, and pending notice.
    pub update_check: crate::update_check::UpdateCheckState,
    // Project domain slice: file menu, path, dirty flag, undo.
    pub project: ProjectState,
    /// Automatically detect sample BPM and warp to project tempo on
    /// import. Mirrored from `UiSettings::auto_warp_on_import`.
    pub auto_warp_on_import: bool,
    /// The ONNX model Separate Stems may use, and what was read of it.
    pub stem_model: crate::domains::stem_model::StemModelState,
    /// Minimum BPM-detect confidence required to auto-warp. Mirrored
    /// from `UiSettings::warp_confidence_threshold`.
    pub warp_confidence_threshold: f32,
    pub automation_ui: crate::domains::automation::AutomationState,
    /// The cue marker whose name is shown in the marker lane.
    pub cue_marker_selected: Option<u32>,
    /// A marker name typed but not entered.
    pub cue_marker_name: Option<String>,
    pub modulation_ui: crate::domains::modulation::ModulationState,
    pub rack_ui: crate::domains::rack::RackUiState,
    /// The Grid editor over the workspace.
    pub grid: crate::domains::grid::GridEditorState,
    pub missing_files: crate::domains::missing_files::MissingFilesState,
    /// The racks saved as presets, by name, as the Browser lists them.
    pub rack_presets: Vec<(String, std::path::PathBuf)>,
    /// The saved rack each rack was last loaded from or saved as.
    pub rack_preset_names: std::collections::HashMap<foniq_core::id::EffectId, String>,
    /// Arrange lane heights, saved with the project but outside undo.
    pub track_heights: crate::domains::track_heights::TrackHeights,

    // Browser domain slice (sample library, drag-drop).
    pub browser: BrowserState,
    // Appearance / themes
    pub current_theme_name: String,
    /// The language of the interface, as chosen in Settings.
    pub language: crate::i18n::Language,
    pub user_themes: Vec<crate::themes::UserTheme>,
    pub theme_save_name: String,

    // Plugin hosting
    pub plugin_settings: PluginSettings,
    pub plugin_scan_in_progress: bool,
    /// The scan folders changed while a scan ran.
    pub plugin_scan_queued: bool,
    pub plugin_scan_status: String,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            sampler_slices: Default::default(),
            transport: TransportState {
                bpm: DEFAULT_BPM,
                bpm_text: format!("{DEFAULT_BPM:.0}"),
                meter: Default::default(),
                signature_text: None,
                ..TransportState::default()
            },
            loudness: Default::default(),
            peak_l: 0.0,
            peak_r: 0.0,
            output_hold: Default::default(),
            audio_cpu_load_percent: 0.0,
            cpu_load: Default::default(),
            audio_dropouts: 0,
            audio_dropout_at: None,
            status_text: "Ready — Add a track to get started".to_string(),
            export_progress: None,
            audio_stream_health: AudioStreamHealth::default(),
            view: ViewState::default(),
            piano_roll: PianoRollState::default(),
            perform: crate::domains::perform::PerformState::default(),
            project_tracks: Arc::new(ProjectTracksState {
                reduced_latency_monitoring: false,
                next_track_number: 1,
                ..ProjectTracksState::default()
            }),
            arrangement: ArrangementState::default(),
            clip_clipboard: ClipClipboard::default(),
            devices: crate::domains::devices::DevicesState::default(),
            settings_open: false,
            about_open: false,
            welcome: Default::default(),
            settings_tab: SettingsTab::default(),
            audio_settings: crate::domains::audio_settings::AudioSettingsState::default(),
            audio_recording: crate::domains::audio_recording::AudioRecordingState::default(),
            midi_recording: Default::default(),
            confirm_project_track_deletion: false,
            marker_jump: Default::default(),
            auto_save_enabled: true,
            follow_playhead: true,
            export_format: Default::default(),
            export_dither: Default::default(),
            export_mp3_rate: Default::default(),
            export_artist: String::new(),
            loudness_restarts: true,
            multicore: true,
            record_quantize: false,
            record_grid: Default::default(),
            record_overdub: false,
            record_count_in: 0,
            new_track_volume_db: 0.0,
            folded_devices: Default::default(),
            midi_timing_offset_ms: 0,
            computer_keyboard: Default::default(),
            export_bit_depth: Default::default(),
            update_check: crate::update_check::UpdateCheckState::default(),
            project: ProjectState::default(),
            auto_warp_on_import: false,
            stem_model: Default::default(),
            warp_confidence_threshold: 0.6,
            automation_ui: crate::domains::automation::AutomationState::default(),
            cue_marker_selected: None,
            cue_marker_name: None,
            modulation_ui: Default::default(),
            rack_ui: Default::default(),
            grid: Default::default(),
            missing_files: Default::default(),
            rack_presets: Vec::new(),
            rack_preset_names: Default::default(),
            track_heights: Default::default(),
            browser: BrowserState::default(),
            current_theme_name: "Charcoal".to_string(),
            language: crate::i18n::Language::default(),
            user_themes: Vec::new(),
            theme_save_name: String::new(),
            plugin_settings: PluginSettings::load_from(&crate::ui_settings::plugin_settings_path()),
            plugin_scan_in_progress: false,
            plugin_scan_queued: false,
            plugin_scan_status: String::new(),
        }
    }
}

pub fn default_drum_rack_pads() -> Vec<UiDrumPad> {
    (0..foniq_core::track::DRUM_RACK_PAD_COUNT)
        .map(|_| UiDrumPad::default())
        .collect()
}

#[cfg(test)]
#[path = "audio_stream_health_tests.rs"]
mod audio_stream_health_tests;

#[cfg(test)]
#[path = "app_state_tests.rs"]
mod tests;
