use iced::keyboard::{key::Named, Event, Key, Location, Modifiers};

use crate::domains::transport::TransportMsg;
use crate::message::Message;

#[test]
fn releasing_escape_discards_a_signature_not_entered() {
    let mut app = super::test_support::app();
    let _ = app.update(Message::Transport(TransportMsg::SignatureChanged(
        "7/".into(),
    )));
    assert!(app.state.transport.signature_text.is_some());

    let _ = app.update(Message::KeyboardInput {
        event: Event::KeyReleased {
            key: Key::Named(Named::Escape),
            location: Location::Standard,
            modifiers: Modifiers::empty(),
        },
        occurred_at: std::time::Instant::now(),
    });

    assert_eq!(app.state.transport.signature_text, None);
}
