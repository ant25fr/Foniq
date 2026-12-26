//! The Key Match's picture: the twelve notes, those of the key tuned to lit,
//! each in its own colour. With no other track to follow, a click on a note
//! makes it the key.

use foniq_core::effect::KeyMeter;
use foniq_core::id::{EffectId, TrackId};
use foniq_dsp::key_finder::NOTE_NAMES;
use foniq_dsp::key_match::{param, SCALE_NAMES};
use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

use crate::message::Message;
use crate::theme as th;

pub struct KeyNotes {
    /// The effect a click sets the key of.
    pub edit: Option<(TrackId, EffectId)>,
    /// The key and scale set by hand.
    pub tonic: usize,
    pub scale: usize,
    pub transposes: bool,
    /// What the effect says it is tuning to.
    pub reading: Option<KeyMeter>,
    pub accent: Color,
}

/// Room above the notes for the key's name.
const TITLE_H: f32 = 34.0;
const MARGIN: f32 = 10.0;

/// The colour of pitch class `note`: round the colour wheel by fifths, so
/// keys that share notes share colours.
fn hue(note: usize) -> Color {
    const WHEEL: [[f32; 3]; 12] = [
        [0.95, 0.37, 0.37],
        [0.96, 0.53, 0.26],
        [0.95, 0.70, 0.22],
        [0.83, 0.82, 0.24],
        [0.56, 0.83, 0.32],
        [0.27, 0.82, 0.50],
        [0.21, 0.80, 0.75],
        [0.27, 0.68, 0.95],
        [0.40, 0.54, 0.97],
        [0.60, 0.45, 0.95],
        [0.80, 0.42, 0.89],
        [0.94, 0.39, 0.66],
    ];
    let [r, g, b] = WHEEL[(note * 7) % 12];
    Color::from_rgb(r, g, b)
}

/// The notes of `scale` from `tonic`.
fn lit(tonic: usize, scale: usize) -> [bool; 12] {
    let steps: &[usize] = match scale {
        0 => &[0, 2, 4, 5, 7, 9, 11],
        1 => &[0, 2, 3, 5, 7, 8, 10],
        _ => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    };
    let mut notes = [false; 12];
    for step in steps {
        notes[(tonic + step) % 12] = true;
    }
    notes
}

impl KeyNotes {
    /// The key shown: the one followed, else the one set.
    fn shown(&self) -> (usize, usize, bool) {
        match self.reading.filter(|reading| reading.confidence > 0) {
            Some(reading) => match reading.tonic_and_mode() {
                Some((tonic, minor)) => (tonic, usize::from(minor), true),
                None => (self.tonic, self.scale, false),
            },
            None => (self.tonic, self.scale, false),
        }
    }

    fn tile(size: Size, note: usize) -> Rectangle {
        let width = ((size.width - 2.0 * MARGIN) / 12.0).max(1.0);
        Rectangle::new(
            Point::new(MARGIN + note as f32 * width + 1.5, TITLE_H),
            Size::new(
                (width - 3.0).max(1.0),
                (size.height - TITLE_H - MARGIN).max(1.0),
            ),
        )
    }

    fn note_at(size: Size, at: Point) -> Option<usize> {
        (0..12).find(|&note| Self::tile(size, note).contains(at))
    }
}

impl canvas::Program<Message> for KeyNotes {
    type State = ();

    fn update(
        &self,
        _: &mut (),
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        let pressed = matches!(
            event,
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
        );
        let note = cursor
            .position_in(bounds)
            .and_then(|at| Self::note_at(bounds.size(), at));
        match (pressed, note, self.edit) {
            (true, Some(note), Some((track_id, effect_id))) => (
                canvas::event::Status::Captured,
                Some(Message::set_effect_param(
                    track_id,
                    effect_id,
                    param::KEY,
                    note as f32,
                )),
            ),
            _ => (canvas::event::Status::Ignored, None),
        }
    }

    fn mouse_interaction(
        &self,
        _: &(),
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        let over = cursor
            .position_in(bounds)
            .and_then(|at| Self::note_at(bounds.size(), at));
        if over.is_some() && self.edit.is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), th::bg_dark());
        let (tonic, scale, followed) = self.shown();
        let title = format!(
            "{} {}",
            NOTE_NAMES[tonic % 12],
            SCALE_NAMES[scale.min(SCALE_NAMES.len() - 1)]
        );
        frame.fill_text(canvas::Text {
            content: title,
            position: Point::new(MARGIN, TITLE_H / 2.0),
            color: hue(tonic),
            size: iced::Pixels(18.0),
            vertical_alignment: iced::alignment::Vertical::Center,
            ..Default::default()
        });
        let mut status = if followed {
            "from the other track".to_owned()
        } else {
            "set by hand".to_owned()
        };
        let cents = self.reading.map_or(0, |reading| reading.tuning_cents);
        if !self.transposes && cents != 0 {
            status = format!("{cents:+} ct · {status}");
        }
        frame.fill_text(canvas::Text {
            content: status,
            position: Point::new(bounds.width - MARGIN, TITLE_H / 2.0),
            color: th::text_dim(),
            size: iced::Pixels(10.0),
            horizontal_alignment: iced::alignment::Horizontal::Right,
            vertical_alignment: iced::alignment::Vertical::Center,
            ..Default::default()
        });
        for (note, on) in lit(tonic, scale).into_iter().enumerate() {
            let tile = Self::tile(bounds.size(), note);
            let shape = canvas::Path::rounded_rectangle(tile.position(), tile.size(), 5.0.into());
            let colour = hue(note);
            let alpha = match (on, note == tonic) {
                (true, true) => 1.0,
                (true, false) => 0.62,
                (false, _) => 0.08,
            };
            frame.fill(&shape, th::with_alpha(colour, alpha));
            frame.fill_text(canvas::Text {
                content: NOTE_NAMES[note].into(),
                position: Point::new(tile.center_x(), tile.y + tile.height - 10.0),
                color: if on {
                    Color::from_rgb(0.05, 0.05, 0.07)
                } else {
                    th::text_dim()
                },
                size: iced::Pixels(11.0),
                horizontal_alignment: iced::alignment::Horizontal::Center,
                vertical_alignment: iced::alignment::Vertical::Center,
                ..Default::default()
            });
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_lands_on_the_note_under_it_at_any_width() {
        for width in [380.0, 900.0] {
            let size = Size::new(width, 200.0);
            for note in 0..12 {
                let tile = KeyNotes::tile(size, note);
                assert_eq!(KeyNotes::note_at(size, tile.center()), Some(note));
            }
            assert_eq!(KeyNotes::note_at(size, Point::new(2.0, 100.0)), None);
        }
    }

    #[test]
    fn a_minor_key_lights_the_notes_of_its_relative_major() {
        assert_eq!(lit(9, 1), lit(0, 0));
    }
}
