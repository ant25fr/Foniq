//! The FONIQ wordmark and Q, filled from their outlines.

use iced::widget::canvas::{self, fill, path::Builder, Fill, Frame, Path};
use iced::{mouse, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use super::foniq_shapes::{
    Segment, Q_SIZE, Q_THIN_RING, Q_THIN_TAIL, WORD_LETTERS, WORD_SIZE, WORD_TAIL,
};
use crate::message::Message;
use crate::theme as th;

/// Width of the wordmark in the control bar.
pub const BAR_LOGO_W: f32 = 72.0;
const BAR_LOGO_H: f32 = BAR_LOGO_W * WORD_SIZE.1 / WORD_SIZE.0;

/// `outlines` as one path, its top left at `origin`, `scale` pixels to a unit.
pub fn outline_path(outlines: &[&[Segment]], origin: Point, scale: f32) -> Path {
    let at = |x: f32, y: f32| Point::new(origin.x + x * scale, origin.y + y * scale);
    Path::new(|path: &mut Builder| {
        for outline in outlines {
            for segment in *outline {
                match *segment {
                    Segment::Move(x, y) => path.move_to(at(x, y)),
                    Segment::Line(x, y) => path.line_to(at(x, y)),
                    Segment::Curve(ax, ay, bx, by, x, y) => {
                        path.bezier_curve_to(at(ax, ay), at(bx, by), at(x, y));
                    }
                }
            }
            path.close();
        }
    })
}

/// Fill `outlines`; an outline inside another opens a hole in it.
pub fn fill_outlines(
    frame: &mut Frame,
    outlines: &[&[Segment]],
    origin: Point,
    scale: f32,
    color: Color,
) {
    frame.fill(
        &outline_path(outlines, origin, scale),
        Fill {
            style: color.into(),
            rule: fill::Rule::EvenOdd,
        },
    );
}

/// The wordmark with its top left at `origin`, `width` pixels wide.
pub fn draw_wordmark(frame: &mut Frame, origin: Point, width: f32, ink: Color, accent: Color) {
    let scale = width / WORD_SIZE.0;
    fill_outlines(frame, WORD_LETTERS, origin, scale, ink);
    fill_outlines(frame, WORD_TAIL, origin, scale, accent);
}

/// The control bar's logo: the theme's ink, the Q's tail in its accent.
struct BarLogo;

impl canvas::Program<Message> for BarLogo {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        draw_wordmark(
            &mut frame,
            Point::ORIGIN,
            bounds.width,
            th::text(),
            th::accent(),
        );
        vec![frame.into_geometry()]
    }
}

pub fn bar_logo<'a>() -> Element<'a, Message> {
    canvas::Canvas::new(BarLogo)
        .width(Length::Fixed(BAR_LOGO_W))
        .height(Length::Fixed(BAR_LOGO_H.ceil()))
        .into()
}

/// Width of the Q on a control bar button.
const Q_ICON_W: f32 = 15.0;

/// The Q as a button's sign, inked like the other transport controls: dim
/// when off, brighter under the pointer, in the `lit` colour when on.
struct QSign {
    lit: Option<Color>,
}

impl canvas::Program<Message> for QSign {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let ink = self.lit.unwrap_or(if cursor.is_over(bounds) {
            th::text()
        } else {
            th::text_dim()
        });
        let scale = Q_ICON_W / Q_SIZE.0;
        let origin = Point::new(
            (bounds.width - Q_ICON_W) / 2.0,
            (bounds.height - Q_SIZE.1 * scale) / 2.0,
        );
        for outlines in [Q_THIN_RING, Q_THIN_TAIL] {
            fill_outlines(&mut frame, outlines, origin, scale, ink);
        }
        vec![frame.into_geometry()]
    }
}

/// The Q filling a button of `size`, so the pointer lights it anywhere on it.
pub fn q_sign<'a>(size: Size, lit: Option<Color>) -> Element<'a, Message> {
    canvas::Canvas::new(QSign { lit })
        .width(Length::Fixed(size.width))
        .height(Length::Fixed(size.height))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::foniq_shapes::{Q_RING, Q_TAIL};

    /// Where a step ends; a curve's control points may lie outside the shape.
    fn end(segment: Segment) -> (f32, f32) {
        match segment {
            Segment::Move(x, y) | Segment::Line(x, y) | Segment::Curve(.., x, y) => (x, y),
        }
    }

    #[test]
    fn every_outline_starts_with_a_move_and_stays_inside_its_artwork() {
        for (outlines, size) in [
            (WORD_LETTERS, WORD_SIZE),
            (WORD_TAIL, WORD_SIZE),
            (Q_RING, Q_SIZE),
            (Q_TAIL, Q_SIZE),
            (Q_THIN_RING, Q_SIZE),
            (Q_THIN_TAIL, Q_SIZE),
        ] {
            for outline in outlines {
                assert!(matches!(outline[0], Segment::Move(..)));
                for (x, y) in outline.iter().copied().map(end) {
                    assert!((-0.5..=size.0 + 0.5).contains(&x), "x {x}");
                    assert!((-0.5..=size.1 + 0.5).contains(&y), "y {y}");
                }
            }
        }
    }
}
