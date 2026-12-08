//! Plots for the Tape, Exciter and Microshift cards, each drawn from the
//! effect's own maths: the saturation curve and pitch drift, the harmonics a
//! test tone gains, and where the two shifted voices sit.

use foniq_core::effect::ParamDescriptor;
use foniq_dsp::{exciter, microshift, tape};
use iced::alignment::Horizontal;
use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

use crate::message::Message;
use crate::theme as th;
use crate::widgets::phaser_display::{area, grid, label, panel, LABEL_H, LABEL_W};

/// Seconds of pitch drift shown.
const DRIFT_SECONDS: f32 = 2.0;
/// Harmonics of the test tone the Exciter plot shows, the tone included.
const HARMONICS: usize = 6;
const FLOOR_DB: f32 = -72.0;

fn value(params: &[f32], descriptors: &[ParamDescriptor], index: usize) -> f32 {
    params
        .get(index)
        .copied()
        .unwrap_or(descriptors[index].default)
}

fn stroke(color: Color, width: f32) -> canvas::Stroke<'static> {
    canvas::Stroke::default()
        .with_color(color)
        .with_width(width)
}

/// A curve through `y` of each position from 0 to 1 across the plot.
fn curve(plot: Rectangle, y: impl Fn(f32) -> f32) -> canvas::Path {
    canvas::Path::new(|builder| {
        for step in 0..=160 {
            let position = step as f32 / 160.0;
            let point = Point::new(plot.x + position * plot.width, y(position));
            if step == 0 {
                builder.move_to(point);
            } else {
                builder.line_to(point);
            }
        }
    })
}

fn horizontal_line(frame: &mut canvas::Frame, plot: Rectangle, y: f32) {
    frame.stroke(
        &canvas::Path::line(Point::new(plot.x, y), Point::new(plot.x + plot.width, y)),
        stroke(grid(), 1.0),
    );
}

/// Output against input: the tape's curve, and in grey the straight wire.
pub struct TapeCurvePlot<'a> {
    /// The device a drag of the plot's points edits.
    pub edit: crate::widgets::plot_points::Edit,
    pub params: &'a [f32],
    pub accent: Color,
}

impl canvas::Program<Message> for TapeCurvePlot<'_> {
    type State = crate::widgets::plot_points::PointDrag;

    fn update(
        &self,
        state: &mut crate::widgets::plot_points::PointDrag,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        crate::widgets::plot_points::update(self, state, event, bounds, cursor)
    }

    fn mouse_interaction(
        &self,
        state: &crate::widgets::plot_points::PointDrag,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        crate::widgets::plot_points::interaction(self, state, bounds, cursor)
    }

    fn draw(
        &self,
        state: &crate::widgets::plot_points::PointDrag,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        panel(&mut frame, bounds.size());
        let (plot, labels) = area(bounds.size());
        let drive = value(self.params, tape::TAPE_PARAMS, tape::param::DRIVE_DB);
        let y = |out: f32| plot.y + plot.height * (0.5 - 0.5 * out.clamp(-1.0, 1.0));
        for level in [-1.0, 0.0, 1.0] {
            horizontal_line(&mut frame, plot, y(level));
            if labels {
                label(
                    &mut frame,
                    format!("{level:.0}"),
                    Point::new(LABEL_W - 4.0, y(level)),
                    Horizontal::Right,
                );
            }
        }
        frame.stroke(
            &curve(plot, |position| y(position * 2.0 - 1.0)),
            stroke(th::with_alpha(th::text_muted(), 0.5), 1.0),
        );
        frame.stroke(
            &curve(plot, |position| {
                y(tape::saturate(position * 2.0 - 1.0, drive))
            }),
            stroke(self.accent, 2.0),
        );
        crate::widgets::plot_points::draw(self, state, &mut frame, bounds, cursor, self.accent);
        vec![frame.into_geometry()]
    }
}

/// How far the transport bends the pitch, in cents, over two seconds.
pub struct DriftPlot<'a> {
    /// The device a drag of the plot's points edits.
    pub edit: crate::widgets::plot_points::Edit,
    pub params: &'a [f32],
    pub accent: Color,
}

impl DriftPlot<'_> {
    /// The cents scale's top: both wobbles at their fullest.
    fn top() -> f32 {
        tape::WOW_CENTS + tape::FLUTTER_CENTS
    }

    fn y(plot: Rectangle, cents: f32) -> f32 {
        plot.y + plot.height * (0.5 - 0.5 * cents / Self::top())
    }
}

/// Wow's swing at the crest of its slow cycle, above the line; Flutter's at
/// the first crest of its fast one, below: up and down set each depth.
impl PlotPoints for DriftPlot<'_> {
    fn edit(&self) -> Edit {
        self.edit
    }

    fn points(&self, size: Size) -> Vec<Point> {
        let (plot, _) = area(size);
        let wow = value(self.params, tape::TAPE_PARAMS, tape::param::WOW);
        let flutter = value(self.params, tape::TAPE_PARAMS, tape::param::FLUTTER);
        let x = |seconds: f32| plot.x + plot.width * seconds / DRIFT_SECONDS;
        vec![
            Point::new(x(0.5 / tape::WOW_HZ), Self::y(plot, wow * tape::WOW_CENTS)),
            Point::new(
                x(1.0 / tape::FLUTTER_HZ),
                Self::y(plot, -flutter * tape::FLUTTER_CENTS),
            ),
        ]
    }

    fn dragged(&self, size: Size, index: usize, at: Point) -> Vec<(usize, f32)> {
        let (plot, _) = area(size);
        let cents = (0.5 - fraction_y(plot, at.y)) * 2.0 * Self::top();
        if index == 0 {
            vec![(tape::param::WOW, (cents / tape::WOW_CENTS).clamp(0.0, 1.0))]
        } else {
            vec![(
                tape::param::FLUTTER,
                (-cents / tape::FLUTTER_CENTS).clamp(0.0, 1.0),
            )]
        }
    }
}

/// The pitch deviation in cents, `seconds` after both wobbles start.
fn drift_cents(wow: f32, flutter: f32, seconds: f32) -> f32 {
    let turn = std::f32::consts::TAU * seconds;
    // The pitch follows the delay's slope, a quarter cycle from the delay.
    -(wow * tape::WOW_CENTS * (turn * tape::WOW_HZ).cos()
        + flutter * tape::FLUTTER_CENTS * (turn * tape::FLUTTER_HZ).cos())
}

impl canvas::Program<Message> for DriftPlot<'_> {
    type State = crate::widgets::plot_points::PointDrag;

    fn update(
        &self,
        state: &mut crate::widgets::plot_points::PointDrag,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        crate::widgets::plot_points::update(self, state, event, bounds, cursor)
    }

    fn mouse_interaction(
        &self,
        state: &crate::widgets::plot_points::PointDrag,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        crate::widgets::plot_points::interaction(self, state, bounds, cursor)
    }

    fn draw(
        &self,
        state: &crate::widgets::plot_points::PointDrag,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        panel(&mut frame, bounds.size());
        let (plot, labels) = area(bounds.size());
        let wow = value(self.params, tape::TAPE_PARAMS, tape::param::WOW);
        let flutter = value(self.params, tape::TAPE_PARAMS, tape::param::FLUTTER);
        let top = Self::top();
        let y = |cents: f32| Self::y(plot, cents);
        for cents in [-top, 0.0, top] {
            horizontal_line(&mut frame, plot, y(cents));
            if labels {
                label(
                    &mut frame,
                    format!("{cents:.0}"),
                    Point::new(LABEL_W - 4.0, y(cents)),
                    Horizontal::Right,
                );
            }
        }
        if labels {
            label(
                &mut frame,
                format!("{DRIFT_SECONDS:.0} s"),
                Point::new(
                    plot.x + plot.width,
                    plot.y + plot.height + LABEL_H / 2.0 + 1.0,
                ),
                Horizontal::Right,
            );
        }
        frame.stroke(
            &curve(plot, |position| {
                y(drift_cents(wow, flutter, position * DRIFT_SECONDS))
            }),
            stroke(self.accent, 1.5),
        );
        crate::widgets::plot_points::draw(self, state, &mut frame, bounds, cursor, self.accent);
        vec![frame.into_geometry()]
    }
}

/// The level of each harmonic the Exciter adds to a half-scale tone well
/// above its split frequency.
pub struct HarmonicsPlot<'a> {
    /// The device a drag of the plot's points edits.
    pub edit: crate::widgets::plot_points::Edit,
    pub params: &'a [f32],
    pub accent: Color,
}

/// Levels in dB of the tone and its first harmonics at the output.
fn harmonic_levels(drive_db: f32, amount: f32) -> [f32; HARMONICS] {
    const POINTS: usize = 128;
    std::array::from_fn(|index| {
        let order = index + 1;
        let (mut re, mut im) = (0.0_f32, 0.0_f32);
        for point in 0..POINTS {
            let angle = std::f32::consts::TAU * point as f32 / POINTS as f32;
            let input = 0.5 * angle.sin();
            let output = input + amount * exciter::shape(input, drive_db);
            re += output * (angle * order as f32).cos();
            im += output * (angle * order as f32).sin();
        }
        let level = 2.0 * (re * re + im * im).sqrt() / POINTS as f32;
        20.0 * level.max(1e-6).log10()
    })
}

impl canvas::Program<Message> for HarmonicsPlot<'_> {
    type State = crate::widgets::plot_points::PointDrag;

    fn update(
        &self,
        state: &mut crate::widgets::plot_points::PointDrag,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        crate::widgets::plot_points::update(self, state, event, bounds, cursor)
    }

    fn mouse_interaction(
        &self,
        state: &crate::widgets::plot_points::PointDrag,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        crate::widgets::plot_points::interaction(self, state, bounds, cursor)
    }

    fn draw(
        &self,
        state: &crate::widgets::plot_points::PointDrag,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        panel(&mut frame, bounds.size());
        let (plot, labels) = area(bounds.size());
        let descriptors = exciter::EXCITER_PARAMS;
        let drive = value(self.params, descriptors, exciter::param::DRIVE_DB);
        let amount = value(self.params, descriptors, exciter::param::AMOUNT);
        let y = |db: f32| plot.y + plot.height * (db / FLOOR_DB).clamp(0.0, 1.0);
        for db in [0.0, FLOOR_DB / 2.0, FLOOR_DB] {
            horizontal_line(&mut frame, plot, y(db));
            if labels {
                label(
                    &mut frame,
                    format!("{db:.0}"),
                    Point::new(LABEL_W - 4.0, y(db)),
                    Horizontal::Right,
                );
            }
        }
        let slot = plot.width / HARMONICS as f32;
        for (index, db) in harmonic_levels(drive, amount).into_iter().enumerate() {
            let top = y(db);
            let color = if index == 0 {
                th::with_alpha(th::text_muted(), 0.6)
            } else {
                self.accent
            };
            frame.fill_rectangle(
                Point::new(plot.x + slot * (index as f32 + 0.3), top),
                Size::new(slot * 0.4, (plot.y + plot.height - top).max(0.0)),
                color,
            );
            if labels {
                label(
                    &mut frame,
                    format!("{}", index + 1),
                    Point::new(
                        plot.x + slot * (index as f32 + 0.5),
                        plot.y + plot.height + LABEL_H / 2.0 + 1.0,
                    ),
                    Horizontal::Center,
                );
            }
        }
        crate::widgets::plot_points::draw(self, state, &mut frame, bounds, cursor, self.accent);
        vec![frame.into_geometry()]
    }
}

/// The two voices on a plane of delay (across) and tuning (up).
pub struct VoicesPlot<'a> {
    /// The device a drag of the plot's points edits.
    pub edit: crate::widgets::plot_points::Edit,
    pub params: &'a [f32],
    pub accent: Color,
}

impl canvas::Program<Message> for VoicesPlot<'_> {
    type State = crate::widgets::plot_points::PointDrag;

    fn update(
        &self,
        state: &mut crate::widgets::plot_points::PointDrag,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        crate::widgets::plot_points::update(self, state, event, bounds, cursor)
    }

    fn mouse_interaction(
        &self,
        state: &crate::widgets::plot_points::PointDrag,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        crate::widgets::plot_points::interaction(self, state, bounds, cursor)
    }

    fn draw(
        &self,
        state: &crate::widgets::plot_points::PointDrag,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        panel(&mut frame, bounds.size());
        let (plot, labels) = area(bounds.size());
        let descriptors = microshift::MICROSHIFT_PARAMS;
        let cents = value(self.params, descriptors, microshift::param::DETUNE_CENTS);
        let delay = value(self.params, descriptors, microshift::param::DELAY_MS);
        let mix = value(self.params, descriptors, microshift::param::MIX);
        let top = descriptors[microshift::param::DETUNE_CENTS].max;
        let longest = descriptors[microshift::param::DELAY_MS].max;
        let y = |cents: f32| plot.y + plot.height * (0.5 - 0.5 * cents / top);
        for level in [-top, 0.0, top] {
            horizontal_line(&mut frame, plot, y(level));
            if labels {
                label(
                    &mut frame,
                    format!("{level:.0}"),
                    Point::new(LABEL_W - 4.0, y(level)),
                    Horizontal::Right,
                );
            }
        }
        if labels {
            label(
                &mut frame,
                format!("{longest:.0} ms"),
                Point::new(
                    plot.x + plot.width,
                    plot.y + plot.height + LABEL_H / 2.0 + 1.0,
                ),
                Horizontal::Right,
            );
        }
        // The untouched signal sits at the origin.
        frame.fill(
            &canvas::Path::circle(Point::new(plot.x + 4.0, y(0.0)), 3.0),
            th::text_muted(),
        );
        let x = plot.x + 4.0 + (plot.width - 8.0) * delay / longest;
        for (name, tuning) in [("L", cents), ("R", -cents)] {
            let at = Point::new(x, y(tuning));
            frame.stroke(
                &canvas::Path::line(Point::new(x, y(0.0)), at),
                stroke(th::with_alpha(self.accent, 0.5), 1.0),
            );
            frame.fill(&canvas::Path::circle(at, 3.0 + 4.0 * mix), self.accent);
            if labels {
                label(
                    &mut frame,
                    name.to_string(),
                    Point::new(at.x + 12.0, at.y),
                    Horizontal::Center,
                );
            }
        }
        crate::widgets::plot_points::draw(self, state, &mut frame, bounds, cursor, self.accent);
        vec![frame.into_geometry()]
    }
}

use crate::widgets::plot_points::{fraction_x, fraction_y, Edit, PlotPoints};

/// The knee, where the tape starts to round the curve, moves across: more
/// to the left is more Drive.
impl PlotPoints for TapeCurvePlot<'_> {
    fn edit(&self) -> Edit {
        self.edit
    }

    fn points(&self, size: Size) -> Vec<Point> {
        let (plot, _) = area(size);
        let drive = value(self.params, tape::TAPE_PARAMS, tape::param::DRIVE_DB);
        let knee = 10f32.powf(-drive / 20.0).clamp(0.0, 1.0);
        let y = plot.y + plot.height * (0.5 - 0.5 * tape::saturate(knee, drive).clamp(-1.0, 1.0));
        vec![Point::new(plot.x + plot.width * (knee + 1.0) / 2.0, y)]
    }

    fn dragged(&self, size: Size, _index: usize, at: Point) -> Vec<(usize, f32)> {
        let (plot, _) = area(size);
        let knee = (fraction_x(plot, at.x) * 2.0 - 1.0).max(1e-3);
        let range = &tape::TAPE_PARAMS[tape::param::DRIVE_DB];
        vec![(
            tape::param::DRIVE_DB,
            (-20.0 * knee.log10()).clamp(range.min, range.max),
        )]
    }
}

/// The second harmonic's bar, moved up and down, sets Amount.
impl PlotPoints for HarmonicsPlot<'_> {
    fn edit(&self) -> Edit {
        self.edit
    }

    fn points(&self, size: Size) -> Vec<Point> {
        let (plot, _) = area(size);
        let d = exciter::EXCITER_PARAMS;
        let levels = harmonic_levels(
            value(self.params, d, exciter::param::DRIVE_DB),
            value(self.params, d, exciter::param::AMOUNT),
        );
        let slot = plot.width / HARMONICS as f32;
        let y = plot.y + plot.height * (levels[1] / FLOOR_DB).clamp(0.0, 1.0);
        vec![Point::new(plot.x + slot * 1.5, y)]
    }

    fn dragged(&self, size: Size, _index: usize, at: Point) -> Vec<(usize, f32)> {
        let (plot, _) = area(size);
        let d = exciter::EXCITER_PARAMS;
        let wanted_db = fraction_y(plot, at.y) * FLOOR_DB;
        // The harmonic grows in proportion to Amount.
        let full = harmonic_levels(value(self.params, d, exciter::param::DRIVE_DB), 1.0)[1];
        let range = &d[exciter::param::AMOUNT];
        let amount = if fraction_y(plot, at.y) >= 1.0 {
            range.min
        } else {
            10f32.powf((wanted_db - full) / 20.0)
        };
        vec![(exciter::param::AMOUNT, amount.clamp(range.min, range.max))]
    }
}

/// The left voice moves across for Delay and up and down for Detune; the
/// right one mirrors it.
impl PlotPoints for VoicesPlot<'_> {
    fn edit(&self) -> Edit {
        self.edit
    }

    fn points(&self, size: Size) -> Vec<Point> {
        let (plot, _) = area(size);
        let d = microshift::MICROSHIFT_PARAMS;
        let cents = value(self.params, d, microshift::param::DETUNE_CENTS);
        let delay = value(self.params, d, microshift::param::DELAY_MS);
        let top = d[microshift::param::DETUNE_CENTS].max.max(1e-3);
        let longest = d[microshift::param::DELAY_MS].max.max(1e-3);
        vec![Point::new(
            plot.x + 4.0 + (plot.width - 8.0) * delay / longest,
            plot.y + plot.height * (0.5 - 0.5 * cents / top),
        )]
    }

    fn dragged(&self, size: Size, _index: usize, at: Point) -> Vec<(usize, f32)> {
        let (plot, _) = area(size);
        let d = microshift::MICROSHIFT_PARAMS;
        let detune = &d[microshift::param::DETUNE_CENTS];
        let delay = &d[microshift::param::DELAY_MS];
        let across = ((at.x - plot.x - 4.0) / (plot.width - 8.0).max(1.0)).clamp(0.0, 1.0);
        let up = (1.0 - 2.0 * fraction_y(plot, at.y)).abs();
        vec![
            (
                microshift::param::DELAY_MS,
                (across * delay.max).clamp(delay.min, delay.max),
            ),
            (
                microshift::param::DETUNE_CENTS,
                (up * detune.max).clamp(detune.min, detune.max),
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harmonics_appear_only_with_some_amount() {
        let dry = harmonic_levels(18.0, 0.0);
        assert!(dry[1..].iter().all(|db| *db < -90.0), "{dry:?}");
        let wet = harmonic_levels(18.0, 1.0);
        assert!(wet[1] > -40.0 && wet[2] > -50.0, "{wet:?}");
    }

    #[test]
    fn drift_stays_within_the_sum_of_both_depths() {
        for step in 0..200 {
            let cents = drift_cents(1.0, 1.0, step as f32 * 0.01);
            assert!(cents.abs() <= tape::WOW_CENTS + tape::FLUTTER_CENTS);
        }
        assert_eq!(drift_cents(0.0, 0.0, 0.3), 0.0);
    }
}
