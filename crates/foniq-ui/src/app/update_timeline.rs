//! Routes shared editor messages to Arrange or to the Clip open in Perform.

use std::sync::Arc;

use crate::domains::arrangement::{ArrangementAction, ArrangementCtx, ArrangementMsg};
use crate::domains::automation::{AutomationAction, AutomationMsg};
use crate::domains::perform::PerformEditorFocus;
use crate::domains::piano_roll::{PianoRollAction, PianoRollCtx, PianoRollMsg};
use crate::domains::timeline_editor::TimelineEditorAdapter;
use crate::state::Workspace;

use super::*;

fn clipboard_targets_clip(
    workspace: Workspace,
    selected_clip: bool,
    focus: PerformEditorFocus,
) -> bool {
    workspace == Workspace::Perform && selected_clip && focus == PerformEditorFocus::TimelineEditor
}

/// Whether a shortcut that edits a timeline without naming one has a focused
/// timeline to act on.
///
/// Perform keeps the Clips grid and the Clip editor on screen together, so
/// unlike Arrange it cannot answer "which timeline" from visibility alone.
/// While the grid owns focus these shortcuts are dropped rather than aimed at
/// a timeline nobody is looking at. Delete and Command+A share this gate with
/// the clipboard, so one keystroke cannot destroy a selection that Copy would
/// have left alone.
fn editor_shortcuts_reach_a_focused_timeline(
    workspace: Workspace,
    selected_clip: bool,
    focus: PerformEditorFocus,
) -> bool {
    workspace != Workspace::Perform || clipboard_targets_clip(workspace, selected_clip, focus)
}

impl App {
    fn empty_clip_editor(&self) -> bool {
        self.state.view.workspace == Workspace::Perform
            && !self.state.perform.has_selected_timeline()
    }

    pub(super) fn active_timeline_location(&self) -> foniq_project::TimelineLocation {
        if self.state.view.workspace == Workspace::Perform {
            if let Some(location) = self.state.perform.selected_timeline_location() {
                return location;
            }
        }
        foniq_project::TimelineLocation::Arrange
    }

    pub(super) fn timeline_content_at(
        &self,
        location: foniq_project::TimelineLocation,
        track_id: foniq_core::id::TrackId,
    ) -> Option<&crate::state::TrackTimelineContent> {
        match location {
            foniq_project::TimelineLocation::Arrange => self.state.arrange_content(track_id),
            foniq_project::TimelineLocation::LauncherClip(id) => self
                .state
                .perform
                .clips
                .by_id(id)
                .and_then(|clip| clip.timeline.get(track_id)),
            foniq_project::TimelineLocation::Section(section_id) => self
                .state
                .perform
                .sections
                .by_id(section_id)
                .and_then(|section| section.timeline.get(track_id)),
        }
    }

    pub(super) fn focused_editor_is_clip(&self) -> bool {
        clipboard_targets_clip(
            self.state.view.workspace,
            self.state.perform.has_selected_timeline(),
            self.state.perform.editor_focus,
        )
    }

    /// Gate for Delete and Command+A, which name no timeline of their own.
    pub(super) fn editor_shortcuts_have_focus(&self) -> bool {
        editor_shortcuts_reach_a_focused_timeline(
            self.state.view.workspace,
            self.state.perform.has_selected_timeline(),
            self.state.perform.editor_focus,
        )
    }

    pub(super) fn focused_editor_playhead_beats(&self) -> f64 {
        // A Clip has no edit cursor: what is pasted goes to its start.
        if self.focused_editor_is_clip() {
            0.0
        } else {
            self.state.transport.position_beats()
        }
    }

    /// Whether `msg` is a seek made while the Clip editor has the focus, which
    /// must not move the Arrange playhead.
    pub(super) fn seek_belongs_to_the_clip_editor(
        &self,
        msg: &crate::domains::transport::TransportMsg,
    ) -> bool {
        matches!(msg, crate::domains::transport::TransportMsg::SeekToBeat(_))
            && self.focused_editor_is_clip()
    }

    pub(super) fn route_automation_editor_message(
        &mut self,
        msg: AutomationMsg,
    ) -> AutomationAction {
        if self.empty_clip_editor() {
            return Default::default();
        }
        let editing_clip = self.state.view.workspace == Workspace::Perform
            && self.state.perform.has_selected_timeline();
        let action = if editing_clip {
            let mut engine = crate::domains::DiscardingEngine;
            self.state.automation_ui.update(
                msg,
                &mut engine,
                Arc::make_mut(&mut self.state.project_tracks),
                self.state.perform.timeline_editor_mut(),
            )
        } else {
            let mut engine = crate::domains::EngineTx(&mut self.cmd_tx);
            self.state.automation_ui.update(
                msg,
                &mut engine,
                Arc::make_mut(&mut self.state.project_tracks),
                self.state.arrangement.resolve_timeline_mut().editor,
            )
        };
        if editing_clip {
            self.state.perform.commit_selected_timeline();
        }
        action
    }

    pub(super) fn route_arrangement_editor_message(
        &mut self,
        msg: ArrangementMsg,
        ctx: ArrangementCtx,
    ) -> ArrangementAction {
        // A channel's colour is chosen in the session too, with no Clip open.
        if self.empty_clip_editor()
            && msg.is_timeline_editor_message()
            && !matches!(msg, ArrangementMsg::SetTrackColor { .. })
        {
            return ArrangementAction::default();
        }
        if self.state.view.workspace == Workspace::Perform && msg.requires_multiple_slot_parts() {
            return ArrangementAction {
                status: Some(
                    "Clip slots hold one part. Use Duplicate to make an alternative.".into(),
                ),
                ..Default::default()
            };
        }
        let clipboard_message = msg.is_clipboard_message();
        let editing_clip = if clipboard_message {
            clipboard_targets_clip(
                self.state.view.workspace,
                self.state.perform.has_selected_timeline(),
                self.state.perform.editor_focus,
            )
        } else {
            self.state.view.workspace == Workspace::Perform
                && self.state.perform.has_selected_timeline()
        };
        if editing_clip {
            if let ArrangementMsg::SelectTrack(track_id) = &msg {
                if !track_id.is_master()
                    && !self
                        .state
                        .project_tracks
                        .channel_ids()
                        .any(|id| id == *track_id)
                {
                    return ArrangementAction::default();
                }
                self.state.arrangement.selected_track = Some(*track_id);
                self.state.perform.timeline_editor_mut().selected_track = Some(*track_id);
                return ArrangementAction::default();
            }
        }
        if clipboard_message {
            let action = if editing_clip {
                let mut engine = crate::domains::DiscardingEngine;
                self.state.perform.timeline_editor_mut().update_clipboard(
                    &self.state.project_tracks,
                    msg,
                    &mut self.state.clip_clipboard,
                    &mut engine,
                    ctx,
                )
            } else {
                let mut engine = crate::domains::EngineTx(&mut self.cmd_tx);
                self.state.arrangement.editor.update_clipboard(
                    &self.state.project_tracks,
                    msg,
                    &mut self.state.clip_clipboard,
                    &mut engine,
                    ctx,
                )
            };
            if editing_clip {
                self.state.perform.commit_selected_timeline();
                if let Some(track_id) = self.state.perform.timeline_editor().selected_track {
                    self.state.arrangement.selected_track = Some(track_id);
                }
            }
            return action;
        }
        if editing_clip && msg.is_timeline_editor_message() {
            let mut engine = crate::domains::DiscardingEngine;
            let action = self.state.perform.timeline_editor_mut().update(
                Arc::make_mut(&mut self.state.project_tracks),
                msg,
                &mut engine,
                ctx,
            );
            self.state.perform.commit_selected_timeline();
            if let Some(track_id) = self.state.perform.timeline_editor().selected_track {
                self.state.arrangement.selected_track = Some(track_id);
            }
            action
        } else {
            let mut engine = crate::domains::EngineTx(&mut self.cmd_tx);
            self.state.arrangement.update(
                Arc::make_mut(&mut self.state.project_tracks),
                msg,
                &mut engine,
                ctx,
            )
        }
    }

    pub(super) fn route_piano_roll_editor_message(
        &mut self,
        msg: PianoRollMsg,
        ctx: PianoRollCtx,
    ) -> PianoRollAction {
        if self.empty_clip_editor() {
            return Default::default();
        }
        let editing_clip = self.state.view.workspace == Workspace::Perform
            && self.state.perform.has_selected_timeline();
        if editing_clip {
            if let PianoRollMsg::AddNoteClipToTrack(track_id) = &msg {
                let midi_track = self
                    .state
                    .project_tracks
                    .tracks
                    .iter()
                    .any(|track| track.id == *track_id && track.kind.is_midi());
                if !midi_track {
                    self.state.status_text = "MIDI clips require a MIDI Project Track".into();
                    return PianoRollAction::default();
                }
            }
            let mut engine = crate::domains::DiscardingEngine;
            let action = self.state.piano_roll.update(
                msg,
                &mut engine,
                self.state.perform.timeline_editor_mut(),
                ctx,
            );
            self.state.perform.commit_selected_timeline();
            action
        } else {
            let mut engine = crate::domains::EngineTx(&mut self.cmd_tx);
            self.state.piano_roll.update(
                msg,
                &mut engine,
                self.state.arrangement.resolve_timeline_mut().editor,
                ctx,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edit_keys_act_on_a_clip_only_while_its_editor_has_the_focus() {
        let clip = PerformEditorFocus::TimelineEditor;
        let grid = PerformEditorFocus::PadSurface;
        assert!(clipboard_targets_clip(Workspace::Perform, true, clip));
        assert!(!clipboard_targets_clip(Workspace::Perform, true, grid));
        assert!(!clipboard_targets_clip(Workspace::Perform, false, clip));
        assert!(!clipboard_targets_clip(Workspace::Arrange, true, clip));
        assert!(editor_shortcuts_reach_a_focused_timeline(
            Workspace::Arrange,
            false,
            grid
        ));
        assert!(!editor_shortcuts_reach_a_focused_timeline(
            Workspace::Perform,
            true,
            grid
        ));
    }
}
