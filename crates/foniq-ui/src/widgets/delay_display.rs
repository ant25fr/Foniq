//! The Delay's echoes over the next beats: when each repeat arrives and how
//! loud, from its times and feedback. Ping-pong shows a sound that starts
//! on the left bouncing between the sides.

use foniq_dsp::delay::{line_times_ms, param, DELAY_PARAMS};
use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

use crate::message::Message;
use crate::theme as th;

const FLOOR_DB: f32 = -48.0;
const LABEL_W: f32 = 30.0;
const LABEL_H: f32 = 14.0;
const MIN_BEATS: f64 = 4.0;
const MAX_TAPS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tap {
    pub beats: f64,
    pub db: f32,
    pub right: bool,
}

/// The repeats a single sound makes, in order, until they fall below the
/// floor.
pub fn taps(params: &[f32], bpm: f64) -> Vec<Tap> {
    let value = |index: usize| {
        params
            .get(index)
            .copied()
            .unwrap_or(DELAY_PARAMS[index].default)
    };
    let beats_per_ms = bpm.max(1.0) / 60_000.0;
    let [left, right] = line_times_ms(params, bpm).map(|ms| ms * beats_per_ms);
    let feedback = value(param::FEEDBACK).clamp(0.0, 0.95);
    let ping_pong = value(param::ROUTING) >= 0.5;
    let db = |repeat: i32| {
        if repeat == 0 {
            0.0
        } else if feedback <= 0.0 {
            f32::NEG_INFINITY
        } else {
            20.0 * repeat as f32 * feedback.log10()
        }
    };
    let mut taps = Vec::new();
    if ping_pong {
        let mut at = 0.0;
        for repeat in 0..MAX_TAPS as i32 {
            let on_right = repeat % 2 == 1;
            at += if on_right { right } else { left };
            if db(repeat) < FLOOR_DB {
                break;
            }
            taps.push(Tap {
                beats: at,
                db: db(repeat),
                right: on_right,
            });
        }
    } else {
        let linked = value(param::LINK) >= 0.5;
        for (time, on_right) in [(left, false), (right, true)] {
            if on_right && linked {
                break;
            }
            for repeat in 0..MAX_TAPS as i32 / 2 {
                if db(repeat) < FLOOR_DB {
                    break;
                }
                taps.push(Tap {
                    beats: time * f64::from(repeat + 1),
                    db: db(repeat),
                    right: on_right,
                });
            }
        }
    }
    taps
}

pub struct EchoPlot<'a> {
    pub params: &'a [f32],
    pub bpm: f64,
    pub accent: Color,
    /// The device a drag edits; `None` draws no point to move.
    pub edit: Option<(foniq_core::id::TrackId, foniq_core::id::EffectId)>,
}

/// How close the pointer must come to the feedback point to take it.
const REACH: f32 = 9.0;

/// The undo step of a drag of the feedback point.
#[derive(Debug, Default)]
pub struct EchoPlotState {
    drag: Option<crate::state::UndoGestureId>,
}

fn plot_rect(size: Size) -> (Rectangle, bool) {
    let labels = size.height >= 60.0;
    let left = if labels { LABEL_W } else { 4.0 };
    let bottom = if labels { LABEL_H } else { 4.0 };
    let plot = Rectangle::new(
        Point::new(left, 6.0),
        Size::new(
            (size.width - left - 8.0).max(1.0),
            (size.height - bottom - 8.0).max(1.0),
        ),
    );
    (plot, labels)
}

impl EchoPlot<'_> {
    fn value(&self, index: usize) -> f32 {
        self.params
            .get(index)
            .copied()
            .filter(|value| value.is_finite())
            .unwrap_or(DELAY_PARAMS[index].default)
    }

    /// How many beats the plot shows: four times the first echo, at least
    /// four. Feedback never changes it, so a drag holds the axis still.
    fn span(&self) -> f64 {
        let first = taps(self.params, self.bpm)
            .first()
            .map_or(1.0, |tap| tap.beats);
        MIN_BEATS.max((first * 4.0).ceil())
    }

    /// The first repeat, whose height is the feedback: on the left line
    /// after two of its times, or ping-pong's first bounce to the right.
    fn feedback_point(&self, size: Size) -> Option<Point> {
        self.edit?;
        let (plot, _) = plot_rect(size);
        let beats_per_ms = self.bpm.max(1.0) / 60_000.0;
        let [left, right] = line_times_ms(self.params, self.bpm).map(|ms| ms * beats_per_ms);
        let beats = if self.value(param::ROUTING) >= 0.5 {
            left + right
        } else {
            left * 2.0
        };
        let feedback = self.value(param::FEEDBACK);
        let db = if feedback > 0.0 {
            20.0 * feedback.log10()
        } else {
            FLOOR_DB
        };
        let x = plot.x + plot.width * (beats / self.span()).clamp(0.0, 1.0) as f32;
        let y = plot.y + plot.height * (db.clamp(FLOOR_DB, 0.0) / FLOOR_DB);
        Some(Point::new(x, y))
    }

    fn near_feedback(&self, size: Size, at: Point) -> bool {
        self.feedback_point(size)
            .is_some_and(|point| point.distance(at) <= REACH)
    }

    /// The feedback a drag to height `y` gives: the repeat's level, none at
    /// the floor.
    pub fn dragged_feedback(&self, size: Size, y: f32) -> f32 {
        let (plot, _) = plot_rect(size);
        let fraction = ((y - plot.y) / plot.height).clamp(0.0, 1.0);
        let range = &DELAY_PARAMS[param::FEEDBACK];
        if fraction >= 1.0 {
            return range.min;
        }
        10.0_f32
            .powf(fraction * FLOOR_DB / 20.0)
            .clamp(range.min, range.max)
    }
}

impl canvas::Program<Message> for EchoPlot<'_> {
    type State = EchoPlotState;

    fn update(
        &self,
        state: &mut EchoPlotState,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        let ignored = (canvas::event::Status::Ignored, None);
        let Some((track_id, effect_id)) = self.edit else {
            return ignored;
        };
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                match cursor.position_in(bounds) {
                    Some(at) if self.near_feedback(bounds.size(), at) => {
                        state.drag = Some(crate::state::UndoGestureId::new());
                        (canvas::event::Status::Captured, None)
                    }
                    _ => ignored,
                }
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (Some(gesture), Some(at)) = (state.drag, cursor.position()) else {
                    return ignored;
                };
                let feedback = self.dragged_feedback(bounds.size(), at.y - bounds.y);
                (
                    canvas::event::Status::Captured,
                    Some(
                        Message::set_effect_params(
                            track_id,
                            effect_id,
                            vec![(param::FEEDBACK, feedback)],
                        )
                        .in_undo_gesture(gesture),
                    ),
                )
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.drag.take().is_some() =>
            {
                (canvas::event::Status::Captured, None)
            }
            _ => ignored,
        }
    }

    fn mouse_interaction(
        &self,
        state: &EchoPlotState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.drag.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor
            .position_in(bounds)
            .is_some_and(|at| self.near_feedback(bounds.size(), at))
        {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        state: &EchoPlotState,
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
        let (plot, labels) = plot_rect(bounds.size());
        let taps = taps(self.params, self.bpm);
        let span = self.span();
        let x = |beats: f64| plot.x + plot.width * (beats / span).clamp(0.0, 1.0) as f32;
        let y = |db: f32| plot.y + plot.height * (db.clamp(FLOOR_DB, 0.0) / FLOOR_DB);
        let grid = Color {
            a: 0.35,
            ..th::border()
        };
        let label = |frame: &mut canvas::Frame, text: String, at: Point, right: bool| {
            frame.fill_text(canvas::Text {
                content: text,
                position: at,
                color: th::text_dim(),
                size: 9.0.into(),
                horizontal_alignment: if right {
                    iced::alignment::Horizontal::Right
                } else {
                    iced::alignment::Horizontal::Center
                },
                vertical_alignment: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });
        };
        for db in [0.0f32, -12.0, -24.0, -36.0, -48.0] {
            frame.stroke(
                &canvas::Path::line(
                    Point::new(plot.x, y(db)),
                    Point::new(plot.x + plot.width, y(db)),
                ),
                canvas::Stroke::default().with_color(grid).with_width(1.0),
            );
            if labels {
                let text = if db == 0.0 {
                    "0 dB".to_string()
                } else {
                    format!("{db:.0}")
                };
                label(&mut frame, text, Point::new(LABEL_W - 4.0, y(db)), true);
            }
        }
        let step = (span / 4.0).ceil().max(1.0);
        let mut beat = 0.0;
        while beat <= span {
            frame.stroke(
                &canvas::Path::line(
                    Point::new(x(beat), plot.y),
                    Point::new(x(beat), plot.y + plot.height),
                ),
                canvas::Stroke::default().with_color(grid).with_width(1.0),
            );
            if labels {
                label(
                    &mut frame,
                    format!("{beat:.0}"),
                    Point::new(x(beat), plot.y + plot.height + LABEL_H / 2.0 + 1.0),
                    false,
                );
            }
            beat += step;
        }
        let stem = |frame: &mut canvas::Frame, beats: f64, db: f32, color: Color| {
            let top = Point::new(x(beats), y(db));
            frame.stroke(
                &canvas::Path::line(Point::new(top.x, plot.y + plot.height), top),
                canvas::Stroke::default().with_color(color).with_width(2.0),
            );
            frame.fill(&canvas::Path::circle(top, 4.0), color);
        };
        stem(&mut frame, 0.0, 0.0, th::text_dim());
        let right_color = Color {
            a: 0.55,
            ..self.accent
        };
        for tap in taps.iter().filter(|tap| tap.beats <= span) {
            stem(
                &mut frame,
                tap.beats,
                tap.db,
                if tap.right { right_color } else { self.accent },
            );
        }
        if labels {
            label(
                &mut frame,
                "Beats".into(),
                Point::new(plot.x + plot.width, plot.y + plot.height - 8.0),
                true,
            );
        }
        if let Some(point) = self.feedback_point(bounds.size()) {
            let hovered = state.drag.is_some()
                || cursor
                    .position_in(bounds)
                    .is_some_and(|at| point.distance(at) <= REACH);
            frame.fill(
                &canvas::Path::circle(point, if hovered { 6.0 } else { 5.0 }),
                self.accent,
            );
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(edits: &[(usize, f32)]) -> Vec<f32> {
        let mut params: Vec<f32> = DELAY_PARAMS.iter().map(|d| d.default).collect();
        for &(index, value) in edits {
            params[index] = value;
        }
        params
    }

    #[test]
    fn linked_stereo_repeats_fall_by_the_feedback_each_time() {
        let taps = taps(&params(&[(param::FEEDBACK, 0.5)]), 120.0);
        assert_eq!(taps[0].beats, 1.0);
        assert_eq!(taps[0].db, 0.0);
        assert_eq!(taps[1].beats, 2.0);
        assert!((taps[1].db + 6.02).abs() < 0.01);
        assert!(taps.iter().all(|tap| !tap.right && tap.db >= FLOOR_DB));
    }

    #[test]
    fn ping_pong_alternates_sides_at_each_lines_time() {
        let taps = taps(
            &params(&[
                (param::ROUTING, 1.0),
                (param::LINK, 0.0),
                (param::RIGHT_TIME_MS, 250.0),
            ]),
            120.0,
        );
        assert_eq!(
            taps[..3]
                .iter()
                .map(|tap| (tap.beats, tap.right))
                .collect::<Vec<_>>(),
            vec![(1.0, false), (1.5, true), (2.5, false)]
        );
    }

    #[test]
    fn no_feedback_leaves_a_single_echo() {
        assert_eq!(taps(&params(&[(param::FEEDBACK, 0.0)]), 120.0).len(), 1);
    }

    fn editable(params: &[f32]) -> EchoPlot<'_> {
        EchoPlot {
            params,
            bpm: 120.0,
            accent: Color::WHITE,
            edit: Some((
                foniq_core::id::TrackId::new(),
                foniq_core::id::EffectId::new(),
            )),
        }
    }

    #[test]
    fn the_first_repeat_s_height_is_the_feedback_and_drags_it() {
        let params = params(&[(param::FEEDBACK, 0.5)]);
        let plot = editable(&params);
        let size = Size::new(300.0, 120.0);
        let point = plot.feedback_point(size).unwrap();
        assert!(plot.near_feedback(size, point));
        let feedback = plot.dragged_feedback(size, point.y);
        assert!((feedback - 0.5).abs() < 0.01, "{feedback}");
        // Higher is more feedback, at most the device's own ceiling; the
        // floor is none.
        assert!(plot.dragged_feedback(size, point.y - 10.0) > feedback);
        assert_eq!(plot.dragged_feedback(size, -50.0), 0.95);
        assert_eq!(plot.dragged_feedback(size, 500.0), 0.0);
        // The axis does not depend on the feedback.
        assert_eq!(plot.span(), editable(&params_with_feedback(0.1)).span());
    }

    fn params_with_feedback(feedback: f32) -> Vec<f32> {
        params(&[(param::FEEDBACK, feedback)])
    }

    #[test]
    fn a_read_only_plot_has_no_point() {
        let params = params(&[]);
        let mut plot = editable(&params);
        plot.edit = None;
        assert!(plot.feedback_point(Size::new(300.0, 120.0)).is_none());
    }
}
