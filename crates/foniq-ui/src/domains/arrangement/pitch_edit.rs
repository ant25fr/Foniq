//! A Clip's audio after one of its notes was moved in the Pitch view.

use std::path::PathBuf;
use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::track::MediaSourceRef;
use foniq_engine::commands::EngineCommand;

use super::{ArrangementAction, EngineHandle};
use crate::state::TimelineEditorState;

/// What the render of one pitch edit gives back.
#[derive(Debug, Clone)]
pub struct PitchEditDone {
    /// The audio the edit was made on: another one under the Clip by now
    /// means the edit is out of date.
    pub from: Arc<DecodedAudio>,
    /// The same audio, with the note moved.
    pub audio: Arc<DecodedAudio>,
    /// Where `audio` was written, so the project keeps it.
    pub path: PathBuf,
    /// What was done, for the status bar.
    pub summary: String,
}

impl TimelineEditorState {
    /// Puts the edited audio under the Clip. Nothing is done, and nothing is
    /// said, when the Clip is gone or plays other audio than the edit was
    /// made on: a later edit made the answer stale.
    pub fn apply_pitch_edit(
        &mut self,
        engine: &mut impl EngineHandle,
        track_id: TrackId,
        clip_id: ClipId,
        done: PitchEditDone,
    ) -> ArrangementAction {
        let mut action = ArrangementAction::default();
        let Some(clip) = self
            .find_content_mut(track_id)
            .and_then(|content| content.clips.iter_mut().find(|clip| clip.id == clip_id))
        else {
            return action;
        };
        if !Arc::ptr_eq(&clip.audio, &done.from) {
            action.status = Some("The Clip changed while its note was moved: nothing done".into());
            return action;
        }
        clip.audio = Arc::clone(&done.audio);
        clip.source = MediaSourceRef::LocalFile { path: done.path };
        // Warping again or clearing the warp starts from the edited audio.
        if clip.original_audio.is_some() {
            clip.original_audio = Some(Arc::clone(&done.audio));
        }
        engine.send(EngineCommand::ReplaceClipBuffer {
            track_id,
            clip_id,
            audio: done.audio,
        });
        action.mark_dirty = true;
        action.status = Some(done.summary);
        action
    }
}
