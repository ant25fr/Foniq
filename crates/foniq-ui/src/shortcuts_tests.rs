//! Shortcut tests.

use super::*;

fn ctrl() -> Modifiers {
    Modifiers::CTRL
}

#[test]
fn zero_mutes_the_selected_clips_and_command_zero_still_zooms() {
    let shortcuts = Shortcuts::default();
    let zero = Key::Character("0".into());
    assert_eq!(
        shortcuts.action_for(&zero, Modifiers::empty(), false),
        Some(ShortcutAction::ToggleClipMute)
    );
    assert_eq!(
        shortcuts.action_for(&zero, ctrl(), false),
        Some(ShortcutAction::ZoomToFit)
    );
    assert!(matches!(
        ShortcutAction::ToggleClipMute.message(),
        Message::Arrangement(ArrangementMsg::ToggleSelectedClipMute)
    ));
}

#[test]
fn defaults_match_the_historic_bindings() {
    let shortcuts = Shortcuts::default();
    let key = |c: &str| Key::Character(c.into());
    assert_eq!(
        shortcuts.action_for(&key("d"), ctrl(), false),
        Some(ShortcutAction::Duplicate)
    );
    assert_eq!(
        shortcuts.action_for(&Key::Named(Named::Delete), Modifiers::empty(), false),
        Some(ShortcutAction::Delete)
    );
    assert_eq!(
        shortcuts.action_for(&Key::Named(Named::Space), Modifiers::empty(), false),
        Some(ShortcutAction::TogglePlayback)
    );
    assert_eq!(
        shortcuts.action_for(&key("z"), Modifiers::empty(), false),
        Some(ShortcutAction::ZoomToSelection)
    );
    // Ctrl+Z is undo, not zoom.
    assert_eq!(
        shortcuts.action_for(&key("z"), ctrl(), false),
        Some(ShortcutAction::Undo)
    );
    // An unrelated key triggers nothing.
    assert_eq!(shortcuts.action_for(&key("q"), ctrl(), false), None);
}

#[test]
fn a_rebound_action_stops_answering_its_default_key() {
    let mut shortcuts = Shortcuts::default();
    shortcuts.set_binding(
        ShortcutAction::Duplicate,
        vec![KeyCombo::new("p", true, false, false)],
    );
    assert_eq!(
        shortcuts.action_for(&Key::Character("p".into()), ctrl(), false),
        Some(ShortcutAction::Duplicate)
    );
    assert_eq!(
        shortcuts.action_for(&Key::Character("d".into()), ctrl(), false),
        None
    );
    assert!(shortcuts.is_custom(ShortcutAction::Duplicate));
}

#[test]
fn resetting_restores_the_default() {
    let mut shortcuts = Shortcuts::default();
    shortcuts.set_binding(
        ShortcutAction::Duplicate,
        vec![KeyCombo::new("p", true, false, false)],
    );
    shortcuts.set_binding(
        ShortcutAction::Duplicate,
        ShortcutAction::Duplicate.default_combos(),
    );
    assert!(!shortcuts.is_custom(ShortcutAction::Duplicate));
    assert_eq!(
        shortcuts.action_for(&Key::Character("d".into()), ctrl(), false),
        Some(ShortcutAction::Duplicate)
    );
}

#[test]
fn one_combo_cannot_trigger_two_actions() {
    let mut shortcuts = Shortcuts::default();
    // Bind Copy to Ctrl+D, which Duplicate owns by default.
    shortcuts.set_binding(
        ShortcutAction::Copy,
        vec![KeyCombo::new("d", true, false, false)],
    );
    assert_eq!(
        shortcuts.action_for(&Key::Character("d".into()), ctrl(), false),
        Some(ShortcutAction::Copy)
    );
}

#[test]
fn pure_modifier_presses_are_not_shortcuts() {
    assert!(KeyCombo::from_event(&Key::Named(Named::Control), ctrl(), false).is_none());
    assert!(KeyCombo::from_event(&Key::Named(Named::Shift), Modifiers::SHIFT, false).is_none());
}

#[test]
fn wheel_actions_default_to_ctrl_wheel() {
    let shortcuts = Shortcuts::default();
    assert!(ShortcutAction::OverviewZoomIn.is_wheel());
    assert!(ShortcutAction::OverviewZoomOut.is_wheel());
    assert!(!ShortcutAction::Duplicate.is_wheel());
    let zooms = |up, held| wheel_zoom(&shortcuts, held).matches(up, false);
    assert!(zooms(true, ctrl()));
    assert!(zooms(false, ctrl()));
    // Plain wheel and Shift+Ctrl+wheel are not bound by default.
    assert!(!zooms(true, Modifiers::empty()));
    assert!(!zooms(true, ctrl() | Modifiers::SHIFT));
    // Wheel combos never answer key events.
    assert_eq!(
        shortcuts.action_for(&Key::Character(WHEEL_UP.into()), ctrl(), false),
        None
    );
}

#[test]
fn wheel_binding_can_be_rebound_and_labels_pretty_print() {
    let mut shortcuts = Shortcuts::default();
    shortcuts.set_binding(
        ShortcutAction::OverviewZoomIn,
        vec![KeyCombo::new(WHEEL_UP, false, false, false)],
    );
    let zooms = |up, held| wheel_zoom(&shortcuts, held).matches(up, false);
    assert!(zooms(true, Modifiers::empty()));
    assert!(!zooms(true, ctrl()));
    assert!(shortcuts.is_custom(ShortcutAction::OverviewZoomIn));
    assert_eq!(
        KeyCombo::new(WHEEL_UP, true, false, false).label(false),
        "Ctrl+Wheel ↑"
    );
    assert_eq!(
        KeyCombo::new(WHEEL_DOWN, true, false, false).label(false),
        "Ctrl+Wheel ↓"
    );
    // A wheel combo survives a serde round-trip (ui.json overrides).
    let json = serde_json::to_string(&KeyCombo::new(WHEEL_UP, true, false, false)).unwrap();
    let back: KeyCombo = serde_json::from_str(&json).unwrap();
    assert_eq!(back, KeyCombo::new(WHEEL_UP, true, false, false));
}

#[test]
fn copy_gestures_default_to_the_command_modifier_and_either_button() {
    let gestures = CopyGestures::default();
    let press = |button, held| gestures.matching(button, held, false);
    assert_eq!(press(mouse::Button::Left, ctrl()), Some(false));
    assert_eq!(press(mouse::Button::Right, ctrl()), Some(true));
    assert_eq!(press(mouse::Button::Left, Modifiers::empty()), None);
    assert_eq!(press(mouse::Button::Left, ctrl() | Modifiers::SHIFT), None);
    assert_eq!(press(mouse::Button::Middle, ctrl()), None);
}

#[test]
fn a_rebound_copy_gesture_replaces_the_default_one() {
    let mut shortcuts = Shortcuts::default();
    let alt_left = KeyCombo::pointer(mouse::Button::Left, Modifiers::ALT, false).unwrap();
    assert_eq!(alt_left.label(false), "Alt+Left button");
    shortcuts.set_binding(ShortcutAction::CopyClipDrag, vec![alt_left]);
    let gestures = copy_gestures(&shortcuts);
    assert_eq!(
        gestures.matching(mouse::Button::Left, Modifiers::ALT, false),
        Some(false)
    );
    assert_eq!(gestures.matching(mouse::Button::Left, ctrl(), false), None);
}

#[test]
fn a_plain_or_shift_click_is_never_a_gesture() {
    for held in [Modifiers::empty(), Modifiers::SHIFT] {
        assert!(KeyCombo::pointer(mouse::Button::Left, held, false).is_none());
    }
}

#[test]
fn taking_another_actions_default_combo_leaves_that_one_unbound() {
    let mut shortcuts = Shortcuts::default();
    // Ctrl+C belongs to Copy, listed before Duplicate.
    let ctrl_c = KeyCombo::new("c", true, false, false);
    shortcuts.set_binding(ShortcutAction::Duplicate, vec![ctrl_c]);
    let key = Key::Character("c".into());
    assert_eq!(
        shortcuts.action_for(&key, ctrl(), false),
        Some(ShortcutAction::Duplicate)
    );
    assert!(shortcuts.combos_for(ShortcutAction::Copy).is_empty());

    shortcuts.set_binding(ShortcutAction::Copy, Vec::new());

    assert_eq!(
        shortcuts.action_for(&key, ctrl(), false),
        Some(ShortcutAction::Copy)
    );
    assert!(shortcuts.combos_for(ShortcutAction::Duplicate).is_empty());
}

#[test]
fn the_grid_deletes_a_cable_with_a_key_that_deletion_elsewhere_shares() {
    let mut shortcuts = Shortcuts::default();
    let delete = Key::Named(Named::Delete);
    assert!(shortcuts.matches_key(
        ShortcutAction::GridDeleteWire,
        &delete,
        Modifiers::empty(),
        false
    ));
    assert_eq!(
        shortcuts.action_for(&delete, Modifiers::empty(), false),
        Some(ShortcutAction::Delete)
    );
    // Rebinding it leaves the general Delete alone.
    shortcuts.set_binding(
        ShortcutAction::GridDeleteWire,
        vec![KeyCombo::new("w", false, false, false)],
    );
    assert!(shortcuts
        .combos_for(ShortcutAction::Delete)
        .contains(&KeyCombo::new("Delete", false, false, false)));
}
