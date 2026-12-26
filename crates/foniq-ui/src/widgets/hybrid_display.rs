//! The Hybrid Synth's two displays, drawn as the other synths draw theirs:
//! the oscillator's cycle and the filter's response. Each takes a drag:
//! across the oscillator moves Shape, up it moves Timbre; along the filter
//! moves Cutoff, up it moves Resonance. A drag is one undo step, and the
//! values it sets show in a corner while it lasts.

use foniq_core::id::TrackId;
use foniq_instruments::hybrid::{
    filter_response, oscillator, oscillator_preview, param, swarm_ratios, table_of, HYBRID_PARAMS,
};
use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

use crate::message::Message;
use crate::spectrum::{freq_to_norm, norm_to_freq};
use crate::state::UndoGestureId;
use crate::theme as th;
use crate::widgets::wavetable_display::{draw_stack, Stack};

pub(crate) const FLOOR_DB: f32 = -48.0;
pub(crate) const DISPLAY_RATE: f32 = 48_000.0;
pub(crate) const LABEL_W: f32 = 26.0;
pub(crate) const LABEL_H: f32 = 14.0;
/// Axis labels need this much height to sit apart.
pub(crate) const LABELS_MIN_H: f32 = 80.0;

fn value(params: &[f32], index: usize) -> f32 {
    params
        .get(index)
        .copied()
        .filter(|value| value.is_finite())
        .unwrap_or(HYBRID_PARAMS[index].default)
}

pub(crate) fn grid() -> Color {
    th::with_alpha(th::border(), 0.35)
}

/// The plot's area, with room for axis labels when asked for and tall
/// enough for them.
pub(crate) fn area(size: Size, axes: bool) -> (Rectangle, bool) {
    let labels = axes && size.height >= LABELS_MIN_H;
    let left = if labels { LABEL_W } else { 4.0 };
    let bottom = if labels { LABEL_H } else { 4.0 };
    (
        Rectangle::new(
            Point::new(left, 6.0),
            Size::new(
                (size.width - left - 8.0).max(1.0),
                (size.height - bottom - 10.0).max(1.0),
            ),
        ),
        labels,
    )
}

pub(crate) fn label(
    frame: &mut canvas::Frame,
    text: String,
    at: Point,
    horizontal: iced::alignment::Horizontal,
) {
    frame.fill_text(canvas::Text {
        content: text,
        position: at,
        color: th::text_dim(),
        size: 9.0.into(),
        horizontal_alignment: horizontal,
        vertical_alignment: iced::alignment::Vertical::Center,
        ..canvas::Text::default()
    });
}

/// The top of the filter's axis: 0 dB unless a resonant peak rises above
/// it, then the next 6 dB up.
pub(crate) fn axis_top_db(peak_db: f32) -> f32 {
    if peak_db <= 0.25 {
        0.0
    } else {
        ((peak_db / 6.0).ceil() * 6.0).min(30.0)
    }
}

/// What a display shows and edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pad {
    Oscillator,
    Filter,
}

impl Pad {
    /// The parameters along and up the display.
    pub fn axes(self) -> (usize, usize) {
        match self {
            Pad::Oscillator => (param::SHAPE, param::TIMBRE),
            Pad::Filter => (param::CUTOFF, param::RESONANCE),
        }
    }

    /// Where along the display (0 to 1) a value of the along parameter
    /// sits.
    pub fn along_place(self, value: f32) -> f32 {
        match self {
            Pad::Oscillator => value.clamp(0.0, 1.0),
            Pad::Filter => freq_to_norm(value),
        }
    }

    /// The along parameter's value at a place along the display, within
    /// its range.
    pub fn along_value(self, place: f32) -> f32 {
        let place = place.clamp(0.0, 1.0);
        let (along, _) = self.axes();
        let descriptor = &HYBRID_PARAMS[along];
        match self {
            Pad::Oscillator => place,
            Pad::Filter => norm_to_freq(place),
        }
        .clamp(descriptor.min, descriptor.max)
    }

    /// The two values a drag from `start` (where it was pressed, with the
    /// values then) to `at` sets: the along value follows the pointer, the
    /// up value moves by the height travelled, so a press never jumps it.
    pub fn dragged(self, plot: Rectangle, start: (Point, f32), at: Point) -> (f32, f32) {
        let along = self.along_value((at.x - plot.x) / plot.width.max(1.0));
        let up = start.1 + (start.0.y - at.y) / plot.height.max(1.0);
        (along, up.clamp(0.0, 1.0))
    }
}

pub struct PadPlot<'a> {
    pub track_id: TrackId,
    pub params: &'a [f32],
    pub accent: Color,
    pub pad: Pad,
    /// The samples of the imported wavetable.
    pub imported: Option<&'a [f32]>,
}

#[derive(Default)]
pub struct PadState {
    /// The drag's undo step, where it was pressed and the up value then.
    drag: Option<(UndoGestureId, Point, f32)>,
}

impl PadPlot<'_> {
    fn labels(&self) -> bool {
        self.pad == Pad::Filter
    }

    fn set(&self, gesture: UndoGestureId, values: (f32, f32)) -> Message {
        let (along, up) = self.pad.axes();
        Message::Batch(vec![
            Message::set_instrument_param(self.track_id, along, values.0).in_undo_gesture(gesture),
            Message::set_instrument_param(self.track_id, up, values.1).in_undo_gesture(gesture),
        ])
    }

    fn response(&self) -> Vec<(f32, f32)> {
        // A comb's teeth crowd together up the axis: it needs more points.
        let comb = value(self.params, param::FILTER).round() as usize
            == foniq_instruments::hybrid::filter::COMB;
        let steps = if comb { 640 } else { 160 };
        (0..=steps)
            .map(|step| {
                let place = step as f32 / steps as f32;
                (
                    place,
                    filter_response(self.params, norm_to_freq(place), DISPLAY_RATE),
                )
            })
            .collect()
    }

    /// The point the drag holds: on the wave at Shape's place, or on the
    /// response at the cutoff.
    fn point(&self, plot: Rectangle, top_db: f32) -> Point {
        let (along, _) = self.pad.axes();
        let place = self.pad.along_place(value(self.params, along));
        let x = plot.x + place * plot.width;
        let y = match self.pad {
            Pad::Oscillator => {
                let sample = oscillator_preview(self.params, 2.0 * place);
                wave_y(plot, sample)
            }
            Pad::Filter => {
                let db = filter_response(self.params, norm_to_freq(place), DISPLAY_RATE);
                db_y(plot, db, top_db)
            }
        };
        Point::new(x, y)
    }

    fn draw_oscillator(&self, frame: &mut canvas::Frame, plot: Rectangle) {
        let mid = wave_y(plot, 0.0);
        frame.stroke(
            &canvas::Path::line(
                Point::new(plot.x, mid),
                Point::new(plot.x + plot.width, mid),
            ),
            canvas::Stroke::default().with_color(grid()).with_width(1.0),
        );
        let steps = (plot.width as usize).clamp(32, 400);
        if value(self.params, param::OSCILLATOR).round() as usize == oscillator::SWARM {
            // The detuned saws, faint, drifting from the centre one over the
            // two cycles: twelve times wider than they play, so the spread
            // reads at a glance.
            let shape = value(self.params, param::SHAPE);
            for ratio in swarm_ratios(shape) {
                if (ratio - 1.0).abs() < 1e-6 {
                    continue;
                }
                let ratio = 1.0 + (ratio - 1.0) * 12.0;
                let ghost: Vec<Point> = (0..=steps)
                    .map(|step| {
                        let place = step as f32 / steps as f32;
                        let phase = (2.0 * place * ratio).rem_euclid(1.0);
                        Point::new(plot.x + place * plot.width, wave_y(plot, 2.0 * phase - 1.0))
                    })
                    .collect();
                curve_width(frame, &ghost, th::with_alpha(self.accent, 0.3), 1.0);
            }
        }
        let points: Vec<Point> = (0..=steps)
            .map(|step| {
                let place = step as f32 / steps as f32;
                let sample = oscillator_preview(self.params, 2.0 * place);
                Point::new(plot.x + place * plot.width, wave_y(plot, sample))
            })
            .collect();
        let area = canvas::Path::new(|builder| {
            builder.move_to(Point::new(points[0].x, mid));
            for point in &points {
                builder.line_to(*point);
            }
            builder.line_to(Point::new(points[points.len() - 1].x, mid));
            builder.close();
        });
        frame.fill(&area, th::with_alpha(self.accent, 0.14));
        curve(frame, &points, self.accent);
    }

    fn is_wavetable(&self) -> bool {
        value(self.params, param::OSCILLATOR).round() as usize == oscillator::WAVETABLE
    }

    /// The table's frames in depth, the one Shape plays in the accent.
    fn draw_table(&self, frame: &mut canvas::Frame, plot: Rectangle) {
        let table = table_of(
            value(self.params, param::TABLE),
            value(self.params, param::TIMBRE),
            self.imported,
        );
        let look = Stack {
            accent: self.accent,
            line: 0.8,
            played: 2.0,
            fewest: 8,
        };
        let shape = value(self.params, param::SHAPE);
        draw_stack(frame, plot, table, shape, &|phase| phase, look);
    }

    fn draw_filter(&self, frame: &mut canvas::Frame, plot: Rectangle, labels: bool) -> f32 {
        let response = self.response();
        let top_db = axis_top_db(response.iter().map(|(_, db)| *db).fold(f32::MIN, f32::max));
        let mut levels = vec![0.0f32, -12.0, -24.0, -36.0, -48.0];
        if top_db > 0.0 {
            levels.insert(0, top_db);
        }
        for db in levels {
            let y = db_y(plot, db, top_db);
            frame.stroke(
                &canvas::Path::line(Point::new(plot.x, y), Point::new(plot.x + plot.width, y)),
                canvas::Stroke::default().with_color(grid()).with_width(1.0),
            );
            if labels && db as i32 % 24 == 0 {
                label(
                    frame,
                    format!("{db:.0}"),
                    Point::new(plot.x - 4.0, y),
                    iced::alignment::Horizontal::Right,
                );
            }
        }
        for hz in [100.0f32, 1_000.0, 10_000.0] {
            let x = plot.x + freq_to_norm(hz) * plot.width;
            frame.stroke(
                &canvas::Path::line(Point::new(x, plot.y), Point::new(x, plot.y + plot.height)),
                canvas::Stroke::default().with_color(grid()).with_width(1.0),
            );
            if labels {
                let text = if hz >= 1_000.0 {
                    format!("{:.0}k", hz / 1_000.0)
                } else {
                    format!("{hz:.0}")
                };
                label(
                    frame,
                    text,
                    Point::new(x, plot.y + plot.height + LABEL_H * 0.5 + 1.0),
                    iced::alignment::Horizontal::Center,
                );
            }
        }
        let points: Vec<Point> = response
            .iter()
            .map(|(place, db)| Point::new(plot.x + place * plot.width, db_y(plot, *db, top_db)))
            .collect();
        let bottom = plot.y + plot.height;
        let area = canvas::Path::new(|builder| {
            builder.move_to(Point::new(points[0].x, bottom));
            for point in &points {
                builder.line_to(*point);
            }
            builder.line_to(Point::new(points[points.len() - 1].x, bottom));
            builder.close();
        });
        frame.fill(&area, th::with_alpha(self.accent, 0.16));
        curve(frame, &points, self.accent);
        top_db
    }

    /// The values the drag sets, as the knobs would show them.
    fn readout(&self) -> String {
        match self.pad {
            Pad::Oscillator => format!(
                "Shape {:.0} %   Timbre {:.0} %",
                100.0 * value(self.params, param::SHAPE),
                100.0 * value(self.params, param::TIMBRE)
            ),
            Pad::Filter => {
                let hz = value(self.params, param::CUTOFF);
                let cutoff = if hz >= 1_000.0 {
                    format!("{:.2} kHz", hz / 1_000.0)
                } else {
                    format!("{hz:.0} Hz")
                };
                format!(
                    "{cutoff}   Res {:.0} %",
                    100.0 * value(self.params, param::RESONANCE)
                )
            }
        }
    }
}

fn wave_y(plot: Rectangle, sample: f32) -> f32 {
    plot.y + plot.height * 0.5 * (1.0 - sample.clamp(-1.1, 1.1) / 1.1 * 0.92)
}

pub(crate) fn db_y(plot: Rectangle, db: f32, top_db: f32) -> f32 {
    plot.y + plot.height * (top_db - db.clamp(FLOOR_DB, top_db)) / (top_db - FLOOR_DB)
}

pub(crate) fn curve(frame: &mut canvas::Frame, points: &[Point], color: Color) {
    curve_width(frame, points, color, 2.0);
}

pub(crate) fn curve_width(frame: &mut canvas::Frame, points: &[Point], color: Color, width: f32) {
    let path = canvas::Path::new(|builder| {
        builder.move_to(points[0]);
        for point in &points[1..] {
            builder.line_to(*point);
        }
    });
    frame.stroke(
        &path,
        canvas::Stroke::default()
            .with_color(color)
            .with_width(width)
            .with_line_join(canvas::LineJoin::Round),
    );
}

impl canvas::Program<Message> for PadPlot<'_> {
    type State = PadState;

    fn update(
        &self,
        state: &mut Self::State,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(at) = cursor.position_in(bounds) else {
                    return (canvas::event::Status::Ignored, None);
                };
                let (_, up) = self.pad.axes();
                state.drag = Some((UndoGestureId::new(), at, value(self.params, up)));
                (canvas::event::Status::Captured, None)
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (Some((gesture, start, up)), Some(at)) = (state.drag, cursor.position()) else {
                    return (canvas::event::Status::Ignored, None);
                };
                let (plot, _) = area(bounds.size(), self.labels());
                let at = Point::new(at.x - bounds.x, at.y - bounds.y);
                let values = self.pad.dragged(plot, (start, up), at);
                (
                    canvas::event::Status::Captured,
                    Some(self.set(gesture, values)),
                )
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.drag.take().is_some() =>
            {
                (canvas::event::Status::Captured, None)
            }
            _ => (canvas::event::Status::Ignored, None),
        }
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.drag.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill(
            &canvas::Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 3.0.into()),
            th::bg_dark(),
        );
        let (plot, labels) = area(bounds.size(), self.labels());
        let top_db = match self.pad {
            Pad::Oscillator if self.is_wavetable() => {
                self.draw_table(&mut frame, plot);
                0.0
            }
            Pad::Oscillator => {
                self.draw_oscillator(&mut frame, plot);
                0.0
            }
            Pad::Filter => self.draw_filter(&mut frame, plot, labels),
        };
        // The point the drag moves, and what it sets, only while it is
        // wanted: the display reads as a display otherwise.
        let active = state.drag.is_some() || cursor.is_over(bounds);
        // A table seen in depth has no point on a curve to hold.
        if !(self.pad == Pad::Oscillator && self.is_wavetable()) {
            let dot = self.point(plot, top_db);
            frame.fill(
                &canvas::Path::circle(dot, if active { 4.5 } else { 3.0 }),
                if active {
                    self.accent
                } else {
                    th::with_alpha(self.accent, 0.7)
                },
            );
        }
        if active {
            frame.fill_text(canvas::Text {
                content: self.readout(),
                position: Point::new(plot.x + plot.width - 2.0, plot.y + 6.0),
                color: th::text_dim(),
                size: 9.0.into(),
                horizontal_alignment: iced::alignment::Horizontal::Right,
                vertical_alignment: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_follows_the_pointer_along_and_moves_up_by_the_height_travelled() {
        let plot = Rectangle::new(Point::new(4.0, 6.0), Size::new(200.0, 100.0));
        for pad in [Pad::Oscillator, Pad::Filter] {
            let start = (Point::new(50.0, 50.0), 0.3);
            // A press without a move changes nothing up the display.
            let (_, up) = pad.dragged(plot, start, start.0);
            assert!((up - 0.3).abs() < 1e-6, "{pad:?}");
            // Half the height up adds half.
            let (_, up) = pad.dragged(plot, start, Point::new(50.0, 0.0));
            assert!((up - 0.8).abs() < 1e-6, "{pad:?} {up}");
            let (_, up) = pad.dragged(plot, start, Point::new(50.0, 500.0));
            assert_eq!(up, 0.0);
            // Along, the value is where the pointer is, within range.
            let (along, _) = pad.dragged(plot, start, Point::new(plot.x + plot.width, 50.0));
            let (index, _) = pad.axes();
            assert!(along <= HYBRID_PARAMS[index].max && along >= HYBRID_PARAMS[index].min);
            let place = pad.along_place(pad.along_value(0.4));
            assert!((place - 0.4).abs() < 1e-3, "{pad:?} {place}");
        }
    }

    #[test]
    fn the_filter_axis_rises_above_zero_only_for_a_resonant_peak() {
        assert_eq!(axis_top_db(-3.0), 0.0);
        assert_eq!(axis_top_db(7.0), 12.0);
        assert_eq!(axis_top_db(80.0), 30.0);
    }
}
