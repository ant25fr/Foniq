//! The track palette's swatches that tell a synth card's sections apart, the
//! same section taking the same colour on every synth.

use iced::widget::{text, Text};

use crate::theme as th;
use crate::widgets::device_controls::heading;

pub const SOURCE: u8 = 4;
pub const SECOND: u8 = 1;
pub const FILTER: u8 = 2;
pub const AMP: u8 = 3;
pub const FILTER_ENV: u8 = 5;
pub const MOTION: u8 = 6;

/// A section's heading in its colour.
pub fn titled<'a>(name: impl text::IntoFragment<'a>, hue: u8) -> Text<'a> {
    heading(name).color(th::track_color(hue))
}
