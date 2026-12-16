//! Perform workspace interaction state: the Clip launcher, recording into its
//! slots, Capture and the computer keys that launch.

use std::collections::HashSet;
use std::sync::Arc;

use foniq_core::id::TrackId;
use foniq_core::perform::{SwingAmount, SwingOffset};

use super::EngineHandle;
use crate::state::ProjectTrack;

pub(crate) mod capture;
pub mod clip_launcher;
pub(crate) mod clip_record;
mod computer_input;
mod input_mapping;
pub(crate) mod loop_record;
pub mod performance_clock;
mod playback;
mod sections;
mod swing;
pub use capture::{
    CaptureAction, CaptureMsg, CapturePhase, CaptureState, CapturedTimelineSource,
    MaterializedCapture,
};
pub use clip_launcher::{
    ClipEditor, ClipLaunchRequest, ClipMsg, ClipStore, LauncherClip, LAUNCHER_SLOT_GONE,
    MENU_SIGNATURES,
};
pub use input_mapping::{ComputerKey, PerformInputMapping};
pub(crate) use playback::stale_stretch_rate;
pub use sections::{Section, SectionStore, TimelineContentLocation};

/// A stable physical location in the four by four grid of launch keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PadPosition {
    pub row: u8,
    pub column: u8,
}

impl PadPosition {
    pub const ALL: [Self; 16] = [
        Self::new(0, 0),
        Self::new(0, 1),
        Self::new(0, 2),
        Self::new(0, 3),
        Self::new(1, 0),
        Self::new(1, 1),
        Self::new(1, 2),
        Self::new(1, 3),
        Self::new(2, 0),
        Self::new(2, 1),
        Self::new(2, 2),
        Self::new(2, 3),
        Self::new(3, 0),
        Self::new(3, 1),
        Self::new(3, 2),
        Self::new(3, 3),
    ];

    const fn new(row: u8, column: u8) -> Self {
        Self { row, column }
    }

    const fn index(self) -> usize {
        self.row as usize * 4 + self.column as usize
    }
}

/// Which part of the workspace the edit keys act on. Runtime only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PerformEditorFocus {
    #[default]
    PadSurface,
    TimelineEditor,
}

/// Input mapping and focus are global and runtime only; the Clips and the
/// Sections of older projects are saved with the project.
#[derive(Default)]
pub struct PerformState {
    pub clips: Arc<ClipStore>,
    pub clip_editor: ClipEditor,
    pub clip_record: clip_record::ClipRecordState,
    pub editor_focus: PerformEditorFocus,
    pub input_mapping: PerformInputMapping,
    pub key_rebind_target: Option<PadPosition>,
    project_swing: SwingAmount,
    target_swing_input: String,
    target_swing_input_track: Option<TrackId>,
    pub capture: CaptureState,
    /// Sections of a project made before Perform played Clips only, kept so
    /// that saving it loses nothing.
    pub sections: Arc<SectionStore>,
    /// Engine-owned, zero-based clock for the current Perform session.
    /// This is deliberately independent of the Arrange cursor.
    pub performance_position_samples: u64,
    /// The beats that clock has played, at the tempo of each stretch.
    pub performance_clock: performance_clock::PerformanceClock,
    /// The launch keys held down, so that a repeat does not launch again.
    active_computer_keys: HashSet<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PerformMsg {
    Clips(ClipMsg),
    Capture(CaptureMsg),
    ClipRecord(clip_record::ClipRecordMsg),
    ToggleRecord,
    BeginKeyRebind(PadPosition),
    CancelKeyRebind,
    SetTrackSwingOffset {
        track_id: TrackId,
        value: Option<f32>,
    },
    TargetSwingInput {
        track_id: TrackId,
        value: String,
    },
    ComputerKeyPressed {
        key: ComputerKey,
        key_id: String,
    },
    ComputerKeyReleased {
        key_id: String,
    },
    WindowUnfocused,
}

impl PerformMsg {
    pub const fn defers_project_edit(&self) -> bool {
        matches!(self, Self::Clips(msg) if msg.defers_project_edit())
    }

    pub const fn marks_dirty(&self) -> bool {
        match self {
            Self::Clips(msg) => msg.marks_dirty(),
            Self::SetTrackSwingOffset { .. } => true,
            _ => false,
        }
    }
}

/// Read-only facts supplied by the router.
#[derive(Debug, Clone, Copy, Default)]
pub struct PerformCtx<'a> {
    pub workspace_visible: bool,
    pub project_tracks: &'a [ProjectTrack],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackSwingRequest {
    pub track_id: TrackId,
    pub swing_offset: Option<SwingOffset>,
}

/// Cross-domain effects requested by Perform.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PerformAction {
    pub keyboard_consumed: bool,
    pub focus_clip_tab: bool,
    pub persist_settings: bool,
    pub track_swing_request: Option<TrackSwingRequest>,
    /// The track of the Clip or slot just chosen.
    pub select_project_track: Option<TrackId>,
    pub clip_launch: Option<clip_launcher::ClipLaunchRequest>,
    pub capture: Option<CaptureAction>,
    pub clip_record: Option<clip_record::ClipRecordAction>,
    pub status: Option<&'static str>,
}

impl PerformState {
    pub fn update(
        &mut self,
        msg: PerformMsg,
        engine: &mut impl EngineHandle,
        ctx: PerformCtx<'_>,
    ) -> PerformAction {
        match msg {
            PerformMsg::ClipRecord(msg) => return self.update_clip_record(msg),
            PerformMsg::Clips(msg) => return self.update_clips(msg, ctx),
            PerformMsg::Capture(msg) => return self.capture.update(msg),
            PerformMsg::ToggleRecord => return self.toggle_clip_record(),
            PerformMsg::BeginKeyRebind(position) => {
                self.key_rebind_target = Some(position);
            }
            PerformMsg::CancelKeyRebind => {
                self.key_rebind_target = None;
            }
            PerformMsg::SetTrackSwingOffset { track_id, value } => {
                return self.update_track_swing(track_id, value, engine, ctx);
            }
            PerformMsg::TargetSwingInput { track_id, value } => {
                self.target_swing_input_track = Some(track_id);
                self.target_swing_input = value;
            }
            PerformMsg::ComputerKeyPressed { key, key_id } => {
                return self.computer_key_pressed(key, key_id, ctx);
            }
            PerformMsg::ComputerKeyReleased { key_id } => {
                return PerformAction {
                    keyboard_consumed: self.active_computer_keys.remove(&key_id),
                    ..PerformAction::default()
                };
            }
            PerformMsg::WindowUnfocused => self.active_computer_keys.clear(),
        }
        PerformAction::default()
    }

    pub fn sync_project_tracks(&mut self, tracks: &[ProjectTrack]) {
        self.clip_editor.first_track = self
            .clip_editor
            .first_track
            .min(tracks.len().saturating_sub(4));
    }

    /// Lets go of the edited Clip when it is gone, and reloads it otherwise.
    pub fn sync_selected_timeline_editor(&mut self) {
        if let Some(id) = self.clip_editor.selected {
            if self.select_launcher_clip(id).is_none() {
                self.clip_editor.selected = None;
                self.clip_editor.editor = Default::default();
            }
        }
    }

    /// Writes the editor's content back into the edited Clip.
    pub fn commit_selected_timeline(&mut self) {
        let Some(id) = self.clip_editor.selected else {
            return;
        };
        let deleted = self.clips.by_id(id).is_some_and(|clip| {
            clip.part().is_some()
                && clip_launcher::SlotPart::at(&self.clip_editor.editor.timeline, clip.track_id)
                    .is_none()
        });
        if deleted {
            Arc::make_mut(&mut self.clips)
                .clips
                .retain(|clip| clip.id != id);
            self.clip_editor.selected = None;
            self.clip_editor.editor = Default::default();
        } else if let Some(clip) = Arc::make_mut(&mut self.clips).by_id_mut(id) {
            clip.timeline = Arc::clone(&self.clip_editor.editor.timeline);
        }
    }
}
