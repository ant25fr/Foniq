//! The Arrange view's horizontal scrollbar, under the lanes: it shows which
//! part of the song is in view, its thumb is dragged to scroll, and a click
//! beside it brings the thumb there. It scrolls as the overview and the wheel
//! do, by [`ViewMsg::ScrollArrangement`].

use iced::widget::canvas;
use iced::{mouse, Rectangle, Renderer, Theme};

use crate::domains::view::ViewMsg;
use crate::message::Message;
use crate::timeline_geometry::{TimelineGeometry, TimelineViewport};
use crate::widgets::horizontal_bar::{paint, thumb_span, BAR_HEIGHT};

pub struct ArrangeScrollbar {
    /// How far the view can be scrolled: what the Arrange scrolls over.
    pub total_beats: f64,
    pub scroll_offset_beats: f64,
    pub zoom_level: f32,
}

/// What the bar stands for across a width.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Reach {
    /// Beats in view.
    visible: f64,
    /// Beats the whole bar stands for: the scroll that can be made plus what
    /// is in view.
    length: f64,
}

impl ArrangeScrollbar {
    /// `None` while all of the song is in view, or the numbers are not.
    fn reach(&self, width: f32) -> Option<Reach> {
        let visible = TimelineGeometry::from_zoom(self.zoom_level, self.scroll_offset_beats)
            .visible_beats(width);
        let scroll = TimelineViewport::new(self.zoom_level, self.scroll_offset_beats)
            .max_scroll(self.total_beats, width);
        let length = scroll + visible;
        // Written so that a number that is not one shows no bar.
        let scrolls = scroll > 1e-6 && length > 0.0 && length.is_finite() && visible.is_finite();
        scrolls.then_some(Reach { visible, length })
    }

    /// The thumb as fractions of the bar.
    fn thumb(&self, reach: Reach) -> (f32, f32) {
        let start = (self.scroll_offset_beats / reach.length).clamp(0.0, 1.0);
        let end = ((self.scroll_offset_beats + reach.visible) / reach.length).clamp(0.0, 1.0);
        (start as f32, end as f32)
    }

    /// The scroll that brings the thumb's start to `x` on a bar `width` wide.
    fn scroll_at(reach: Reach, x: f32, width: f32) -> f64 {
        f64::from(x) / f64::from(width.max(1.0)) * reach.length
    }
}

/// A thumb being dragged: the scroll it was taken at and where.
#[derive(Debug, Default)]
pub struct ArrangeScrollbarState {
    drag: Option<(f32, f64)>,
}

impl canvas::Program<Message> for ArrangeScrollbar {
    type State = ArrangeScrollbarState;

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let width = bounds.width.max(1.0);
        if let Some(reach) = self.reach(width) {
            paint(
                &mut frame,
                (bounds.height - BAR_HEIGHT).max(0.0),
                width,
                self.thumb(reach),
                state.drag.is_some(),
            );
        }
        vec![frame.into_geometry()]
    }

    fn update(
        &self,
        state: &mut Self::State,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        let width = bounds.width.max(1.0);
        let scroll_to = |target: f64| {
            Some(Message::View(ViewMsg::ScrollArrangement(
                target.max(0.0) - self.scroll_offset_beats,
            )))
        };
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let (Some(reach), Some(position)) = (self.reach(width), cursor.position_in(bounds))
                else {
                    return (canvas::event::Status::Ignored, None);
                };
                let (left, right) = {
                    let (start, end) = self.thumb(reach);
                    thumb_span(start, end, width)
                };
                if (left..=right).contains(&position.x) {
                    state.drag = Some((position.x, self.scroll_offset_beats));
                    return (canvas::event::Status::Captured, None);
                }
                // Beside the thumb: it comes to the pointer, and goes on from
                // there.
                let target = self.scroll_offset_beats
                    + Self::scroll_at(reach, position.x - (left + right) / 2.0, width);
                state.drag = Some((position.x, target.max(0.0)));
                (canvas::event::Status::Captured, scroll_to(target))
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let (Some((pressed_x, from)), Some(reach)) = (state.drag, self.reach(width)) else {
                    return (canvas::event::Status::Ignored, None);
                };
                let x = position.x - bounds.x;
                (
                    canvas::event::Status::Captured,
                    scroll_to(from + Self::scroll_at(reach, x - pressed_x, width)),
                )
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.drag.is_some() =>
            {
                state.drag = None;
                (canvas::event::Status::Captured, None)
            }
            _ => (canvas::event::Status::Ignored, None),
        }
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.is_over(bounds) && self.reach(bounds.width.max(1.0)).is_some() {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(zoom_level: f32, scroll_offset_beats: f64) -> ArrangeScrollbar {
        ArrangeScrollbar {
            total_beats: 256.0,
            scroll_offset_beats,
            zoom_level,
        }
    }

    #[test]
    fn there_is_no_bar_while_the_whole_song_is_in_view() {
        assert_eq!(bar(0.01, 0.0).reach(800.0), None);
    }

    #[test]
    fn the_thumb_follows_the_scroll_and_shrinks_with_the_zoom() {
        let near = bar(2.0, 0.0);
        let reach = near.reach(800.0).expect("a bar");
        let (start, end) = near.thumb(reach);
        assert_eq!(start, 0.0);
        assert!(end > 0.0 && end < 1.0);

        let far = bar(2.0, 100.0);
        let (later, later_end) = far.thumb(far.reach(800.0).unwrap());
        assert!(later > start && later_end > end);
        assert!(((later_end - later) - (end - start)).abs() < 1e-4);

        let zoomed = bar(8.0, 0.0);
        let (_, narrow_end) = zoomed.thumb(zoomed.reach(800.0).unwrap());
        assert!(narrow_end < end);

        let last = bar(2.0, 1e9);
        let (_, last_end) = last.thumb(last.reach(800.0).unwrap());
        assert!((last_end - 1.0).abs() < 1e-4);
    }

    #[test]
    fn a_pixel_of_the_bar_is_the_same_share_of_the_song_wherever_it_is() {
        let bar = bar(2.0, 0.0);
        let reach = bar.reach(800.0).unwrap();
        let half = ArrangeScrollbar::scroll_at(reach, 400.0, 800.0);
        assert!((half - reach.length / 2.0).abs() < 1e-9);
    }

    #[test]
    fn hostile_widths_and_totals_show_no_bar_and_do_not_panic() {
        for width in [0.0, -5.0, f32::NAN, f32::INFINITY, 1e-30] {
            let _ = bar(2.0, 3.0).reach(width);
        }
        let broken = ArrangeScrollbar {
            total_beats: f64::NAN,
            scroll_offset_beats: 0.0,
            zoom_level: 2.0,
        };
        assert_eq!(broken.reach(800.0), None);
    }

    fn press_and_move(bar: &ArrangeScrollbar, press: f32, to: f32) -> Option<f64> {
        use canvas::Program;
        let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(800.0, BAR_HEIGHT));
        let mut state = ArrangeScrollbarState::default();
        let at = |x: f32| mouse::Cursor::Available(iced::Point::new(x, 7.0));
        let _ = bar.update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            bounds,
            at(press),
        );
        let (_, message) = bar.update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::CursorMoved {
                position: iced::Point::new(to, 7.0),
            }),
            bounds,
            at(to),
        );
        match message {
            Some(Message::View(ViewMsg::ScrollArrangement(delta))) => Some(delta),
            _ => None,
        }
    }

    #[test]
    fn dragging_the_thumb_scrolls_by_the_share_of_the_song_it_moved() {
        let bar = bar(2.0, 0.0);
        let reach = bar.reach(800.0).unwrap();
        // The thumb starts at the left edge: grab it at 5 px, move 80 px.
        let delta = press_and_move(&bar, 5.0, 85.0).expect("a scroll");
        assert!((delta - reach.length / 10.0).abs() < 1e-6, "{delta}");
    }

    #[test]
    fn a_press_beside_the_thumb_brings_it_to_the_pointer() {
        let bar = bar(2.0, 0.0);
        let reach = bar.reach(800.0).unwrap();
        let (start, end) = bar.thumb(reach);
        let (left, right) = thumb_span(start, end, 800.0);
        use canvas::Program;
        let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(800.0, BAR_HEIGHT));
        let mut state = ArrangeScrollbarState::default();
        let x = 600.0;
        let (_, message) = bar.update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(iced::Point::new(x, 7.0)),
        );
        let Some(Message::View(ViewMsg::ScrollArrangement(delta))) = message else {
            panic!("a scroll was expected");
        };
        // The centre of the thumb lands under the pointer.
        let moved = (delta / reach.length * 800.0) as f32;
        assert!(((left + right) / 2.0 + moved - x).abs() < 0.5, "{moved}");
    }
}
