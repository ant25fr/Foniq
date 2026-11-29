//! The Analog Drums card's plot of how long each drum rings, and its eight
//! pads that play them.

use iced::alignment::{Horizontal, Vertical};
use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};
use vibez_core::id::TrackId;
use vibez_instruments::analog_drums::{param, Drum, ANALOG_DRUMS_PARAMS};

use crate::message::Message;
use crate::theme as th;

const LABEL_W: f32 = 66.0;
const TEXT_SIZE: f32 = 9.5;
/// The ends of the logarithmic time axis, in seconds.
const SHORTEST: f32 = 0.01;
const LONGEST: f32 = 6.0;
const PAD_GAP: f32 = 4.0;
/// Pads side by side below this width fold into two rows.
const ONE_ROW_W: f32 = 8.0 * 52.0;

/// A name short enough for a pad.
fn short_name(drum: Drum) -> &'static str {
    match drum {
        Drum::ClosedHat => "CH",
        Drum::OpenHat => "OH",
        Drum::LowTom => "Lo Tom",
        Drum::HighTom => "Hi Tom",
        other => other.name(),
    }
}

fn values(params: &[f32]) -> [f32; param::COUNT] {
    std::array::from_fn(|index| {
        params
            .get(index)
            .copied()
            .unwrap_or(ANALOG_DRUMS_PARAMS[index].default)
    })
}

/// Where `seconds` falls on the time axis, from 0 to 1.
fn position(seconds: f32) -> f32 {
    ((seconds / SHORTEST).ln() / (LONGEST / SHORTEST).ln()).clamp(0.0, 1.0)
}

fn text(frame: &mut canvas::Frame, content: &str, at: Point, horizontal: Horizontal, color: Color) {
    frame.fill_text(canvas::Text {
        content: content.to_string(),
        position: at,
        color,
        size: TEXT_SIZE.into(),
        horizontal_alignment: horizontal,
        vertical_alignment: Vertical::Center,
        ..canvas::Text::default()
    });
}

/// One bar per drum: the time it takes to die away.
pub struct DecayPlot<'a> {
    pub params: &'a [f32],
    pub accent: Color,
}

impl canvas::Program<Message> for DecayPlot<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), th::bg_dark());
        let params = values(self.params);
        let width = (bounds.width - LABEL_W - 8.0).max(1.0);
        let line = bounds.height / Drum::ALL.len() as f32;
        let labels = line >= TEXT_SIZE;
        for seconds in [0.1, 1.0] {
            let x = LABEL_W + position(seconds) * width;
            frame.stroke(
                &canvas::Path::line(Point::new(x, 0.0), Point::new(x, bounds.height)),
                canvas::Stroke::default()
                    .with_color(th::with_alpha(th::border(), 0.5))
                    .with_width(1.0),
            );
        }
        for (index, drum) in Drum::ALL.into_iter().enumerate() {
            let top = index as f32 * line;
            let length = position(drum.decay_seconds(&params)) * width;
            let height = (line * 0.55).max(1.0);
            frame.fill_rectangle(
                Point::new(LABEL_W, top + (line - height) / 2.0),
                Size::new(length.max(1.0), height),
                th::with_alpha(self.accent, 0.75),
            );
            if labels {
                text(
                    &mut frame,
                    drum.name(),
                    Point::new(LABEL_W - 6.0, top + line / 2.0),
                    Horizontal::Right,
                    th::text_dim(),
                );
            }
        }
        vec![frame.into_geometry()]
    }
}

/// The pads: press plays a drum, releasing lets its note go.
pub struct DrumPads {
    pub track_id: TrackId,
    pub accent: Color,
}

impl DrumPads {
    fn pad(index: usize, size: Size) -> Rectangle {
        let columns = if size.width >= ONE_ROW_W { 8 } else { 4 };
        let rows = Drum::ALL.len() / columns;
        let width = (size.width - PAD_GAP * (columns - 1) as f32) / columns as f32;
        let height = (size.height - PAD_GAP * (rows - 1) as f32) / rows as f32;
        Rectangle::new(
            Point::new(
                (index % columns) as f32 * (width + PAD_GAP),
                (index / columns) as f32 * (height + PAD_GAP),
            ),
            Size::new(width.max(0.0), height.max(0.0)),
        )
    }

    fn drum_at(point: Point, size: Size) -> Option<Drum> {
        Drum::ALL
            .into_iter()
            .enumerate()
            .find(|(index, _)| Self::pad(*index, size).contains(point))
            .map(|(_, drum)| drum)
    }
}

impl canvas::Program<Message> for DrumPads {
    /// The note held down by the mouse.
    type State = Option<u8>;

    fn update(
        &self,
        held: &mut Self::State,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(drum) = cursor
                    .position_in(bounds)
                    .and_then(|point| Self::drum_at(point, bounds.size()))
                else {
                    return (canvas::event::Status::Ignored, None);
                };
                *held = Some(drum.note());
                (
                    canvas::event::Status::Captured,
                    Some(Message::audition_note(self.track_id, drum.note(), true)),
                )
            }
            canvas::Event::Mouse(
                mouse::Event::ButtonReleased(mouse::Button::Left) | mouse::Event::CursorLeft,
            ) => match held.take() {
                Some(note) => (
                    canvas::event::Status::Captured,
                    Some(Message::release_audition_notes(self.track_id, vec![note])),
                ),
                None => (canvas::event::Status::Ignored, None),
            },
            _ => (canvas::event::Status::Ignored, None),
        }
    }

    fn draw(
        &self,
        held: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let pointer = cursor.position_in(bounds);
        for (index, drum) in Drum::ALL.into_iter().enumerate() {
            let pad = Self::pad(index, bounds.size());
            let down = *held == Some(drum.note());
            let over = pointer.is_some_and(|point| pad.contains(point));
            let fill = if down {
                self.accent
            } else {
                th::with_alpha(self.accent, if over { 0.3 } else { 0.14 })
            };
            frame.fill_rectangle(pad.position(), pad.size(), th::bg_dark());
            frame.fill_rectangle(pad.position(), pad.size(), fill);
            if pad.height >= TEXT_SIZE + 2.0 {
                text(
                    &mut frame,
                    short_name(drum),
                    pad.center(),
                    Horizontal::Center,
                    if down { th::bg_dark() } else { th::text() },
                );
            }
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pad_is_hit_at_its_centre_in_both_layouts() {
        for size in [Size::new(520.0, 40.0), Size::new(320.0, 60.0)] {
            for (index, drum) in Drum::ALL.into_iter().enumerate() {
                let pad = DrumPads::pad(index, size);
                assert!(pad.x + pad.width <= size.width + 0.01);
                assert!(pad.y + pad.height <= size.height + 0.01);
                assert_eq!(DrumPads::drum_at(pad.center(), size), Some(drum));
            }
        }
    }

    #[test]
    fn the_time_axis_grows_with_the_decay() {
        assert_eq!(position(SHORTEST), 0.0);
        assert!(position(0.1) < position(1.0));
        assert_eq!(position(60.0), 1.0);
    }
}
