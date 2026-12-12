//! A note clip opens with its notes in view, as in Live.

use crate::widgets::piano_roll::VelocityLaneWidget;
use crate::widgets::piano_roll::{default_scroll_y, framing_scroll_y};

use super::App;

/// What the clip panel stacks around the piano roll and its velocity lane:
/// the tabs, the clip's row, the toolbar and the paddings.
const PANEL_CHROME: f32 = 125.0;
/// The least height the piano roll is framed for: its ruler and a few keys.
const LEAST_HEIGHT: f32 = 78.0;
/// The strip above the lane that its height is dragged by.
pub(super) const HANDLE_H: f32 = 4.0;
/// The pitches of a Drum Rack's first bank.
const FIRST_BANK: (u8, u8) = (36, 51);

impl App {
    /// Whether the clip panel has room for the velocity lane under a piano
    /// roll still showing a few keys. The notes come first.
    pub(super) fn velocity_lane_shown(&self) -> bool {
        self.effective_detail_height() - PANEL_CHROME - VelocityLaneWidget::MIN_HEIGHT - HANDLE_H
            >= LEAST_HEIGHT
    }

    /// The height the lane under the notes has: the one dragged to, kept to
    /// what leaves the piano roll a few keys.
    pub(super) fn velocity_lane_height(&self) -> f32 {
        let room = self.effective_detail_height() - PANEL_CHROME - HANDLE_H - LEAST_HEIGHT;
        crate::state::PianoRollState::clamped_lane_height(self.state.piano_roll.lane_height)
            .min(room.max(VelocityLaneWidget::MIN_HEIGHT))
    }

    /// The height the piano roll has in the clip panel, ruler included.
    pub(super) fn piano_roll_canvas_height(&self) -> f32 {
        let lane = if self.velocity_lane_shown() {
            self.velocity_lane_height() + HANDLE_H
        } else {
            0.0
        };
        (self.effective_detail_height() - PANEL_CHROME - lane).max(LEAST_HEIGHT)
    }

    /// Scrolls the piano roll to the notes of a clip it has just opened. An
    /// empty clip shows the first pads of a Drum Rack, or the middle of the
    /// keyboard.
    pub(super) fn frame_opened_note_clip(&mut self) {
        let open = self.visible_piano_roll_clip();
        let id = open.map(|(_, clip_id)| clip_id);
        if id == self.state.piano_roll.framed_clip {
            return;
        }
        self.state.piano_roll.framed_clip = id;
        let Some((track_id, clip_id)) = open else {
            return;
        };
        let pitches = self
            .state
            .active_timeline_content(track_id)
            .and_then(|content| content.note_clips.iter().find(|clip| clip.id == clip_id))
            .and_then(|clip| {
                let low = clip.notes.iter().map(|note| note.pitch).min()?;
                let high = clip.notes.iter().map(|note| note.pitch).max()?;
                Some((low, high))
            });
        let drum_rack = self
            .state
            .find_track(track_id)
            .is_some_and(crate::domains::sampler::is_native_drum_rack);
        let height = self.piano_roll_canvas_height();
        self.state.piano_roll.scroll_y = match pitches.or(drum_rack.then_some(FIRST_BANK)) {
            Some((low, high)) => framing_scroll_y(low, high, height),
            None => default_scroll_y(height),
        };
    }
}
