//! Project snapshots and bounded undo/redo history.

use std::path::PathBuf;
use std::sync::Arc;

use super::{ArrangementTimeline, ProjectTracksState};

/// A point-in-time snapshot of the editable project state, used to implement
/// undo / redo. Project Tracks, Arrange, and the Section store are independently
/// shared so edits clone only the project-owned structure they change.
#[derive(Debug, Clone)]
pub struct ProjectSnapshot {
    pub project_tracks: Arc<ProjectTracksState>,
    pub arrange_timeline: Arc<ArrangementTimeline>,
    pub sections: Arc<crate::domains::perform::SectionStore>,
    pub launcher_clips: Arc<crate::domains::perform::ClipStore>,
    pub bpm: f64,
    pub meter: foniq_core::meter::MeterMap,
    pub project_swing: foniq_core::perform::SwingAmount,
    pub loop_enabled: bool,
    pub loop_start_beats: f64,
    pub loop_end_beats: f64,
}

/// Runtime identity for one continuous pointer gesture; see `foniq-session`.
pub use foniq_session::UndoGestureId;

/// Project domain slice: file-menu visibility, the current file,
/// the dirty flag, and the undo/redo history.
#[derive(Debug, Default)]
pub struct ProjectState {
    pub file_menu_open: bool,
    pub recent_projects_open: bool,
    pub recent_project_paths: Vec<PathBuf>,
    pub current_path: Option<PathBuf>,
    pub dirty: bool,
    pub history: UndoHistory,
    /// Clips whose media could not be hydrated at load time. Invisible in
    /// the arrangement, but serialized back into every save so unavailable
    /// media stays relinkable instead of silently vanishing.
    pub unresolved_clips: Vec<crate::message::UnresolvedTimelineClip>,
    /// Multisample zones whose file was missing at load, saved back as they were.
    pub unresolved_zones: Vec<(foniq_core::id::TrackId, foniq_core::track::SamplerZoneInfo)>,
    /// Whether the save/discard/cancel dialog raised by a close request with
    /// unsaved edits is up.
    pub close_confirm_open: bool,
    /// Whether the in-flight save was started by that dialog's Save button.
    /// A save has to complete asynchronously (and may still open a save-as
    /// dialog first), so the intent to quit has to outlive the message that
    /// expressed it.
    pub exit_after_save: bool,
    /// A save asked for while a Clip's new length was rendering: it is
    /// written once the length is in place, so the file never holds a
    /// percentage its Clip does not have.
    pub save_after_stretch: bool,
    /// The project the producer asked for while this one had unsaved edits,
    /// waiting for the dialog's answer or for its Save to complete.
    pub pending_replacement: Option<ProjectReplacement>,
    /// The project being loaded, and the revision of the one it is to replace
    /// as it was when asked for.
    pub loading: Option<(PathBuf, (u64, u64))>,
}

/// What would take the current project's place.
#[derive(Debug, Clone, PartialEq)]
pub enum ProjectReplacement {
    Open(PathBuf),
    Template(crate::domains::welcome::ProjectTemplate),
}

/// The bounded undo and redo history, which `foniq-session` implements for
/// any snapshot; here the snapshot is the editable project.
pub type UndoHistory = foniq_session::UndoHistory<ProjectSnapshot>;

#[cfg(test)]
#[path = "compensation_undo_tests.rs"]
mod compensation_undo_tests;

#[cfg(test)]
#[path = "history_redo_tests.rs"]
mod history_redo_tests;
