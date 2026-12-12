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
mod transport_state;
mod ui_types;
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

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::constants::DEFAULT_BPM;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::track::MediaSourceRef;
use foniq_plugin_host::PluginSettings;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AuditionMode {
    Raw,
    #[default]
    Warp,
}

impl AuditionMode {
    /// Warp waits for the next bar while the project plays; Raw starts now.
    pub fn engine_start(self) -> foniq_engine::commands::AuditionStart {
        match self {
            Self::Raw => foniq_engine::commands::AuditionStart::Immediate,
            Self::Warp => foniq_engine::commands::AuditionStart::NextBar,
        }
    }

    /// Warp loops in time with the project; Raw plays once.
    pub fn loops(self) -> bool {
        self == Self::Warp
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Raw => "RAW",
            Self::Warp => "WARP",
        }
    }

    /// How many beats `seconds` of audio lasts once imported this way at
    /// `project_bpm`; WARP fits a loop to its whole bars, and audio with no
    /// loop fit imports RAW.
    pub fn imported_beats(
        self,
        seconds: f64,
        loop_fit: Option<crate::warp::LoopGridFit>,
        project_bpm: f64,
    ) -> Option<f64> {
        let raw = (project_bpm > 0.0).then_some(seconds * project_bpm / 60.0);
        match self {
            Self::Raw => raw,
            // As long as the clip the drop will make: the loop read at the
            // project's octave, warped as the import warps it.
            Self::Warp => loop_fit
                .filter(|_| project_bpm > 0.0)
                .map(|fit| {
                    const RATE: f64 = 48_000.0;
                    let read = fit.nearest_reading("", project_bpm);
                    let frames = crate::warp::warp_target_frames(
                        (seconds * RATE).round() as usize,
                        RATE,
                        read.source_bpm,
                        project_bpm,
                    );
                    frames as f64 / RATE * project_bpm / 60.0
                })
                .or(raw),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AuditionImportInput {
    pub mode: AuditionMode,
    pub source_bpm: Option<f64>,
}

impl AuditionImportInput {
    /// Resolve Browser WARP from source evidence only. Project tempo is not an
    /// input because it must never change the identified source tempo.
    pub fn resolve_for_analysis(
        mut self,
        analysed: &crate::message::AnalysedBrowserAudio,
    ) -> Result<Self, String> {
        if self.mode == AuditionMode::Raw {
            return Ok(self);
        }
        if analysed.audio.num_frames() == 0 || analysed.audio.sample_rate == 0 {
            return Err("Cannot prepare empty or invalid audio".into());
        }
        if self.source_bpm.is_some() {
            return Ok(self);
        }
        let Some(fit) = analysed.loop_fit else {
            self.mode = AuditionMode::Raw;
            self.source_bpm = None;
            return Ok(self);
        };
        self.source_bpm = Some(fit.source_bpm);
        Ok(self)
    }
}

pub const MEDIA_DRAG_THRESHOLD_PX: f32 = 6.0;
pub const PERFORM_SURFACE_DEFAULT_WIDTH: f32 = 560.0;
pub const DETAIL_PANEL_DEFAULT_HEIGHT: f32 = 280.0;
#[derive(Debug, Clone, PartialEq)]
pub struct PendingMediaDrag {
    pub source: MediaSourceRef,
    /// The rest of a multi-row selection being dragged along, if any.
    pub extra: Vec<MediaSourceRef>,
    pub label: String,
    pub origin_x: f32,
    pub origin_y: f32,
}

/// A press on a device row (instrument, effect, plug-in) that may become a
/// drag onto a tag row.
#[derive(Debug, Clone)]
pub struct PendingTaggableDrag {
    pub item: BrowserTaggable,
    pub label: String,
    pub origin_x: f32,
    pub origin_y: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BrowserDropTarget {
    ArrangementLane {
        track_id: TrackId,
        beat: f64,
        compatible: bool,
    },
    EmptyArrangement {
        beat: f64,
    },
    Sampler {
        track_id: TrackId,
    },
    DrumRackPad {
        track_id: TrackId,
        pad_index: usize,
    },
    /// A Drum Rack card away from its pads, where a drop loads the selected
    /// pad.
    DrumRack {
        track_id: TrackId,
        pad_index: usize,
    },
    /// An empty Clip slot of a track that takes the drag.
    ClipSlot {
        track_id: TrackId,
        row: u32,
    },
    /// The empty space beside the clip launcher's last column, where a drop
    /// adds a track with its Clip in `row`.
    NewTrackSlot {
        row: u32,
    },
    /// A tag row of the browser's TAGS section: a release there tags the
    /// dragged items with that tag.
    TagRow {
        tag_id: u32,
    },
    /// A device panel outside any instrument card, and what a drop there does.
    DevicePanel {
        track_id: TrackId,
        drop: crate::domains::device_panel_drop::DevicePanelDrop,
    },
}
/// View-domain state; none of it is part of the project itself.
#[derive(Debug)]
pub struct ViewState {
    /// What the control under the pointer says of itself.
    pub help: Option<String>,
    pub workspace: Workspace,
    pub detail_panel_tab: DetailPanelTab,
    /// The detail card's height in Arrange and Perform once its divider has
    /// been dragged. `None` until then, so the resting height can still grow
    /// to an open editor's preferred one; a dragged height is honoured over
    /// the whole range, piano roll included.
    pub detail_panel_height: Option<f32>,
    pub detail_panel_resize_active: bool,
    /// The detail card's height in Mix once its divider has been dragged.
    pub mix_detail_panel_height: Option<f32>,
    pub perform_surface_width: f32,
    pub perform_surface_resize_active: bool,
    /// How far the Arrange timeline is zoomed and scrolled.
    pub viewport: crate::timeline_geometry::TimelineViewport,
    /// The Arrange view a zoom to selection replaced, for zoom back.
    pub zoom_before_selection: Option<crate::timeline_geometry::TimelineViewport>,
    /// What the producer asked the clip editor to show of the clip it last
    /// showed. Opening another clip shows that clip afresh.
    pub stored_clip_editor_view: Option<(ClipId, StoredClipView)>,
    /// Whether the audio editor shows its stretch marker.
    pub timestretch: bool,
    /// The notes shown over the waveform of the Clips whose Pitch switch is on.
    pub pitch: PitchView,
    /// The clip editor view a frame of the loop replaced, for zoom back.
    pub clip_view_before_loop: Option<(ClipId, Option<StoredClipView>)>,
    /// Arrange and Section timelines. The transport bar always edits it; the
    /// grid shortcuts edit it unless a clip editor has focus.
    pub arrange_grid: GridConfig,
    /// Piano roll and audio clip editor, following their own zoom.
    pub clip_grid: GridConfig,
    pub context_menu: Option<ContextMenu>,
    /// The Ctrl+P quick-add palette, while open.
    pub quick_add: Option<QuickAddState>,
    /// The palette's last query, kept between openings.
    pub quick_add_last_query: String,
    pub drum_rack_slice_dialog: Option<DrumRackSliceDialog>,
    /// A bounce in place waiting for the go-ahead, since it removes the
    /// track's Perform material.
    pub bounce_confirm: Option<TrackId>,
    /// A dropped multi-track MIDI file waiting for the producer to choose
    /// how it lands.
    pub midi_file_layout_choice: Option<crate::domains::midi_file_import::MidiFileLayoutChoice>,
    pub transient_analysis_dialog: Option<TransientAnalysisDialog>,
    pub edit_menu_open: bool,
    pub cursor_x: f32, // globally tracked for popup positioning and pane drags
    pub cursor_y: f32,
    pub window_width: f32, // last known size for responsive view clamping
    pub window_height: f32,
    /// Whether the window has reported its size yet: until it has, the
    /// widths above are guesses.
    pub window_size_reported: bool,
    /// A project opened before the window reported its size is framed
    /// again once it does, so the whole song shows in Arrange.
    pub frame_song_on_resize: bool,
    pub editing_track_name: Option<TrackId>,
    /// The last press on a channel name, which a quick second one completes.
    pub name_press: Option<(TrackId, std::time::Instant)>,
    pub editing_clip_name: Option<(TrackId, ClipId)>,
    /// The take lane being renamed: its track and lane id.
    pub editing_take_lane: Option<(TrackId, u32)>,
    /// The launcher scene being renamed, by its row.
    pub editing_scene: Option<u32>,
    /// The scene whose name is being dragged, by its row.
    pub dragged_scene: Option<u32>,
    /// The scene name last pressed, and when.
    pub last_scene_press: Option<(u32, std::time::Instant)>,
    pub edit_name_text: String,
    /// The Arrange track header under the pointer, which shows its quieter
    /// actions only while hovered.
    pub hovered_track_header: Option<TrackId>,
    /// Short-lived, engine-authored note flashes for device feedback.
    /// This is view state only and is never persisted with the project.
    pub(crate) drum_pad_flash_until: HashMap<(TrackId, u8), std::time::Instant>,
    /// Modifier keys held now, for mouse clicks that change meaning with
    /// them.
    pub held_modifiers: iced::keyboard::Modifiers,
    /// While rebinding a shortcut in Settings → Shortcuts, the action whose
    /// next key press becomes its new binding.
    pub shortcut_capture: Option<crate::shortcuts::ShortcutAction>,
    /// The bank of buses the mixer's send rows show.
    pub mixer_send_bank: usize,
    /// Whether Perform's launcher hides the mixer under its tracks.
    pub session_mixer_hidden: bool,
    /// What Arrange shows under its timeline.
    pub arrange_lower: ArrangeLowerPane,
    /// Whether the window fills the screen, as last set or read.
    pub fullscreen: bool,
    /// That mixer's height, once its top edge has been dragged.
    pub session_mixer_height: Option<f32>,
    /// The drag of that edge: where the pointer and the height were.
    pub session_mixer_resize: Option<(f32, f32)>,
}
impl Default for ViewState {
    fn default() -> Self {
        Self {
            help: None,
            workspace: Workspace::Perform,
            detail_panel_tab: DetailPanelTab::Clip,
            detail_panel_height: None,
            detail_panel_resize_active: false,
            mix_detail_panel_height: None,
            perform_surface_width: PERFORM_SURFACE_DEFAULT_WIDTH,
            perform_surface_resize_active: false,
            viewport: crate::timeline_geometry::TimelineViewport::new(1.0, 0.0),
            zoom_before_selection: None,
            stored_clip_editor_view: None,
            timestretch: false,
            pitch: PitchView::default(),
            clip_view_before_loop: None,
            arrange_grid: GridConfig::default(),
            clip_grid: GridConfig::default(),
            context_menu: None,
            quick_add: None,
            quick_add_last_query: String::new(),
            drum_rack_slice_dialog: None,
            bounce_confirm: None,
            midi_file_layout_choice: None,
            transient_analysis_dialog: None,
            edit_menu_open: false,
            cursor_x: 0.0,
            cursor_y: 0.0,
            window_width: 1400.0,
            window_height: 900.0,
            window_size_reported: false,
            frame_song_on_resize: false,
            editing_track_name: None,
            name_press: None,
            editing_clip_name: None,
            editing_take_lane: None,
            editing_scene: None,
            dragged_scene: None,
            last_scene_press: None,
            edit_name_text: String::new(),
            hovered_track_header: None,
            drum_pad_flash_until: HashMap::new(),
            held_modifiers: iced::keyboard::Modifiers::empty(),
            shortcut_capture: None,
            mixer_send_bank: 0,
            session_mixer_hidden: false,
            arrange_lower: ArrangeLowerPane::Detail,
            fullscreen: false,
            session_mixer_height: None,
            session_mixer_resize: None,
        }
    }
}

impl ViewState {
    pub(crate) fn clip_editor_view(&self, clip_id: ClipId) -> Option<StoredClipView> {
        self.stored_clip_editor_view
            .filter(|(shown, _)| *shown == clip_id)
            .map(|(_, viewport)| viewport)
    }

    const DRUM_PAD_FLASH_HOLD: std::time::Duration = std::time::Duration::from_millis(140);

    pub fn trigger_drum_pad_flash(
        &mut self,
        track_id: TrackId,
        pitch: u8,
        now: std::time::Instant,
    ) {
        self.drum_pad_flash_until
            .insert((track_id, pitch), now + Self::DRUM_PAD_FLASH_HOLD);
    }

    pub fn drum_pad_is_flashing(
        &self,
        track_id: TrackId,
        pitch: u8,
        now: std::time::Instant,
    ) -> bool {
        self.drum_pad_flash_until
            .get(&(track_id, pitch))
            .is_some_and(|expires_at| *expires_at > now)
    }

    pub fn drum_pad_bank_is_flashing(
        &self,
        track_id: TrackId,
        bank: usize,
        now: std::time::Instant,
    ) -> bool {
        let first_pad = bank.saturating_mul(foniq_core::track::DRUM_RACK_BANK_SIZE);
        let end_pad = first_pad
            .saturating_add(foniq_core::track::DRUM_RACK_BANK_SIZE)
            .min(foniq_core::track::DRUM_RACK_PAD_COUNT);
        (first_pad..end_pad).any(|pad| {
            foniq_core::track::drum_rack_pad_pitch(pad)
                .is_some_and(|pitch| self.drum_pad_is_flashing(track_id, pitch, now))
        })
    }

    pub fn prune_drum_pad_flashes(&mut self, now: std::time::Instant) {
        self.drum_pad_flash_until
            .retain(|_, expires_at| *expires_at > now);
    }

    pub fn dismiss_clip_dialogs_for(
        &mut self,
        location: foniq_project::TimelineLocation,
        deleted: &HashSet<(TrackId, ClipId)>,
    ) {
        if self.drum_rack_slice_dialog.is_some_and(|dialog| {
            dialog.location == location && deleted.contains(&(dialog.track_id, dialog.clip_id))
        }) {
            self.drum_rack_slice_dialog = None;
        }
        if self
            .transient_analysis_dialog
            .as_ref()
            .is_some_and(|dialog| {
                dialog.location == location && deleted.contains(&(dialog.track_id, dialog.clip_id))
            })
        {
            self.transient_analysis_dialog = None;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrumRackSliceDialog {
    pub location: foniq_project::TimelineLocation,
    pub track_id: TrackId,
    pub clip_id: ClipId,
    pub markers: crate::domains::arrangement::AudioSliceMarkers,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransientAnalysisDialog {
    pub location: foniq_project::TimelineLocation,
    pub track_id: TrackId,
    pub clip_id: ClipId,
    pub sensitivity: foniq_core::onset::TransientSensitivity,
    pub sensitivity_input: String,
}

impl TransientAnalysisDialog {
    pub fn set_sensitivity(&mut self, percent: u8) {
        self.sensitivity = foniq_core::onset::TransientSensitivity::new(percent);
        self.sensitivity_input = self.sensitivity.percent().to_string();
    }

    pub fn edit_sensitivity_input(&mut self, input: String) {
        if let Some(sensitivity) = parse_transient_sensitivity(&input) {
            self.sensitivity = sensitivity;
        }
        self.sensitivity_input = input;
    }

    pub fn normalize_sensitivity_input(&mut self) {
        self.sensitivity_input = self.sensitivity.percent().to_string();
    }

    pub fn commit_sensitivity_input(&mut self) -> bool {
        let Some(sensitivity) = parse_transient_sensitivity(&self.sensitivity_input) else {
            return false;
        };
        self.set_sensitivity(sensitivity.percent());
        true
    }
}

fn parse_transient_sensitivity(input: &str) -> Option<foniq_core::onset::TransientSensitivity> {
    let percent = input
        .trim()
        .trim_end_matches('%')
        .trim()
        .parse::<u16>()
        .ok()?;
    Some(foniq_core::onset::TransientSensitivity::new(
        percent.min(u8::MAX.into()) as u8,
    ))
}

/// Right-click context menu state.
#[derive(Debug, Clone)]
pub struct ContextMenu {
    pub x: f32,
    pub y: f32,
    pub target: ContextMenuTarget,
}

/// The Ctrl+P quick-add palette's transient state.
#[derive(Debug, Clone)]
pub struct QuickAddState {
    /// The search text; kept between openings.
    pub query: String,
    /// The highlighted row in the filtered list.
    pub selected: usize,
    /// Which kind of item the list shows.
    pub kind: QuickAddKind,
}

/// The kind filters of the quick-add palette's bottom row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickAddKind {
    All,
    Instruments,
    Effects,
    Plugins,
    Samples,
}

impl QuickAddKind {
    pub const ALL: [QuickAddKind; 5] = [
        QuickAddKind::All,
        QuickAddKind::Instruments,
        QuickAddKind::Effects,
        QuickAddKind::Plugins,
        QuickAddKind::Samples,
    ];

    pub fn label(self) -> &'static str {
        match self {
            QuickAddKind::All => "All",
            QuickAddKind::Instruments => "Instruments",
            QuickAddKind::Effects => "Effects",
            QuickAddKind::Plugins => "Plugins",
            QuickAddKind::Samples => "Samples",
        }
    }
}

/// What the context menu targets.
#[derive(Debug, Clone)]
pub enum ContextMenuTarget {
    Clip {
        track_id: TrackId,
        clip_id: ClipId,
        is_note_clip: bool,
    },
    TimeSelection {
        start_beats: f64,
        end_beats: f64,
        track_id: Option<TrackId>,
    },
    AudioClipDetail {
        location: foniq_project::TimelineLocation,
        track_id: TrackId,
        clip_id: ClipId,
        source_frame: u64,
        timeline_frame: u64,
        transient_marker: Option<u64>,
        warp_marker: Option<u64>,
    },
    TrackHeader {
        track_id: TrackId,
    },
    /// The bar of an automation Clip on a lane.
    AutomationClip {
        track_id: TrackId,
        lane_id: foniq_core::id::LaneId,
        index: usize,
    },
    /// A scene of Perform's launcher.
    LauncherScene {
        row: u32,
    },
    ArrangementEmpty,
    /// The list of a Grid module's choice (a wave, a filter type, a mode).
    GridChoice {
        target: crate::domains::grid::GridTarget,
        module: u8,
        param: usize,
    },
    /// The metronome button: its count-in, as Live's metronome menu.
    Metronome,
    /// Free space on a track's row in Arrange: a track added from here goes
    /// below it.
    ArrangementLane {
        track_id: TrackId,
    },
    /// A browser result row: media file entry.
    BrowserEntry {
        source: MediaSourceRef,
    },
    /// A tag row of the browser's TAGS section.
    BrowserTag {
        id: u32,
    },
    /// A tag folder row of the browser's TAGS section.
    BrowserTagFolder {
        id: u32,
    },
    /// A device row of the browser's results (instrument, effect, plug-in),
    /// for its tag toggles.
    BrowserTaggable {
        item: BrowserTaggable,
    },
    /// A device parameter control (knob), for its "Automate" item.
    AutomationParam {
        track_id: TrackId,
        target: foniq_core::automation::AutomationTarget,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PianoRollEditMode {
    #[default]
    Select,
    Draw,
}

/// A value of each note drawn as bars under the piano roll.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum NoteLane {
    #[default]
    Velocity,
    Chance,
    Repeats,
}

impl NoteLane {
    pub const ALL: [Self; 3] = [Self::Velocity, Self::Chance, Self::Repeats];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Velocity => "VEL",
            Self::Chance => "CHA",
            Self::Repeats => "REP",
        }
    }

    /// The lowest and highest value a note can hold.
    pub const fn range(self) -> (u8, u8) {
        match self {
            Self::Velocity => (1, 127),
            Self::Chance => (0, foniq_core::note_play::MAX_CHANCE),
            Self::Repeats => (1, foniq_core::note_play::MAX_REPEATS),
        }
    }

    pub fn value(self, note: &foniq_core::midi::MidiNote) -> u8 {
        let (low, high) = self.range();
        match self {
            Self::Velocity => note.velocity,
            Self::Chance => note.play.chance(),
            Self::Repeats => note.play.repeats(),
        }
        .clamp(low, high)
    }

    /// `play` with this lane's value set; velocity is not part of it.
    pub fn with_value(
        self,
        play: foniq_core::note_play::NotePlay,
        value: u8,
    ) -> foniq_core::note_play::NotePlay {
        match self {
            Self::Velocity => play,
            Self::Chance => play.with_chance(value),
            Self::Repeats => play.with_repeats(value),
        }
    }
}

/// Piano roll domain slice: view scroll and the edit-mode toggle.
#[derive(Debug)]
pub struct PianoRollState {
    pub scroll_y: f32,
    /// The note clip the scroll was last set for.
    pub framed_clip: Option<foniq_core::id::ClipId>,
    pub edit_mode: PianoRollEditMode,
    /// Drawn and moved notes keep to the clip's scale.
    pub snap_to_scale: bool,
    /// What the lane under the notes draws.
    pub lane: NoteLane,
    /// How hard step input writes the computer keyboard and clicked keys.
    pub step_velocity: u8,
    /// The note of the computer keyboard's first key in step input.
    pub step_base: u8,
    /// Computer keys held in step input, with the note each one wrote.
    pub step_keys: Vec<(String, u8)>,
    /// The chord each drawn note stands for.
    pub chord: foniq_core::scale::ChordKind,
    /// Step input, while it is on.
    pub step: Option<crate::domains::piano_roll::StepInput>,
    /// The height of the lane under the notes, set by dragging its top edge.
    pub lane_height: f32,
    /// The lane's edge being dragged: where the pointer and the height were.
    pub lane_resize: Option<(f32, f32)>,
}

impl Default for PianoRollState {
    fn default() -> Self {
        Self {
            scroll_y: crate::widgets::piano_roll::default_scroll_y(200.0),
            framed_clip: None,
            edit_mode: PianoRollEditMode::default(),
            snap_to_scale: true,
            lane: NoteLane::default(),
            step_velocity: 100,
            step_base: 60,
            step_keys: Vec::new(),
            chord: Default::default(),
            step: None,
            lane_height: crate::widgets::piano_roll::VelocityLaneWidget::HEIGHT,
            lane_resize: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    Audio,
    Midi,
    Project,
    Plugins,
    Warping,
    Stems,
    Perform,
    Appearance,
    Shortcuts,
    Updates,
}

#[cfg(test)]
mod undo_tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceMenuCategory {
    Instruments,
    Effects,
    Plugins,
}

#[derive(Debug, Clone)]
pub struct DeviceContextMenu {
    pub x: f32,
    pub y: f32,
    pub track_id: TrackId,
    pub category: Option<DeviceMenuCategory>,
    pub search: String,
}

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

pub struct AppState {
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

impl AppState {
    /// Capture the complete canonical project state shared by Undo, Capture,
    /// engine-event commits, and project replay.
    /// Arrange's tempo lane, when it draws anything.
    pub fn tempo_lane(&self) -> Option<&foniq_core::automation::AutomationLane> {
        self.arrange_content(foniq_core::id::TrackId::MASTER)
            .and_then(|content| foniq_core::tempo::tempo_lane(&content.automation))
    }

    /// Copy the project's signatures into the grids, so bar snaps land on
    /// bar lines. The clip editor counts from its clip's own start and keeps
    /// one signature throughout, as a Live clip does: its scene's, else the
    /// one in force where the Arrange Clip begins.
    pub fn sync_grid_meter(&mut self) {
        let meter = self.transport.meter;
        self.view.arrange_grid.meter = meter;
        let signature = self
            .launcher_clip_signature()
            .or_else(|| self.arrange_clip_signature())
            .unwrap_or_else(|| meter.signature_at_bar(0));
        self.view.clip_grid.meter = foniq_core::meter::MeterMap::uniform(signature);
    }

    /// The signature where the Arrange note Clip open in the editor begins.
    fn arrange_clip_signature(&self) -> Option<foniq_core::meter::TimeSignature> {
        if self.view.workspace == Workspace::Perform {
            return None;
        }
        let (track_id, clip_id) = self.arrangement.selected_note_clip?;
        let clip = self
            .arrange_content(track_id)?
            .note_clips
            .iter()
            .find(|clip| clip.id == clip_id)?;
        Some(
            self.transport
                .meter
                .position_at(clip.position_beats)
                .signature,
        )
    }

    /// The signature of the scene whose row holds the Clip open in the
    /// Clips view, when that scene sets one: its bars are counted in it.
    pub fn launcher_clip_signature(&self) -> Option<foniq_core::meter::TimeSignature> {
        if self.view.workspace != Workspace::Perform
            || self.perform.layout != foniq_project::PerformLayout::Clips
        {
            return None;
        }
        let clip = self
            .perform
            .clips
            .by_id(self.perform.clip_editor.selected?)?;
        self.perform.clips.scene(clip.row)?.signature
    }

    pub fn project_snapshot(&self) -> ProjectSnapshot {
        ProjectSnapshot {
            project_tracks: Arc::clone(&self.project_tracks),
            arrange_timeline: Arc::clone(&self.arrangement.timeline),
            sections: Arc::clone(&self.perform.sections),
            launcher_clips: Arc::clone(&self.perform.clips),
            bpm: self.transport.bpm,
            meter: self.transport.meter,
            project_swing: self.perform.project_swing(),
            loop_enabled: self.transport.loop_enabled,
            loop_start_beats: self.transport.loop_start_beats,
            loop_end_beats: self.transport.loop_end_beats,
        }
    }

    pub fn apply_audio_stream_event(
        &mut self,
        event: foniq_audio_io::audio_stream::AudioStreamEvent,
    ) {
        use foniq_audio_io::audio_stream::AudioStreamEvent;

        match event {
            AudioStreamEvent::Running => {
                self.audio_stream_health = AudioStreamHealth::Running;
            }
            AudioStreamEvent::Error(cause) => {
                self.status_text = format!("Audio stream error: {cause}");
                self.audio_stream_health = AudioStreamHealth::Error(cause);
                self.audio_cpu_load_percent = 0.0;
            }
            AudioStreamEvent::Rebuilding => {
                self.status_text = "Rebuilding audio stream…".into();
                self.audio_stream_health = AudioStreamHealth::Rebuilding;
            }
            AudioStreamEvent::Recovered => {
                self.status_text = "Audio stream recovered".into();
                self.audio_stream_health = AudioStreamHealth::Running;
            }
            AudioStreamEvent::ConfigurationRejected(cause) => {
                self.status_text = format!(
                    "Audio configuration rejected — previous output remains active: {cause}"
                );
                self.audio_stream_health = AudioStreamHealth::Running;
            }
        }
    }

    /// Takes the stream's dropout count, saying so when it has grown.
    pub fn observe_audio_dropouts(&mut self, count: u32, now: std::time::Instant) {
        if count > self.audio_dropouts {
            self.audio_dropout_at = Some(now);
            self.status_text = format!(
                "Audio dropout ({count} so far) · a larger buffer in Settings gives more room"
            );
        }
        self.audio_dropouts = count;
    }

    /// Whether the load indicator still shows a recent dropout at `now`.
    pub fn audio_dropped_out(&self, now: std::time::Instant) -> bool {
        self.audio_dropout_at.is_some_and(|at| {
            now.saturating_duration_since(at) < crate::widgets::level_meter::CLIP_HOLD
        })
    }

    pub fn update_audio_cpu_load(&mut self, measured_percent: Option<f32>) {
        let running = matches!(self.audio_stream_health, AudioStreamHealth::Running);
        match measured_percent.filter(|_| running) {
            Some(measured) => {
                if let Some(shown) = self.cpu_load.take(measured, std::time::Instant::now()) {
                    self.audio_cpu_load_percent = shown;
                }
            }
            // Without a stream there is nothing to average.
            None => {
                self.cpu_load = Default::default();
                self.audio_cpu_load_percent = 0.0;
            }
        }
    }

    pub fn position_seconds(&self) -> f64 {
        self.transport.position_samples as f64 / self.transport.sample_rate as f64
    }

    pub fn duration_seconds(&self) -> f64 {
        let samples = self.total_duration_samples();
        if samples > 0 {
            samples as f64 / self.transport.sample_rate as f64
        } else {
            0.0
        }
    }

    #[allow(dead_code)]
    pub fn position_normalized(&self) -> f64 {
        let dur = self.duration_seconds();
        if dur <= 0.0 {
            0.0
        } else {
            (self.position_seconds() / dur).clamp(0.0, 1.0)
        }
    }

    pub fn format_time(seconds: f64) -> String {
        let mins = (seconds / 60.0) as u32;
        let secs = seconds % 60.0;
        format!("{mins:02}:{secs:05.2}")
    }

    /// Pixels per beat at the current zoom level.
    #[allow(dead_code)]
    pub fn pixels_per_beat(&self) -> f32 {
        self.view.viewport.geometry().pixels_per_beat()
    }

    /// Number of beats visible in a canvas of the given width.
    #[allow(dead_code)]
    pub fn visible_beats(&self, canvas_width: f32) -> f64 {
        self.view.viewport.geometry().visible_beats(canvas_width)
    }

    /// Convert a beat value to a pixel x coordinate in the viewport.
    #[allow(dead_code)]
    pub fn beat_to_x(&self, beat: f64) -> f32 {
        self.view.viewport.geometry().beat_to_x(beat)
    }

    /// Convert a pixel x coordinate in the viewport to a beat value.
    #[allow(dead_code)]
    pub fn x_to_beat(&self, x: f32) -> f64 {
        self.view.viewport.geometry().x_to_beat(x)
    }

    /// Where the song's last clip ends, in beats; zero for an empty song.
    pub fn song_beats(&self) -> f64 {
        if self.transport.bpm > 0.0 {
            self.duration_seconds() * self.transport.bpm / 60.0
        } else {
            0.0
        }
    }

    /// How long the song lasts as heard, under the tempo lane when there is
    /// one.
    pub fn song_seconds(&self) -> f64 {
        match self.tempo_lane() {
            Some(lane) => foniq_core::tempo::seconds_at(
                std::slice::from_ref(lane),
                self.song_beats(),
                self.transport.bpm,
            ),
            None => self.duration_seconds(),
        }
    }

    /// Total duration in beats across all tracks, with generous padding.
    pub fn total_beats(&self) -> f64 {
        let content_beats = self.song_beats();
        if content_beats > 0.0 {
            // Pad by 32 beats or 25% of content, whichever is larger
            let padding = (content_beats * 0.25).max(32.0);
            (content_beats + padding).max(64.0)
        } else {
            // Minimum 64 beats for empty projects
            64.0
        }
    }

    /// Check if a clip is in the multi-selection set.
    #[allow(dead_code)]
    pub fn is_clip_selected(&self, clip_id: ClipId) -> bool {
        self.arrangement.selected_clips.iter().any(|sel| match sel {
            ArrangementSelection::AudioClip { clip_id: cid, .. } => *cid == clip_id,
            ArrangementSelection::NoteClip { clip_id: cid, .. } => *cid == clip_id,
        })
    }

    /// Returns the single selected clip if exactly one is selected.
    #[allow(dead_code)]
    pub fn single_selected_clip(&self) -> Option<ArrangementSelection> {
        if self.arrangement.selected_clips.len() == 1 {
            self.arrangement.selected_clips.iter().next().copied()
        } else {
            None
        }
    }

    pub fn find_track(&self, id: TrackId) -> Option<&ProjectTrack> {
        self.project_tracks.find(id)
    }

    /// Whether any channel, bus or the master still holds this effect.
    pub fn has_effect(&self, id: foniq_core::id::EffectId) -> bool {
        let project = &self.project_tracks;
        project
            .tracks
            .iter()
            .chain(&project.buses)
            .chain(std::iter::once(&project.master))
            .any(|track| track.effects.iter().any(|effect| effect.id == id))
    }

    pub fn find_track_mut(&mut self, id: TrackId) -> Option<&mut ProjectTrack> {
        Arc::make_mut(&mut self.project_tracks).find_mut(id)
    }

    pub fn arrange_content(&self, id: TrackId) -> Option<&TrackTimelineContent> {
        self.arrangement.timeline.get(id)
    }

    pub fn arrange_content_mut(&mut self, id: TrackId) -> &mut TrackTimelineContent {
        Arc::make_mut(&mut self.arrangement.timeline).ensure(id)
    }

    /// The Timeline Editor currently visible to the producer.
    ///
    /// Workspace identity is resolved here at the application boundary; the
    /// editor and its widgets only receive the resolved target.
    pub fn active_timeline_editor(&self) -> &TimelineEditorState {
        if self.view.workspace == Workspace::Perform
            && (self.perform.layout == foniq_project::PerformLayout::Clips
                || self.perform.has_selected_timeline())
        {
            self.perform.timeline_editor()
        } else {
            &self.arrangement.editor
        }
    }

    pub fn active_timeline_editor_mut(&mut self) -> &mut TimelineEditorState {
        if self.view.workspace == Workspace::Perform
            && (self.perform.layout == foniq_project::PerformLayout::Clips
                || self.perform.has_selected_timeline())
        {
            self.perform.timeline_editor_mut()
        } else {
            &mut self.arrangement.editor
        }
    }

    pub fn active_timeline_content(&self, id: TrackId) -> Option<&TrackTimelineContent> {
        self.active_timeline_editor().timeline.get(id)
    }

    /// Total duration in samples across all tracks (max clip end position).
    pub fn total_duration_samples(&self) -> u64 {
        let audio_max = self
            .arrangement
            .timeline
            .by_track
            .values()
            .flat_map(|content| content.clips.iter())
            .map(|c| c.position.saturating_add(c.duration))
            .max()
            .unwrap_or(0);

        // Include note clips: convert beat positions to samples
        let spb = if self.transport.bpm > 0.0 {
            self.transport.sample_rate as f64 * 60.0 / self.transport.bpm
        } else {
            0.0
        };
        let note_max = if spb > 0.0 {
            self.arrangement
                .timeline
                .by_track
                .values()
                .flat_map(|content| content.note_clips.iter())
                .map(|c| ((c.position_beats + c.duration_beats) * spb) as u64)
                .max()
                .unwrap_or(0)
        } else {
            0
        };

        audio_max.max(note_max)
    }
}

#[cfg(test)]
#[path = "audio_stream_health_tests.rs"]
mod audio_stream_health_tests;

#[cfg(test)]
#[path = "app_state_tests.rs"]
mod tests;
