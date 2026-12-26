//! The Granular Synth's three displays, drawn as the other synths draw theirs
//! and edited by the point on each: the source with the place the grains are
//! cut from (along: Position, up: Spray), the grain's window (along: Skew,
//! up: how flat its top is held) and the filter's response (along: Cutoff,
//! up: Resonance). A drag is one undo step, and the values it sets show in a
//! corner while it lasts.

use foniq_core::id::TrackId;
use foniq_instruments::granular::param;
use foniq_instruments::granular::{
    filter_response, source_overview, window, GRANULAR_PARAMS, SCAN_RATE, SPRAY_RANGE,
};
use foniq_instruments::sampler_slices::Playheads;
use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

use crate::message::Message;
use crate::spectrum::{freq_to_norm, norm_to_freq};
use crate::state::UndoGestureId;
use crate::theme as th;
use crate::widgets::hybrid_display::{
    area, axis_top_db, curve, curve_width, db_y, grid, label, DISPLAY_RATE, LABEL_H,
};

fn value(params: &[f32], index: usize) -> f32 {
    params
        .get(index)
        .copied()
        .filter(|value| value.is_finite())
        .unwrap_or(GRANULAR_PARAMS[index].default)
}

/// What a display shows and edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pad {
    Source,
    Window,
    Filter,
}

impl Pad {
    /// The parameters along and up the display.
    pub fn axes(self) -> (usize, usize) {
        match self {
            Pad::Source => (param::POSITION, param::SPRAY),
            Pad::Window => (param::SKEW, param::WINDOW),
            Pad::Filter => (param::CUTOFF, param::RESONANCE),
        }
    }

    /// Where along the display (0 to 1) a value of the along parameter
    /// sits.
    pub fn along_place(self, value: f32) -> f32 {
        match self {
            Pad::Source | Pad::Window => value.clamp(0.0, 1.0),
            Pad::Filter => freq_to_norm(value),
        }
    }

    /// The along parameter's value at a place along the display, within
    /// its range.
    pub fn along_value(self, place: f32) -> f32 {
        let place = place.clamp(0.0, 1.0);
        let (along, _) = self.axes();
        let descriptor = &GRANULAR_PARAMS[along];
        match self {
            Pad::Source | Pad::Window => place,
            Pad::Filter => norm_to_freq(place),
        }
        .clamp(descriptor.min, descriptor.max)
    }

    /// The two values a drag from `start` (where it was pressed, with the
    /// up value then) to `at` sets: the along value follows the pointer, the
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
    /// The grains sounding now, shown on the source.
    pub heads: Playheads,
}

#[derive(Default)]
pub struct PadState {
    /// The drag's undo step, where it was pressed and the up value then.
    drag: Option<(UndoGestureId, Point, f32)>,
}

fn line(frame: &mut canvas::Frame, from: Point, to: Point) {
    frame.stroke(
        &canvas::Path::line(from, to),
        canvas::Stroke::default().with_color(grid()).with_width(1.0),
    );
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
        (0..=160)
            .map(|step| {
                let place = step as f32 / 160.0;
                (
                    place,
                    filter_response(self.params, norm_to_freq(place), DISPLAY_RATE),
                )
            })
            .collect()
    }

    /// The point the drag holds: on the source at the place the grains are
    /// cut, on the window at its peak, or on the response at the cutoff.
    fn point(&self, plot: Rectangle, top_db: f32) -> Point {
        let (along, _) = self.pad.axes();
        let place = self.pad.along_place(value(self.params, along));
        let x = plot.x + place * plot.width;
        let y = match self.pad {
            // On the source's middle line, and on the window's peak.
            Pad::Source => plot.y + plot.height * 0.5,
            Pad::Window => plot.y + plot.height * 0.06,
            Pad::Filter => {
                let db = filter_response(self.params, norm_to_freq(place), DISPLAY_RATE);
                db_y(plot, db, top_db)
            }
        };
        Point::new(x, y)
    }

    fn draw_source(&self, frame: &mut canvas::Frame, plot: Rectangle) {
        let mid = plot.y + plot.height * 0.5;
        line(
            frame,
            Point::new(plot.x, mid),
            Point::new(plot.x + plot.width, mid),
        );
        for quarter in 1..4 {
            let x = plot.x + plot.width * quarter as f32 / 4.0;
            line(
                frame,
                Point::new(x, plot.y),
                Point::new(x, plot.y + plot.height),
            );
        }
        let position = value(self.params, param::POSITION).clamp(0.0, 1.0);
        let spray = value(self.params, param::SPRAY).clamp(0.0, 1.0);
        // The span the grains are scattered over, wrapping round the loop.
        let reach = spray * SPRAY_RANGE;
        let mut spans = Vec::new();
        let (low, high) = (position - reach, position + reach);
        if low < 0.0 {
            spans.push((0.0, high));
            spans.push((1.0 + low, 1.0));
        } else if high > 1.0 {
            spans.push((low, 1.0));
            spans.push((0.0, high - 1.0));
        } else {
            spans.push((low, high));
        }
        for (from, to) in spans {
            frame.fill_rectangle(
                Point::new(plot.x + from * plot.width, plot.y),
                Size::new(((to - from) * plot.width).max(1.0), plot.height),
                th::with_alpha(self.accent, 0.16),
            );
        }
        // The loop itself, its peaks above and below the middle.
        let overview = source_overview(value(self.params, param::SOURCE).round() as usize);
        let top: Vec<Point> = overview
            .iter()
            .enumerate()
            .map(|(column, (_, high))| {
                let x = plot.x + plot.width * (column as f32 + 0.5) / overview.len() as f32;
                Point::new(x, mid - high.clamp(0.0, 1.0) * plot.height * 0.5 * 0.92)
            })
            .collect();
        let bottom: Vec<Point> = overview
            .iter()
            .enumerate()
            .map(|(column, (low, _))| {
                let x = plot.x + plot.width * (column as f32 + 0.5) / overview.len() as f32;
                Point::new(x, mid - low.clamp(-1.0, 0.0) * plot.height * 0.5 * 0.92)
            })
            .collect();
        let shape = canvas::Path::new(|builder| {
            builder.move_to(top[0]);
            for point in &top {
                builder.line_to(*point);
            }
            for point in bottom.iter().rev() {
                builder.line_to(*point);
            }
            builder.close();
        });
        frame.fill(&shape, th::with_alpha(self.accent, 0.32));
        curve_width(frame, &top, th::with_alpha(self.accent, 0.8), 1.0);
        curve_width(frame, &bottom, th::with_alpha(self.accent, 0.8), 1.0);
        // Where Scan carries the place in a second, as an arrow.
        let scan = value(self.params, param::SCAN).clamp(-1.0, 1.0);
        if scan.abs() > 0.01 {
            let from = plot.x + position * plot.width;
            let to = (from + scan * SCAN_RATE * plot.width).clamp(plot.x, plot.x + plot.width);
            let y = plot.y + plot.height - 8.0;
            curve_width(
                frame,
                &[Point::new(from, y), Point::new(to, y)],
                self.accent,
                1.5,
            );
            let way = if to >= from { -1.0 } else { 1.0 };
            curve_width(
                frame,
                &[
                    Point::new(to + way * 5.0, y - 3.5),
                    Point::new(to, y),
                    Point::new(to + way * 5.0, y + 3.5),
                ],
                self.accent,
                1.5,
            );
        }
        // The grains sounding, each as loud as it is heard. Heights are
        // spread so that grains cut at one place stay apart.
        for (index, &(at, level)) in self.heads.get().iter().enumerate() {
            let x = plot.x + at * plot.width;
            let spread = (index as f32 * 0.618).fract() - 0.5;
            let y = mid + spread * plot.height * 0.72;
            let alpha = 0.25 + 0.75 * level;
            curve_width(
                frame,
                &[
                    Point::new(x, y - 3.0 - 7.0 * level),
                    Point::new(x, y + 3.0 + 7.0 * level),
                ],
                th::with_alpha(th::text(), alpha * 0.5),
                1.0,
            );
            frame.fill(
                &canvas::Path::circle(Point::new(x, y), 1.5 + 2.0 * level),
                th::with_alpha(th::text(), alpha),
            );
        }
        // The place itself.
        let x = plot.x + position * plot.width;
        curve_width(
            frame,
            &[Point::new(x, plot.y), Point::new(x, plot.y + plot.height)],
            self.accent,
            1.5,
        );
    }

    fn draw_window(&self, frame: &mut canvas::Frame, plot: Rectangle) {
        for step in 1..4 {
            let y = plot.y + plot.height * step as f32 / 4.0;
            line(
                frame,
                Point::new(plot.x, y),
                Point::new(plot.x + plot.width, y),
            );
        }
        let skew = value(self.params, param::SKEW);
        let flat = value(self.params, param::WINDOW);
        let steps = (plot.width as usize).clamp(32, 400);
        let bottom = plot.y + plot.height;
        // The plain window, faint, for what the skew and the flat top change.
        let plain: Vec<Point> = (0..=steps)
            .map(|step| {
                let place = step as f32 / steps as f32;
                Point::new(
                    plot.x + place * plot.width,
                    bottom - window(0.5, 0.0, place) * plot.height * 0.94,
                )
            })
            .collect();
        curve_width(frame, &plain, th::with_alpha(self.accent, 0.28), 1.0);
        let points: Vec<Point> = (0..=steps)
            .map(|step| {
                let place = step as f32 / steps as f32;
                Point::new(
                    plot.x + place * plot.width,
                    bottom - window(skew, flat, place) * plot.height * 0.94,
                )
            })
            .collect();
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
            line(
                frame,
                Point::new(plot.x, y),
                Point::new(plot.x + plot.width, y),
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
            line(
                frame,
                Point::new(x, plot.y),
                Point::new(x, plot.y + plot.height),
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
        let percent = |index: usize| 100.0 * value(self.params, index);
        match self.pad {
            Pad::Source => format!(
                "Position {:.0} %   Spray {:.0} %",
                percent(param::POSITION),
                percent(param::SPRAY)
            ),
            Pad::Window => format!(
                "Skew {:.0} %   Flat {:.0} %",
                percent(param::SKEW),
                percent(param::WINDOW)
            ),
            Pad::Filter => {
                let hz = value(self.params, param::CUTOFF);
                let cutoff = if hz >= 1_000.0 {
                    format!("{:.2} kHz", hz / 1_000.0)
                } else {
                    format!("{hz:.0} Hz")
                };
                format!("{cutoff}   Res {:.0} %", percent(param::RESONANCE))
            }
        }
    }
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
            Pad::Source => {
                self.draw_source(&mut frame, plot);
                0.0
            }
            Pad::Window => {
                self.draw_window(&mut frame, plot);
                0.0
            }
            Pad::Filter => self.draw_filter(&mut frame, plot, labels),
        };
        // The point the drag moves, and what it sets, only while it is
        // wanted: the display reads as a display otherwise.
        let active = state.drag.is_some() || cursor.is_over(bounds);
        let dot = self.point(plot, top_db);
        frame.fill(
            &canvas::Path::circle(dot, if active { 4.5 } else { 3.0 }),
            if active {
                self.accent
            } else {
                th::with_alpha(self.accent, 0.7)
            },
        );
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
        for pad in [Pad::Source, Pad::Window, Pad::Filter] {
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
            let (index, up_index) = pad.axes();
            assert!(
                along <= GRANULAR_PARAMS[index].max && along >= GRANULAR_PARAMS[index].min,
                "{pad:?}"
            );
            assert!(GRANULAR_PARAMS[up_index].min == 0.0 && GRANULAR_PARAMS[up_index].max == 1.0);
            let place = pad.along_place(pad.along_value(0.4));
            assert!((place - 0.4).abs() < 1e-3, "{pad:?} {place}");
        }
    }

    #[test]
    fn each_point_sits_inside_its_plot() {
        let size = Size::new(240.0, 120.0);
        let defaults: Vec<f32> = GRANULAR_PARAMS.iter().map(|d| d.default).collect();
        for pad in [Pad::Source, Pad::Window, Pad::Filter] {
            let plot = PadPlot {
                track_id: TrackId::MASTER,
                params: &defaults,
                accent: Color::WHITE,
                pad,
                heads: Playheads::default(),
            };
            let (area, _) = area(size, plot.labels());
            let point = plot.point(area, 0.0);
            assert!(area.contains(point), "{pad:?} {point:?} {area:?}");
        }
    }
}
