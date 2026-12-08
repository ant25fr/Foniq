//! Switching clips off: a muted clip stays where it is on the timeline and
//! plays nothing, as Live's Deactivate Clip (0).

use foniq_engine::commands::EngineCommand;

use super::{ArrangementAction, EngineHandle};
use crate::state::{ArrangementSelection, TimelineEditorState};

impl TimelineEditorState {
    /// Whether every selected clip is muted: the next toggle then switches
    /// them back on, otherwise it switches all of them off.
    fn selection_all_muted(&self) -> bool {
        let mut any = false;
        for selection in &self.selected_clips {
            let muted = match selection {
                ArrangementSelection::AudioClip { track_id, clip_id } => self
                    .find_content(*track_id)
                    .and_then(|t| t.clips.iter().find(|c| c.id == *clip_id))
                    .map(|c| c.muted),
                ArrangementSelection::NoteClip { track_id, clip_id } => self
                    .find_content(*track_id)
                    .and_then(|t| t.note_clips.iter().find(|c| c.id == *clip_id))
                    .map(|c| c.muted),
            };
            match muted {
                Some(true) => any = true,
                Some(false) => return false,
                None => {}
            }
        }
        any
    }

    pub(super) fn op_toggle_selected_clip_mute(
        &mut self,
        engine: &mut impl EngineHandle,
    ) -> ArrangementAction {
        let muted = !self.selection_all_muted();
        let selections: Vec<_> = self.selected_clips.iter().copied().collect();
        let mut changed = false;
        for selection in selections {
            let (track_id, clip_id, was) = match selection {
                ArrangementSelection::AudioClip { track_id, clip_id } => {
                    let Some(clip) = self
                        .find_content_mut(track_id)
                        .and_then(|t| t.clips.iter_mut().find(|c| c.id == clip_id))
                    else {
                        continue;
                    };
                    (track_id, clip_id, std::mem::replace(&mut clip.muted, muted))
                }
                ArrangementSelection::NoteClip { track_id, clip_id } => {
                    let Some(clip) = self
                        .find_content_mut(track_id)
                        .and_then(|t| t.note_clips.iter_mut().find(|c| c.id == clip_id))
                    else {
                        continue;
                    };
                    (track_id, clip_id, std::mem::replace(&mut clip.muted, muted))
                }
            };
            if was != muted {
                changed = true;
                engine.send(EngineCommand::SetClipMuted {
                    track_id,
                    clip_id,
                    muted,
                });
            }
        }
        ArrangementAction {
            mark_dirty: changed,
            ..Default::default()
        }
    }
}
