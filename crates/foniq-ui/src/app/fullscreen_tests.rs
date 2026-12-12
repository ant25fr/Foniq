//! The full-screen button at the top right of the bar, and its F11 key.

use iced::{mouse, Point};

use super::view_harness::events_at;
use super::*;
use crate::domains::browser::BrowserMsg;
use crate::domains::timeline_editor::TimelineEditorAdapter;
use crate::domains::view::ViewMsg;
use crate::shortcuts::{KeyCombo, ShortcutAction};

fn click(app: &App, x: f32, y: f32) -> Vec<Message> {
    events_at(
        app,
        Point::new(x, y),
        &[
            iced::Event::Mouse(mouse::Event::CursorMoved {
                position: Point::new(x, y),
            }),
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
    )
}

fn is_toggle(message: &Message) -> bool {
    matches!(message, Message::View(ViewMsg::ToggleFullscreen))
}

#[test]
fn the_button_is_the_last_control_of_the_bar_in_one_row_and_in_two() {
    let mut app = super::test_support::app();
    for width in [1920.0, 1690.0, 1689.0, 1554.0, 1553.0, 1280.0, 960.0] {
        app.state.view.window_width = width;
        app.state.view.window_height = 900.0;
        // Scanning from the right edge, the first control met is it.
        let mut x = width - 1.0;
        let first = loop {
            // A release anywhere also ends a Browser drag, and the help
            // follows the pointer: neither is a control.
            let messages: Vec<Message> = click(&app, x, 20.0)
                .into_iter()
                .filter(|m| {
                    !matches!(
                        m,
                        Message::Browser(BrowserMsg::EndDragSample)
                            | Message::ShowHelp(_)
                            | Message::HideHelp(_)
                    )
                })
                .collect();
            if !messages.is_empty() || x < width - 120.0 {
                break messages;
            }
            x -= 2.0;
        };
        assert!(first.iter().any(is_toggle), "{width}: {first:?}");
    }
}

#[test]
fn pressing_it_asks_the_window_and_the_answer_lights_it() {
    let mut app = super::test_support::app();
    assert!(!app.state.view.fullscreen);
    let action = app.state.view.update(
        ViewMsg::ToggleFullscreen,
        app.state.arrangement.resolve_timeline().editor,
        crate::domains::view::ViewCtx::default(),
    );
    assert!(action.toggle_fullscreen);
    // The flag follows the window, not the press.
    assert!(!app.state.view.fullscreen);
    let _ = app.update(Message::View(ViewMsg::FullscreenChanged(true)));
    assert!(app.state.view.fullscreen);
    let _ = app.view();
    let _ = app.update(Message::View(ViewMsg::FullscreenChanged(false)));
    assert!(!app.state.view.fullscreen);
}

#[test]
fn f11_toggles_it() {
    assert_eq!(
        ShortcutAction::ToggleFullscreen.default_combos(),
        vec![KeyCombo::new("F11", false, false, false)]
    );
    assert!(is_toggle(&ShortcutAction::ToggleFullscreen.message()));
    // The key event names the key as the binding does.
    let combo = KeyCombo::from_event(
        &iced::keyboard::Key::Named(iced::keyboard::key::Named::F11),
        iced::keyboard::Modifiers::empty(),
        false,
    );
    assert_eq!(combo, Some(KeyCombo::new("F11", false, false, false)));
}
