//! Sample-browser and audition UI state.
//! Split from state/mod.rs.

use super::ArrangementSelection;
use super::*;
use foniq_core::id::ClipId;

/// A preview that starts on the head of its file, decoded at once, and moves
/// on to the whole file when that is decoded. The number is the audition
/// request it belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AuditionHead {
    #[default]
    None,
    /// The head is being decoded; nothing plays yet.
    Waiting(u64),
    /// The head plays; the whole file takes its place when it arrives.
    Playing(u64),
}

/// A device category the browser can show in place of samples, listed in
/// the Places pane above the sample roots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserCategory {
    Instruments,
    Fx,
    Plugins,
    /// The plugins that play notes, under Plugins.
    PluginInstruments,
    /// The plugins that change a sound, under Plugins.
    PluginEffects,
}

impl BrowserCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::Instruments => "Instruments",
            Self::Fx => "FX",
            Self::Plugins => "Plugins",
            Self::PluginInstruments => "Instruments",
            Self::PluginEffects => "Effects",
        }
    }

    /// The small-caps caption over the category's entries in the results pane.
    pub fn caption(self) -> &'static str {
        match self {
            Self::Instruments => "INSTRUMENTS",
            Self::Fx => "FX",
            Self::Plugins => "PLUGINS",
            Self::PluginInstruments => "PLUGIN INSTRUMENTS",
            Self::PluginEffects => "PLUGIN EFFECTS",
        }
    }

    pub fn icon(self) -> char {
        match self {
            Self::Instruments => crate::icons::MUSIC,
            Self::Fx => crate::icons::SLIDERS_VERTICAL,
            Self::Plugins => crate::icons::PLUG,
            Self::PluginInstruments => crate::icons::MUSIC,
            Self::PluginEffects => crate::icons::SLIDERS_VERTICAL,
        }
    }
}

/// A special sidebar place, shown in the results pane like a folder but
/// listing the library's pins or recent items instead of a folder's files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpecialPlace {
    Pinned,
    Recent,
    /// Items carrying any of these tag ids.
    Tags(Vec<u32>),
}

impl SpecialPlace {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Pinned => "Pinned",
            Self::Recent => "Recent",
            Self::Tags(_) => "Tags",
        }
    }

    pub fn icon(&self) -> char {
        match self {
            Self::Pinned => crate::icons::PIN,
            Self::Recent => crate::icons::HISTORY,
            Self::Tags(_) => crate::icons::PALETTE,
        }
    }

    /// The small-caps caption over the place's rows in the results pane.
    pub fn caption(&self) -> &'static str {
        match self {
            Self::Pinned => "PINNED",
            Self::Recent => "RECENT",
            Self::Tags(_) => "TAGS",
        }
    }
}

/// The persistent form of a pinned or recent entry: its absolute path.
/// Only local files can be pinned or recent, so one string is enough.
pub fn browser_path_string(source: &MediaSourceRef) -> String {
    match source {
        MediaSourceRef::LocalFile { path } => path.display().to_string(),
        MediaSourceRef::StagedProjectMedia { source_path, .. } => source_path.display().to_string(),
        MediaSourceRef::StagedRemoteProjectMedia { provenance, .. } => match provenance.as_ref() {
            foniq_core::track::MediaProvenance::Local { source_path } => {
                source_path.display().to_string()
            }
            _ => String::new(),
        },
        MediaSourceRef::ProjectMedia { .. } | MediaSourceRef::DropboxFile { .. } => String::new(),
    }
}

pub const BROWSER_DOCK_MIN_WIDTH: f32 = 300.0;
pub const BROWSER_DOCK_DEFAULT_WIDTH: f32 = 410.0;
pub const BROWSER_DOCK_MAX_WIDTH: f32 = 650.0;
pub const ARRANGE_MIN_WIDTH_WITH_BROWSER: f32 = 560.0;
pub const BROWSER_PLACES_MIN_WIDTH: f32 = 124.0;
pub const BROWSER_PLACES_MAX_WIDTH: f32 = 176.0;
pub const BROWSER_RESULTS_PAGE_SIZE: usize = 200;
/// How many recent items the browser keeps.
pub const BROWSER_RECENT_CAP: usize = 50;
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BrowserAuditionPlan {
    Raw,
    Warp { source_bpm: f64 },
}

/// A MIDI file handed to the Audition Bus and the track it plays on, fixed
/// when it started.
#[derive(Debug, Clone, PartialEq)]
pub struct MidiAuditionStart {
    pub source: MediaSourceRef,
    pub target: Option<TrackId>,
}

/// What the Audition footer says the Audition is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditionStatus {
    /// A Raw buffer plays while its Warp treatment is prepared.
    Warping,
    Preparing,
    Queued,
    Playing(Option<AuditionMode>),
    /// The selected source could not be read, so its strip or waveform is
    /// empty.
    Unavailable,
    /// A source is ready to audition in the selected treatment.
    Ready(AuditionMode),
    Select,
}

impl AuditionStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Warping => "WARPING",
            Self::Preparing => "PREPARING",
            Self::Queued => "QUEUED",
            Self::Playing(Some(mode)) | Self::Ready(mode) => mode.label(),
            Self::Playing(None) => "PLAYING",
            Self::Unavailable => "UNAVAILABLE",
            Self::Select => "SELECT",
        }
    }

    /// Whether the status keeps the footer's fixed width, so the waveform or
    /// strip beside it never shifts. An unreadable source leaves that empty,
    /// so its longer status may push it aside.
    pub fn keeps_its_width(self) -> bool {
        self != Self::Unavailable
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BrowserSearchScope {
    #[default]
    SelectedFolder,
    Root,
    Everywhere,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalRootCatalogState {
    Indexing,
    Updating,
    Ready { warnings: Vec<String> },
    Stale { error: String },
}

impl LocalRootCatalogState {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Indexing => "INDEXING",
            Self::Updating => "UPDATING",
            Self::Ready { warnings } if warnings.is_empty() => "READY",
            Self::Ready { .. } => "WARN",
            Self::Stale { .. } => "STALE",
        }
    }

    pub fn is_busy(&self) -> bool {
        matches!(self, Self::Indexing | Self::Updating)
    }
}

/// Browser domain slice: local sample browsing, and
/// drag-and-drop from the browser into the arrangement.
#[derive(Debug, Clone)]
pub struct BrowserState {
    pub open: bool,
    pub keyboard_focus: bool,
    /// Remembered user width. The rendered width may temporarily yield to a
    /// narrow window without overwriting this preference.
    pub dock_width: f32,
    pub dock_resize_active: bool,
    pub search: String,
    pub roots: Vec<PathBuf>,
    /// The samples that come with FONIQ, shown as Library > Samples; one of
    /// the roots, but neither saved nor listed with the user's folders.
    pub samples_root: Option<PathBuf>,
    pub entries: Vec<SampleBrowserEntry>,
    pub folders: Vec<SampleBrowserFolder>,
    /// Bumped whenever `entries`/`folders` change so memoized result
    /// lists (see [`Self::local_results`]) know to recompute.
    pub catalog_revision: u64,
    pub(crate) local_results_cache: std::cell::RefCell<LocalResults>,
    /// Absolute Local Source Storage folder currently shown in Results. `None`
    /// is the All Roots location.
    pub current_folder: Option<PathBuf>,
    pub expanded_local_folders: HashSet<PathBuf>,
    pub search_scope: BrowserSearchScope,
    pub results_visible_limit: usize,
    pub root_catalog_states: HashMap<PathBuf, LocalRootCatalogState>,
    pub root_refresh_revisions: HashMap<PathBuf, u64>,
    pub root_watch_errors: HashMap<PathBuf, String>,
    pub scan_warnings: Vec<String>,
    pub scan_error: Option<String>,
    pub selected_source: Option<MediaSourceRef>,
    /// Extra selected rows of a multi-selection (Ctrl+click); the primary
    /// selection stays `selected_source`, so preview/audition keep working.
    pub selected_extra: std::collections::HashSet<MediaSourceRef>,
    /// Which sidebar place is shown besides folders and categories.
    pub special_place: Option<SpecialPlace>,
    /// Pinned items, most recently pinned last. Persisted in ui.json.
    pub pins: Vec<MediaSourceRef>,
    /// Recently imported items, newest first, capped at 50. Persisted.
    pub recent: Vec<MediaSourceRef>,
    /// Row under the pointer, to show its play button.
    pub hovered_source: Option<MediaSourceRef>,
    /// Sidebar section open state: "PINNED", "LIBRARY", "FOLDERS".
    pub sections_open: std::collections::HashMap<&'static str, bool>,
    /// Double-click detection for result rows.
    pub entry_double_click: crate::widgets::double_click::DoubleClick,
    /// Colour tags of the library, seven at first. Persisted in ui.json.
    pub tags: Vec<TagDef>,
    /// Tag folders tree (top level). Persisted.
    pub tag_tree: Vec<TagFolderNode>,
    /// Tag ids sitting at the top level (not inside any folder).
    pub top_tag_ids: Vec<u32>,
    /// The highest tag or folder id ever removed, so none is reused.
    pub retired_tag_id: u32,
    /// Per-item tagging, keyed by absolute path. Persisted.
    pub item_tags: std::collections::HashMap<String, Vec<u32>>,
    /// Active footer-dot tag filters (any-of); empty shows everything.
    pub tag_filters: Vec<u32>,
    /// Expanded tag folders in the sidebar.
    pub expanded_tag_folders: std::collections::HashSet<u32>,
    /// Inline rename shown inside a tag context menu (transient).
    pub renaming_tag: Option<u32>,
    pub renaming_folder: Option<u32>,
    pub rename_text: String,
    /// Two-step remove confirmation inside the tag context menus.
    pub confirm_remove_tag: Option<u32>,
    pub confirm_remove_folder: Option<u32>,
    /// Decoded audio used only for the selected Browser source's visual
    /// waveform. Audition still travels through the existing engine path.
    pub waveform_source: Option<MediaSourceRef>,
    pub waveform_audio: Option<Arc<DecodedAudio>>,
    pub waveform_loop_fit: Option<crate::warp::LoopGridFit>,
    pub waveform_loading: bool,
    pub waveform_error: Option<String>,
    /// Decoded previews of recently selected local files, so selecting one
    /// again neither decodes nor re-analyses it. Bounded by entry count
    /// and total cached frames.
    pub preview_cache: HashMap<PathBuf, Arc<crate::message::AnalysedBrowserAudio>>,
    pub preview_cache_order: std::collections::VecDeque<PathBuf>,
    pub audition_enabled: bool,
    pub audition_gain: f32,
    pub audition_loading: bool,
    pub audition_playing: bool,
    pub audition_queued: bool,
    pub audition_position_frames: u64,
    /// Where the next audition starts, because the playhead was dragged
    /// there while nothing played. Not the position the last voice reached:
    /// a new sample always starts at its beginning.
    pub audition_start_at: Option<u64>,
    /// The next audition is another treatment of the sample that plays (Raw
    /// to Warp): it goes on from the same proportion of the sample as the
    /// voice has reached when it starts, however long each one is.
    pub audition_continues: bool,
    /// Treatment currently handed to the Audition Bus. This can be RAW while
    /// the selected intent remains WARP and its source BPM is unresolved.
    pub audition_playback_mode: Option<AuditionMode>,
    /// Monotonic token minted by [`Self::begin_audition_load`] and
    /// invalidated by [`Self::cancel_audition_requests`]; async decode
    /// and WARP completions carry it so stale results never start
    /// playback after the user stopped or superseded the request.
    pub audition_generation: u64,
    /// Where a preview stands that starts on the first seconds of its file
    /// while the whole file is still being decoded.
    pub audition_head: AuditionHead,
    /// The file being decoded ahead, for the preview of the row the arrow
    /// keys will reach next.
    pub prefetching: Option<PathBuf>,
    /// The audio the Audition Bus plays, and the buffers its fading voices
    /// may still hold.
    pub audition_audio: super::EngineHeld<DecodedAudio, 4>,
    /// The selected MIDI file's notes, shown in place of a waveform.
    pub midi_preview: Option<crate::domains::midi_audition::MidiPreview>,
    /// The MIDI file the Audition Bus plays, and the ones it may still hold.
    pub audition_pattern: super::EngineHeld<foniq_engine::midi_audition::MidiAuditionPattern, 4>,
    /// The MIDI file last handed to the Audition Bus.
    pub midi_audition: Option<MidiAuditionStart>,
    pub audition_mode: AuditionMode,
    pub scan_in_progress: bool,
    /// The device category shown in the results pane instead of samples;
    /// `None` while browsing samples.
    pub category: Option<BrowserCategory>,
    pub pending_drag: Option<PendingMediaDrag>,
    pub drag_source: Option<MediaSourceRef>,
    /// The other selected rows of a multi-row drag (primary is drag_source).
    pub drag_extra: Vec<MediaSourceRef>,
    /// A press on a device row that has not moved far enough to be a drag.
    pub pending_taggable: Option<PendingTaggableDrag>,
    /// The device (instrument / effect / plug-in) an active drag carries.
    pub tag_drag: Option<BrowserTaggable>,
    /// The channel whose device rack a dragged device is over.
    pub rack_hover: Option<foniq_core::id::TrackId>,
    /// The device row clicked last, and when: a double-click adds one device.
    pub last_device_click: Option<(BrowserTaggable, std::time::Instant)>,
    /// Transient: the track a multi-row empty-area drop's group created, so
    /// the group's other clips land on it instead of making new tracks.
    pub new_track_group: Option<(u64, foniq_core::id::TrackId)>,
    /// Transient: the Clips each multi-row lane drop has placed so far.
    pub drop_batches: std::collections::HashMap<u64, std::collections::HashSet<ClipId>>,
    /// Transient: where each ordered drop starts on its lane, in samples.
    pub drop_origins: std::collections::HashMap<u64, u64>,
    /// Transient: the number the last such drop took.
    pub last_drop_batch: u64,
    pub drag_label: Option<String>,
    pub drag_target: Option<BrowserDropTarget>,
    /// Set while the drag in flight is a file from another app.
    pub desktop_drop: Option<DesktopDrop>,
    /// What the drag in flight has read of its file, kept for the drag's
    /// life so the ghost never reads it twice.
    pub ghost_cache: Option<crate::domains::drop_ghost::GhostCache>,
}

/// Where a file dragged in from another app is in its drop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopDrop {
    /// Over the window; the pointer is the other app's until the drop.
    Hovering,
    /// Over the window, and the pointer has reported where it is, so a drop
    /// with no target under it lands nowhere.
    PointerSeen,
    /// Dropped before any target was under the pointer, so the next target
    /// the pointer reports takes it.
    Dropped,
}

/// Two clicks on one device row closer than this are one double-click.
const DOUBLE_CLICK: std::time::Duration = std::time::Duration::from_millis(400);

impl BrowserState {
    /// A number for a drop of several sources on one lane.
    pub fn begin_drop_batch(&mut self) -> u64 {
        self.last_drop_batch += 1;
        self.last_drop_batch
    }

    /// Adds `placed` to a drop's Clips and returns every one it holds; none
    /// for a source dropped on its own.
    pub fn join_drop_batch(
        &mut self,
        batch: Option<u64>,
        placed: &[ArrangementSelection],
    ) -> std::collections::HashSet<ClipId> {
        let Some(batch) = batch else {
            return Default::default();
        };
        let clips = self.drop_batches.entry(batch).or_default();
        clips.extend(placed.iter().map(|selection| selection.clip_id()));
        clips.clone()
    }

    /// Whether a click on a device row at `now` acts. The second click of a
    /// double-click does not; the first has already added the device.
    pub fn accepts_device_click(
        &mut self,
        item: &BrowserTaggable,
        now: std::time::Instant,
    ) -> bool {
        let repeat = self.last_device_click.as_ref().is_some_and(|(last, at)| {
            last == item && now.saturating_duration_since(*at) < DOUBLE_CLICK
        });
        self.last_device_click = Some((item.clone(), now));
        !repeat
    }
}

impl Default for BrowserState {
    fn default() -> Self {
        Self {
            open: true,
            keyboard_focus: false,
            dock_width: BROWSER_DOCK_DEFAULT_WIDTH,
            dock_resize_active: false,
            search: String::new(),
            roots: Vec::new(),
            samples_root: None,
            entries: Vec::new(),
            folders: Vec::new(),
            catalog_revision: 0,
            local_results_cache: std::cell::RefCell::new(LocalResults::default()),
            current_folder: None,
            expanded_local_folders: HashSet::new(),
            search_scope: BrowserSearchScope::default(),
            results_visible_limit: BROWSER_RESULTS_PAGE_SIZE,
            root_catalog_states: HashMap::new(),
            root_refresh_revisions: HashMap::new(),
            root_watch_errors: HashMap::new(),
            scan_warnings: Vec::new(),
            scan_error: None,
            selected_source: None,
            selected_extra: std::collections::HashSet::new(),
            special_place: None,
            pins: Vec::new(),
            recent: Vec::new(),
            hovered_source: None,
            sections_open: [
                ("PINNED", true),
                ("TAGS", true),
                ("LIBRARY", true),
                ("FOLDERS", true),
            ]
            .into_iter()
            .collect(),
            entry_double_click: Default::default(),
            tags: Self::default_tags(),
            tag_tree: Vec::new(),
            top_tag_ids: (1..=7).collect(),
            retired_tag_id: 0,
            item_tags: std::collections::HashMap::new(),
            tag_filters: Vec::new(),
            expanded_tag_folders: std::collections::HashSet::new(),
            renaming_tag: None,
            renaming_folder: None,
            rename_text: String::new(),
            confirm_remove_tag: None,
            confirm_remove_folder: None,
            waveform_source: None,
            waveform_audio: None,
            waveform_loop_fit: None,
            waveform_loading: false,
            waveform_error: None,
            preview_cache: HashMap::new(),
            preview_cache_order: std::collections::VecDeque::new(),
            audition_enabled: true,
            audition_gain: 1.0,
            audition_loading: false,
            audition_playing: false,
            audition_queued: false,
            audition_position_frames: 0,
            audition_start_at: None,
            audition_continues: false,
            audition_playback_mode: None,
            audition_generation: 0,
            audition_head: AuditionHead::None,
            prefetching: None,
            audition_audio: super::EngineHeld::default(),
            midi_preview: None,
            audition_pattern: super::EngineHeld::default(),
            midi_audition: None,
            audition_mode: AuditionMode::default(),
            scan_in_progress: false,
            category: None,
            pending_drag: None,
            drag_source: None,
            drag_extra: Vec::new(),
            pending_taggable: None,
            tag_drag: None,
            rack_hover: None,
            last_device_click: None,
            drop_batches: Default::default(),
            drop_origins: Default::default(),
            last_drop_batch: 0,
            new_track_group: None,
            drag_label: None,
            drag_target: None,
            desktop_drop: None,
            ghost_cache: None,
        }
    }
}


/// Where the samples that come with FONIQ are: beside the program once
/// installed, or in the source tree while developing.
pub fn bundled_samples_dir() -> Option<PathBuf> {
    let beside_program = std::env::current_exe().ok().and_then(|exe| {
        let folder = exe.parent()?.to_path_buf();
        Some([
            folder.join("samples"),
            folder.join("../Resources/samples"),
            folder.join("assets").join("sample"),
        ])
    });
    beside_program
        .into_iter()
        .flatten()
        .chain(std::iter::once(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sample"),
        ))
        .find(|folder| folder.is_dir())
        .and_then(|folder| folder.canonicalize().ok().or(Some(folder)))
        .map(dunce_free)
}

/// A canonical Windows path without its `\\?\` prefix, which the rest of the
/// browser does not use.
fn dunce_free(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => path,
    }
}

#[path = "browser_state_selection.rs"]
mod selection;
#[path = "browser_state_audition.rs"]
mod audition;

#[cfg(test)]
mod device_click_tests {
    use super::*;
    use foniq_core::effect::EffectType;
    use std::time::{Duration, Instant};

    #[test]
    fn a_double_click_on_a_device_acts_once() {
        let mut browser = BrowserState::default();
        let delay = BrowserTaggable::Effect(EffectType::Delay);
        let reverb = BrowserTaggable::Effect(EffectType::Reverb);
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        assert!(browser.accepts_device_click(&delay, at(0)));
        assert!(!browser.accepts_device_click(&delay, at(150)));
        assert!(browser.accepts_device_click(&reverb, at(200)));
        assert!(browser.accepts_device_click(&delay, at(300)));
        assert!(browser.accepts_device_click(&delay, at(900)));
    }
}
