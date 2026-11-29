//! Devices dragged from the Browser onto a channel's rack.

use vibez_core::id::TrackId;

use crate::domains::browser::BrowserMsg;
use crate::domains::rack_drop::{self, Dragged};
use crate::message::Message;
use crate::state::{BrowserTaggable, ProjectTrack};
use crate::widgets::drop_highlight::{drop_highlight, CARD_ZONE_INSET, CARD_ZONE_RADIUS};

use super::*;

use iced::widget::mouse_area;
use iced::Element;

impl App {
    /// The device in flight: what it is to a rack, and its name. `None` for
    /// a drag of anything else.
    fn dragged_device(&self) -> Option<(Dragged, String)> {
        Some(match self.state.browser.tag_drag.as_ref()? {
            BrowserTaggable::Instrument(kind) => (Dragged::Instrument, kind.name().to_string()),
            BrowserTaggable::Effect(effect) => (Dragged::Effect, effect.name().to_string()),
            BrowserTaggable::Plugin(id) => {
                let plugin = self
                    .state
                    .plugin_settings
                    .cache
                    .iter()
                    .find(|plugin| &plugin.id == id)?;
                let kind = if plugin.category.is_instrument() {
                    Dragged::Instrument
                } else {
                    Dragged::Effect
                };
                (kind, plugin.name.clone())
            }
            BrowserTaggable::Sample(_) => return None,
        })
    }

    /// `panel` as the target of the device in flight, or as it is without
    /// one.
    pub(super) fn device_drop_target<'a>(
        &'a self,
        channel: &'a ProjectTrack,
        panel: Element<'a, Message>,
    ) -> Result<Element<'a, Message>, Element<'a, Message>> {
        let Some((device, name)) = self.dragged_device() else {
            return Err(panel);
        };
        let track_id = channel.id;
        let over = self.state.browser.rack_hover == Some(track_id);
        let marked = drop_highlight(
            panel,
            over.then(|| rack_drop::zone(device, &name, channel)),
            CARD_ZONE_RADIUS,
            iced::Padding::new(CARD_ZONE_INSET),
        );
        Ok(mouse_area(marked)
            .on_move(move |_| Message::Browser(BrowserMsg::DragHoverRack(Some(track_id))))
            .on_exit(Message::Browser(BrowserMsg::DragHoverRack(None)))
            .on_release(Message::DropDeviceOnRack(track_id))
            .into())
    }

    /// Adds the device in flight to `track_id`, as a click on its Browser
    /// row does for the selected track.
    pub(super) fn drop_device_on_rack(&mut self, track_id: TrackId) -> Task<Message> {
        let item = self.state.browser.tag_drag.clone();
        let device = self.dragged_device();
        self.state.browser.cancel_media_drag();
        let (Some(item), Some((device, name))) = (item, device) else {
            return Task::none();
        };
        let Some(channel) = self.state.find_track(track_id) else {
            return Task::none();
        };
        let zone = rack_drop::zone(device, &name, channel);
        if zone.action.refuses() {
            self.state.status_text = zone.label.unwrap_or_default();
            return Task::none();
        }
        let add = match item {
            BrowserTaggable::Instrument(kind) => Message::set_track_instrument(track_id, kind),
            BrowserTaggable::Effect(effect) => Message::add_effect(track_id, effect),
            BrowserTaggable::Plugin(id) => Message::AddPluginToTrack(track_id, id),
            BrowserTaggable::Sample(_) => return Task::none(),
        };
        self.update(add)
    }
}

#[cfg(test)]
#[path = "rack_drop_tests.rs"]
mod tests;
