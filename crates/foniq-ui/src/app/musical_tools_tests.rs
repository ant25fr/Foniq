//! Cue markers, the project key, note chance and step input through the app:
//! undo, saving and reopening.

use std::sync::Arc;

use foniq_core::id::{ClipId, TrackId};
use foniq_core::note_play::NotePlay;
use foniq_core::scale::{Scale, ScaleKind};

use crate::domains::cue_markers::CueMarkerMsg;
use crate::domains::piano_roll::PianoRollMsg;
use crate::domains::project::ProjectMsg;
use crate::message::Message;
use crate::state::{ProjectTrack, UiNoteClip, Workspace};

const D_MINOR: Scale = Scale {
    root: 2,
    kind: ScaleKind::Minor,
};

/// An app with an empty four-beat note Clip open in the piano roll.
fn app_with_clip() -> (super::App, TrackId, ClipId) {
    let mut app = super::test_support::app();
    let mut track = ProjectTrack::new(TrackId::new(), "Keys".into(), 0);
    track.kind = foniq_core::midi::TrackKind::Midi;
    let track_id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    let clip = UiNoteClip::test_clip(0.0, 4.0);
    let clip_id = clip.id;
    app.state
        .arrange_content_mut(track_id)
        .note_clips
        .push(clip);
    app.state.view.workspace = Workspace::Arrange;
    app.state.arrangement.selected_track = Some(track_id);
    app.state.arrangement.selected_note_clip = Some((track_id, clip_id));
    (app, track_id, clip_id)
}

fn notes(app: &super::App, track_id: TrackId) -> Vec<foniq_core::midi::MidiNote> {
    app.state.arrange_content(track_id).unwrap().note_clips[0]
        .notes
        .clone()
}

fn key(app: &mut super::App, pitch: u8, down: bool) {
    let msg = if down {
        PianoRollMsg::StepNoteOn {
            pitch,
            velocity: 90,
            audition: false,
        }
    } else {
        PianoRollMsg::StepNoteOff {
            pitch,
            audition: false,
        }
    };
    let _ = app.update(Message::PianoRoll(msg));
}

#[test]
fn a_step_input_chord_lands_on_one_step_and_undoes_as_one() {
    let (mut app, track_id, clip_id) = app_with_clip();
    let _ = app.update(Message::PianoRoll(PianoRollMsg::ToggleStepInput(
        track_id, clip_id,
    )));
    for (pitch, down) in [(60, true), (64, true), (60, false), (64, false)] {
        key(&mut app, pitch, down);
    }
    key(&mut app, 67, true);
    key(&mut app, 67, false);

    let entered = notes(&app, track_id);
    assert_eq!(entered.len(), 3);
    assert_eq!(entered[0].start_beat, entered[1].start_beat);
    assert_eq!(entered[0].velocity, 90);
    assert!(entered[2].start_beat > entered[0].start_beat);

    let _ = app.update(Message::Project(ProjectMsg::Undo));
    assert_eq!(notes(&app, track_id).len(), 2);
    let _ = app.update(Message::Project(ProjectMsg::Undo));
    assert!(notes(&app, track_id).is_empty());
}

#[test]
fn step_delete_removes_the_step_behind_and_moves_alone_when_it_is_empty() {
    let (mut app, track_id, clip_id) = app_with_clip();
    let _ = app.update(Message::PianoRoll(PianoRollMsg::ToggleStepInput(
        track_id, clip_id,
    )));
    key(&mut app, 60, true);
    key(&mut app, 60, false);
    let _ = app.update(Message::PianoRoll(PianoRollMsg::StepDelete));
    assert!(notes(&app, track_id).is_empty());
    assert_eq!(
        app.state.piano_roll.step.as_ref().unwrap().cursor_beats,
        0.0
    );
    let _ = app.update(Message::Project(ProjectMsg::Undo));
    assert_eq!(notes(&app, track_id).len(), 1);
}

#[test]
fn drawn_notes_follow_the_project_key_and_repeating_a_setting_adds_no_undo_step() {
    let (mut app, track_id, clip_id) = app_with_clip();
    let _ = app.update(Message::SetProjectKey(Some(D_MINOR)));
    let _ = app.update(Message::PianoRoll(PianoRollMsg::AddNote {
        track_id,
        clip_id,
        // C sharp is not in D minor.
        pitch: 61,
        start_beat: 0.0,
        duration_beats: 1.0,
    }));
    assert!(D_MINOR.contains(notes(&app, track_id)[0].pitch));

    let _ = app.update(Message::PianoRoll(PianoRollMsg::SelectAllNotes(
        track_id, clip_id,
    )));
    let half = Message::PianoRoll(PianoRollMsg::SetSelectedNotePlay {
        track_id,
        clip_id,
        chance: Some(50),
        repeats: None,
    });
    let _ = app.update(half.clone());
    let _ = app.update(half);
    assert_eq!(notes(&app, track_id)[0].play, NotePlay::new(50, 1));
    let _ = app.update(Message::Project(ProjectMsg::Undo));
    assert!(notes(&app, track_id)[0].play.is_default());
}

#[test]
fn a_whole_marker_drag_is_one_undo_step() {
    let (mut app, _, _) = app_with_clip();
    let _ = app.update(Message::CueMarker(CueMarkerMsg::Add(0.0)));
    let id = app.state.project_tracks.cue_markers.as_slice()[0].id;
    let gesture = crate::state::UndoGestureId::new();
    for beat in [4.0, 8.0, 12.0] {
        let _ = app
            .update(Message::CueMarker(CueMarkerMsg::Move { id, beat }).in_undo_gesture(gesture));
    }
    let beat = |app: &super::App| app.state.project_tracks.cue_markers.as_slice()[0].beat;
    assert_eq!(beat(&app), 12.0);
    let _ = app.update(Message::Project(ProjectMsg::Undo));
    assert_eq!(beat(&app), 0.0);
}

#[test]
fn markers_the_key_and_note_play_survive_undo_and_a_project_s_round_trip() {
    let (mut app, track_id, clip_id) = app_with_clip();
    let _ = app.update(Message::CueMarker(CueMarkerMsg::Add(8.0)));
    let _ = app.update(Message::SetProjectKey(Some(D_MINOR)));
    let _ = app.update(Message::Project(ProjectMsg::Undo));
    assert_eq!(app.state.project_tracks.key, None);
    assert_eq!(app.state.project_tracks.cue_markers.as_slice().len(), 1);
    let _ = app.update(Message::Project(ProjectMsg::Redo));
    assert_eq!(app.state.project_tracks.key, Some(D_MINOR));

    app.state.arrange_content_mut(track_id).note_clips[0]
        .notes
        .push(foniq_core::midi::MidiNote {
            pitch: 62,
            velocity: 100,
            start_beat: 0.0,
            duration_beats: 1.0,
            play: NotePlay::new(25, 3),
        });
    let _ = clip_id;
    let saved = serde_json::to_string(&app.project_from_state()).unwrap();
    let read: foniq_project::Project = serde_json::from_str(&saved).unwrap();
    assert_eq!(read.key, Some(D_MINOR));
    assert_eq!(read.cue_markers, app.state.project_tracks.cue_markers);
    assert_eq!(
        read.arrange.note_clips[0].notes[0].play,
        NotePlay::new(25, 3)
    );
}

#[test]
fn the_computer_keyboard_writes_notes_in_step_input() {
    use iced::keyboard::key::{Code, Physical};
    use iced::keyboard::{Event, Key, Location, Modifiers};

    let (mut app, track_id, clip_id) = app_with_clip();
    let _ = app.update(Message::PianoRoll(PianoRollMsg::ToggleStepInput(
        track_id, clip_id,
    )));
    let tap = |app: &mut super::App, letter: &str, code: Code| {
        let key = Key::Character(letter.into());
        for event in [
            Event::KeyPressed {
                key: key.clone(),
                modified_key: key.clone(),
                physical_key: Physical::Code(code),
                location: Location::Standard,
                modifiers: Modifiers::empty(),
                text: None,
            },
            Event::KeyReleased {
                key: key.clone(),
                location: Location::Standard,
                modifiers: Modifiers::empty(),
            },
        ] {
            let _ = app.handle_keyboard_input(event, std::time::Instant::now());
        }
    };
    // On a French keyboard the key at A's position types Q: the position
    // decides the note.
    tap(&mut app, "q", Code::KeyA);
    tap(&mut app, "x", Code::KeyX);
    tap(&mut app, "v", Code::KeyV);
    tap(&mut app, "e", Code::KeyE);
    let written: Vec<_> = notes(&app, track_id)
        .iter()
        .map(|note| (note.pitch, note.velocity))
        .collect();
    assert_eq!(written, [(60, 100), (75, 120)]);
    assert!(app.state.piano_roll.step_keys.is_empty());
}
