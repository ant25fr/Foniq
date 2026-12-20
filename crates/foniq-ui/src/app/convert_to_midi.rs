//! "Convert to New MIDI Track", as Live offers it on an Audio Clip: the
//! Clip's drum hits or melody become notes on a new track below it.

use std::sync::Arc;

use foniq_core::audio_to_midi::{notes_of, HeardNote, Reading};
use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::{InstrumentKind, MidiNote, TrackKind};
use foniq_engine::commands::EngineCommand;

use crate::domains::devices::DevicesMsg;
use crate::message::Message;
use crate::state::{ArrangementSelection, TrackPlace, UiClip, UiNoteClip};

use super::*;

/// The shortest note a conversion writes, in beats: a thirty-second.
const SHORTEST_NOTE: f64 = 1.0 / 8.0;

/// What the notes read from a Clip are called.
fn label(reading: Reading) -> &'static str {
    match reading {
        Reading::Drums => "Drums",
        Reading::Melody => "Melody",
    }
}

impl App {
    pub(super) fn arrange_audio_clip(&self, track_id: TrackId, clip_id: ClipId) -> Option<&UiClip> {
        self.state
            .arrange_content(track_id)?
            .clips
            .iter()
            .find(|clip| clip.id == clip_id)
    }

    /// Reads the notes of an Arrange Audio Clip, away from the interface.
    pub(super) fn convert_audio_to_midi(
        &mut self,
        track_id: TrackId,
        clip_id: ClipId,
        reading: Reading,
    ) -> Task<Message> {
        let Some(clip) = self.arrange_audio_clip(track_id, clip_id).cloned() else {
            self.state.status_text = "Convert to MIDI works on an Audio Clip in Arrange".into();
            return Task::none();
        };
        self.state.status_text = format!("Reading the {} of '{}'…", label(reading), clip.name);
        let source = Arc::clone(&clip.audio);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    // What the Clip plays: its loop, warp and reverse included.
                    notes_of(&crate::played_audio::played_audio(&clip), reading)
                })
                .await
                .map_err(|error| error.to_string())
            },
            move |notes| Message::AudioToMidiRead {
                track_id,
                clip_id,
                reading,
                source: source.clone(),
                notes,
            },
        )
    }

    /// The notes were read: they go to a new MIDI track below the Clip's.
    pub(super) fn on_audio_to_midi_read(
        &mut self,
        track_id: TrackId,
        clip_id: ClipId,
        reading: Reading,
        source: &Arc<foniq_core::audio_buffer::DecodedAudio>,
        notes: Result<Vec<HeardNote>, String>,
    ) {
        let notes = match notes {
            Ok(notes) => notes,
            Err(error) => {
                self.state.status_text = format!("Convert to MIDI failed: {error}");
                return;
            }
        };
        let Some(clip) = self
            .arrange_audio_clip(track_id, clip_id)
            .filter(|clip| Arc::ptr_eq(&clip.audio, source))
        else {
            self.state.status_text = "The Clip changed: nothing was converted".into();
            return;
        };
        let (name, position, duration) = (clip.name.clone(), clip.position, clip.duration);
        let per_beat = self.state.transport.samples_per_beat();
        if notes.is_empty() || per_beat <= 0.0 {
            self.state.status_text =
                format!("No {} found in '{name}'", label(reading).to_lowercase());
            return;
        }
        if !self.state.project_tracks.has_room_for(1) {
            self.state.status_text = crate::domains::arrangement::PROJECT_TRACKS_FULL.into();
            return;
        }
        self.push_undo_snapshot(None);
        self.mark_project_dirty();

        let new_track = {
            let project = Arc::make_mut(&mut self.state.project_tracks);
            // Room for the track was checked above.
            let Some(id) = project.add_numbered_track(
                "MIDI",
                TrackKind::Midi,
                &mut crate::domains::DiscardingEngine,
            ) else {
                self.state.status_text = crate::domains::arrangement::PROJECT_TRACKS_FULL.into();
                return;
            };
            if let Some(track) = project.find_mut(id) {
                track.name = format!("{name} {}", label(reading));
                track.has_instrument = false;
            }
            id
        };
        self.state.arrange_content_mut(new_track);
        if let Some(track) = self.state.find_track(new_track).cloned() {
            self.replay_track_to_engine(&track);
        }
        self.state
            .perform
            .sync_project_tracks(&self.state.project_tracks.tracks);
        let instrument = match reading {
            Reading::Drums => InstrumentKind::AnalogDrums,
            Reading::Melody => InstrumentKind::SubtractiveSynth,
        };
        self.route_devices(DevicesMsg::SetTrackInstrument(new_track, instrument), None);
        let project = Arc::make_mut(&mut self.state.project_tracks);
        if let Some(placement) = project.placement(&[new_track], TrackPlace::After(track_id)) {
            if project.place(&[new_track], placement) {
                let order = project.tracks.iter().map(|track| track.id).collect();
                self.send_command(EngineCommand::ReorderTracks(order));
            }
        }

        let beats = duration as f64 / per_beat;
        let written: Vec<MidiNote> = notes
            .iter()
            .map(|note| MidiNote {
                play: Default::default(),
                pitch: note.pitch,
                velocity: note.velocity,
                start_beat: note.start as f64 / per_beat,
                duration_beats: ((note.end - note.start) as f64 / per_beat).max(SHORTEST_NOTE),
            })
            .collect();
        let count = written.len();
        let id = ClipId::new();
        let made = UiNoteClip {
            controllers: Default::default(),
            muted: false,
            id,
            name: format!("{name} {}", label(reading)),
            position_beats: position as f64 / per_beat,
            duration_beats: beats,
            notes: written,
            selected_notes: Default::default(),
            start_marker_beats: 0.0,
            loop_enabled: false,
            loop_start_beats: 0.0,
            loop_end_beats: beats,
            groove_grid: Default::default(),
            scale: None,
            color_index: None,
        };
        self.add_imported_note_clips_at(
            foniq_project::TimelineLocation::Arrange,
            vec![(new_track, made)],
        );
        let arrangement = &mut self.state.arrangement;
        arrangement.selected_track = Some(new_track);
        arrangement.selected_channels = vec![new_track];
        arrangement.selected_note_clip = Some((new_track, id));
        arrangement.selected_clips.clear();
        arrangement
            .selected_clips
            .insert(ArrangementSelection::NoteClip {
                track_id: new_track,
                clip_id: id,
            });
        self.state.status_text = format!(
            "{count} note{} read from '{name}' · one undo step",
            if count == 1 { "" } else { "s" }
        );
    }
}

#[cfg(test)]
#[path = "convert_to_midi_tests.rs"]
mod tests;
