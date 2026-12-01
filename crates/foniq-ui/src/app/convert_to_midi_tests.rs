//! An Audio Clip's notes land on a new MIDI track below it.

use std::sync::Arc;

use foniq_core::audio_to_midi::{HeardNote, Reading};
use foniq_core::id::TrackId;
use foniq_core::midi::InstrumentKind;

use super::*;
use crate::domains::project::ProjectMsg;
use crate::state::{ProjectTrack, UiClip};

fn app() -> (App, [TrackId; 2], UiClip) {
    let mut app = super::super::test_support::app();
    let tracks = ["Loop", "Bass"].map(|name| ProjectTrack::new(TrackId::new(), name.into(), 0));
    let ids = [tracks[0].id, tracks[1].id];
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .extend(tracks);
    let beat = app.state.transport.samples_per_beat() as u64;
    let clip = UiClip::test_clip(4 * beat, 8 * beat);
    Arc::make_mut(&mut app.state.arrangement.timeline)
        .ensure(ids[0])
        .clips
        .push(clip.clone());
    (app, ids, clip)
}

fn heard(app: &App, pitch: u8, beat: f64) -> HeardNote {
    let per_beat = app.state.transport.samples_per_beat();
    HeardNote {
        pitch,
        velocity: 90,
        start: (beat * per_beat) as u64,
        end: ((beat + 0.5) * per_beat) as u64,
    }
}

#[test]
fn drum_hits_become_a_clip_on_a_new_drum_track_in_one_undo_step() {
    let (mut app, [source, other], clip) = app();
    let notes = vec![heard(&app, 36, 0.0), heard(&app, 38, 1.0)];

    app.on_audio_to_midi_read(source, clip.id, Reading::Drums, &clip.audio, Ok(notes));

    let order: Vec<TrackId> = app
        .state
        .project_tracks
        .tracks
        .iter()
        .map(|track| track.id)
        .collect();
    let made = order[1];
    assert_eq!(order, [source, made, other]);
    let track = app.state.find_track(made).unwrap();
    assert_eq!(track.instrument_kind, Some(InstrumentKind::AnalogDrums));
    let written = &app.state.arrange_content(made).unwrap().note_clips[0];
    assert!((written.position_beats - 4.0).abs() < 0.01);
    assert!((written.duration_beats - 8.0).abs() < 0.01);
    let pitches: Vec<u8> = written.notes.iter().map(|note| note.pitch).collect();
    assert_eq!(pitches, [36, 38]);
    // The Audio Clip stays as it was.
    assert_eq!(app.state.arrange_content(source).unwrap().clips.len(), 1);

    let _ = app.update(Message::Project(ProjectMsg::Undo));
    assert_eq!(app.state.project_tracks.tracks.len(), 2);
}

#[test]
fn nothing_found_or_a_changed_clip_adds_no_track() {
    let (mut app, [source, _], clip) = app();

    app.on_audio_to_midi_read(source, clip.id, Reading::Melody, &clip.audio, Ok(vec![]));
    assert!(app.state.status_text.starts_with("No melody found"));

    let other = UiClip::test_clip(0, 10).audio;
    let notes = vec![heard(&app, 60, 0.0)];
    app.on_audio_to_midi_read(source, clip.id, Reading::Melody, &other, Ok(notes));

    assert_eq!(app.state.project_tracks.tracks.len(), 2);
    assert!(!app.state.project.dirty);
}
