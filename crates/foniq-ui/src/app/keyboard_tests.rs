//! Keyboard shortcut tests.

use super::*;
use crate::domains::piano_roll::PianoRollMsg;
use crate::domains::project::ProjectMsg;

/// The modifier a producer actually holds for a command shortcut: Cmd on
/// macOS, Ctrl everywhere else. Every command shortcut is expected to
/// answer to this one modifier, so a Mac does not end up with Cmd for the
/// grid and Ctrl for editing.
fn command_modifier() -> iced::keyboard::Modifiers {
    #[cfg(target_os = "macos")]
    {
        iced::keyboard::Modifiers::LOGO
    }
    #[cfg(not(target_os = "macos"))]
    {
        iced::keyboard::Modifiers::CTRL
    }
}

#[test]
fn command_a_routes_centrally_instead_of_binding_a_canvas() {
    use iced::keyboard::{Key, Modifiers};

    // Context resolution happens in update(); the shortcut itself is
    // surface-agnostic so the piano roll and the timeline canvases
    // cannot race each other for it.
    assert!(matches!(
        gkh(Key::Character("a".into()), command_modifier()),
        Some(Message::SelectAllPressed)
    ));
    assert!(matches!(
        gkh(Key::Character("A".into()), command_modifier()),
        Some(Message::SelectAllPressed)
    ));
    // Bare "a" is a Perform pad key, not select-all.
    assert!(gkh(Key::Character("a".into()), Modifiers::empty()).is_none());
}

#[test]
fn the_command_modifier_is_cmd_on_macos_and_control_elsewhere() {
    use iced::keyboard::Modifiers;

    // Asserted for both platforms from any host. `Modifiers::command()`
    // resolves at compile time, so on Linux it silently answers Ctrl and
    // a macOS regression would go unnoticed until someone opened the app.
    assert!(command_held(Modifiers::LOGO, true));
    assert!(!command_held(Modifiers::CTRL, true));

    assert!(command_held(Modifiers::CTRL, false));
    assert!(!command_held(Modifiers::LOGO, false));
}

#[test]
fn clipboard_shortcuts_answer_the_platform_command_modifier() {
    use iced::keyboard::Key;

    assert!(matches!(
        gkh(Key::Character("c".into()), command_modifier()),
        Some(Message::Arrangement(ArrangementMsg::CopySelectedClips))
    ));
}

#[test]
fn save_shortcut_answers_the_platform_command_modifier() {
    use iced::keyboard::{Key, Modifiers};

    for key in ["s", "S"] {
        assert!(matches!(
            gkh(Key::Character(key.into()), command_modifier()),
            Some(Message::SaveProject)
        ));
    }
    assert!(gkh(Key::Character("s".into()), Modifiers::empty()).is_none());
}

#[test]
fn editing_shortcuts_share_the_grid_shortcuts_modifier() {
    use iced::keyboard::Key;

    // The whole point of the fix: one modifier reaches both, so a Mac
    // cannot end up with Cmd for the grid and Ctrl for undo.
    let command = command_modifier();

    assert!(matches!(
        gkh(Key::Character("1".into()), command),
        Some(Message::GridShortcutPressed(GridCommand::Narrow))
    ));
    assert!(matches!(
        gkh(Key::Character("v".into()), command),
        Some(Message::Arrangement(ArrangementMsg::PasteClips))
    ));
    assert!(matches!(
        gkh(Key::Character("z".into()), command),
        Some(Message::Project(ProjectMsg::Undo))
    ));
    assert!(matches!(
        gkh(Key::Character("0".into()), command),
        Some(Message::View(ViewMsg::ZoomToFit))
    ));
}

#[test]
fn bare_key_shortcuts_are_blocked_by_the_command_modifier_not_literal_control() {
    use iced::keyboard::{key::Named, Key, Modifiers};

    // B and Delete are bare-key shortcuts, so holding the command
    // modifier must suppress them. Guarding on literal Ctrl meant that on
    // macOS Cmd+B toggled draw mode while Ctrl+B was the blocked one.
    assert!(matches!(
        gkh(Key::Character("b".into()), Modifiers::empty()),
        Some(Message::PianoRoll(PianoRollMsg::ToggleEditMode))
    ));
    assert!(gkh(Key::Character("b".into()), command_modifier()).is_none());

    assert!(matches!(
        gkh(Key::Named(Named::Delete), Modifiers::empty()),
        Some(Message::DeleteKeyPressed)
    ));
    assert!(gkh(Key::Named(Named::Delete), command_modifier()).is_none());
}

#[test]
fn the_super_key_never_stands_in_for_the_command_modifier_off_macos() {
    use iced::keyboard::{Key, Modifiers};

    // Accepting both Ctrl and Logo everywhere would be the lazy fix, and
    // would quietly capture the desktop's own Super shortcuts on Linux
    // and Windows.
    #[cfg(not(target_os = "macos"))]
    {
        assert!(gkh(Key::Character("c".into()), Modifiers::LOGO).is_none());
        assert!(gkh(Key::Character("z".into()), Modifiers::LOGO).is_none());
    }
    #[cfg(target_os = "macos")]
    {
        assert!(gkh(Key::Character("c".into()), Modifiers::CTRL).is_none());
        assert!(gkh(Key::Character("z".into()), Modifiers::CTRL).is_none());
    }
}

#[test]
fn command_number_shortcuts_control_the_focused_grid() {
    use iced::keyboard::Key;

    let command = command_modifier();

    let expected = [
        GridCommand::Narrow,
        GridCommand::Widen,
        GridCommand::ToggleTriplet,
        GridCommand::ToggleSnap,
        GridCommand::ToggleAdaptive,
    ];
    for (number, expected) in ["1", "2", "3", "4", "5"].into_iter().zip(expected) {
        let message = gkh(Key::Character(number.into()), command);
        assert!(
            matches!(message, Some(Message::GridShortcutPressed(sent)) if sent == expected),
            "Command+{number} should send {expected:?}"
        );
    }
}

#[test]
fn alt_arrows_resize_the_browser_without_header_buttons() {
    use iced::keyboard::{key::Named, Key, Modifiers};

    let narrower = gkh(Key::Named(Named::ArrowLeft), Modifiers::ALT);
    let wider = gkh(Key::Named(Named::ArrowRight), Modifiers::ALT);

    assert!(matches!(
        narrower,
        Some(Message::Browser(BrowserMsg::NudgeDockWidth(delta))) if delta == -40.0
    ));
    assert!(matches!(
        wider,
        Some(Message::Browser(BrowserMsg::NudgeDockWidth(delta))) if delta == 40.0
    ));
}

#[test]
fn create_clip_shortcut_accepts_shifted_m() {
    use iced::keyboard::{Key, Modifiers};

    assert!(matches!(
        gkh(
            Key::Character("M".into()),
            command_modifier() | Modifiers::SHIFT
        ),
        Some(Message::Arrangement(
            ArrangementMsg::CreateClipFromSelection
        ))
    ));
}

#[test]
fn held_track_shortcut_dispatches_once_until_key_release() {
    let mut state = EdgeShortcutState::default();
    let add = Message::Arrangement(ArrangementMsg::AddInstrumentTrack);
    let started = std::time::Instant::now();

    assert!(state.should_dispatch("Character(\"T\")", &add, started));
    assert!(!state.should_dispatch("Character(\"T\")", &add, started));

    // X11 auto-repeat is delivered as a synthetic release/press pair.
    state.release(
        "Character(\"T\")",
        started + std::time::Duration::from_millis(500),
    );
    assert!(!state.should_dispatch(
        "Character(\"T\")",
        &add,
        started + std::time::Duration::from_millis(501),
    ));

    state.release(
        "Character(\"T\")",
        started + std::time::Duration::from_millis(900),
    );
    assert!(state.should_dispatch(
        "Character(\"T\")",
        &add,
        started + std::time::Duration::from_millis(1_000),
    ));
}

#[test]
fn enter_is_always_arrangement_import() {
    use iced::keyboard::{key::Named, Key, Modifiers};

    assert!(matches!(
        gkh(Key::Named(Named::Enter), Modifiers::empty()),
        Some(Message::ImportSelectedBrowserSampleToArrangement)
    ));
    assert!(gkh(Key::Named(Named::Enter), Modifiers::SHIFT).is_none());
}

#[test]
fn plain_arrows_navigate_browser_results_without_stealing_track_reorder() {
    use iced::keyboard::{key::Named, Key, Modifiers};

    assert!(matches!(
        gkh(Key::Named(Named::ArrowUp), Modifiers::empty()),
        Some(Message::SelectAdjacentBrowserResult(-1))
    ));
    assert!(matches!(
        gkh(Key::Named(Named::ArrowDown), Modifiers::empty()),
        Some(Message::SelectAdjacentBrowserResult(1))
    ));
    assert!(matches!(
        gkh(Key::Named(Named::ArrowUp), command_modifier()),
        Some(Message::Arrangement(ArrangementMsg::MoveSelectedTrackUp))
    ));
}

#[test]
fn plain_right_replays_the_selected_sample() {
    use iced::keyboard::{key::Named, Key, Modifiers};

    assert!(matches!(
        gkh(Key::Named(Named::ArrowRight), Modifiers::empty()),
        Some(Message::ReplaySelectedBrowserSample)
    ));
}

#[test]
fn space_is_transport_and_escape_routes_through_audition_priority() {
    use iced::keyboard::{key::Named, Key, Modifiers};

    assert!(matches!(
        gkh(Key::Named(Named::Space), Modifiers::empty()),
        Some(Message::Transport(TransportMsg::TogglePlayback))
    ));
    assert!(matches!(
        gkh(Key::Named(Named::Space), Modifiers::SHIFT),
        Some(Message::Transport(TransportMsg::ContinuePlayback))
    ));
    assert!(matches!(
        gkh(Key::Named(Named::Home), Modifiers::empty()),
        Some(Message::Transport(TransportMsg::SeekToBeat(beat))) if beat == 0.0
    ));
    assert!(matches!(
        gkh(Key::Named(Named::Escape), Modifiers::empty()),
        Some(Message::EscapePressed)
    ));
}

#[test]
fn f4_and_f5_toggle_recording_controls_only_without_modifiers_in_perform() {
    use iced::keyboard::{key::Named, Key, Modifiers};

    assert!(matches!(
        perform_workspace_key_handler(&Key::Named(Named::F4), Modifiers::empty()),
        Some(Message::Perform(PerformMsg::ToggleRecord))
    ));
    assert!(perform_workspace_key_handler(&Key::Named(Named::F4), Modifiers::SHIFT).is_none());
    assert!(gkh(Key::Named(Named::F4), Modifiers::empty()).is_none());
    assert!(matches!(
        perform_workspace_key_handler(&Key::Named(Named::F5), Modifiers::empty()),
        Some(Message::Perform(PerformMsg::Capture(CaptureMsg::Toggle)))
    ));
    assert!(perform_workspace_key_handler(&Key::Named(Named::F5), Modifiers::ALT).is_none());
    assert!(gkh(Key::Named(Named::F5), Modifiers::empty()).is_none());
}

#[test]
fn text_field_capture_suppresses_computer_pad_presses() {
    use iced::keyboard::key::{Code, Physical};
    use iced::keyboard::{Event, Key, Location, Modifiers};

    let event = Event::KeyPressed {
        key: Key::Character("q".into()),
        modified_key: Key::Character("q".into()),
        physical_key: Physical::Code(Code::KeyQ),
        location: Location::Standard,
        modifiers: Modifiers::empty(),
        text: Some("q".into()),
    };

    assert!(keyboard_input_message(event.clone(), iced::event::Status::Captured).is_none());
    assert!(matches!(
        keyboard_input_message(event, iced::event::Status::Ignored),
        Some(Message::KeyboardInput { .. })
    ));
}

#[test]
fn uncaptured_shift_changes_reach_the_instrument_target_overlay() {
    use iced::keyboard::{Event, Modifiers};

    assert!(matches!(
        keyboard_input_message(
            Event::ModifiersChanged(Modifiers::SHIFT),
            iced::event::Status::Ignored,
        ),
        Some(Message::KeyboardInput {
            event: Event::ModifiersChanged(modifiers),
            ..
        }) if modifiers.shift()
    ));
    assert!(keyboard_input_message(
        Event::ModifiersChanged(Modifiers::SHIFT),
        iced::event::Status::Captured,
    )
    .is_none());
}

#[test]
fn repeated_t_taps_dispatch_while_control_stays_held() {
    let mut state = EdgeShortcutState::default();
    let add = Message::Arrangement(ArrangementMsg::AddTrack);
    let started = std::time::Instant::now();

    for tap in 0..4 {
        let pressed_at = started + std::time::Duration::from_millis(tap * 300);
        assert!(state.should_dispatch("Character(\"t\")", &add, pressed_at));
        state.release(
            "Character(\"t\")",
            pressed_at + std::time::Duration::from_millis(100),
        );
    }
}

#[test]
fn bare_z_and_x_zoom_to_the_selection_and_back() {
    use iced::keyboard::{Key, Modifiers};

    assert!(matches!(
        gkh(Key::Character("z".into()), Modifiers::empty()),
        Some(Message::View(ViewMsg::ZoomToSelection))
    ));
    assert!(matches!(
        gkh(Key::Character("x".into()), Modifiers::empty()),
        Some(Message::View(ViewMsg::ZoomBack))
    ));
    assert!(matches!(
        gkh(Key::Character("z".into()), command_modifier()),
        Some(Message::Project(ProjectMsg::Undo))
    ));
    assert!(matches!(
        gkh(Key::Character("x".into()), command_modifier()),
        Some(Message::Arrangement(ArrangementMsg::CutSelectedClips))
    ));
    assert!(gkh(Key::Character("Z".into()), Modifiers::SHIFT).is_none());
}

#[test]
fn held_z_and_x_zoom_once_each() {
    let mut state = EdgeShortcutState::default();
    let started = std::time::Instant::now();

    for (key_id, message) in [
        ("Character(\"z\")", ViewMsg::ZoomToSelection),
        ("Character(\"x\")", ViewMsg::ZoomBack),
    ] {
        let message = Message::View(message);
        assert!(state.should_dispatch(key_id, &message, started));
        assert!(!state.should_dispatch(
            key_id,
            &message,
            started + std::time::Duration::from_millis(500),
        ));
    }
}

#[test]
fn held_right_replays_the_selected_sample_once() {
    let mut state = EdgeShortcutState::default();
    let started = std::time::Instant::now();
    let replay = Message::ReplaySelectedBrowserSample;

    assert!(state.should_dispatch("Named(ArrowRight)", &replay, started));
    assert!(!state.should_dispatch(
        "Named(ArrowRight)",
        &replay,
        started + std::time::Duration::from_millis(500),
    ));
}
