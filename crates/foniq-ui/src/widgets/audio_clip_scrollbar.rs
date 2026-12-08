//! The audio editor's horizontal scrollbar: once zoomed in, a thin bar along
//! the bottom shows which part of the clip is in view. Its thumb is dragged
//! to scroll; a click beside it brings the thumb there.

use iced::widget::canvas;
use iced::{Point, Rectangle};

use super::audio_clip_detail::AudioClipDetailWidget;
use crate::message::Message;
use crate::timeline_geometry::TimelineViewport;

pub(super) use super::horizontal_bar::BAR_HEIGHT as SCROLLBAR_HEIGHT;
use super::horizontal_bar::{paint, thumb_span};

/// A thumb being dragged: the view it was taken at, and where the pointer
/// took it.
#[derive(Debug, Clone, Copy)]
pub(super) struct ScrollbarDrag {
    from: TimelineViewport,
    pressed_x: f32,
}

impl AudioClipDetailWidget {
    /// Whether `position` is on the strip the scrollbar sits in.
    fn on_scrollbar_strip(&self, position: Point, bounds: &Rectangle) -> bool {
        position.y >= bounds.height - SCROLLBAR_HEIGHT && position.y <= bounds.height
    }

    /// A press at `position`: the drag it starts when it lands on the bar,
    /// and the scroll it makes when it lands beside the thumb.
    pub(super) fn grab_scrollbar(
        &self,
        position: Point,
        bounds: &Rectangle,
    ) -> Option<(ScrollbarDrag, Option<Message>)> {
        if !self.on_scrollbar_strip(position, bounds) {
            return None;
        }
        let width = bounds.width.max(1.0);
        let view = self.clip_view();
        let thumb = view.scrollbar(width)?;
        let (left, right) = thumb_span(thumb.start, thumb.end, width);
        let from = view.viewport(width);
        if (left..=right).contains(&position.x) {
            return Some((
                ScrollbarDrag {
                    from,
                    pressed_x: position.x,
                },
                None,
            ));
        }
        // Beside the thumb: it comes to the pointer, and goes on from there.
        let moved = view.scrolled_by_thumb(from, position.x - (left + right) / 2.0, width);
        Some((
            ScrollbarDrag {
                from: moved,
                pressed_x: position.x,
            },
            Some(self.store_view(moved)),
        ))
    }

    /// The pointer is at `x` while a thumb is held.
    pub(super) fn drag_scrollbar(
        &self,
        drag: ScrollbarDrag,
        x: f32,
        bounds: &Rectangle,
    ) -> Message {
        let width = bounds.width.max(1.0);
        let viewport = self
            .clip_view()
            .scrolled_by_thumb(drag.from, x - drag.pressed_x, width);
        self.store_view(viewport)
    }

    /// Draws the bar along the bottom, when there is more than is in view.
    pub(super) fn draw_scrollbar(&self, frame: &mut canvas::Frame, bounds: &Rectangle, held: bool) {
        let width = bounds.width.max(1.0);
        let Some(thumb) = self.clip_view().scrollbar(width) else {
            return;
        };
        paint(
            frame,
            bounds.height - SCROLLBAR_HEIGHT,
            width,
            (thumb.start, thumb.end),
            held,
        );
    }
}
