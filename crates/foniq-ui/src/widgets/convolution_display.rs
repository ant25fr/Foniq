//! The Convolution Reverb's plots. The impulse response, as REVerence shows
//! it: its envelope in dB after the pre-delay, the ER/Tail split, and the
//! −60 dB line it falls to. Beside it the EQ on the wet signal. Both are
//! computed by the device's own code, and their points move as its knobs do:
//! Pre-Delay, the split and the response's end (Time); each EQ band's
//! frequency and gain.

use foniq_dsp::convolution::{eq_response_db, impulse_response, param, CONVOLUTION_PARAMS};
use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Size};

use crate::message::Message;
use crate::theme as th;
use crate::widgets::plot_points::{self, fraction_of, value_at, Edit, PlotPoints, PointDrag};

/// The rate the plot builds the response at: enough for its envelope.
const PLOT_RATE: f32 = 4_000.0;
const FLOOR_DB: f32 = -60.0;
const LEFT: f32 = 24.0;
const BOTTOM: f32 = 14.0;
const TOP: f32 = 4.0;
const RIGHT: f32 = 6.0;
/// The spans the time axis snaps to, in seconds.
const SPANS: [f32; 7] = [0.5, 1.0, 2.0, 3.0, 4.0, 6.0, 8.0];
const EQ_RANGE_DB: f32 = 24.0;

/// The plotting area inside a canvas of `size`, past the scale's margins.
fn area(size: Size) -> Rectangle {
    Rectangle::new(
        Point::new(LEFT, TOP),
        Size::new(
            (size.width - LEFT - RIGHT).max(1.0),
            (size.height - TOP - BOTTOM).max(1.0),
        ),
    )
}

fn label(
    frame: &mut canvas::Frame,
    content: String,
    at: Point,
    align: iced::alignment::Horizontal,
) {
    frame.fill_text(canvas::Text {
        content,
        position: at,
        color: th::text_dim(),
        size: iced::Pixels(9.0),
        font: crate::typography::PERFORM_TECH,
        horizontal_alignment: align,
        vertical_alignment: iced::alignment::Vertical::Center,
        ..Default::default()
    });
}

fn grid(frame: &mut canvas::Frame, from: Point, to: Point) {
    frame.stroke(
        &canvas::Path::line(from, to),
        canvas::Stroke::default()
            .with_color(th::with_alpha(th::border(), 0.35))
            .with_width(1.0),
    );
}

/// The impulse response over time.
pub struct ImpulseDisplay {
    pub edit: Edit,
    /// The device's parameters, every one.
    pub params: Vec<f32>,
    pub accent: Color,
}

impl ImpulseDisplay {
    fn value(&self, index: usize) -> f32 {
        self.params
            .get(index)
            .copied()
            .unwrap_or(CONVOLUTION_PARAMS[index].default)
    }

    fn pre_delay(&self) -> f32 {
        self.value(param::PRE_DELAY) / 1_000.0
    }

    fn length(&self) -> f32 {
        foniq_dsp::convolution::response_seconds(&self.params)
    }

    /// RT60: where the reference line reaches the floor.
    fn decay(&self) -> f32 {
        foniq_dsp::convolution::decay_seconds(&self.params)
    }

    /// The seconds the axis shows: the response and its pre-delay, with room.
    fn span(&self) -> f32 {
        let needed = (self.pre_delay() + self.length()) * 1.08;
        SPANS
            .iter()
            .copied()
            .find(|span| *span >= needed)
            .unwrap_or(SPANS[SPANS.len() - 1])
    }

    fn x(&self, plot: Rectangle, seconds: f32) -> f32 {
        plot.x + plot.width * (seconds / self.span()).clamp(0.0, 1.0)
    }

    fn seconds(&self, plot: Rectangle, x: f32) -> f32 {
        plot_points::fraction_x(plot, x) * self.span()
    }

    fn y(plot: Rectangle, db: f32) -> f32 {
        plot.y + plot.height * (db / FLOOR_DB).clamp(0.0, 1.0)
    }
}

/// Pre-Delay at the response's start, the split on its −20 dB line, and
/// RT60 (Time) where the reference line meets the floor.
impl PlotPoints for ImpulseDisplay {
    fn edit(&self) -> Edit {
        self.edit
    }

    fn points(&self, size: Size) -> Vec<Point> {
        let plot = area(size);
        let pre = self.pre_delay();
        let split = self.value(param::ER_TAIL_SPLIT) / 1_000.0;
        vec![
            Point::new(self.x(plot, pre), Self::y(plot, -6.0)),
            Point::new(self.x(plot, pre + split), Self::y(plot, -20.0)),
            Point::new(self.x(plot, pre + self.decay()), Self::y(plot, FLOOR_DB)),
        ]
    }

    fn dragged(&self, size: Size, index: usize, at: Point) -> Vec<(usize, f32)> {
        let plot = area(size);
        let seconds = self.seconds(plot, at.x);
        let pre = self.pre_delay();
        let clamped = |index: usize, value: f32| {
            let range = &CONVOLUTION_PARAMS[index];
            (index, value.clamp(range.min, range.max))
        };
        match index {
            0 => vec![clamped(param::PRE_DELAY, seconds * 1_000.0)],
            1 => vec![clamped(param::ER_TAIL_SPLIT, (seconds - pre) * 1_000.0)],
            _ => {
                // Time scales the decay in proportion.
                let decay = self.decay().max(0.01);
                let wanted = (seconds - pre).max(0.01);
                vec![clamped(
                    param::TIME,
                    self.value(param::TIME) * wanted / decay,
                )]
            }
        }
    }
}

impl canvas::Program<Message> for ImpulseDisplay {
    type State = PointDrag;

    fn update(
        &self,
        state: &mut PointDrag,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        plot_points::update(self, state, event, bounds, cursor)
    }

    fn mouse_interaction(
        &self,
        state: &PointDrag,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        plot_points::interaction(self, state, bounds, cursor)
    }

    fn draw(
        &self,
        state: &PointDrag,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill(
            &canvas::Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 3.0.into()),
            th::bg_dark(),
        );
        let plot = area(bounds.size());
        let span = self.span();
        let tall = plot.height >= 60.0;
        for db in [-12.0, -24.0, -36.0, -48.0] {
            let y = Self::y(plot, db);
            grid(
                &mut frame,
                Point::new(plot.x, y),
                Point::new(plot.x + plot.width, y),
            );
            if tall && db as i32 % 24 == 0 {
                label(
                    &mut frame,
                    format!("{db:.0}"),
                    Point::new(LEFT - 3.0, y),
                    iced::alignment::Horizontal::Right,
                );
            }
        }
        let tick = if span <= 1.0 {
            0.25
        } else if span <= 4.0 {
            1.0
        } else {
            2.0
        };
        let mut at = tick;
        while at < span - tick * 0.3 {
            let x = self.x(plot, at);
            grid(
                &mut frame,
                Point::new(x, plot.y),
                Point::new(x, plot.y + plot.height),
            );
            if tall {
                let text = if tick < 1.0 {
                    format!("{:.0} ms", at * 1_000.0)
                } else {
                    format!("{at:.0} s")
                };
                label(
                    &mut frame,
                    text,
                    Point::new(x, bounds.height - BOTTOM / 2.0),
                    iced::alignment::Horizontal::Center,
                );
            }
            at += tick;
        }
        // The pre-delay: nothing heard yet.
        let pre = self.pre_delay();
        let start = self.x(plot, pre);
        frame.fill_rectangle(
            Point::new(plot.x, plot.y),
            Size::new(start - plot.x, plot.height),
            th::with_alpha(th::text_muted(), 0.08),
        );
        // The response's envelope: the loudest sample under each pixel.
        let response = impulse_response(&self.params, PLOT_RATE);
        // 0 dB is the response's loudest moment, as REVerence draws it.
        let loudest = response.iter().fold(0f32, |m, s| m.max(s.abs())).max(1e-9);
        let columns = (plot.width as usize).max(1);
        let seconds_per_column = span / columns as f32;
        let floor = plot.y + plot.height;
        let envelope = canvas::Path::new(|builder| {
            builder.move_to(Point::new(start, floor));
            for column in 0..columns {
                let from_s = column as f32 * seconds_per_column - pre;
                if from_s + seconds_per_column < 0.0 {
                    continue;
                }
                let from = (from_s.max(0.0) * PLOT_RATE) as usize;
                let to = (((from_s + seconds_per_column) * PLOT_RATE) as usize).max(from + 1);
                if from >= response.len() {
                    builder.line_to(Point::new(plot.x + column as f32, floor));
                    break;
                }
                let peak = response[from..to.min(response.len())]
                    .iter()
                    .fold(0f32, |m, s| m.max(s.abs()));
                let db = 20.0 * (peak / loudest).max(1e-6).log10();
                builder.line_to(Point::new(plot.x + column as f32, Self::y(plot, db)));
            }
            builder.line_to(Point::new(plot.x + plot.width, floor));
        });
        frame.fill(&envelope, th::with_alpha(self.accent, 0.16));
        frame.stroke(
            &envelope,
            canvas::Stroke::default()
                .with_color(self.accent)
                .with_width(1.5)
                .with_line_join(canvas::LineJoin::Round),
        );
        // The −60 dB line from the start to the end, as the Reverb draws it.
        let end = self.x(plot, pre + self.decay());
        frame.stroke(
            &canvas::Path::line(Point::new(start, plot.y), Point::new(end, floor)),
            canvas::Stroke::default()
                .with_color(th::text_muted())
                .with_width(1.0),
        );
        // The split between early reflections and the tail.
        let split = self.x(plot, pre + self.value(param::ER_TAIL_SPLIT) / 1_000.0);
        let mut y = plot.y;
        while y < floor {
            frame.stroke(
                &canvas::Path::line(
                    Point::new(split, y),
                    Point::new(split, (y + 3.0).min(floor)),
                ),
                canvas::Stroke::default()
                    .with_color(th::text_dim())
                    .with_width(1.0),
            );
            y += 6.0;
        }
        if tall {
            let y = floor - 7.0;
            label(
                &mut frame,
                "ER".into(),
                Point::new(split - 4.0, y),
                iced::alignment::Horizontal::Right,
            );
            label(
                &mut frame,
                "Tail".into(),
                Point::new(split + 4.0, y),
                iced::alignment::Horizontal::Left,
            );
        }
        // The length, as the display's information reads it.
        label(
            &mut frame,
            format!("RT60 {:.2} s", self.decay()),
            Point::new(plot.x + plot.width - 2.0, plot.y + 6.0),
            iced::alignment::Horizontal::Right,
        );
        plot_points::draw(self, state, &mut frame, bounds, cursor, self.accent);
        vec![frame.into_geometry()]
    }
}

/// The EQ on the wet signal: low shelf, mid peak, high shelf.
pub struct EqDisplay {
    pub edit: Edit,
    pub params: Vec<f32>,
    pub accent: Color,
}

/// Each band's frequency and gain parameters.
const BANDS: [(usize, usize); 3] = [
    (param::LOW_FREQ, param::LOW_GAIN),
    (param::MID_FREQ, param::MID_GAIN),
    (param::HIGH_FREQ, param::HIGH_GAIN),
];

fn frequency_x(plot: Rectangle, hz: f32) -> f32 {
    let (low, high) = (20f32.ln(), 20_000f32.ln());
    plot.x + plot.width * ((hz.max(1.0).ln() - low) / (high - low)).clamp(0.0, 1.0)
}

fn frequency_at(plot: Rectangle, x: f32) -> f32 {
    let (low, high) = (20f32.ln(), 20_000f32.ln());
    (low + plot_points::fraction_x(plot, x) * (high - low)).exp()
}

fn gain_y(plot: Rectangle, db: f32) -> f32 {
    plot.y + plot.height * (0.5 - db / (2.0 * EQ_RANGE_DB)).clamp(0.0, 1.0)
}

impl EqDisplay {
    fn value(&self, index: usize) -> f32 {
        self.params
            .get(index)
            .copied()
            .unwrap_or(CONVOLUTION_PARAMS[index].default)
    }
}

impl PlotPoints for EqDisplay {
    fn edit(&self) -> Edit {
        self.edit
    }

    fn points(&self, size: Size) -> Vec<Point> {
        let plot = area(size);
        BANDS
            .iter()
            .map(|&(frequency, gain)| {
                Point::new(
                    frequency_x(plot, self.value(frequency)),
                    gain_y(plot, self.value(gain)),
                )
            })
            .collect()
    }

    fn dragged(&self, size: Size, index: usize, at: Point) -> Vec<(usize, f32)> {
        let plot = area(size);
        let Some(&(frequency, gain)) = BANDS.get(index) else {
            return Vec::new();
        };
        let hz_range = &CONVOLUTION_PARAMS[frequency];
        let hz = frequency_at(plot, at.x).clamp(hz_range.min, hz_range.max);
        let db_range = &CONVOLUTION_PARAMS[gain];
        let db = (EQ_RANGE_DB * (1.0 - 2.0 * plot_points::fraction_y(plot, at.y)))
            .clamp(db_range.min, db_range.max);
        // Keep the knob's own steps: through the same fraction it reads.
        let db = value_at(db_range, fraction_of(db_range, db, false), false);
        vec![(frequency, hz), (gain, db)]
    }
}

impl canvas::Program<Message> for EqDisplay {
    type State = PointDrag;

    fn update(
        &self,
        state: &mut PointDrag,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        plot_points::update(self, state, event, bounds, cursor)
    }

    fn mouse_interaction(
        &self,
        state: &PointDrag,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        plot_points::interaction(self, state, bounds, cursor)
    }

    fn draw(
        &self,
        state: &PointDrag,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill(
            &canvas::Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 3.0.into()),
            th::bg_dark(),
        );
        let plot = area(bounds.size());
        let tall = plot.height >= 60.0;
        for hz in [100.0, 1_000.0, 10_000.0] {
            let x = frequency_x(plot, hz);
            grid(
                &mut frame,
                Point::new(x, plot.y),
                Point::new(x, plot.y + plot.height),
            );
            if tall {
                let text = if hz >= 1_000.0 {
                    format!("{}k", hz as u32 / 1_000)
                } else {
                    format!("{hz:.0}")
                };
                label(
                    &mut frame,
                    text,
                    Point::new(x, bounds.height - BOTTOM / 2.0),
                    iced::alignment::Horizontal::Center,
                );
            }
        }
        for db in [-12.0, 12.0] {
            let y = gain_y(plot, db);
            grid(
                &mut frame,
                Point::new(plot.x, y),
                Point::new(plot.x + plot.width, y),
            );
            if tall {
                label(
                    &mut frame,
                    format!("{db:+.0}"),
                    Point::new(LEFT - 3.0, y),
                    iced::alignment::Horizontal::Right,
                );
            }
        }
        let zero = gain_y(plot, 0.0);
        frame.stroke(
            &canvas::Path::line(
                Point::new(plot.x, zero),
                Point::new(plot.x + plot.width, zero),
            ),
            canvas::Stroke::default()
                .with_color(th::text_muted())
                .with_width(1.0),
        );
        let steps = (plot.width as usize / 2).clamp(32, 400);
        let curve: Vec<Point> = (0..=steps)
            .map(|step| {
                let x = plot.x + plot.width * step as f32 / steps as f32;
                Point::new(
                    x,
                    gain_y(plot, eq_response_db(&self.params, frequency_at(plot, x))),
                )
            })
            .collect();
        let fill = canvas::Path::new(|builder| {
            builder.move_to(Point::new(plot.x, zero));
            for point in &curve {
                builder.line_to(*point);
            }
            builder.line_to(Point::new(plot.x + plot.width, zero));
            builder.close();
        });
        frame.fill(&fill, th::with_alpha(self.accent, 0.16));
        let line = canvas::Path::new(|builder| {
            for (index, point) in curve.iter().enumerate() {
                if index == 0 {
                    builder.move_to(*point);
                } else {
                    builder.line_to(*point);
                }
            }
        });
        frame.stroke(
            &line,
            canvas::Stroke::default()
                .with_color(self.accent)
                .with_width(1.5)
                .with_line_join(canvas::LineJoin::Round),
        );
        plot_points::draw(self, state, &mut frame, bounds, cursor, self.accent);
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> Vec<f32> {
        CONVOLUTION_PARAMS.iter().map(|d| d.default).collect()
    }

    fn edit() -> Edit {
        Some((
            foniq_core::id::TrackId::new(),
            foniq_core::id::EffectId::new(),
        ))
    }

    #[test]
    fn dragging_a_point_back_to_where_it_sits_keeps_its_value() {
        let size = Size::new(300.0, 120.0);
        let plot = ImpulseDisplay {
            edit: edit(),
            params: defaults(),
            accent: Color::WHITE,
        };
        let points = plot.points(size);
        let pre = plot.dragged(size, 0, points[0]);
        assert!(
            (pre[0].1 - plot.value(param::PRE_DELAY)).abs() < 1.0,
            "{pre:?}"
        );
        let split = plot.dragged(size, 1, points[1]);
        assert!(
            (split[0].1 - plot.value(param::ER_TAIL_SPLIT)).abs() < 2.0,
            "{split:?}"
        );
        let time = plot.dragged(size, 2, points[2]);
        assert!((time[0].1 - 1.0).abs() < 0.05, "{time:?}");
        let eq = EqDisplay {
            edit: edit(),
            params: defaults(),
            accent: Color::WHITE,
        };
        for (index, point) in eq.points(size).into_iter().enumerate() {
            let (frequency, gain) = BANDS[index];
            let moved = eq.dragged(size, index, point);
            assert!(
                (moved[0].1 / eq.value(frequency) - 1.0).abs() < 0.02,
                "{moved:?}"
            );
            assert!((moved[1].1 - eq.value(gain)).abs() < 0.3, "{moved:?}");
        }
    }

    #[test]
    fn dragging_the_end_right_lengthens_the_response() {
        let size = Size::new(300.0, 120.0);
        let plot = ImpulseDisplay {
            edit: edit(),
            params: defaults(),
            accent: Color::WHITE,
        };
        let end = plot.points(size)[2];
        let longer = plot.dragged(size, 2, Point::new(end.x + 40.0, end.y));
        assert!(longer[0].1 > 1.1, "{longer:?}");
    }
}
