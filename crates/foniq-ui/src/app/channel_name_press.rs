//! A press on a channel's name selects the channel, as anywhere on its
//! header; a second one in quick succession renames it.

use std::time::{Duration, Instant};

use foniq_core::id::TrackId;
use iced::Task;

use crate::domains::view::ViewMsg;
use crate::message::Message;

use super::App;

/// The longest pause between the two presses of a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

impl App {
    pub(super) fn on_channel_name_pressed(
        &mut self,
        track_id: TrackId,
        now: Instant,
    ) -> Task<Message> {
        let held = self.state.view.held_modifiers;
        let again = self.state.view.name_press.take().is_some_and(|(id, at)| {
            id == track_id && now.saturating_duration_since(at) < DOUBLE_CLICK
        });
        // With a modifier held the presses build a selection.
        if again && held.is_empty() {
            let name = self
                .state
                .project_tracks
                .sender(track_id)
                .map(|channel| channel.name.clone());
            return match name {
                Some(name) => self.update(Message::View(ViewMsg::StartEditingTrackName {
                    track_id,
                    name,
                })),
                None => Task::none(),
            };
        }
        self.state.view.name_press = Some((track_id, now));
        // The name drags its header too, as the rest of it does.
        self.press_header(track_id)
    }
}
