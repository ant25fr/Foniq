//! A note of the Pitch view, moved, snapped or straightened: the Clip's audio
//! is rendered again with that note changed, written beside the project, and
//! put under the Clip as one undo step.

use std::path::PathBuf;
use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::pitch_correction::{correct, Correction, PitchNote};
use foniq_core::wav_depth::WavBitDepth;
use foniq_project::TimelineLocation;

use crate::domains::arrangement::PitchEditDone;
use crate::message::Message;
use crate::state::{PitchEdit, PitchShown, UiClip};

use super::*;

/// What `edit` asks of `note`.
fn correction_for(note: &PitchNote, edit: PitchEdit) -> Correction {
    match edit {
        PitchEdit::MoveTo(target) => Correction {
            target,
            center_amount: 1.0,
            drift_amount: 0.0,
        },
        PitchEdit::Snap => Correction::to_semitone(note, 1.0),
        PitchEdit::Straighten => Correction {
            target: note.center,
            center_amount: 1.0,
            drift_amount: 1.0,
        },
    }
}

/// What the status bar says once `edit` is done.
fn summary_of(note: &PitchNote, edit: PitchEdit) -> String {
    match edit {
        PitchEdit::MoveTo(target) => {
            format!("Note moved {:+.0} st", (target - note.center).round())
        }
        PitchEdit::Snap => "Note brought to the nearest semitone".into(),
        PitchEdit::Straighten => "Note straightened".into(),
    }
}

/// A file name in `folder` that nothing has: a project can still point at the
/// older edits an Undo brings back.
fn free_path(wanted: PathBuf) -> PathBuf {
    if !wanted.exists() {
        return wanted;
    }
    let stem = wanted
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    (2..)
        .map(|n| wanted.with_file_name(format!("{stem}-{n}.wav")))
        .find(|path| !path.exists())
        .unwrap_or(wanted)
}

impl App {
    /// A Clip that plays its own audio as it was recorded or imported: the
    /// notes of the Pitch view are in it. A warped, stretched or transposed
    /// Clip is rendered from its source again whenever one of those changes,
    /// which would take the edit back.
    fn pitch_editable(clip: &UiClip) -> Result<(), &'static str> {
        if clip.warped || clip.transpose.semitones() != 0 || !clip.stretch.is_neutral() {
            Err("Notes can be edited on a Clip that is not warped, stretched or transposed")
        } else {
            Ok(())
        }
    }

    pub(super) fn edit_pitch_note(
        &mut self,
        location: TimelineLocation,
        track_id: TrackId,
        clip_id: ClipId,
        index: usize,
        edit: PitchEdit,
    ) -> Task<Message> {
        let mut found = None;
        let _ = self.with_timeline_editor_at(location, |editor, _tracks, _engine| {
            found = editor
                .timeline
                .get(track_id)
                .and_then(|content| content.clips.iter().find(|clip| clip.id == clip_id))
                .cloned();
            Default::default()
        });
        let Some(clip) = found else {
            return Task::none();
        };
        if let Err(why) = Self::pitch_editable(&clip) {
            self.state.status_text = why.into();
            return Task::none();
        }
        let PitchShown::Notes(notes) = self.state.view.pitch.shown(clip_id, &clip.audio) else {
            return Task::none();
        };
        let Some(note) = notes.get(index).cloned() else {
            return Task::none();
        };
        let correction = correction_for(&note, edit);
        let summary = summary_of(&note, edit);
        let path = self.next_bounce_path();
        let path = path.with_file_name(
            path.file_name()
                .map(|name| name.to_string_lossy().replacen("bounce-", "pitch-", 1))
                .unwrap_or_else(|| "pitch.wav".into()),
        );
        let from: Arc<DecodedAudio> = Arc::clone(&clip.audio);
        self.state.status_text = "Moving the note…".into();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let audio = Arc::new(correct(&from, &[(&note, correction)]));
                    let path = free_path(path);
                    foniq_audio_io::file_io::write_wav_file_as(&path, &audio, WavBitDepth::Float32)
                        .map_err(|error| error.to_string())?;
                    Ok(PitchEditDone {
                        from,
                        audio,
                        path,
                        summary,
                    })
                })
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result)
            },
            move |result| Message::PitchEdited {
                location,
                track_id,
                clip_id,
                result,
            },
        )
    }

    pub(super) fn on_pitch_edited(
        &mut self,
        location: TimelineLocation,
        track_id: TrackId,
        clip_id: ClipId,
        result: Result<PitchEditDone, String>,
    ) -> Task<Message> {
        let done = match result {
            Ok(done) => done,
            Err(error) => {
                self.state.status_text = format!("The note could not be moved: {error}");
                return Task::none();
            }
        };
        // An answer the Clip has moved on from changes nothing, and must not
        // leave an undo step behind.
        let mut current = false;
        let _ = self.with_timeline_editor_at(location, |editor, _tracks, _engine| {
            current = editor
                .timeline
                .get(track_id)
                .and_then(|content| content.clips.iter().find(|clip| clip.id == clip_id))
                .is_some_and(|clip| Arc::ptr_eq(&clip.audio, &done.from));
            Default::default()
        });
        if !current {
            self.state.status_text =
                "The Clip changed while its note was moved: nothing done".into();
            return Task::none();
        }
        self.push_undo_snapshot(None);
        let action = self.with_timeline_editor_at(location, |editor, _tracks, engine| {
            editor.apply_pitch_edit(engine, track_id, clip_id, done)
        });
        self.apply_arrangement_action_at(action, location)
    }
}
