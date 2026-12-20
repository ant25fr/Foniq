//! Interface state types: browser drags, the view, dialogs, menus, piano roll.

use super::*;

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
    /// Whether Perform leaves the rack out, so its launcher takes the height.
    pub perform_rack_hidden: bool,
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
            perform_rack_hidden: false,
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

    pub(super) const DRUM_PAD_FLASH_HOLD: std::time::Duration = std::time::Duration::from_millis(140);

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
    /// The list of a Grid family's modules, to add one to the patch.
    GridFamily {
        target: crate::domains::grid::GridTarget,
        family: foniq_core::grid::ModuleFamily,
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
    /// What the step sequencer shows.
    pub steps: crate::domains::piano_roll::steps::StepSequencerState,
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
            steps: Default::default(),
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
