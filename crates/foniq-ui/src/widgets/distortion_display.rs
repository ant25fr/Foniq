//! The Distortion's picture: its curve on the left, its two cuts on the
//! right, each with a point to drag. On the curve, up is more Drive and
//! sideways is Bias; on the cuts, sideways is Tight and Tone.

use foniq_core::id::{EffectId, TrackId};
use foniq_dsp::distortion::{param, transfer, DISTORTION_PARAMS};
use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

use crate::message::Message;
use crate::theme as th;

pub struct DistortionPicture {
    /// The effect the points set.
    pub edit: Option<(TrackId, EffectId)>,
    pub kind: usize,
    pub drive: f32,
    pub tone: f32,
    pub tight: f32,
    pub bias: f32,
}

/// What a press took hold of.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Held {
    #[default]
    Nothing,
    Curve,
    Tight,
    Tone,
}

const MARGIN: f32 = 8.0;
const GAP: f32 = 10.0;
const LOW_HZ: f32 = 20.0;
const HIGH_HZ: f32 = 20_000.0;

/// Each type's colour: amber, red, violet, teal, green.
fn colour(kind: usize) -> Color {
    let [r, g, b] = [
        [0.98, 0.68, 0.22],
        [0.97, 0.32, 0.30],
        [0.76, 0.40, 0.95],
        [0.20, 0.82, 0.82],
        [0.48, 0.85, 0.35],
    ][kind.min(4)];
    Color::from_rgb(r, g, b)
}

fn panels(size: Size) -> [Rectangle; 2] {
    let height = (size.height - 2.0 * MARGIN).max(1.0);
    let width = (size.width - 2.0 * MARGIN - GAP).max(2.0);
    let left = (width * 0.45).max(1.0);
    [
        Rectangle::new(Point::new(MARGIN, MARGIN), Size::new(left, height)),
        Rectangle::new(
            Point::new(MARGIN + left + GAP, MARGIN),
            Size::new((width - left).max(1.0), height),
        ),
    ]
}

fn x_of(panel: Rectangle, hz: f32) -> f32 {
    panel.x + panel.width * (hz / LOW_HZ).ln() / (HIGH_HZ / LOW_HZ).ln()
}

fn hz_at(panel: Rectangle, x: f32) -> f32 {
    let along = ((x - panel.x) / panel.width).clamp(0.0, 1.0);
    LOW_HZ * (HIGH_HZ / LOW_HZ).powf(along)
}

/// The level of the two cuts at `hz`, 0 to 1.
fn response(hz: f32, tight: f32, tone: f32) -> f32 {
    let low = (hz / tight).powi(2) / (1.0 + (hz / tight).powi(2));
    let high = 1.0 / (1.0 + (hz / tone).powi(2));
    low * high
}

impl DistortionPicture {
    /// Where the curve's point sits: Bias across, Drive up.
    fn curve_point(&self, panel: Rectangle) -> Point {
        let drive = &DISTORTION_PARAMS[param::DRIVE];
        Point::new(
            panel.x + panel.width * (self.bias.clamp(-1.0, 1.0) + 1.0) / 2.0,
            panel.y + panel.height * (1.0 - (self.drive / drive.max).clamp(0.0, 1.0)),
        )
    }

    fn cut_point(&self, panel: Rectangle, hz: f32) -> Point {
        Point::new(
            x_of(panel, hz),
            panel.y + panel.height * (1.0 - 0.9 * response(hz, self.tight, self.tone)),
        )
    }

    /// What a press at `at` takes: a point of the cuts by the nearer one.
    fn hold(&self, size: Size, at: Point) -> Held {
        let [curve, cuts] = panels(size);
        if curve.contains(at) {
            Held::Curve
        } else if cuts.contains(at) {
            let near = |hz| (x_of(cuts, hz) - at.x).abs();
            if near(self.tight) <= near(self.tone) {
                Held::Tight
            } else {
                Held::Tone
            }
        } else {
            Held::Nothing
        }
    }

    /// The parameters `held` sets when dragged to `at`.
    fn dragged(&self, held: Held, size: Size, at: Point) -> Vec<(usize, f32)> {
        let [curve, cuts] = panels(size);
        let within = |index: usize, value: f32| {
            let descriptor = &DISTORTION_PARAMS[index];
            (index, value.clamp(descriptor.min, descriptor.max))
        };
        match held {
            Held::Nothing => Vec::new(),
            Held::Curve => vec![
                within(param::BIAS, (at.x - curve.x) / curve.width * 2.0 - 1.0),
                within(
                    param::DRIVE,
                    (1.0 - (at.y - curve.y) / curve.height) * DISTORTION_PARAMS[param::DRIVE].max,
                ),
            ],
            Held::Tight => vec![within(param::TIGHT, hz_at(cuts, at.x))],
            Held::Tone => vec![within(param::TONE, hz_at(cuts, at.x))],
        }
    }
}

impl canvas::Program<Message> for DistortionPicture {
    type State = Held;

    fn update(
        &self,
        held: &mut Held,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        use canvas::event::Status;
        let Some((track_id, effect_id)) = self.edit else {
            return (Status::Ignored, None);
        };
        // One message a move: the two of the curve's point take turns.
        let send = |held: Held, horizontal: bool| {
            let at = cursor.position_from(bounds.position())?;
            let changes = self.dragged(held, bounds.size(), at);
            let pick = changes.get(usize::from(!horizontal)).or(changes.first())?;
            Some(Message::set_effect_param(
                track_id, effect_id, pick.0, pick.1,
            ))
        };
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(at) = cursor.position_in(bounds) else {
                    return (Status::Ignored, None);
                };
                *held = self.hold(bounds.size(), at);
                (Status::Captured, send(*held, false))
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) if *held != Held::Nothing => {
                let at = cursor.position_from(bounds.position());
                // The axis that has moved furthest from its knob goes first.
                let horizontal = at.is_some_and(|at| {
                    let point = self.curve_point(panels(bounds.size())[0]);
                    (at.x - point.x).abs() > (at.y - point.y).abs()
                });
                (Status::Captured, send(*held, horizontal))
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if *held != Held::Nothing =>
            {
                *held = Held::Nothing;
                (Status::Captured, None)
            }
            _ => (Status::Ignored, None),
        }
    }

    fn mouse_interaction(
        &self,
        held: &Held,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if *held != Held::Nothing {
            mouse::Interaction::Grabbing
        } else if self.edit.is_some() && cursor.is_over(bounds) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        _: &Held,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let [curve, cuts] = panels(bounds.size());
        let accent = colour(self.kind);
        for panel in [curve, cuts] {
            frame.fill_rectangle(panel.position(), panel.size(), th::bg_dark());
        }
        let middle = curve.y + curve.height / 2.0;
        let dim = th::with_alpha(th::text_dim(), 0.25);
        frame.fill_rectangle(
            Point::new(curve.x, middle),
            Size::new(curve.width, 1.0),
            dim,
        );
        frame.fill_rectangle(
            Point::new(curve.center_x(), curve.y),
            Size::new(1.0, curve.height),
            dim,
        );
        let columns = (curve.width as usize).clamp(2, 400);
        let point = |i: usize| {
            let input = i as f32 / (columns - 1) as f32 * 2.0 - 1.0;
            let out = transfer(self.kind, self.drive, self.bias, input).clamp(-1.0, 1.0);
            Point::new(
                curve.x + curve.width * (input + 1.0) / 2.0,
                middle - out * curve.height * 0.45,
            )
        };
        // Filled down to the axis in bands, hotter the further from it.
        let band = curve.width / columns as f32 + 0.5;
        for i in 0..columns {
            let at = point(i);
            let heat = ((at.y - middle).abs() / (curve.height * 0.45)).clamp(0.0, 1.0);
            frame.fill_rectangle(
                Point::new(at.x, at.y.min(middle)),
                Size::new(
                    band.min(curve.x + curve.width - at.x),
                    (at.y - middle).abs(),
                ),
                th::with_alpha(accent, 0.08 + 0.30 * heat),
            );
        }
        let line = canvas::Path::new(|path| {
            path.move_to(point(0));
            (1..columns).for_each(|i| path.line_to(point(i)));
        });
        frame.stroke(
            &line,
            canvas::Stroke::default().with_color(accent).with_width(2.0),
        );
        let columns = (cuts.width as usize).clamp(2, 400);
        for i in 0..columns {
            let x = cuts.x + cuts.width * i as f32 / columns as f32;
            let level = response(hz_at(cuts, x), self.tight, self.tone);
            let height = cuts.height * 0.9 * level;
            // Warm on the left, cool on the right, as the pitch climbs.
            let along = i as f32 / columns as f32;
            let tint = Color::from_rgb(
                accent.r * (1.0 - along) + 0.30 * along,
                accent.g * (1.0 - along) + 0.55 * along,
                accent.b * (1.0 - along) + 0.98 * along,
            );
            frame.fill_rectangle(
                Point::new(x, cuts.y + cuts.height - height),
                Size::new(cuts.width / columns as f32 + 0.3, height),
                th::with_alpha(tint, 0.35),
            );
            frame.fill_rectangle(
                Point::new(x, cuts.y + cuts.height - height),
                Size::new(cuts.width / columns as f32 + 0.3, 2.0),
                tint,
            );
        }
        for at in [
            self.curve_point(curve),
            self.cut_point(cuts, self.tight),
            self.cut_point(cuts, self.tone),
        ] {
            frame.fill(&canvas::Path::circle(at, 6.0), accent);
            frame.fill(&canvas::Path::circle(at, 2.5), Color::WHITE);
        }
        for (text, x) in [("Curve", curve.x + 6.0), ("Tight / Tone", cuts.x + 6.0)] {
            frame.fill_text(canvas::Text {
                content: text.into(),
                position: Point::new(x, curve.y + 4.0),
                color: th::text_dim(),
                size: iced::Pixels(10.0),
                ..Default::default()
            });
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture() -> DistortionPicture {
        DistortionPicture {
            edit: None,
            kind: 1,
            drive: 24.0,
            tone: 6_000.0,
            tight: 80.0,
            bias: 0.0,
        }
    }

    #[test]
    fn each_point_takes_hold_and_drags_its_own_settings() {
        let size = Size::new(700.0, 200.0);
        let picture = picture();
        let [curve, cuts] = panels(size);
        assert_eq!(picture.hold(size, picture.curve_point(curve)), Held::Curve);
        for (held, hz) in [(Held::Tight, 80.0), (Held::Tone, 6_000.0)] {
            let at = picture.cut_point(cuts, hz);
            assert_eq!(picture.hold(size, at), held);
            let set = picture.dragged(held, size, at);
            assert!((set[0].1 / hz - 1.0).abs() < 0.01, "{set:?}");
        }
        let top = picture.dragged(Held::Curve, size, Point::new(-50.0, -50.0));
        assert_eq!(top, vec![(param::BIAS, -1.0), (param::DRIVE, 48.0)]);
    }
}
