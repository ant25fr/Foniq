//! The sign of the transport's Follow button: an arrow crossing a playhead.

use iced::widget::canvas::{self, Frame, LineCap, LineJoin, Path, Stroke};
use iced::{mouse, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::message::Message;
use crate::theme as th;

/// Width and height of the drawing, centred in the button.
const SIGN_W: f32 = 18.0;
const SIGN_H: f32 = 14.0;
const STROKE: f32 = 1.5;

/// The points of the sign, in a box of `SIGN_W` by `SIGN_H` with its top left
/// at the origin: the playhead's stem and flag, then the arrow's shaft and
/// head crossing the stem.
pub(crate) struct SignShape {
    pub stem: [Point; 2],
    pub flag: [Point; 3],
    pub shaft: [Point; 2],
    pub head: [Point; 3],
}

pub(crate) fn sign_shape() -> SignShape {
    let stem_x = SIGN_W * 0.5;
    let shaft_y = SIGN_H * 0.62;
    let tip_x = SIGN_W - 0.75;
    SignShape {
        stem: [Point::new(stem_x, 3.0), Point::new(stem_x, SIGN_H)],
        flag: [
            Point::new(stem_x - 3.0, 0.0),
            Point::new(stem_x + 3.0, 0.0),
            Point::new(stem_x, 3.5),
        ],
        shaft: [Point::new(0.75, shaft_y), Point::new(tip_x, shaft_y)],
        head: [
            Point::new(tip_x - 3.5, shaft_y - 3.0),
            Point::new(tip_x, shaft_y),
            Point::new(tip_x - 3.5, shaft_y + 3.0),
        ],
    }
}

struct FollowSign {
    lit: Option<Color>,
}

impl canvas::Program<Message> for FollowSign {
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
        let shape = sign_shape();
        let origin = Point::new(
            ((bounds.width - SIGN_W) / 2.0).round(),
            ((bounds.height - SIGN_H) / 2.0).round(),
        );
        let at = |point: Point| Point::new(origin.x + point.x, origin.y + point.y);
        let stroke = Stroke::default()
            .with_color(ink)
            .with_width(STROKE)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);
        let line = |points: &[Point]| {
            Path::new(|path| {
                path.move_to(at(points[0]));
                for point in &points[1..] {
                    path.line_to(at(*point));
                }
            })
        };
        frame.stroke(&line(&shape.stem), stroke);
        frame.fill(
            &Path::new(|path| {
                path.move_to(at(shape.flag[0]));
                path.line_to(at(shape.flag[1]));
                path.line_to(at(shape.flag[2]));
                path.close();
            }),
            ink,
        );
        frame.stroke(&line(&shape.shaft), stroke);
        frame.stroke(&line(&shape.head), stroke);
        vec![frame.into_geometry()]
    }
}

/// The sign filling a button of `size`, so the pointer lights it anywhere on
/// it: dim when off, brighter under the pointer, in the `lit` colour when on.
pub fn follow_sign<'a>(size: Size, lit: Option<Color>) -> Element<'a, Message> {
    canvas::Canvas::new(FollowSign { lit })
        .width(Length::Fixed(size.width))
        .height(Length::Fixed(size.height))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrow_crosses_the_playhead_and_everything_stays_in_its_box() {
        let shape = sign_shape();
        let stem_x = shape.stem[0].x;
        assert!(shape.shaft[0].x < stem_x && stem_x < shape.shaft[1].x);
        assert!(
            shape.flag[0].y < shape.stem[0].y,
            "the flag sits on the stem"
        );
        for point in shape
            .stem
            .iter()
            .chain(&shape.flag)
            .chain(&shape.shaft)
            .chain(&shape.head)
        {
            assert!((0.0..=SIGN_W).contains(&point.x), "{point:?}");
            assert!((0.0..=SIGN_H).contains(&point.y), "{point:?}");
        }
    }
}
