use std::path::PathBuf;
use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::effect::EffectType;
use foniq_core::id::{ClipId, EffectId, TrackId};
use foniq_core::midi::InstrumentKind;
use foniq_core::track::{AudioInputRoute, InputMonitoring, MediaSourceRef};
use foniq_plugin_host::gui::PluginGuiKey;
use foniq_plugin_host::PluginId;
use foniq_project::TimelineLocation;

use crate::domains::audio_settings::{AudioDeviceChoice, AudioSampleRate};
use crate::state::TrackPlace;
use crate::state::{
    AuditionImportInput, AuditionMode, BrowserTaggable, GridCommand, SettingsTab, UndoGestureId,
};

/// Menus and dialogs whose lifecycle is owned by their overlay rather than
/// inferred from unrelated application messages.
/// One row of the quick-add palette.
#[derive(Debug, Clone)]
pub enum QuickAddItem {
    Instrument(InstrumentKind),
    Effect(EffectType),
    Plugin(foniq_plugin_host::PluginInfo),
    Sample(MediaSourceRef),
}

impl QuickAddItem {
    pub fn label(&self) -> String {
        match self {
            QuickAddItem::Instrument(kind) => kind.name().to_string(),
            QuickAddItem::Effect(effect) => effect.name().to_string(),
            QuickAddItem::Plugin(plugin) => plugin.name.clone(),
            QuickAddItem::Sample(source) => source.display_name(),
        }
    }

    pub fn kind_label(&self) -> &'static str {
        match self {
            QuickAddItem::Instrument(_) => "INSTRUMENT",
            QuickAddItem::Effect(_) => "EFFECT",
            QuickAddItem::Plugin(_) => "PLUGIN",
            QuickAddItem::Sample(_) => "SAMPLE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuOverlay {
    ArrangementContext,
    File,
    Edit,
    /// The About dialog joins the menus rather than the Settings modal so
    /// that Escape and a backdrop press close it, which Settings predates.
    About,
    /// The welcome screen, closed the same ways.
    Welcome,
    /// The Missing files dialog.
    MissingFiles,
    /// The dialog asking for a template's name.
    TemplateName,
}

#[path = "message_results.rs"]
mod results;
pub use results::*;

/// Where a header dragged in Arrange would land.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderDropTarget {
    /// Between rows of the track list.
    Place(TrackPlace),
    /// Inside this group.
    Into(TrackId),
}

impl HeaderDropTarget {
    /// The row the target belongs to; `None` is the space below the tracks.
    pub fn row(self) -> Option<TrackId> {
        match self {
            Self::Place(TrackPlace::Before(row) | TrackPlace::After(row)) | Self::Into(row) => {
                Some(row)
            }
            Self::Place(TrackPlace::End) => None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    /// A menu item was chosen. The router dispatches the action, then closes
    /// only the overlay that produced it.
    MenuItemSelected(MenuOverlay, Box<Message>),
    /// Explicit dismissal from an overlay backdrop or another first-class
    /// lifecycle input such as Escape.
    DismissMenu(MenuOverlay),
    /// Several messages from one input, handled in order.
    Batch(Vec<Message>),
    /// One incremental update within a continuous pointer edit. Messages from
    /// the same gesture share one pre-edit undo snapshot.
    UndoGesture {
        id: UndoGestureId,
        edit: Box<Message>,
    },
    /// A lane drag cancelled by Escape: its gesture's edits are taken back
    /// and leave no undo step.
    CancelUndoGesture(UndoGestureId),
    /// A channel moved on the visual mixer: its fader and its pan at once,
    /// one step of Undo with the rest of `gesture`.
    /// Keep an Effect Rack in a file, to bring it onto another track.
    SaveRackPreset {
        track_id: foniq_core::id::TrackId,
        effect_id: foniq_core::id::EffectId,
    },
    RackPresetSaved(foniq_core::id::EffectId, Result<std::path::PathBuf, String>),
    /// Add the rack saved in `path` to the end of a track's chain.
    InsertRackPreset {
        track_id: foniq_core::id::TrackId,
        path: std::path::PathBuf,
    },
    /// Ask for a rack preset file to load into a rack.
    OpenRackPreset {
        track_id: foniq_core::id::TrackId,
        effect_id: foniq_core::id::EffectId,
    },
    /// Load the rack saved in `path` into a rack.
    LoadRackPreset {
        track_id: foniq_core::id::TrackId,
        effect_id: foniq_core::id::EffectId,
        path: std::path::PathBuf,
    },
    MissingFiles(crate::domains::missing_files::MissingFilesMsg),
    StemModel(crate::domains::stem_model::StemModelMsg),
    PlaceChannel {
        track_id: foniq_core::id::TrackId,
        gain: f32,
        pan: f32,
        gesture: UndoGestureId,
    },
    /// Transport domain (playback, tempo, arrangement loop).
    Transport(crate::domains::transport::TransportMsg),
    /// Devices domain (effect chain, instruments, drum pads, menu).
    Devices(crate::domains::devices::DevicesMsg),
    GainControl(crate::domains::gain::GainMsg),
    Eq(crate::domains::eq::EqMsg),
    /// Sends a device's scope over the arrangement, or takes it back.
    ToggleScope(foniq_core::id::EffectId),
    /// The same for a Sampler's waveform, named by its track.
    ToggleSamplerScope(TrackId),
    Wavetables(crate::app::wavetable_library::WavetableMsg),
    Compressor(crate::domains::compressor::CompressorMsg),
    Filter(crate::domains::filter::FilterMsg),
    Gate(crate::domains::gate::GateMsg),
    Card(crate::domains::device_card::CardMsg),
    InstrumentCard(crate::domains::instrument_card::InstrumentCardMsg),
    /// Typing a value into a built-in device parameter.
    ParamEntry(crate::domains::param_entry::EntryMsg),
    ApplyDevicePreset(
        TrackId,
        crate::domains::device_params::DeviceSlot,
        foniq_core::device_preset::DevicePreset,
    ),
    DevicePreset(crate::domains::device_presets::DevicePresetMsg),
    /// Arrangement domain (tracks, selection; clips arriving next).
    Arrangement(crate::domains::arrangement::ArrangementMsg),
    SetDrumRackSliceMarkers(crate::domains::arrangement::AudioSliceMarkers),
    ConfirmDrumRackSlice,
    CancelDrumRackSlice,
    ConfirmBounceInPlace,
    CancelBounceInPlace,
    OpenTransientAnalysisDialog {
        location: TimelineLocation,
        track_id: TrackId,
        clip_id: ClipId,
    },
    SetTransientAnalysisSensitivity(u8),
    TransientAnalysisSensitivityInputChanged(String),
    SubmitTransientAnalysisSensitivity,
    ConfirmTransientAnalysis,
    CancelTransientAnalysis,
    AudioJoinPrepared {
        location: TimelineLocation,
        request: crate::domains::arrangement::AudioJoinRequest,
        result: Result<crate::domains::arrangement::PreparedAudioJoin, String>,
    },
    AudioClipDrumRackPrepared {
        location: TimelineLocation,
        track_id: TrackId,
        clip_id: ClipId,
        markers: crate::domains::arrangement::AudioSliceMarkers,
        expected_clip: Box<crate::state::UiClip>,
        result: Result<PreparedDrumRackAudio, String>,
    },
    PianoRoll(crate::domains::piano_roll::PianoRollMsg),
    Browser(crate::domains::browser::BrowserMsg),
    Project(crate::domains::project::ProjectMsg),
    Modulation(crate::domains::modulation::ModulationMsg),
    Rack(crate::domains::rack::RackMsg),
    Grid(crate::domains::grid::GridMsg),
    CueMarker(crate::domains::cue_markers::CueMarkerMsg),
    SetProjectKey(Option<foniq_core::scale::Scale>),
    Automation(crate::domains::automation::AutomationMsg),
    TrackHeight(crate::domains::track_heights::TrackHeightMsg),
    Perform(crate::domains::perform::PerformMsg),
    KeyboardInput {
        event: iced::keyboard::Event,
        occurred_at: std::time::Instant,
    },
    /// Every mouse-wheel turn, seen app-wide. Widgets handle their own wheel
    /// through canvas events; this exists so Settings → Shortcuts can capture
    /// a wheel turn as a binding while rebinding a wheel action.
    GlobalWheelScrolled(iced::mouse::ScrollDelta),
    /// A left or right press anywhere, which a mouse gesture being rebound
    /// takes.
    GlobalPointerPressed(iced::mouse::Button),
    View(crate::domains::view::ViewMsg),

    // Workspace

    // Engine events
    Tick,
    /// A MIDI event reached the process: played now, not at the next tick.
    MidiArrived,
    /// The app's window, where the pointer can be read against it, and its
    /// scale factor.
    DesktopPointerWindow {
        window: Option<Arc<crate::app::PointerWindow>>,
        scale: f32,
    },
    /// How far across the window a poll found the pointer during another
    /// app's drag, and the drop target the view laid out under it.
    DesktopPointerProbed {
        x: f32,
        /// The target there and its left edge.
        under: Option<(crate::domains::desktop_pointer::PointerTarget, f32)>,
    },
    /// Starts the master's loudness measure again.
    ResetLoudness,
    /// The Visual Mix's view after a zoom or a move, to show again later.
    KeepVisualMixView(crate::widgets::visual_mixer::View),
    /// Puts out a channel's clip witness, which stays lit until clicked.
    ClearClipWitness(foniq_core::id::TrackId),
    ToggleLoudnessRestarts,
    ToggleMulticore,

    // Multi-track
    AddClipToTrack(TrackId),
    ClipFileSelected(TrackId, Option<PathBuf>),
    ClipAudioDecoded(TrackId, ClipId, Arc<DecodedAudio>, String, MediaSourceRef),
    ClipDecodeError(TrackId, String),

    // Track controls
    ToggleAudioTrackArm(TrackId),
    ToggleMidiTrackArm(TrackId),
    /// Whether recorded MIDI notes are moved to a grid, and which.
    ToggleRecordQuantize,
    SetRecordGrid(crate::domains::midi_recording::RecordGrid),
    /// Whether a take joins the clips it lands on or replaces them.
    ToggleRecordOverdub,
    /// How many bars are counted before an Arrange take starts.
    SetRecordCountIn(u8),
    /// Settings > Project: the level of a track the user adds, in dB.
    SetNewTrackVolumeDb(f32),
    /// Moves recorded keys earlier or later by some milliseconds.
    NudgeMidiTimingOffset(i32),
    /// Plays instrument tracks from the computer keyboard, or stops.
    ToggleComputerKeyboard,
    /// Settings: read MPE controllers (a channel per note) or not, and how far
    /// their wheels bend.
    SetMpe(foniq_core::mpe::MpeSettings),
    /// Settings: share tempo and start and stop with Ableton Link peers.
    SetLink(bool),
    /// Every note still sounding let go: the panic button.
    Panic,
    /// The pointer entered a control, which says what it is, or left it.
    ShowHelp(String),
    HideHelp(String),
    SetAudioTrackInputRoute(TrackId, AudioInputRoute),
    /// Set or clear the track a MIDI track takes its played notes from.
    SetMidiFrom(TrackId, Option<TrackId>),
    SetAudioTrackMonitoring(TrackId, InputMonitoring),
    ToggleAudioRecording,
    AudioRecordingFinalized(Result<AudioRecordingOutcome, String>),

    // Per-track metering

    // Effects

    // Instrument tracks

    // Sampler
    LoadSamplerSample(TrackId),
    SamplerFileSelected(TrackId, Option<PathBuf>),
    SamplerSampleDecoded(TrackId, Arc<DecodedAudio>, String, MediaSourceRef),
    SamplerDecodeError(TrackId, String),
    /// Sampler: pick a folder of samples and lay it out as a multisample.
    LoadSamplerMultisample(TrackId),
    /// Sampler: the folder's samples, read and placed by their names, with
    /// the names that told no note and so were left out.
    SamplerZonesLoaded(
        TrackId,
        Result<Box<crate::message::LoadedMultisample>, String>,
    ),
    /// Sampler: drop every zone of the multisample.
    ClearSamplerZones(TrackId),
    /// The attacks of a Sampler track's sample have been found.
    SamplerSlicesReady(
        TrackId,
        std::sync::Arc<foniq_core::audio_buffer::DecodedAudio>,
        Box<(
            foniq_instruments::sampler_slices::SliceMap,
            foniq_instruments::sampler_detect::SampleAnalysis,
        )>,
    ),
    /// Slice cuts placed by hand on a Sampler's waveform, or `None` to go
    /// back to where the slice controls say.
    SetSamplerCuts {
        track_id: TrackId,
        cuts: Option<Vec<f32>>,
    },
    /// A multisample zone moved on the keys and velocities.
    SetSamplerZone {
        track_id: TrackId,
        index: usize,
        spec: foniq_instruments::sampler_zones::SampleZoneSpec,
    },
    /// The file picked for a Grid's Sampler module, decoded.
    GridPatchSaved(Result<usize, String>),
    GridPatchLoaded(
        crate::domains::grid::GridTarget,
        Result<Box<foniq_core::grid::GridPatch>, String>,
    ),
    GridSampleDecoded(
        crate::domains::grid::GridTarget,
        u8,
        Result<(Arc<DecodedAudio>, MediaSourceRef), String>,
    ),
    LoadDrumRackPadSample(TrackId, usize),
    DrumRackPadFileSelected(TrackId, usize, Option<PathBuf>),
    DrumRackPadSampleDecoded(TrackId, usize, Arc<DecodedAudio>, String, MediaSourceRef),
    DrumRackPadDecodeError(TrackId, usize, String),
    /// Drum Rack kits.
    LoadFactoryDrumKit(TrackId, usize),
    OpenDrumKit(TrackId),
    DrumKitFolderSelected(TrackId, Option<PathBuf>),
    DrumKitReady(
        TrackId,
        Result<
            (
                foniq_core::drum_kit::DrumKit,
                Vec<crate::domains::drum_kits::KitSample>,
            ),
            String,
        >,
    ),
    SaveDrumKit(TrackId),
    DrumKitSaveSelected(TrackId, Option<PathBuf>),
    DrumKitSaved(TrackId, Result<String, String>),

    // Zoom / scroll

    // Snap grid

    // Detail panel tabs

    // Arrangement loop

    // Time selection + context menu

    // Track reordering

    // Renaming

    // MIDI track (no auto-synth)

    // Instrument attach/detach

    // Device context menu

    // Cursor tracking
    DeleteKeyPressed,
    /// Command+A. Context-resolved in `update`, like [`Self::DeleteKeyPressed`]:
    /// the open piano roll's notes first, then the active timeline's clips.
    SelectAllPressed,
    /// Command+D. Context-resolved in `update`: duplicates the selected
    /// notes when the piano roll has a selection, else the selected clips.
    DuplicatePressed,
    /// Command+1 to 5, for the grid of the editor with focus.
    GridShortcutPressed(GridCommand),

    // File menu
    /// Read an Arrange Audio Clip's drum hits or melody into a new MIDI
    /// track.
    ConvertAudioToMidi {
        track_id: TrackId,
        clip_id: ClipId,
        reading: foniq_core::audio_to_midi::Reading,
    },
    /// The notes read from the Clip that played `source`.
    AudioToMidiRead {
        track_id: TrackId,
        clip_id: ClipId,
        reading: foniq_core::audio_to_midi::Reading,
        source: std::sync::Arc<foniq_core::audio_buffer::DecodedAudio>,
        notes: Result<Vec<foniq_core::audio_to_midi::HeardNote>, String>,
    },
    /// The Pitch switch of an audio Clip's editor: shows or hides the notes
    /// read from its audio over the waveform.
    TogglePitchView {
        track_id: TrackId,
        clip_id: ClipId,
    },
    /// A note of the Pitch view was moved, straightened or snapped.
    EditPitchNote {
        location: foniq_project::TimelineLocation,
        track_id: TrackId,
        clip_id: ClipId,
        /// Its place among the notes shown.
        note: usize,
        edit: crate::state::PitchEdit,
    },
    /// The audio of a Clip, rendered with a note edited.
    PitchEdited {
        location: foniq_project::TimelineLocation,
        track_id: TrackId,
        clip_id: ClipId,
        result: Result<crate::domains::arrangement::PitchEditDone, String>,
    },
    /// The notes read from the audio `source` of a Clip.
    PitchNotesRead {
        clip_id: ClipId,
        source: std::sync::Arc<foniq_core::audio_buffer::DecodedAudio>,
        notes: Result<Vec<foniq_core::pitch_correction::PitchNote>, String>,
    },
    /// Separate an Arrange Audio Clip into drums, bass, vocals and other,
    /// each on a new audio track.
    SeparateStems {
        track_id: TrackId,
        clip_id: ClipId,
    },
    /// Stops the stem separation in flight.
    CancelStems,
    /// The stems of the Clip that played `source`, written to disk.
    StemsSeparated {
        track_id: TrackId,
        clip_id: ClipId,
        source: std::sync::Arc<foniq_core::audio_buffer::DecodedAudio>,
        stems: Result<crate::app::Separated, String>,
    },
    ImportLauncherClip {
        track_id: TrackId,
        row: u32,
    },
    OpenProject,
    /// Choose one of the previous versions kept beside the project.
    OpenBackup,
    SaveProject,
    SaveProjectAs,
    ProjectOpenPathSelected(Option<PathBuf>),
    ProjectSavePathSelected(Option<PathBuf>),
    ProjectLoaded {
        path: PathBuf,
        result: Box<Result<ProjectLoadResult, ProjectLoadError>>,
    },
    ProjectSaved(Box<ProjectSaveCompleted>),
    RemotePluginStatesCaptured(Box<RemoteStatesCaptured>),
    ProjectSampleRateConverted(Box<ConvertedProject>),

    // Window close protection. The window is configured not to exit on its
    // own close request, so every one of these arrives here first.
    /// The user asked to close the window (title bar button, Alt+F4, ...).
    WindowCloseRequested,
    /// Close dialog: save first, then quit. Falls through save-as when the
    /// project has no path yet.
    CloseConfirmSave,
    /// Close dialog: quit and lose the unsaved edits.
    CloseConfirmDiscard,
    /// Close dialog: stay in the project.
    CloseConfirmCancel,
    /// Settings: toggle auto-warp-on-import.
    ToggleAutoWarpOnImport,
    /// Settings: set warp detection confidence threshold.
    SetWarpConfidenceThreshold(f32),
    /// Settings: ask before deleting a Project Track everywhere.
    ToggleProjectTrackDeleteConfirmation,
    SetMarkerJump(crate::domains::cue_markers::MarkerJump),
    /// Settings: save named projects shortly after editing stops.
    ToggleAutoSave,
    /// The Follow switch of the transport: Arrange scrolls with the playhead.
    ToggleFollowPlayhead,
    SetReducedLatencyMonitoring(bool),
    /// MIDI learn and controller mappings.
    MidiMap(crate::app::midi_mapping::MidiMapMsg),
    /// Settings and track headers: MIDI to hardware.
    MidiOut(crate::app::midi_out::MidiOutMsg),
    /// Settings: resize the whole interface. Distinct from timeline
    /// zoom, which changes visible musical time instead.
    SetInterfaceScale(f32),
    /// Settings: how strongly track colours show over the active theme.
    SetColourStrength(crate::theme::ColourStrength),
    SetLanguage(crate::i18n::Language),
    /// Settings: opt in or out of the startup release check. Takes
    /// effect at the next launch; it never triggers a check itself.
    ToggleCheckForUpdates,
    /// User-initiated release check from Settings. Bypasses the once-a-day
    /// startup throttle: an explicit click is consent for one request even
    /// when the automatic startup check is switched off.
    CheckForUpdatesNow,
    /// The startup release check finished. `Some` carries the newest
    /// upstream tag; `None` means the request failed and is reported
    /// only by advancing the throttle.
    UpdateCheckCompleted(Option<String>),
    /// Download the newer release and put it in place of this one.
    InstallUpdate,
    UpdateInstalled(Result<crate::update_install::Installed, String>),
    /// Start the installed version and quit this one.
    RestartAfterUpdate,
    /// Hide the update notice for the rest of this session.
    DismissUpdateNotice,
    /// Open the releases page in the system browser.
    OpenReleasesPage,
    /// Settings: re-warp every warped clip to the current project
    /// tempo. Uses each clip's retained `original_audio` when
    /// available.
    RewarpAllClips,
    /// Settings: refresh the list of visible MIDI input ports.
    RescanMidiInputs,
    /// Settings: open a MIDI input port by name.
    OpenMidiInput(String),
    /// Settings: close the currently-open MIDI input port.
    CloseMidiInput,
    /// Turn one MIDI input off.
    CloseMidiPort(String),
    /// Appearance: activate a theme by name (built-in or user).
    SelectTheme(String),
    /// Appearance: rescan the themes directory for `.vzt` files.
    RescanThemes,
    /// Appearance: live edit of the save-as-theme name field.
    ThemeSaveNameChanged(String),
    /// Appearance: save the current palette as a user `.vzt`.
    SaveCurrentTheme,
    AddSampleLibraryRoot,
    SampleLibraryRootSelected(Option<PathBuf>),
    RescanSampleLibrary,
    /// Select a Local source; starts RAW Audition when selection-follow is on.
    ClickLocalBrowserEntry(MediaSourceRef),
    /// A result row was released without dragging; `ctrl`/`shift` come
    /// from the tracked modifiers, for multi-select (Ctrl toggles, Shift ranges).
    BrowserEntryReleased {
        source: MediaSourceRef,
        ctrl: bool,
        shift: bool,
    },
    /// A result row was double-clicked: select it and add it to the project.
    /// Right-click on a result row: select it if needed, open its menu.
    BrowserEntryRightPressed(MediaSourceRef),
    /// Right-click on a tag row of the browser's TAGS section.
    BrowserTagRightPressed(u32),
    /// Right-click on a tag folder row of the browser's TAGS section.
    BrowserTagFolderRightPressed(u32),
    /// Right-click on a device row (instrument, effect, plug-in) of the
    /// browser's results: open its tag-toggles menu.
    BrowserTaggableRightPressed(BrowserTaggable),
    /// Right-click on a device parameter knob (instrument or effect):
    /// open the "Automate" context menu.
    DeviceParamRightPressed {
        track_id: foniq_core::id::TrackId,
        slot: crate::domains::device_params::DeviceSlot,
        param_index: usize,
    },
    /// The pointer entered (`Some`) or left (`None`) a result row.
    BrowserEntryHover(Option<MediaSourceRef>),
    /// The row's play button: preview this entry, or stop if it is playing.
    ToggleBrowserRowAudition(MediaSourceRef),
    /// Mouse-down creates a Pending Drag at the globally tracked cursor.
    BeginPendingBrowserDrag(MediaSourceRef, String),
    /// Mouse-down on a device row (instrument, effect, plug-in) creates a
    /// pending tag drag at the globally tracked cursor.
    BeginPendingTaggableDrag(BrowserTaggable, String),
    /// The device being dragged was released on a channel's rack.
    DropDeviceOnRack(TrackId),
    /// The pointer was released on a device row; `click` runs when the
    /// pointer did not travel far enough to become a drag.
    TaggableDragReleased {
        item: BrowserTaggable,
        click: Option<Box<Message>>,
    },
    /// Ctrl+P toggles the quick-add palette.
    OpenQuickAdd,
    CloseQuickAdd,
    QuickAddQueryChanged(String),
    /// Arrow keys move the highlighted row.
    QuickAddMove(i8),
    QuickAddSetKind(crate::state::QuickAddKind),
    /// Enter adds the highlighted item.
    QuickAddSubmit,
    /// Add one palette item to the project.
    QuickAddDevice(QuickAddItem),
    /// Explicit Play in the persistent Audition footer.
    PreviewLocalEntry(MediaSourceRef),
    StopBrowserPreview,
    /// The preview waveform was clicked or dragged to `fraction` of the
    /// source; seeks the audition voice, or the next start when stopped.
    SeekBrowserPreview(f32),
    ToggleAuditionEnabled,
    SetAuditionGain(f32),
    SetAuditionMode(AuditionMode),
    EscapePressed,
    /// The `u64` is the audition request generation minted at spawn
    /// time; stale completions (stopped or superseded requests) are
    /// dropped instead of starting playback.
    LocalSamplePreviewReady(MediaSourceRef, u64, Result<AnalysedBrowserAudio, String>),
    BrowserWaveformReady(MediaSourceRef, Result<AnalysedBrowserAudio, String>),
    /// The preview's bounded loop-tempo analysis finished after the audio
    /// was already playing; carries no generation, staleness is checked
    /// against the shown waveform's source.
    BrowserLoopFitReady(MediaSourceRef, Option<crate::warp::LoopGridFit>),
    /// A MIDI file selected in the Browser was read; `play` asks for its
    /// audition once read, under the audition request `generation`.
    BrowserMidiPreviewReady {
        source: MediaSourceRef,
        generation: u64,
        play: bool,
        result: Result<crate::domains::midi_file_import::MidiFileImport, String>,
    },
    /// The first seconds of a file being auditioned, at the engine's rate:
    /// playback starts on them while the whole file is decoded.
    BrowserAuditionHeadReady {
        source: MediaSourceRef,
        generation: u64,
        result: Result<Arc<DecodedAudio>, String>,
    },
    /// A file decoded ahead of its preview, to be kept for it.
    BrowserPreviewPrefetched {
        path: std::path::PathBuf,
        result: Result<Arc<DecodedAudio>, String>,
    },
    /// The whole file of an audition that started on its head, at the
    /// engine's rate.
    BrowserAuditionWholeReady {
        generation: u64,
        result: Result<Arc<DecodedAudio>, String>,
    },
    BrowserAuditionReady {
        source: MediaSourceRef,
        generation: u64,
        mode: crate::state::AuditionMode,
        project_bpm: f64,
        result: Result<Arc<DecodedAudio>, String>,
    },
    DropSampleOnArrangement {
        track_id: TrackId,
        position_samples: u64,
    },
    DropSampleOnEmptyArrangement,
    /// Drops the Browser drag beside the clip launcher's last column: a new
    /// track of the drag's kind, with its Clip in `row`.
    ImportLauncherClipOnNewTrack {
        row: u32,
    },
    /// The producer's answer to how a multi-track MIDI file lands; `None`
    /// cancels the drop.
    ChooseMidiFileLayout(Option<crate::domains::midi_file_import::MidiFileLayout>),
    MidiFileRead {
        target: BrowserImportTarget,
        generation: u64,
        result: Result<crate::domains::midi_file_import::MidiFileImport, String>,
    },
    DropSampleOnDrumPad {
        track_id: TrackId,
        pad_index: usize,
    },
    DropSampleOnSampler {
        track_id: TrackId,
    },
    /// Released on a Drum Rack card away from its pads.
    DropSampleOnDrumRack {
        track_id: TrackId,
    },
    /// Released on a channel's device panel outside any instrument card.
    DropSampleOnDevicePanel {
        track_id: TrackId,
    },
    ImportSelectedBrowserSampleToArrangement,
    SelectAdjacentBrowserResult(i8),
    /// Audition the selected Browser sample again from its start.
    ReplaySelectedBrowserSample,
    BrowserSampleDecoded(
        BrowserImportTarget,
        AuditionImportInput,
        AnalysedBrowserAudio,
        String,
        MediaSourceRef,
    ),
    BrowserImportPrepared {
        target: BrowserImportTarget,
        /// Import generation at spawn time; a New Project or cancelled
        /// import bumps the app counter so the prepared clip is dropped
        /// instead of landing in a reset project.
        generation: u64,
        payload: PreparedBrowserImport,
    },
    /// A source failed to decode or prepare; the slot says where it was in a
    /// drop of several, so the files after it are not held back.
    BrowserSampleDecodeError(String, Option<(u64, usize)>),

    // About
    OpenAbout,
    Welcome(crate::domains::welcome::WelcomeMsg),
    /// Asks for a name to keep the open project under as a template.
    SaveAsTemplate,
    /// Where the template was written, or why it was not.
    TemplateSaved(Result<std::path::PathBuf, String>),
    /// Hand a link to the system browser. Every URL reaching this variant is
    /// a compile-time constant, so there is nothing here to validate.
    OpenUrl(&'static str),
    UrlOpened(Result<(), String>),

    // Settings
    OpenSettings,
    CloseSettings,
    SelectSettingsTab(SettingsTab),
    /// Start capturing the next key press as the new binding of `action`
    /// (clicking the row again cancels).
    BeginShortcutCapture(crate::shortcuts::ShortcutAction),
    /// Restore an action's default binding(s).
    ResetShortcut(crate::shortcuts::ShortcutAction),
    SelectAudioBackend(foniq_audio_io::audio_host::AudioBackend),
    SetBufferSize(u32),
    SetOutputPeriods(u32),
    SetAudioSampleRate(AudioSampleRate),
    SelectAudioInput(AudioDeviceChoice),
    SelectAudioOutput(AudioDeviceChoice),
    RescanAudioDevices,
    ReconnectAudioOutput,

    // Plugin scanning
    ScanPlugins,
    ScanPluginsComplete(foniq_plugin_host::ScanReport),
    AddPluginScanPath,
    PluginScanPathSelected(Option<PathBuf>),
    RemovePluginScanPath(usize),
    ToggleScanDefaultPaths,
    ToggleSandboxPlugins,
    ToggleBufferedSandbox,
    PluginRemoteGuiResult(
        PluginGuiKey,
        Result<bool, foniq_plugin_host::bridge::BridgeError>,
    ),

    // Plugin loading (via device menu)
    AddPluginToTrack(TrackId, PluginId),

    // Plugin GUI windows
    OpenPluginGui(PluginGuiKey),

    // Bounce / resample
    BounceSelectionToAudio,
    BounceClipToAudio {
        track_id: TrackId,
        clip_id: ClipId,
        is_note_clip: bool,
    },
    BounceComplete(Result<BounceOutcome, String>),
    QuantizeAudioClip {
        track_id: TrackId,
        clip_id: ClipId,
    },
    /// Quantize an audio clip with an explicit grid, bypassing the
    /// piano-roll snap setting.
    QuantizeAudioClipAt {
        track_id: TrackId,
        clip_id: ClipId,
        grid: crate::state::SnapGrid,
    },
    /// Background audio-quantize computation finished.
    AudioQuantizeReady {
        location: TimelineLocation,
        track_id: TrackId,
        old_clip_id: ClipId,
        result: Result<AudioQuantizeSuccess, String>,
    },

    // -- Warping (manual + auto) --
    /// Kick off a background BPM detection for the given clip.
    DetectClipBpm {
        location: TimelineLocation,
        track_id: TrackId,
        clip_id: ClipId,
    },
    ClipTransientsDetected(ClipTransientDetection),
    /// Background BPM detection result. `bpm` is `None` when the
    /// detector refused to commit (silence, sparse pad, too short).
    ClipBpmDetected {
        location: TimelineLocation,
        track_id: TrackId,
        clip_id: ClipId,
        bpm: Option<f64>,
        confidence: f32,
    },
    /// Manual BPM text field input change (ephemeral, before commit).
    /// Commit a manually-entered nominal BPM for the clip.
    /// Parse the in-progress `clip_bpm_edit` text and commit it as the
    /// clip's nominal BPM (wired to the BPM text input's Enter key).
    /// Kick off a background warp-to-project-tempo for the clip.
    WarpClipToProject {
        location: TimelineLocation,
        track_id: TrackId,
        clip_id: ClipId,
    },
    /// Background warp result.
    ClipWarpReady {
        location: TimelineLocation,
        track_id: TrackId,
        clip_id: ClipId,
        /// `false` when an earlier edit (for example Source BPM or Project
        /// tempo) already owns the Undo step for this refresh.
        record_undo: bool,
        result: Result<ClipWarpSuccess, String>,
    },
    /// Background duration-preserving Transpose render completed.
    ClipTransposeReady {
        location: TimelineLocation,
        track_id: TrackId,
        clip_id: ClipId,
        result: Result<ClipTransposeSuccess, String>,
    },
    CommitAudioClipTransposeAfterDelay {
        location: TimelineLocation,
        track_id: TrackId,
        clip_id: ClipId,
        expected_semitones: i8,
        expected_revision: u64,
    },
    /// Revert the clip's audio to the un-warped `original_audio` and
    /// clear warp metadata.
    /// Auto-warp pass completed for a freshly-imported clip. The
    /// outcome bundles three cases: the detector refused
    /// (`NotDetected`), detected but confidence below the user's
    /// threshold (`DetectedOnly`), or detected and warped
    /// (`Warped`).
    ClipAutoWarpReady {
        track_id: TrackId,
        clip_id: ClipId,
        outcome: AutoWarpOutcome,
    },

    // Undo / redo

    // Export
    ExportProject,
    SetExportBitDepth(foniq_core::wav_depth::WavBitDepth),
    SetExportDither(foniq_core::wav_depth::Dither),
    SetExportFormat(foniq_core::wav_depth::ExportFormat),
    SetExportMp3Rate(foniq_core::wav_depth::Mp3Rate),
    SetExportArtist(String),
    ExportDawProject,
    /// Write one WAV per track and return into a folder.
    /// Freeze a track, or unfreeze it when it is frozen.
    ToggleTrackFreeze(TrackId),
    /// Replace a track with the audio its devices make.
    BounceTrackInPlace(TrackId),
    /// The same two for the selected track.
    ToggleSelectedTrackFreeze,
    /// The audio device list scanned while the window opened.
    AudioCatalogScanned(
        foniq_audio_io::audio_host::AudioBackend,
        Result<foniq_audio_io::audio_host::AudioDeviceCatalog, String>,
    ),
    /// Start renaming the selected track, group or return.
    RenameSelectedTrack,
    /// A press on a channel's name: it selects the channel, and a second one
    /// in quick succession renames it.
    ChannelNamePressed(TrackId),
    /// Whether the name being edited still has the keyboard after a click.
    RenameFocusChecked(bool),
    /// Show or hide the selected track's take lanes.
    ToggleSelectedTrackTakeLanes,
    /// A track or group header was pressed in Arrange: select it, and it
    /// may be dragged.
    HeaderPressed(TrackId),
    /// A dragged header is over a place it could land.
    HeaderDragOver(HeaderDropTarget),
    /// A dragged header left this row, or with `None` the space below the
    /// tracks.
    HeaderDragLeft(Option<TrackId>),
    /// The button was released: drop the dragged header where it is.
    EndHeaderDrag,
    /// A dragged header reached an end of the track list (-1 top, 1 bottom),
    /// or left it (0).
    HeaderAtEdge(i8),
    /// An effect's header was pressed: the device may be dragged along its
    /// chain.
    DeviceGrabbed {
        track_id: TrackId,
        effect_id: EffectId,
    },
    /// The title of a card that cannot be dragged was pressed, or a folded
    /// strip: twice in a row folds or unfolds it.
    DeviceTitlePressed(foniq_core::effect::FoldedDevice),
    /// A dragged device is over this place in the chain, counted between the
    /// effects, or with `None` off the chain.
    DeviceDragOver(Option<usize>),
    /// An Effect Rack's device was pressed: show it, and it may be dragged
    /// along its chain.
    RackDeviceGrabbed {
        track_id: TrackId,
        effect_id: EffectId,
        chain: usize,
        device: usize,
    },
    RackDeviceEntered {
        effect_id: EffectId,
        chain: usize,
        device: usize,
    },
    RackDeviceLeft {
        effect_id: EffectId,
        chain: usize,
        device: usize,
    },
    /// The button was released: drop the dragged device where it is.
    EndDeviceDrag,
    /// Move the other selected channels into the selected group.
    AddSelectionToSelectedGroup,
    BounceSelectedTrackInPlace,
    ExportStems,
    StemFolderSelected(Option<PathBuf>),
    /// Write the Arrangement's notes to a Standard MIDI File.
    ExportMidi,
    MidiExportPathSelected(Option<PathBuf>),
    /// Write the Perform scenes, one after the other, to a MIDI File.
    ExportSceneMidi,
    SceneMidiExportPathSelected(Option<PathBuf>),
    DawProjectExportPathSelected(Option<PathBuf>),
    DawProjectExported(Result<(PathBuf, Vec<String>), String>),
    ExportPathSelected(Option<PathBuf>),
    ExportComplete(Result<PathBuf, String>),
}

#[path = "message_constructors.rs"]
mod constructors;
