use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Rectangle, Renderer, Theme};

use crate::theme;
use std::time::{Duration, Instant};

use crate::widgets::level_meter::{meter_segments, meter_share};

/// How long a held peak stays on the meter.
const HOLD: Duration = Duration::from_millis(1_500);

/// The highest peak lately heard, which the meter marks until a higher one
/// comes or [`HOLD`] has passed.
#[derive(Debug, Clone, Copy, Default)]
pub struct PeakHold(Option<(f32, Instant)>);

impl PeakHold {
    pub fn observe(&mut self, peak: f32, now: Instant) {
        if peak > 0.0 && self.value(now).is_none_or(|held| peak >= held) {
            self.0 = Some((peak, now));
        }
    }

    pub fn value(&self, now: Instant) -> Option<f32> {
        self.0
            .filter(|(_, at)| now.saturating_duration_since(*at) < HOLD)
            .map(|(peak, _)| peak)
    }
}

/// A meter that puts out `track_id`'s clip witness when clicked while it is
/// lit, as Live's clip indicators do; unlit, the meter takes no clicks.
pub fn clears_witness<'a>(
    meter: impl Into<iced::Element<'a, crate::message::Message>>,
    clipped: bool,
    track_id: foniq_core::id::TrackId,
) -> iced::Element<'a, crate::message::Message> {
    if !clipped {
        return meter.into();
    }
    iced::widget::mouse_area(meter)
        .on_press(crate::message::Message::ClearClipWitness(track_id))
        .interaction(iced::mouse::Interaction::Pointer)
        .into()
}

/// Horizontal stereo VU meter for track headers and the control bar's
/// output. Two bars stacked vertically (L on top, R below), growing left
/// to right in the given colour.
pub struct HorizontalVuMeterWidget {
    pub peak_l: f32,
    pub peak_r: f32,
    pub track_color: Color,
    /// The channel clipped recently: a red witness stays lit at the end.
    pub clipped: bool,
    /// The peak to mark on both bars.
    pub held: Option<f32>,
}

const WITNESS_W: f32 = 5.0;
const HELD_W: f32 = 1.5;

impl HorizontalVuMeterWidget {
    pub fn new(peak_l: f32, peak_r: f32, track_color: Color) -> Self {
        Self {
            peak_l,
            peak_r,
            track_color,
            clipped: false,
            held: None,
        }
    }

    pub fn held(mut self, peak: Option<f32>) -> Self {
        self.held = peak;
        self
    }

    pub fn clipped(mut self, clipped: bool) -> Self {
        self.clipped = clipped;
        self
    }
}

impl canvas::Program<crate::message::Message> for HorizontalVuMeterWidget {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;

        // Background
        frame.fill_rectangle(
            iced::Point::ORIGIN,
            iced::Size::new(w, h),
            theme::bg_elevated(),
        );

        let padding = 1.0;
        let bar_height = (h / 2.0 - padding * 1.5).max(2.0);
        let max_width = w - padding * 2.0;

        let track_color = self.track_color;

        let draw_bar = |frame: &mut canvas::Frame, y: f32, level: f32| {
            for (from, to, color) in meter_segments(level, track_color) {
                frame.fill_rectangle(
                    iced::Point::new(padding + from * max_width, y),
                    iced::Size::new((to - from) * max_width, bar_height),
                    color,
                );
            }
        };

        let top_y = padding;
        let bottom_y = h / 2.0 + padding * 0.5;

        draw_bar(&mut frame, top_y, self.peak_l);
        draw_bar(&mut frame, bottom_y, self.peak_r);
        if let Some(held) = self.held.filter(|&held| meter_share(held) > 0.0) {
            let x = padding + meter_share(held) * max_width - HELD_W;
            frame.fill_rectangle(
                iced::Point::new(x.max(padding), padding),
                iced::Size::new(HELD_W, h - padding * 2.0),
                if held >= 1.0 {
                    theme::meter_red()
                } else {
                    theme::text()
                },
            );
        }
        if self.clipped {
            frame.fill_rectangle(
                iced::Point::new(w - WITNESS_W, 0.0),
                iced::Size::new(WITNESS_W, h),
                theme::meter_red(),
            );
        }

        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_peak_is_held_until_a_higher_one_or_its_time() {
        let start = Instant::now();
        let mut hold = PeakHold::default();
        assert_eq!(hold.value(start), None);
        hold.observe(0.5, start);
        hold.observe(0.2, start + Duration::from_millis(100));
        assert_eq!(hold.value(start + Duration::from_millis(1_400)), Some(0.5));
        hold.observe(0.8, start + Duration::from_millis(200));
        assert_eq!(hold.value(start + Duration::from_millis(1_600)), Some(0.8));
        assert_eq!(hold.value(start + Duration::from_millis(1_700)), None);
        // A silence leaves nothing to hold.
        hold.observe(0.0, start + Duration::from_secs(5));
        assert_eq!(hold.value(start + Duration::from_secs(5)), None);
    }
}
