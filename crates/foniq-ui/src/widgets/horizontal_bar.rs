//! What the horizontal scrollbars drawn on a canvas share: the height of
//! their strip, the thumb inside it, and how it is painted. The bars of
//! lists are the quiet scroll's own.

use iced::widget::canvas;
use iced::{Point, Size};

use crate::theme;

/// Height of the strip a canvas scrollbar sits in.
pub(crate) const BAR_HEIGHT: f32 = 15.0;
/// Height of the thumb inside the strip.
const THUMB_HEIGHT: f32 = 7.0;
/// The thumb is never narrower than this, so it can be taken.
const THUMB_MIN_WIDTH: f32 = 24.0;

/// The thumb's span in pixels along a bar `width` wide, from the fractions
/// `start` and `end` of it: at least [`THUMB_MIN_WIDTH`], kept inside.
pub(crate) fn thumb_span(start: f32, end: f32, width: f32) -> (f32, f32) {
    let left = (start * width).clamp(0.0, width);
    let right = (end * width).clamp(left, width);
    let wide = (right - left).max(THUMB_MIN_WIDTH.min(width));
    let left = left.min(width - wide).max(0.0);
    (left, left + wide)
}

/// Paints the strip at `top` and its thumb between the fractions `start` and
/// `end`; `held` while the pointer has it.
pub(crate) fn paint(
    frame: &mut canvas::Frame,
    top: f32,
    width: f32,
    (start, end): (f32, f32),
    held: bool,
) {
    frame.fill_rectangle(
        Point::new(0.0, top),
        Size::new(width, BAR_HEIGHT),
        theme::with_alpha(theme::bg_surface(), 0.9),
    );
    let (left, right) = thumb_span(start, end, width);
    let bar = canvas::Path::rounded_rectangle(
        Point::new(left, top + (BAR_HEIGHT - THUMB_HEIGHT) / 2.0),
        Size::new(right - left, THUMB_HEIGHT),
        (THUMB_HEIGHT / 2.0).into(),
    );
    frame.fill(
        &bar,
        theme::with_alpha(
            if held {
                theme::accent()
            } else {
                theme::text_dim()
            },
            if held { 0.9 } else { 0.55 },
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumb_keeps_a_width_that_can_be_taken_and_stays_inside_the_bar() {
        let (left, right) = thumb_span(0.5, 0.501, 600.0);
        assert!(right - left >= THUMB_MIN_WIDTH);
        let (left, _) = thumb_span(0.0, 0.001, 600.0);
        assert_eq!(left, 0.0);
        let (_, right) = thumb_span(0.999, 1.0, 600.0);
        assert!(right <= 600.0 + 1e-3);
        let (left, right) = thumb_span(0.0, 1.0, 10.0);
        assert!(left >= 0.0 && right <= 10.0 + 1e-3);
    }

    /// Every bar is as thick as the vertical ones, and the strip of a canvas
    /// bar holds its thumb with room for the pointer.
    const _: () = {
        assert!(THUMB_HEIGHT == crate::widgets::quiet_scroll::THICKNESS);
        assert!(THUMB_HEIGHT == crate::widgets::quiet_scroll::HORIZONTAL_THICKNESS);
        assert!(BAR_HEIGHT > THUMB_HEIGHT);
    };
}
