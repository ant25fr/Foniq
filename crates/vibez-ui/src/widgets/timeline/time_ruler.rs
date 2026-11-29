//! The minutes and seconds scale along the bottom of the Arrange lanes.

use iced::widget::canvas;
use iced::{mouse, Point, Rectangle, Renderer, Size, Theme};
use vibez_core::automation::AutomationLane;
use vibez_core::tempo;

use super::ruler_draw::draw_label;
use crate::message::Message;
use crate::theme;
use crate::time_format::minutes_seconds;
use crate::timeline_geometry::TimelineGeometry;

pub const TIME_RULER_HEIGHT: f32 = 20.0;

/// Second steps a label may take, smallest first.
const SECOND_STEPS: [f64; 10] = [1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0];
/// Labels any closer collide at the label size.
const MIN_LABEL_GAP_PX: f64 = 64.0;
const TICK_HEIGHT: f32 = 6.0;

/// Canvas widget that labels the Arrange timeline in minutes and seconds.
pub struct TimeRulerWidget {
    pub bpm: f64,
    /// The tempo automation, which moves where each second falls.
    pub tempo: Option<AutomationLane>,
    pub zoom_level: f32,
    pub scroll_offset_beats: f64,
}

impl canvas::Program<Message> for TimeRulerWidget {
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
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), theme::ruler_bg());
        frame.fill_rectangle(Point::ORIGIN, Size::new(bounds.width, 1.0), theme::groove());
        let geometry = TimelineGeometry::from_zoom(self.zoom_level, self.scroll_offset_beats);
        for (x, label) in time_marks(geometry, bounds.width, self.bpm, self.tempo.as_slice()) {
            frame.fill_rectangle(
                Point::new(x, 0.0),
                Size::new(1.0, TICK_HEIGHT),
                theme::ruler_tick(),
            );
            draw_label(&mut frame, x, 0.0, label, false);
        }
        vec![frame.into_geometry()]
    }
}

/// Labels across `width` pixels as whole-pixel x and "m:ss" text, through
/// the tempo lane in `lanes` when there is one.
fn time_marks(
    geometry: TimelineGeometry,
    width: f32,
    bpm: f64,
    lanes: &[AutomationLane],
) -> Vec<(f32, String)> {
    if bpm <= 0.0 {
        return Vec::new();
    }
    let start = geometry.x_to_beat(0.0).max(0.0);
    let end = geometry.x_to_beat(width).max(start);
    let from = tempo::seconds_at(lanes, start, bpm);
    let to = tempo::seconds_at(lanes, end, bpm);
    // The step follows the average spacing across the view.
    let pixels_per_second = if to > from {
        (end - start) * f64::from(geometry.pixels_per_beat()) / (to - from)
    } else {
        f64::from(geometry.pixels_per_beat()) * bpm / 60.0
    };
    let step = SECOND_STEPS
        .into_iter()
        .find(|step| step * pixels_per_second >= MIN_LABEL_GAP_PX)
        .unwrap_or(SECOND_STEPS[SECOND_STEPS.len() - 1]);
    let first = (from / step).ceil() as i64;
    let last = (to / step).floor() as i64;
    let mut previous = f32::NEG_INFINITY;
    (first..=last)
        .filter_map(|index| {
            let seconds = index as f64 * step;
            let x = geometry
                .beat_to_x(tempo::beat_at(lanes, seconds, bpm))
                .round();
            // Where the tempo is fast the marks crowd: leave some out.
            let crowded = !lanes.is_empty() && f64::from(x - previous) < MIN_LABEL_GAP_PX * 0.75;
            ((0.0..=width).contains(&x) && !crowded).then(|| {
                previous = x;
                (x, minutes_seconds(seconds))
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_are_labelled_at_least_sixty_four_pixels_apart() {
        // 120 BPM at 20 px per beat is 40 px per second.
        let marks = time_marks(TimelineGeometry::new(20.0, 0.0), 170.0, 120.0, &[]);

        assert_eq!(
            marks,
            vec![
                (0.0, "0:00".to_string()),
                (80.0, "0:02".to_string()),
                (160.0, "0:04".to_string())
            ]
        );
    }

    #[test]
    fn labels_read_minutes_and_seconds_on_whole_pixels_when_scrolled() {
        // 128.3 beats in at 120 BPM is just past 1:04; labels step by 2 s.
        let marks = time_marks(TimelineGeometry::new(20.0, 128.3), 100.0, 120.0, &[]);

        assert_eq!(marks, vec![(74.0, "1:06".to_string())]);
    }

    #[test]
    fn zoomed_out_labels_step_by_minutes() {
        // One pixel per second labels every two minutes.
        let marks = time_marks(TimelineGeometry::new(0.5, 0.0), 300.0, 120.0, &[]);

        assert_eq!(
            marks,
            vec![
                (0.0, "0:00".to_string()),
                (120.0, "2:00".to_string()),
                (240.0, "4:00".to_string())
            ]
        );
    }

    #[test]
    fn labels_follow_the_tempo_automation() {
        // A constant 60 BPM lane over a 120 BPM project: one beat a second.
        let mut lane = AutomationLane::new(vibez_core::automation::AutomationTarget::Tempo);
        lane.insert_point(vibez_core::automation::AutomationPoint {
            beat: 0.0,
            value: tempo::normalized_from_bpm(60.0),
            curve: 0.0,
        });
        let marks = time_marks(
            TimelineGeometry::new(20.0, 0.0),
            170.0,
            120.0,
            std::slice::from_ref(&lane),
        );

        let labels: Vec<_> = marks
            .iter()
            .map(|(x, label)| (*x, label.as_str()))
            .collect();
        assert_eq!(labels, vec![(0.0, "0:00"), (100.0, "0:05")]);
    }
}
