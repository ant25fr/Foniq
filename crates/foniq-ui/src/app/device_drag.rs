//! Dragging a device to another place in its chain: an effect's card by its
//! header, or an Effect Rack's device by its name.

use std::time::{Duration, Instant};

use foniq_core::effect::FoldedDevice;
use foniq_core::id::{EffectId, TrackId};
use iced::widget::scrollable;

use crate::domains::devices::DevicesMsg;
use crate::domains::rack::{RackEdit, RackMsg};

use super::*;

/// How close two presses on a title come to count as a double-click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// How near an end of the chain a dragged effect makes it scroll, and by how
/// much each tick of the interface.
const CHAIN_EDGE: f32 = 48.0;
const CHAIN_STEP: f32 = 16.0;

/// The scroll of the device chain.
pub(super) fn device_chain_scroll_id() -> scrollable::Id {
    scrollable::Id::new("device-chain")
}

/// How far a chain spanning `left` to `right` scrolls with the pointer at `x`.
fn chain_scroll_step(x: f32, left: f32, right: f32) -> f32 {
    if x >= right - CHAIN_EDGE {
        CHAIN_STEP
    } else if x <= left + CHAIN_EDGE {
        -CHAIN_STEP
    } else {
        0.0
    }
}

/// A device held down, and where it would land if released now.
#[derive(Debug, Clone, Copy)]
pub(super) enum DeviceDrag {
    /// An effect of a channel's chain; `gap` counts the places between the
    /// effects, from before the first to after the last.
    Chain {
        track_id: TrackId,
        effect_id: EffectId,
        gap: Option<usize>,
    },
    /// A device of an Effect Rack's chain, which takes the place of the one
    /// under the pointer.
    Rack {
        track_id: TrackId,
        effect_id: EffectId,
        chain: usize,
        from: usize,
        to: Option<usize>,
    },
}

impl App {
    pub(super) fn grab_device(&mut self, track_id: TrackId, effect_id: EffectId) {
        self.dragged_device_card = Some(DeviceDrag::Chain {
            track_id,
            effect_id,
            gap: None,
        });
    }

    /// Whether `device`'s card is shown folded.
    pub(super) fn is_device_folded(&self, device: FoldedDevice) -> bool {
        self.state.folded_devices.contains(&device)
    }

    /// A press on a card's title: a second one soon after folds the card, or
    /// opens it, as in Live. Nothing is then held to be dragged.
    pub(super) fn press_device_title(&mut self, device: FoldedDevice, now: Instant) {
        let (last, clicks) = &mut self.device_title_clicks;
        if last.replace(device) != Some(device) {
            clicks.clear();
        }
        if clicks.press(now, iced::Point::ORIGIN, DOUBLE_CLICK, None) {
            clicks.clear();
            self.dragged_device_card = None;
            self.toggle_device_fold(device);
        }
    }

    pub(super) fn toggle_device_fold(&mut self, device: FoldedDevice) {
        if !self.state.folded_devices.remove(&device) {
            self.state.folded_devices.insert(device);
        }
        // The fold is saved with the project.
        self.mark_project_dirty();
    }

    /// The folds of the devices the project still has, in the chains' order.
    pub(super) fn folded_devices_to_save(&self) -> Vec<FoldedDevice> {
        let project = &self.state.project_tracks;
        project
            .tracks
            .iter()
            .chain(&project.buses)
            .chain(std::iter::once(&project.master))
            .flat_map(|track| {
                let instrument = track.has_instrument.then_some(None);
                let midi = (track.has_instrument && track.kind.is_midi())
                    .then(|| FoldedDevice::midi_effects(track.id))
                    .into_iter()
                    .chain(std::iter::once(FoldedDevice::modulators(track.id)));
                instrument
                    .into_iter()
                    .chain(track.effects.iter().map(|effect| Some(effect.id)))
                    .map(|effect_id| FoldedDevice {
                        track_id: track.id,
                        effect_id,
                        midi: false,
                        modulators: false,
                    })
                    .chain(midi)
            })
            .filter(|&device| self.is_device_folded(device))
            .collect()
    }

    pub(super) fn drag_device_over(&mut self, over: Option<usize>) {
        // A press the pointer moved from is no half of a double-click.
        self.device_title_clicks.1.clear();
        if let Some(DeviceDrag::Chain { gap, .. }) = &mut self.dragged_device_card {
            *gap = over;
        }
    }

    pub(super) fn grab_rack_device(
        &mut self,
        track_id: TrackId,
        effect_id: EffectId,
        chain: usize,
        device: usize,
    ) -> Task<Message> {
        self.dragged_device_card = Some(DeviceDrag::Rack {
            track_id,
            effect_id,
            chain,
            from: device,
            to: None,
        });
        self.update(Message::Rack(RackMsg {
            track_id,
            effect_id,
            edit: RackEdit::Select { chain, device },
        }))
    }

    pub(super) fn enter_rack_device(&mut self, rack: EffectId, over_chain: usize, device: usize) {
        if let Some(DeviceDrag::Rack {
            effect_id,
            chain,
            to,
            ..
        }) = &mut self.dragged_device_card
        {
            if *effect_id == rack && *chain == over_chain {
                *to = Some(device);
            }
        }
    }

    pub(super) fn leave_rack_device(&mut self, rack: EffectId, over_chain: usize, device: usize) {
        if let Some(DeviceDrag::Rack {
            effect_id,
            chain,
            to,
            ..
        }) = &mut self.dragged_device_card
        {
            // The next device may report itself before this one is left.
            if *effect_id == rack && *chain == over_chain && *to == Some(device) {
                *to = None;
            }
        }
    }

    /// Scrolls the chain under an effect dragged to one of its ends. A still
    /// pointer sends no events, so the tick asks.
    pub(super) fn scroll_dragged_chain(&self) -> Task<Message> {
        // Over a gap: a title merely pressed near an end moves nothing.
        let Some(DeviceDrag::Chain { gap: Some(_), .. }) = self.dragged_device_card else {
            return Task::none();
        };
        let span = self.workspace_span();
        let x = chain_scroll_step(self.state.view.cursor_x, span.left, span.left + span.width);
        if x == 0.0 {
            return Task::none();
        }
        scrollable::scroll_by(
            device_chain_scroll_id(),
            scrollable::AbsoluteOffset { x, y: 0.0 },
        )
    }

    /// Whether an effect of `track`'s chain is being dragged.
    pub(super) fn dragging_device_of(&self, track: TrackId) -> bool {
        matches!(
            self.dragged_device_card,
            Some(DeviceDrag::Chain { track_id, .. }) if track_id == track
        )
    }

    /// The gap in `track`'s chain where a release would move the dragged
    /// effect, and the place the effect would then have.
    pub(super) fn device_landing(&self, track: TrackId) -> Option<(usize, usize)> {
        let Some(DeviceDrag::Chain {
            track_id,
            effect_id,
            gap: Some(gap),
        }) = self.dragged_device_card
        else {
            return None;
        };
        let effects = &self.state.find_track(track_id)?.effects;
        let from = effects.iter().position(|effect| effect.id == effect_id)?;
        // The gaps on both sides of the effect leave it where it is.
        let to = if gap > from { gap - 1 } else { gap };
        (track_id == track && to != from && to < effects.len()).then_some((gap, to))
    }

    pub(super) fn drop_device(&mut self) -> Task<Message> {
        let edit = match self.dragged_device_card {
            Some(DeviceDrag::Chain {
                track_id,
                effect_id,
                ..
            }) => self.device_landing(track_id).map(|(_, to)| {
                Message::Devices(DevicesMsg::MoveEffect {
                    track_id,
                    effect_id,
                    to,
                })
            }),
            Some(DeviceDrag::Rack {
                track_id,
                effect_id,
                chain,
                from,
                to: Some(to),
            }) => (from != to).then_some(Message::Rack(RackMsg {
                track_id,
                effect_id,
                edit: RackEdit::MoveDevice { chain, from, to },
            })),
            _ => None,
        };
        self.dragged_device_card = None;
        match edit {
            Some(edit) => self.update(edit),
            None => Task::none(),
        }
    }
}

#[cfg(test)]
#[path = "device_drag_tests.rs"]
mod tests;
