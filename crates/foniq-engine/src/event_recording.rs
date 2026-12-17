//! Source recording coordinates and paired repeat observations.

use super::*;

impl From<SourceRecordingPosition> for HeardNotePosition {
    fn from(position: SourceRecordingPosition) -> Self {
        Self {
            effective_at_samples: position.effective_at_samples,
        }
    }
}

impl EngineEvent {
    pub(crate) fn input_pair(
        track_id: TrackId,
        note: foniq_core::note_output::BlockNote,
        source: SourceRecordingPosition,
        heard: HeardNotePosition,
    ) -> (Self, Self) {
        (
            Self::SourceNoteInput(SourceNoteInputEvent {
                track_id,
                pitch: note.pitch,
                velocity: note.velocity,
                on: note.on,
                position: source,
            }),
            Self::InstrumentNoteInput(InstrumentNoteInputEvent {
                track_id,
                pitch: note.pitch,
                velocity: note.velocity,
                on: note.on,
                effective_at_samples: heard.effective_at_samples,
            }),
        )
    }
}
