//! Tests of the computer keyboard, overdub, the armed track in a project,
//! the timing offset and the hover help.

use std::sync::Arc;
use std::time::Instant;

use foniq_core::id::TrackId;
use foniq_core::midi::MidiNote;
use iced::keyboard::key::{Code, Physical};
use iced::keyboard::{Event, Key, Location, Modifiers};

use crate::domains::view::ViewMsg;
use crate::message::Message;
use crate::state::{ProjectTrack, UiNoteClip, Workspace};

use super::*;

fn app_with_midi_track() -> (App, TrackId) {
    let mut app = super::super::test_support::app();
    let mut track = ProjectTrack::new_instrument(
        TrackId::new(),
        "Keys".into(),
        foniq_core::midi::TrackKind::Midi,
        0,
    );
    track.has_instrument = true;
    let id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    app.state.arrangement.selected_track = Some(id);
    app.state.view.workspace = Workspace::Arrange;
    (app, id)
}

fn key(code: Code, down: bool) -> Event {
    let key = Key::Character("a".into());
    if down {
        Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: Physical::Code(code),
            location: Location::Standard,
            modifiers: Modifiers::empty(),
            text: None,
        }
    } else {
        Event::KeyReleased {
            key,
            location: Location::Standard,
            modifiers: Modifiers::empty(),
        }
    }
}

#[test]
fn the_keyboard_takes_its_keys_only_while_on() {
    let (mut app, _) = app_with_midi_track();
    let now = Instant::now();
    assert!(!app.play_computer_keyboard(&key(Code::KeyA, true), now));

    let _ = app.update(Message::ToggleComputerKeyboard);

    assert!(app.play_computer_keyboard(&key(Code::KeyA, true), now));
    assert!(!app.play_computer_keyboard(&key(Code::Space, true), now));
    assert!(app.play_computer_keyboard(&key(Code::KeyA, false), now));
    assert!(!app.play_computer_keyboard(&key(Code::KeyA, false), now));
}

#[test]
fn changing_surface_clears_the_help_left_on_screen() {
    let (mut app, _) = app_with_midi_track();
    let _ = app.update(Message::ShowHelp("Play".into()));

    let _ = app.update(Message::View(ViewMsg::SwitchWorkspace(Workspace::Mix)));

    assert_eq!(app.state.view.help, None);
}

#[test]
fn the_timing_offset_stays_within_its_range() {
    let (mut app, _) = app_with_midi_track();
    for _ in 0..100 {
        let _ = app.update(Message::NudgeMidiTimingOffset(5));
    }
    assert_eq!(app.state.midi_timing_offset_ms, 200);
}

#[test]
fn an_overdubbed_take_keeps_the_notes_it_lands_on() {
    let (mut app, track) = app_with_midi_track();
    let note = |pitch, start_beat| MidiNote {
        play: Default::default(),
        pitch,
        velocity: 100,
        start_beat,
        duration_beats: 1.0,
    };
    let mut old = UiNoteClip::test_clip(0.0, 4.0);
    old.notes = vec![note(60, 0.0)];
    app.state.arrange_content_mut(track).note_clips.push(old);
    let _ = app.update(Message::ToggleRecordOverdub);

    app.land_midi_take(crate::domains::midi_recording::Landing {
        controllers: Default::default(),
        track,
        position_beats: 2.0,
        duration_beats: 4.0,
        notes: vec![note(64, 0.0)],
    });

    let clips = &app.state.arrange_content(track).unwrap().note_clips;
    assert_eq!(clips.len(), 1);
    assert_eq!(
        (clips[0].position_beats, clips[0].duration_beats),
        (0.0, 6.0)
    );
    let notes: Vec<(u8, f64)> = clips[0]
        .notes
        .iter()
        .map(|note| (note.pitch, note.start_beat))
        .collect();
    assert_eq!(notes, [(60, 0.0), (64, 2.0)]);
    assert_eq!(app.state.project.history.undo.len(), 1);
}

#[test]
fn the_armed_track_is_saved_with_the_project() {
    let (mut app, track) = app_with_midi_track();
    app.state.midi_recording.armed = Some(track);

    assert_eq!(app.project_from_state().armed_midi_track, Some(track));
}

#[test]
fn panic_lets_go_of_the_keys_held_and_says_so() {
    let (mut app, _) = app_with_midi_track();
    let now = Instant::now();
    let _ = app.update(Message::ToggleComputerKeyboard);
    assert!(app.play_computer_keyboard(&key(Code::KeyA, true), now));

    let _ = app.update(Message::Panic);

    assert_eq!(app.state.status_text, "Panic: all notes off");
    // The key was let go already: its release has nothing left to play.
    assert!(!app.play_computer_keyboard(&key(Code::KeyA, false), now));
}

#[test]
fn panic_has_a_shortcut_of_its_own() {
    let shortcuts = crate::shortcuts::Shortcuts::default();
    assert_eq!(
        shortcuts.action_for(
            &Key::Character("p".into()),
            Modifiers::CTRL | Modifiers::ALT,
            false
        ),
        Some(crate::shortcuts::ShortcutAction::Panic)
    );
}

#[test]
fn a_key_released_over_the_quick_add_palette_lets_go() {
    let (mut app, _) = app_with_midi_track();
    let now = Instant::now();
    let _ = app.update(Message::ToggleComputerKeyboard);
    assert!(app.play_computer_keyboard(&key(Code::KeyA, true), now));
    let _ = app.update(Message::OpenQuickAdd);

    let _ = app.handle_keyboard_input(key(Code::KeyA, false), now);

    assert!(
        !app.play_computer_keyboard(&key(Code::KeyA, false), now),
        "nothing is left held"
    );
}

#[test]
fn leaving_the_window_lets_go_of_step_input_keys() {
    let (mut app, _) = app_with_midi_track();
    app.state.piano_roll.step_keys.push(("a".into(), 60));

    let _ = app.update(Message::Perform(
        crate::domains::perform::PerformMsg::WindowUnfocused,
    ));

    assert!(app.state.piano_roll.step_keys.is_empty());
}

#[test]
fn the_keyboard_plays_in_every_workspace() {
    let (mut app, _) = app_with_midi_track();
    let _ = app.update(Message::ToggleComputerKeyboard);
    let now = Instant::now();
    for workspace in [Workspace::Perform, Workspace::Mix, Workspace::Arrange] {
        app.state.view.workspace = workspace;
        assert!(app.play_computer_keyboard(&key(Code::KeyA, true), now));
        assert!(app.play_computer_keyboard(&key(Code::KeyA, false), now));
    }
    // Off, the Perform keys launch Clips as before.
    let _ = app.update(Message::ToggleComputerKeyboard);
    app.state.view.workspace = Workspace::Perform;
    assert!(!app.play_computer_keyboard(&key(Code::KeyA, true), now));
}

#[test]
fn a_key_held_across_a_change_of_view_is_not_struck_again() {
    let (mut app, _) = app_with_midi_track();
    let now = Instant::now();
    app.toggle_computer_keyboard();
    assert!(app.play_computer_keyboard(&key(Code::KeyA, true), now));
    let _ = app.update(Message::View(ViewMsg::SwitchWorkspace(
        crate::state::Workspace::Perform,
    )));
    // The system's repeat of the key still down.
    assert!(matches!(
        app.state.computer_keyboard.press(Code::KeyA),
        Some(crate::domains::computer_keyboard::Pressed::Taken)
    ));
    assert!(app.play_computer_keyboard(&key(Code::KeyA, false), now));
    assert!(matches!(
        app.state.computer_keyboard.press(Code::KeyA),
        Some(crate::domains::computer_keyboard::Pressed::Play(_))
    ));
}
