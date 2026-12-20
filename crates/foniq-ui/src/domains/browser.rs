//! Browser domain: local sample browsing state, and drag-and-drop
//! from the browser into the arrangement.
//!
//! Only the synchronous state transitions live here. Anything that
//! spawns work (file dialogs, decode) stays in app.rs as an iced Task
//! and routes results back through these messages.

use std::path::PathBuf;

use crate::domains::device_panel_drop::DevicePanelDrop;
use crate::message::{LocalRootWatchEvent, SampleLibraryScanResult};
use crate::state::{BrowserState, LocalRootCatalogState};
use foniq_core::id::TrackId;
use foniq_core::track::MediaSourceRef;

/// Messages the browser domain handles (sync tranche).
#[derive(Debug, Clone)]
pub enum BrowserMsg {
    ToggleSampleBrowser,
    SetKeyboardFocus(bool),
    BeginDockResize,
    ResizeDock(f32),
    EndDockResize,
    NudgeDockWidth(f32),
    SampleBrowserSearchChanged(String),
    SelectLocalFolder(Option<PathBuf>),
    ToggleLocalFolder(PathBuf),
    CycleSearchScope,
    ShowMoreLocalResults,
    /// Shows a device category (Instruments, Plugins) in the results pane,
    /// or `None` to go back to browsing samples.
    SetBrowserCategory(Option<crate::state::BrowserCategory>),
    BeginPendingDrag {
        source: MediaSourceRef,
        label: String,
        origin_x: f32,
        origin_y: f32,
    },
    /// Like BeginPendingDrag, but the whole selected rows move together.
    BeginPendingDragMany {
        sources: Vec<MediaSourceRef>,
        label: String,
        origin_x: f32,
        origin_y: f32,
    },
    PendingDragMoved {
        x: f32,
        y: f32,
    },
    DragHoverTrack {
        track_id: TrackId,
        beat: f64,
        compatible: bool,
    },
    /// The pointer entered a tag row of the TAGS section while a drag is
    /// in flight: the row lights up and a release there tags the drag.
    DragHoverTagRow {
        tag_id: u32,
    },
    /// A release over a tag row: set the tag on every dragged item.
    DropOnTagRow {
        tag_id: u32,
    },
    /// A press on a device row (instrument, effect, plug-in), which becomes
    /// a tag drag once the pointer moves.
    BeginPendingTaggableDrag {
        item: crate::state::BrowserTaggable,
        label: String,
        origin_x: f32,
        origin_y: f32,
    },
    DragHoverEmptyArrangement {
        beat: f64,
    },
    DragHoverSampler {
        track_id: TrackId,
    },
    DragHoverDrumRackPad {
        track_id: TrackId,
        pad_index: usize,
    },
    DragHoverDrumRack {
        track_id: TrackId,
        pad_index: usize,
    },
    /// A dragged device is over a channel's rack, or has left it.
    DragHoverRack(Option<foniq_core::id::TrackId>),
    DragHoverDevicePanel {
        track_id: TrackId,
        drop: DevicePanelDrop,
    },
    DragHoverClipSlot {
        track_id: TrackId,
        row: u32,
    },
    DragHoverNewTrackSlot {
        row: u32,
    },
    /// A file from another app entered the window.
    DesktopFileHovered(PathBuf),
    DesktopFileDropped(PathBuf),
    /// The file from another app left the window, or its drag was cancelled.
    DesktopDragLeft,
    /// The pointer moved while a file from another app is dragged, after the
    /// widgets under it reported any target.
    DesktopPointerMoved,
    /// A poll found the pointer of another app's drag over no tagged target,
    /// which may still be over an untagged device card.
    DesktopPointerOffTargets,
    ClearDragTarget,
    /// The cursor left `target`; another target it entered meanwhile stays.
    LeaveDragTarget(crate::state::BrowserDropTarget),
    CancelDrag(String),
    EndDragSample,
    /// What was read of the dragged file for its ghost; a failed read shows
    /// no ghost, and the drop still says why if it fails again.
    DragGhostRead(Result<Box<crate::domains::drop_ghost::DragGhostRead>, String>),
    LocalRootWatchEvent(LocalRootWatchEvent),
    ReconcileLocalRoot {
        root: PathBuf,
        revision: u64,
    },
    LocalRootCatalogReconciled {
        root: PathBuf,
        revision: u64,
        result: Result<SampleLibraryScanResult, String>,
    },
    RemoveSampleLibraryRoot(PathBuf),
    /// Show a special place (Pinned / Recent) in the results pane, or go
    /// back to folders with `None`.
    SelectSpecialPlace(Option<crate::state::SpecialPlace>),
    /// Collapse or expand a sidebar section ("PINNED", "LIBRARY", "FOLDERS").
    TogglePlacesSection(&'static str),
    /// Pin or unpin one entry.
    TogglePin(MediaSourceRef),
    /// Pin or unpin every source in the given selection.
    TogglePinSelection(Vec<MediaSourceRef>),
    /// Select the folder holding `source`, expanding it in the sidebar.
    ShowEntryInFolder(MediaSourceRef),
    /// Show the items carrying any of these tags in the results pane.
    SelectTagPlace(Vec<u32>),
    /// Ctrl-click on a tag row: add/remove it in the current tag place.
    ToggleTagPlace(u32),
    /// Collapse or expand a tag folder in the sidebar.
    ToggleTagFolder(u32),
    /// Toggle one tag of the results header-dot filter (any-of).
    ToggleTagFilter(u32),
    /// Set or clear one tag on every source given (the row, or the whole
    /// selection when the row is part of it).
    ToggleItemTag {
        sources: Vec<MediaSourceRef>,
        tag_id: u32,
    },
    /// Make a tag (optionally inside a folder) and tag `apply_to` with it.
    NewTag {
        apply_to: Vec<MediaSourceRef>,
        folder: Option<u32>,
    },
    /// Set or clear one tag on a device (instrument, effect, plug-in).
    ToggleTaggableTag {
        item: crate::state::BrowserTaggable,
        tag_id: u32,
    },
    /// Make a tag (optionally inside a folder) and tag the device with it.
    NewTagForTaggable {
        item: crate::state::BrowserTaggable,
        folder: Option<u32>,
    },
    /// Make a tag folder (inside `parent`, top level when `None`).
    NewTagFolder {
        parent: Option<u32>,
    },
    /// Start an inline rename of a tag / folder in the context menu.
    StartRenameTag(u32),
    StartRenameFolder(u32),
    RenameTextChanged(String),
    /// Apply the inline rename (or drop it when the name is refused).
    CommitRename,
    CancelRename,
    RecolorTag {
        id: u32,
        color: u8,
    },
    /// Two-step removal: the first press arms the confirm, the second runs.
    RequestRemoveTag(u32),
    RequestRemoveTagFolder(u32),
    RemoveTag(u32),
    RemoveTagFolder(u32),
}

impl BrowserMsg {
    /// Whether this hovers an instrument or device target, which take
    /// samples only.
    fn hovers_a_device_target(&self) -> bool {
        matches!(
            self,
            Self::DragHoverSampler { .. }
                | Self::DragHoverDrumRackPad { .. }
                | Self::DragHoverDrumRack { .. }
                | Self::DragHoverDevicePanel { .. }
        )
    }
}

/// Cross-domain effects requested by a browser update.
#[derive(Debug, Default, PartialEq)]
pub struct BrowserAction {
    /// Status bar text.
    pub status: Option<String>,
    /// UI settings changed (browser visibility, library roots).
    pub persist_settings: bool,
    /// Decode a Local selection for the truthful Audition waveform without
    /// starting playback.
    pub load_waveform: Option<MediaSourceRef>,
    /// Debounce filesystem activity before asking the domain to reconcile.
    pub debounce_root_scans: Vec<(PathBuf, u64)>,
    /// The newest debounce token for this root matured and may be scanned.
    pub scan_root: Option<(PathBuf, u64)>,
    /// Release the drag here, as a button release over it would.
    pub release: Option<crate::state::BrowserDropTarget>,
    /// Read the file a drag just started carrying, off the UI thread, for
    /// its ghost.
    pub read_drag_ghost: Option<MediaSourceRef>,
}

/// What a drag carries, which decides the tracks it lands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragMedia {
    Audio,
    Midi,
}

impl DragMedia {
    pub fn of(source: &MediaSourceRef) -> Self {
        match source {
            MediaSourceRef::LocalFile { path }
                if foniq_core::midi_file::is_midi_file_path(path) =>
            {
                Self::Midi
            }
            _ => Self::Audio,
        }
    }

    /// Whether a lane of `kind` takes this media.
    pub fn lands_on(self, kind: foniq_core::midi::TrackKind) -> bool {
        kind.is_midi() == (self == Self::Midi)
    }

    /// The media's name as a sentence starts it.
    fn title(self) -> &'static str {
        match self {
            Self::Audio => "Audio",
            Self::Midi => "MIDI",
        }
    }

    fn noun(self) -> &'static str {
        match self {
            Self::Audio => "audio",
            Self::Midi => "MIDI",
        }
    }

    /// What a lane of the other kind says when it turns this media away.
    fn refused_lane_status(self) -> String {
        match self {
            Self::Audio => "Audio can't go on a MIDI lane".into(),
            Self::Midi => "MIDI can't go on an audio lane".into(),
        }
    }
}

impl crate::state::BrowserDropTarget {
    /// What a release of `media` here does, as the status bar says it.
    pub fn status(&self, media: DragMedia) -> String {
        use crate::state::BrowserDropTarget as Target;
        let kind = media.noun();
        match self {
            Target::ArrangementLane {
                beat,
                compatible: true,
                ..
            } => format!("{} lane at beat {beat:.2}", media.title()),
            Target::ArrangementLane { .. } => media.refused_lane_status(),
            Target::EmptyArrangement { beat } => format!("New {kind} track at beat {beat:.2}"),
            Target::Sampler { .. } => DevicePanelDrop::LoadIntoExisting.hover_status(),
            Target::DrumRackPad { pad_index, .. } => {
                format!("Load into Drum Rack pad {}", pad_index + 1)
            }
            Target::DrumRack { pad_index, .. } => {
                format!("Load into selected Drum Rack pad {}", pad_index + 1)
            }
            Target::DevicePanel { drop, .. } => drop.hover_status(),
            Target::ClipSlot { row, .. } => format!("Clip slot in row {}", row + 1),
            Target::NewTrackSlot { row } => {
                format!("New {kind} track, Clip slot in row {}", row + 1)
            }
            Target::TagRow { tag_id } => format!("Tag #{tag_id}"),
        }
    }

    /// Whether `other` names the same place under the cursor; a panel's
    /// outcome can change while the cursor stays on it.
    fn is_place_of(&self, other: &Self) -> bool {
        use crate::state::BrowserDropTarget as Target;
        match (self, other) {
            (Target::DevicePanel { track_id, .. }, Target::DevicePanel { track_id: left, .. }) => {
                track_id == left
            }
            (Target::EmptyArrangement { .. }, Target::EmptyArrangement { .. }) => true,
            _ => self == other,
        }
    }

    /// Whether a release here takes the audio.
    pub fn accepts_drop(&self) -> bool {
        !matches!(
            self,
            crate::state::BrowserDropTarget::ArrangementLane {
                compatible: false,
                ..
            }
        )
    }
}

impl BrowserState {
    /// What the drag in flight carries.
    pub fn drag_media(&self) -> Option<DragMedia> {
        self.drag_source.as_ref().map(DragMedia::of)
    }

    /// Whether a lane of `kind` takes the drag in flight.
    pub fn drag_lands_on(&self, kind: foniq_core::midi::TrackKind) -> bool {
        self.drag_media().is_some_and(|media| media.lands_on(kind))
    }

    /// Why a lane of `kind` turns the drag in flight away, if it does.
    pub fn lane_refusal(&self, kind: foniq_core::midi::TrackKind) -> Option<String> {
        let media = self.drag_media()?;
        (!media.lands_on(kind)).then(|| media.refused_lane_status())
    }

    /// Instrument and device targets take samples, never MIDI files; a MIDI
    /// drag passing over one says where it can go instead.
    fn refuses_device_targets(&mut self) -> Option<String> {
        if self.drag_media() != Some(DragMedia::Midi) {
            return None;
        }
        self.drag_target = None;
        Some(crate::domains::midi_file_import::MIDI_FILE_TARGETS.into())
    }

    /// Whether a release would take the audio, for the ghost's dot; with no
    /// target under the cursor there is nothing to judge.
    pub fn drag_accepted(&self) -> Option<bool> {
        self.drag_target
            .as_ref()
            .map(|target| target.accepts_drop())
    }

    /// The zone to mark where a release would land.
    pub fn drop_zone(&self) -> Option<crate::domains::drop_zone::DropZone> {
        self.drag_target
            .as_ref()?
            .drop_zone(self.drag_media().unwrap_or(DragMedia::Audio))
    }

    /// The zone `track_id`'s lane marks while a drag hovers it.
    pub fn lane_drop_zone(&self, track_id: TrackId) -> Option<crate::domains::drop_zone::DropZone> {
        match self.drag_target {
            Some(crate::state::BrowserDropTarget::ArrangementLane { track_id: lane, .. })
                if lane == track_id =>
            {
                self.drop_zone()
            }
            _ => None,
        }
    }

    /// The pad of `track_id`'s Drum Rack a release would load, to highlight it.
    pub fn drum_pad_drop_target(&self, track_id: TrackId) -> Option<usize> {
        match self.drag_target {
            Some(
                crate::state::BrowserDropTarget::DrumRackPad {
                    track_id: rack,
                    pad_index,
                }
                | crate::state::BrowserDropTarget::DrumRack {
                    track_id: rack,
                    pad_index,
                },
            ) if rack == track_id => Some(pad_index),
            _ => None,
        }
    }

    /// Makes `target` the drop target and says what a release there does; a
    /// desktop drop waiting for a target is released on it.
    fn hover(&mut self, target: crate::state::BrowserDropTarget, action: &mut BrowserAction) {
        action.status = Some(target.status(self.drag_media().unwrap_or(DragMedia::Audio)));
        self.drag_target = Some(target.clone());
        if self.desktop_drop_waits_for_target() {
            self.release_desktop_drop(target, action);
        }
    }

    /// Clears the drop target; while dragging, the status goes back to the
    /// drag itself so a left target's outcome does not linger.
    fn clear_drag_target(&mut self) -> Option<String> {
        self.drag_target = None;
        self.drag_source.is_some().then(|| self.moving_status())
    }

    fn moving_status(&self) -> String {
        let label = self.drag_label.as_deref().unwrap_or("media");
        if self.tag_drag.is_some() {
            return format!(
                "Moving {label} - drop it on a track's devices to add it, or on a tag row"
            );
        }
        let targets = match self.drag_media() {
            Some(DragMedia::Midi) => "a MIDI lane, empty Arrange, or a MIDI track's Clip slot",
            _ => "an audio lane, empty Arrange, or a MIDI track's devices, or a tag row",
        };
        format!("Moving {label} - choose {targets}")
    }

    fn hovers_drum_rack_pad(&self, track_id: TrackId) -> bool {
        matches!(
            self.drag_target,
            Some(crate::state::BrowserDropTarget::DrumRackPad { track_id: rack, .. })
                if rack == track_id
        )
    }

    fn hovers_instrument_card(&self, track_id: TrackId) -> bool {
        self.hovers_drum_rack_pad(track_id)
            || matches!(
                self.drag_target,
                Some(
                    crate::state::BrowserDropTarget::Sampler { track_id: card }
                    | crate::state::BrowserDropTarget::DrumRack { track_id: card, .. }
                ) if card == track_id
            )
    }

    /// The files the catalog lists under `root`.
    fn sources_under(&self, root: &std::path::Path) -> Vec<MediaSourceRef> {
        self.entries
            .iter()
            .filter(|entry| entry.root_path == root)
            .map(|entry| entry.source.clone())
            .collect()
    }

    /// Drops from the selection the files of `listed` the catalog no longer
    /// holds. Files from elsewhere, as Recent and Pinned show them, stay.
    fn forget_vanished(&mut self, listed: &[MediaSourceRef]) {
        let gone: Vec<&MediaSourceRef> = listed
            .iter()
            .filter(|source| self.entry_for_source(source).is_none())
            .collect();
        if self
            .selected_source
            .as_ref()
            .is_some_and(|selected| gone.contains(&selected))
        {
            self.clear_selection();
        } else {
            self.selected_extra.retain(|extra| !gone.contains(&extra));
        }
    }

}

#[path = "browser_update.rs"]
mod update_impl;

#[path = "browser_desktop_drop.rs"]
mod desktop_drop;

#[cfg(test)]
#[path = "browser_desktop_drop_tests.rs"]
mod desktop_drop_tests;

#[cfg(test)]
#[path = "browser_midi_drag_tests.rs"]
mod midi_drag_tests;

#[cfg(test)]
#[path = "browser_tests.rs"]
mod tests;
