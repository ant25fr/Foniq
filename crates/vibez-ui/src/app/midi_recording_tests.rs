//! A key played on an armed track ends up as a note of a clip.

use std::sync::Arc;
use std::time::Instant;

use vibez_audio_io::midi_input::MidiEvent;
use vibez_core::id::TrackId;
use vibez_core::midi::TrackKind;

use super::*;
use crate::state::ProjectTrack;

fn armed_app() -> (App, TrackId) {
    let mut app = super::super::test_support::app();
    let mut track = ProjectTrack::new(TrackId::new(), "Keys".into(), 0);
    track.kind = TrackKind::Midi;
    track.has_instrument = true;
    let id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    let _ = app.update(Message::ToggleMidiTrackArm(id));
    assert_eq!(app.state.midi_recording.armed, Some(id));
    (app, id)
}

#[test]
fn the_keyboards_play_the_armed_track_over_the_selected_one() {
    let (mut app, armed) = armed_app();
    let mut other = ProjectTrack::new(TrackId::new(), "Pad".into(), 1);
    other.kind = TrackKind::Midi;
    other.has_instrument = true;
    let other_id = other.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(other);
    app.state.arrangement.selected_track = Some(other_id);
    assert_eq!(
        super::super::midi_input::configured_target(&app.state),
        Some(armed)
    );
    let _ = app.update(Message::ToggleMidiTrackArm(armed));
    assert_eq!(
        super::super::midi_input::configured_target(&app.state),
        Some(other_id)
    );
}

#[test]
fn a_recorded_key_lands_as_one_undoable_clip() {
    let (mut app, track) = armed_app();
    assert!(app.state.midi_recording.begin(0.0, None));
    let beat = app.state.transport.samples_per_beat() as u64;
    for (event, at) in [
        (
            MidiEvent::NoteOn {
                pitch: 60,
                velocity: 100,
            },
            2 * beat,
        ),
        (MidiEvent::NoteOff { pitch: 60 }, 3 * beat),
    ] {
        app.take_played_keys(
            |keys, engine| keys.play(0, event, Some(track), engine),
            Instant::now(),
        );
        // Tokens count up from one.
        let token = if at == 2 * beat { 1 } else { 2 };
        app.place_recorded_key(token, at);
    }
    app.state.transport.position_samples = 4 * beat;
    app.stop_midi_recording();
    app.settle_midi_recording(Instant::now());

    let clips = &app.state.arrange_content(track).unwrap().note_clips;
    assert_eq!(clips.len(), 1);
    let note = &clips[0].notes[0];
    let start = clips[0].position_beats + note.start_beat;
    // A little before the stamp, by the output's delay.
    assert!((1.8..=2.0).contains(&start), "{start}");
    assert_eq!(note.pitch, 60);
    assert!(app.state.project.dirty);
    assert!(app.state.project.history.can_undo());
}

#[test]
fn a_deleted_track_takes_its_arm_with_it() {
    let (mut app, track) = armed_app();
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .retain(|other| other.id != track);
    app.settle_midi_recording(Instant::now());
    assert_eq!(app.state.midi_recording.armed, None);
}

#[test]
fn the_lead_counts_the_output_s_hold() {
    // Two periods and a half of 480 frames at 48 kHz are 25 ms.
    let lead = lead(Duration::from_millis(5), 480, 2, 48_000);
    assert_eq!(lead.as_millis(), 30);
}

#[test]
fn the_q_button_quantizes_the_next_take_on_its_grid() {
    use crate::domains::midi_recording::RecordGrid;

    let (mut app, track) = armed_app();
    let _ = app.update(Message::ToggleRecordQuantize);
    let _ = app.update(Message::SetRecordGrid(RecordGrid::Quarter));
    assert!(app.state.record_quantize);
    assert!(app.state.midi_recording.begin(0.0, None));
    let beat = app.state.transport.samples_per_beat() as u64;
    for (token, event, at) in [
        (
            1,
            MidiEvent::NoteOn {
                pitch: 60,
                velocity: 100,
            },
            2 * beat + beat / 5,
        ),
        (2, MidiEvent::NoteOff { pitch: 60 }, 3 * beat),
    ] {
        app.take_played_keys(
            |keys, engine| keys.play(0, event, Some(track), engine),
            Instant::now(),
        );
        app.place_recorded_key(token, at);
    }
    app.state.transport.position_samples = 4 * beat;
    app.stop_midi_recording();
    app.settle_midi_recording(Instant::now());
    let clip = &app.state.arrange_content(track).unwrap().note_clips[0];
    assert_eq!(clip.position_beats + clip.notes[0].start_beat, 2.0);
}
