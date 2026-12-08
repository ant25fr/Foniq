//! The Pitch switch of the audio editor: the notes of a Clip's audio, as
//! Melodyne shows them, are read in the background and drawn over the
//! waveform. Nothing is changed in the Clip; it is a view of it.

use std::sync::Arc;

use foniq_core::id::{ClipId, TrackId};
use foniq_core::pitch_correction::{analyze, PitchNote};

use crate::message::Message;

use super::*;

impl App {
    /// The Pitch switch of a Clip was pressed.
    pub(super) fn toggle_pitch_view(
        &mut self,
        track_id: TrackId,
        clip_id: ClipId,
    ) -> Task<Message> {
        let on = self.state.view.pitch.toggle(track_id, clip_id);
        // The switch is kept with the project.
        self.state.project.dirty = true;
        if on {
            self.read_pitch_notes()
        } else {
            Task::none()
        }
    }

    /// Starts the reading of every Clip whose switch is on and whose audio
    /// has not been read: after the switch, and again when the Clip's audio
    /// changes under it (a warp, a new stretch).
    pub(super) fn read_pitch_notes(&mut self) -> Task<Message> {
        let wanted = self.state.view.pitch.switched_on();
        if wanted.is_empty() {
            return Task::none();
        }
        let mut tasks = Vec::new();
        for (track_id, clip_id) in wanted {
            let Some(audio) = self
                .state
                .active_timeline_content(track_id)
                .and_then(|content| content.audio_clip(clip_id))
                .map(|clip| Arc::clone(&clip.audio))
            else {
                continue;
            };
            if !self.state.view.pitch.wants_reading(clip_id, &audio) {
                continue;
            }
            self.state.view.pitch.begin(clip_id, &audio);
            let source = Arc::clone(&audio);
            tasks.push(Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        let notes = analyze(&audio);
                        // A reading that found nothing is not a failure: the
                        // view says so.
                        Ok::<Vec<PitchNote>, String>(notes)
                    })
                    .await
                    .map_err(|error| error.to_string())
                    .and_then(|read| read)
                },
                move |notes| Message::PitchNotesRead {
                    clip_id,
                    source: source.clone(),
                    notes,
                },
            ));
        }
        Task::batch(tasks)
    }

    /// A reading is done.
    pub(super) fn on_pitch_notes_read(
        &mut self,
        clip_id: ClipId,
        source: &Arc<foniq_core::audio_buffer::DecodedAudio>,
        notes: Result<Vec<PitchNote>, String>,
    ) {
        self.state.view.pitch.finish(clip_id, source, notes);
    }
}

#[cfg(test)]
#[path = "pitch_view_tests.rs"]
mod tests;
