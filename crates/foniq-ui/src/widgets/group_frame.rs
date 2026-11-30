//! The coloured bands that run down the Arrange headers of a group and its
//! tracks, so a group visibly holds them, as Bitwig draws it.

use iced::widget::{column, container, row, stack, vertical_space, Space};
use iced::{Color, Element, Length, Theme};

use crate::message::Message;

/// Width of one group's band, and so how far its members are set in.
pub const GROUP_BAND_WIDTH: f32 = 8.0;
/// Bare space at the right of each band.
const BAND_GAP: f32 = 1.0;
/// Height of the line that closes a group under its last row.
const CLOSING_HEIGHT: f32 = 2.0;

/// The groups around one row of the Arrange header column.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GroupFrame {
    /// Their colours, the outermost first.
    pub bands: Vec<Color>,
    /// How many of them, the innermost first, end with this row.
    pub closing: usize,
}

impl GroupFrame {
    /// The room the bands take from the header they stand beside.
    pub fn indent(&self) -> f32 {
        self.bands.len() as f32 * GROUP_BAND_WIDTH
    }

    /// The same bands on a row with others of its track still to come.
    pub fn open(&self) -> Self {
        Self {
            bands: self.bands.clone(),
            closing: 0,
        }
    }

    /// Where the closing line starts, and its colour: that of the outermost
    /// group ending here.
    fn closing_line(&self) -> Option<(f32, Color)> {
        let outermost = self
            .bands
            .len()
            .checked_sub(self.closing.min(self.bands.len()))?;
        let colour = self.bands.get(outermost)?;
        Some((outermost as f32 * GROUP_BAND_WIDTH, *colour))
    }

    /// `header`, already narrowed by [`Self::indent`], with the bands to its
    /// left.
    pub fn around<'a>(&self, header: Element<'a, Message>) -> Element<'a, Message> {
        if self.bands.is_empty() {
            return header;
        }
        let bands = self
            .bands
            .iter()
            .fold(row![], |bands, &colour| {
                // A sliver of the card keeps a band apart from what follows,
                // even in the same colour.
                let band = Length::Fixed(GROUP_BAND_WIDTH - BAND_GAP);
                bands
                    .push(fill(band, Length::Fill, colour))
                    .push(Space::with_width(BAND_GAP))
            })
            .push(header)
            .height(Length::Fill);
        let Some((from, colour)) = self.closing_line() else {
            return bands.into();
        };
        let line = row![
            Space::with_width(from),
            fill(Length::Fill, Length::Fixed(CLOSING_HEIGHT), colour)
        ];
        stack![bands, column![vertical_space(), line]].into()
    }
}

fn fill<'a>(width: Length, height: Length, colour: Color) -> Element<'a, Message> {
    container(Space::new(Length::Shrink, Length::Shrink))
        .width(width)
        .height(height)
        .style(move |_theme: &Theme| container::Style {
            background: Some(colour.into()),
            ..Default::default()
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUTER: Color = Color::from_rgb(1.0, 0.0, 0.0);
    const INNER: Color = Color::from_rgb(0.0, 1.0, 0.0);

    #[test]
    fn the_closing_line_starts_at_the_outermost_group_ending_on_the_row() {
        let mut frame = GroupFrame {
            bands: vec![OUTER, INNER],
            closing: 0,
        };
        assert_eq!(frame.indent(), 16.0);
        assert_eq!(frame.closing_line(), None);
        frame.closing = 1;
        assert_eq!(frame.closing_line(), Some((GROUP_BAND_WIDTH, INNER)));
        frame.closing = 2;
        assert_eq!(frame.closing_line(), Some((0.0, OUTER)));
        assert_eq!(frame.open().closing_line(), None);
        assert_eq!(GroupFrame::default().closing_line(), None);
    }
}
