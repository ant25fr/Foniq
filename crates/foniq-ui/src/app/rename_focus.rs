//! A name being edited ends as in Live: Escape gives it up, and a click
//! elsewhere keeps what was typed.

use iced::advanced::widget::operation::{Focusable, Operation, Outcome};
use iced::advanced::widget::Id;
use iced::{Rectangle, Task};

use crate::domains::browser::BrowserMsg;
use crate::domains::view::ViewMsg;
use crate::message::Message;
use crate::widgets::track_header::CHANNEL_NAME_INPUT_ID;

use super::views_clip_launcher::LAUNCHER_NAME_INPUT_ID;
use super::App;

/// Whether one of the name fields has the keyboard.
struct NameFocus {
    fields: [Id; 2],
    focused: bool,
}

impl NameFocus {
    fn new() -> Self {
        Self {
            fields: [CHANNEL_NAME_INPUT_ID, LAUNCHER_NAME_INPUT_ID]
                .map(|id| Id::from(iced::widget::text_input::Id::new(id))),
            focused: false,
        }
    }
}

impl Operation<bool> for NameFocus {
    fn focusable(&mut self, state: &mut dyn Focusable, id: Option<&Id>) {
        self.focused |= state.is_focused() && id.is_some_and(|id| self.fields.contains(id));
    }

    fn container(
        &mut self,
        _id: Option<&Id>,
        _bounds: Rectangle,
        operate_on_children: &mut dyn FnMut(&mut dyn Operation<bool>),
    ) {
        operate_on_children(self);
    }

    fn finish(&self) -> Outcome<bool> {
        Outcome::Some(self.focused)
    }
}

impl App {
    /// Asks whether the name being edited still has the keyboard, once a
    /// click has reached the widgets.
    pub(super) fn check_rename_focus(&self) -> Task<Message> {
        iced::advanced::widget::operate(NameFocus::new()).map(Message::RenameFocusChecked)
    }

    pub(super) fn on_rename_focus_checked(&mut self, focused: bool) -> Task<Message> {
        if focused || self.state.view.editing_track_name.is_none() {
            return Task::none();
        }
        self.update(Message::View(ViewMsg::FinishEditing))
    }

    /// Escape ends a rename without keeping it. A focused field takes the
    /// press, so the release is what reaches here.
    pub(super) fn cancel_rename(&mut self) -> Task<Message> {
        if self.state.browser.renaming_tag.is_some() || self.state.browser.renaming_folder.is_some()
        {
            return self.update(Message::Browser(BrowserMsg::CancelRename));
        }
        if self.state.view.editing_track_name.is_none()
            && self.state.view.editing_clip_name.is_none()
            && self.state.view.editing_take_lane.is_none()
            && self.state.view.editing_scene.is_none()
        {
            return Task::none();
        }
        self.update(Message::View(ViewMsg::CancelEditing))
    }
}

#[cfg(test)]
mod tests {
    use foniq_core::id::TrackId;
    use iced::keyboard::key::Named;
    use iced::keyboard::{Event, Key, Location, Modifiers};

    use super::*;
    use crate::state::ProjectTrack;

    fn renaming() -> (App, TrackId) {
        let mut app = super::super::test_support::app();
        let track = ProjectTrack::new(TrackId::new(), "Keys".into(), 0);
        let id = track.id;
        std::sync::Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
        let _ = app.update(Message::View(ViewMsg::StartEditingTrackName {
            track_id: id,
            name: "Keys".into(),
        }));
        let _ = app.update(Message::View(ViewMsg::EditNameText("Pads".into())));
        (app, id)
    }

    fn name(app: &App, id: TrackId) -> String {
        app.state.find_track(id).unwrap().name.clone()
    }

    #[test]
    fn releasing_escape_gives_the_new_name_up() {
        let (mut app, id) = renaming();
        let _ = app.handle_keyboard_input(
            Event::KeyReleased {
                key: Key::Named(Named::Escape),
                location: Location::Standard,
                modifiers: Modifiers::empty(),
            },
            std::time::Instant::now(),
        );
        assert_eq!(app.state.view.editing_track_name, None);
        assert_eq!(name(&app, id), "Keys");
    }

    #[test]
    fn releasing_escape_gives_up_a_browser_tag_rename() {
        let mut app = super::super::test_support::app();
        app.state.browser.renaming_tag = Some(1);
        app.state.browser.rename_text = "Drums".into();
        let _ = app.handle_keyboard_input(
            Event::KeyReleased {
                key: Key::Named(Named::Escape),
                location: Location::Standard,
                modifiers: Modifiers::empty(),
            },
            std::time::Instant::now(),
        );
        assert_eq!(app.state.browser.renaming_tag, None);
        assert!(app.state.browser.rename_text.is_empty());
    }

    #[test]
    fn a_field_that_lost_the_keyboard_keeps_what_was_typed() {
        let (mut app, id) = renaming();
        let _ = app.on_rename_focus_checked(true);
        assert_eq!(app.state.view.editing_track_name, Some(id));
        let _ = app.on_rename_focus_checked(false);
        assert_eq!(app.state.view.editing_track_name, None);
        assert_eq!(name(&app, id), "Pads");
    }
}
