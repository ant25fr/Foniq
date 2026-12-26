//! The Analog Drums card's plot of how long each drum rings, and its eight
//! pads that play them.

use foniq_core::id::TrackId;
use foniq_instruments::analog_drums::{param, Drum, ANALOG_DRUMS_PARAMS};
use iced::alignment::{Horizontal, Vertical};
use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

use crate::domains::instrument_card::InstrumentCardMsg;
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

/// The drum's own colour, one swatch of the track palette each: its pad, its
/// envelope and its knobs share it.
pub fn drum_color(drum: Drum) -> Color {
    th::track_color(drum as u8)
}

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

/// One bar per drum: the time it takes to die away. Pressing or dragging
/// along a drum's row moves the end of its bar, and so its decay.
pub struct DecayPlot<'a> {
    pub track_id: TrackId,
    pub params: &'a [f32],
    /// Grey, where the card is bypassed, in place of the drums' colours.
    pub muted: Option<Color>,
}

/// The parameter that sets `drum`'s decay, and how many times longer than
/// it the drum rings.
pub fn decay_control(drum: Drum, params: &[f32; param::COUNT]) -> (usize, f32) {
    match drum {
        Drum::Kick => (param::KICK_DECAY, 1.0),
        Drum::Snare => (param::SNARE_DECAY, 1.0),
        Drum::Clap => (param::CLAP_DECAY, 1.0),
        Drum::ClosedHat => (param::HAT_DECAY, 1.0),
        Drum::OpenHat => (param::HAT_DECAY, params[param::OPEN_HAT].max(1.0)),
        Drum::LowTom | Drum::HighTom => (param::TOM_DECAY, 1.0),
        Drum::Cymbal => (param::CYMBAL_DECAY, 1.0),
    }
}

impl DecayPlot<'_> {
    fn drum_at(y: f32, height: f32) -> Option<Drum> {
        let line = height / Drum::ALL.len() as f32;
        Drum::ALL.get((y / line).floor().max(0.0) as usize).copied()
    }

    /// The parameter and value a pointer at `x` gives `drum`.
    pub fn set_at(&self, drum: Drum, x: f32, width: f32) -> (usize, f32) {
        let span = (width - LABEL_W - 8.0).max(1.0);
        let place = ((x - LABEL_W) / span).clamp(0.0, 1.0);
        let seconds = SHORTEST * (LONGEST / SHORTEST).powf(place);
        let (index, times) = decay_control(drum, &values(self.params));
        let range = &ANALOG_DRUMS_PARAMS[index];
        (index, (seconds / times).clamp(range.min, range.max))
    }
}

#[derive(Default)]
pub struct DecayDrag {
    held: Option<(Drum, crate::state::UndoGestureId)>,
}

impl canvas::Program<Message> for DecayPlot<'_> {
    type State = DecayDrag;

    fn update(
        &self,
        state: &mut Self::State,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        let at = cursor.position_in(bounds);
        let drum_and_gesture = match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(drum) = at.and_then(|at| Self::drum_at(at.y, bounds.height)) else {
                    return (canvas::event::Status::Ignored, None);
                };
                let gesture = crate::state::UndoGestureId::new();
                state.held = Some((drum, gesture));
                (drum, gesture)
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => match state.held {
                Some(held) => held,
                None => return (canvas::event::Status::Ignored, None),
            },
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.held.take().is_some() =>
            {
                return (canvas::event::Status::Captured, None);
            }
            _ => return (canvas::event::Status::Ignored, None),
        };
        let (drum, gesture) = drum_and_gesture;
        let Some(x) = cursor.position().map(|at| at.x - bounds.x) else {
            return (canvas::event::Status::Ignored, None);
        };
        let (index, value) = self.set_at(drum, x, bounds.width);
        (
            canvas::event::Status::Captured,
            Some(
                Message::set_instrument_param(self.track_id, index, value).in_undo_gesture(gesture),
            ),
        )
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.held.is_some() || cursor.is_over(bounds) {
            mouse::Interaction::ResizingHorizontally
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        state: &DecayDrag,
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
            let held = state.held.is_some_and(|(held, _)| held == drum);
            let color = self.muted.unwrap_or_else(|| drum_color(drum));
            frame.fill_rectangle(
                Point::new(LABEL_W, top + (line - height) / 2.0),
                Size::new(length.max(1.0), height),
                th::with_alpha(color, if held { 1.0 } else { 0.75 }),
            );
            // The end of the bar is the point to move.
            frame.fill(
                &canvas::Path::circle(
                    Point::new(LABEL_W + length.max(1.0), top + line / 2.0),
                    (height / 2.0 + 1.0).min(4.0),
                ),
                color,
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
/// The card's tab that holds `drum`'s controls.
pub fn section_of(drum: Drum) -> usize {
    match drum {
        Drum::Kick => 0,
        Drum::Snare => 1,
        Drum::Clap => 2,
        Drum::ClosedHat | Drum::OpenHat => 3,
        Drum::LowTom | Drum::HighTom => 4,
        Drum::Cymbal => 5,
    }
}

pub struct DrumPads {
    pub track_id: TrackId,
    pub muted: Option<Color>,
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
                    // Playing a pad also shows its controls.
                    Some(Message::Batch(vec![
                        Message::InstrumentCard(InstrumentCardMsg::ShowDrum(
                            self.track_id,
                            drum as usize,
                        )),
                        Message::audition_note(self.track_id, drum.note(), true),
                    ])),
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
            let color = self.muted.unwrap_or_else(|| drum_color(drum));
            let fill = if down {
                color
            } else {
                th::with_alpha(color, if over { 0.42 } else { 0.24 })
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
