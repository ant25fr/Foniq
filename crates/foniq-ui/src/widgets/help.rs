//! The help shown at the bottom left while the pointer is over a control,
//! like the Info View of Ableton Live: what the control is and the gestures
//! it takes.

use iced::widget::mouse_area;
use iced::Element;

use crate::message::Message;

/// `control`, saying `help` in the status bar while hovered.
pub(crate) fn help<'a>(
    control: impl Into<Element<'a, Message>>,
    help: impl Into<String>,
) -> Element<'a, Message> {
    let help = help.into();
    mouse_area(control)
        .on_enter(Message::ShowHelp(help.clone()))
        .on_exit(Message::HideHelp(help))
        .into()
}

/// What a device's knob says: its name and what the pointer does with it.
pub(crate) fn knob_help(name: &str) -> String {
    format!(
        "{name} · drag up or down to set, double-click for the default, click the value to type"
    )
}

/// Takes a hover in or out into `shown`. Leaving a control only clears its
/// own help, as the next one may be entered first.
pub(crate) fn hovered(shown: &mut Option<String>, help: String, entered: bool) {
    if entered {
        *shown = Some(help);
    } else if shown.as_ref() == Some(&help) {
        *shown = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaving_one_control_keeps_the_help_of_the_next() {
        let mut shown = None;
        hovered(&mut shown, "Play".into(), true);
        hovered(&mut shown, "Stop".into(), true);
        hovered(&mut shown, "Play".into(), false);
        assert_eq!(shown.as_deref(), Some("Stop"));
        hovered(&mut shown, "Stop".into(), false);
        assert_eq!(shown, None);
    }
}
