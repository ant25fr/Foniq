//! The Multiband Dynamics' spectrum scope: the spectrum of each band after its
//! compression, in the band's colour, over the frequency axis cut into its
//! three bands. Each band's gain reduction hangs from the top as a shade,
//! its threshold is a dashed line, and the points move with the mouse: a
//! crossover's handle sets its frequency, a threshold's handle its level.

use crate::widgets::within::within;
use foniq_core::effect::{
    band_spectrum_edge, BandSpectraMeter, BAND_SPECTRUM_BINS, BAND_SPECTRUM_FLOOR_DB,
    BAND_SPECTRUM_HIGH_HZ, BAND_SPECTRUM_LOW_HZ,
};
use foniq_dsp::multiband_dynamics::{param, MULTIBAND_DYNAMICS_PARAMS};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::canvas;
use iced::{mouse, Color, Point, Rectangle, Renderer, Size, Theme};

use crate::message::Message;
use crate::theme as th;
use crate::widgets::device_controls::LABEL_SIZE;
use crate::widgets::multiband_dynamics_display::band_color;
use crate::widgets::plot_points::{self, Edit, PlotPoints, PointDrag};

/// The level axis runs from 0 dBFS at the top to here at the bottom.
const FLOOR_DB: f32 = -60.0;
/// The reduction shade's scale, in dB taken off, over the plot's height.
const REDUCTION_RANGE_DB: f32 = 24.0;
const LABEL_W: f32 = 26.0;
const LABEL_H: f32 = 14.0;
/// The crossovers keep at least this ratio between them.
const MIN_SPACING: f32 = 1.2;
const BANDS: usize = 3;
const BAND_LABELS: [&str; BANDS] = ["LOW", "MID", "HIGH"];
const THRESHOLD_PARAMS: [usize; BANDS] = [
    param::LOW_THRESHOLD,
    param::MID_THRESHOLD,
    param::HIGH_THRESHOLD,
];

pub struct SpectrumScope<'a> {
    pub edit: Edit,
    pub params: &'a [f32],
    pub spectra: Option<&'a BandSpectraMeter>,
    /// What each band takes off now, in dB.
    pub reduction_db: [f32; BANDS],
    pub bypass: bool,
    pub accent: iced::Color,
}

fn value(params: &[f32], index: usize) -> f32 {
    params
        .get(index)
        .copied()
        .filter(|value| value.is_finite())
        .unwrap_or(MULTIBAND_DYNAMICS_PARAMS[index].default)
}

fn plot(size: Size) -> Rectangle {
    let labels = size.height >= 50.0;
    let left = if labels { LABEL_W } else { 4.0 };
    let bottom = if labels { LABEL_H } else { 4.0 };
    Rectangle::new(
        Point::new(left, 4.0),
        Size::new(
            (size.width - left - 6.0).max(1.0),
            (size.height - bottom - 6.0).max(1.0),
        ),
    )
}

fn x_of(plot: Rectangle, hz: f32) -> f32 {
    let fraction = (hz.clamp(BAND_SPECTRUM_LOW_HZ, BAND_SPECTRUM_HIGH_HZ) / BAND_SPECTRUM_LOW_HZ)
        .ln()
        / (BAND_SPECTRUM_HIGH_HZ / BAND_SPECTRUM_LOW_HZ).ln();
    plot.x + plot.width * fraction
}

fn hz_at(plot: Rectangle, x: f32) -> f32 {
    let fraction = plot_points::fraction_x(plot, x);
    BAND_SPECTRUM_LOW_HZ * (BAND_SPECTRUM_HIGH_HZ / BAND_SPECTRUM_LOW_HZ).powf(fraction)
}

fn y_of(plot: Rectangle, db: f32) -> f32 {
    plot.y + plot.height * (db.clamp(FLOOR_DB, 0.0) / FLOOR_DB)
}

/// The three crossover-bounded bands, in hertz, the way the DSP orders them.
fn edges(params: &[f32]) -> [f32; BANDS + 1] {
    let first = value(params, param::XOVER_LOW_MID);
    let second = value(params, param::XOVER_MID_HIGH).max(first);
    [BAND_SPECTRUM_LOW_HZ, first, second, BAND_SPECTRUM_HIGH_HZ]
}

fn hz_label(hz: f32) -> String {
    if hz >= 1_000.0 {
        format!("{}k", (hz / 1_000.0).round() as u32)
    } else {
        format!("{hz:.0}")
    }
}

fn text(
    frame: &mut canvas::Frame,
    content: String,
    at: Point,
    horizontal: Horizontal,
    color: Color,
) {
    frame.fill_text(canvas::Text {
        content,
        position: at,
        color,
        size: LABEL_SIZE.into(),
        horizontal_alignment: horizontal,
        vertical_alignment: Vertical::Center,
        ..canvas::Text::default()
    });
}

impl canvas::Program<Message> for SpectrumScope<'_> {
    type State = PointDrag;

    fn update(
        &self,
        state: &mut PointDrag,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        if self.bypass {
            return (canvas::event::Status::Ignored, None);
        }
        plot_points::update(self, state, event, bounds, cursor)
    }

    fn mouse_interaction(
        &self,
        state: &PointDrag,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if self.bypass {
            return mouse::Interaction::default();
        }
        plot_points::interaction(self, state, bounds, cursor)
    }

    fn draw(
        &self,
        state: &PointDrag,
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
        let labels = bounds.height >= 50.0;
        let plot = plot(bounds.size());
        let grid = th::with_alpha(th::border(), 0.35);
        let line = |from: Point, to: Point| canvas::Path::line(from, to);
        let stroke = |color: Color| canvas::Stroke::default().with_color(color).with_width(1.0);
        for db in [0.0f32, -12.0, -24.0, -36.0, -48.0, -60.0] {
            let y = y_of(plot, db);
            frame.stroke(
                &line(Point::new(plot.x, y), Point::new(plot.x + plot.width, y)),
                stroke(grid),
            );
            if labels {
                text(
                    &mut frame,
                    format!("{db:.0}"),
                    Point::new(LABEL_W - 4.0, y),
                    Horizontal::Right,
                    th::text_dim(),
                );
            }
        }
        for hz in [
            50.0f32, 100.0, 200.0, 500.0, 1_000.0, 2_000.0, 5_000.0, 10_000.0,
        ] {
            let x = x_of(plot, hz);
            frame.stroke(
                &line(Point::new(x, plot.y), Point::new(x, plot.y + plot.height)),
                stroke(grid),
            );
            if labels && plot.width >= 240.0 {
                text(
                    &mut frame,
                    hz_label(hz),
                    Point::new(x, plot.y + plot.height + LABEL_H / 2.0 + 1.0),
                    Horizontal::Center,
                    th::text_dim(),
                );
            }
        }
        let edges = edges(self.params);
        let bottom = plot.y + plot.height;
        for band in 0..BANDS {
            let color = if self.bypass {
                th::text_muted()
            } else {
                band_color(self.accent, band)
            };
            let (left, right) = (x_of(plot, edges[band]), x_of(plot, edges[band + 1]));
            let width = (right - left).max(0.0);
            frame.fill_rectangle(
                Point::new(left, plot.y),
                Size::new(width, plot.height),
                th::with_alpha(color, 0.08),
            );
            // What the band takes off right now, hanging from the top.
            let reduction = self.reduction_db[band];
            if reduction.is_finite() && reduction > 0.05 {
                let depth = (reduction / REDUCTION_RANGE_DB).clamp(0.0, 1.0) * plot.height;
                frame.fill_rectangle(
                    Point::new(left, plot.y),
                    Size::new(width, depth),
                    th::with_alpha(color, 0.22),
                );
            }
            // The band's spectrum after the compression.
            if let Some(levels) = self.spectra.and_then(|spectra| spectra.levels.get(band)) {
                for (bin, &level) in levels.iter().enumerate().take(BAND_SPECTRUM_BINS) {
                    let (from, to) = (band_spectrum_edge(bin), band_spectrum_edge(bin + 1));
                    let centre = (from * to).sqrt();
                    if level == 0 || centre < edges[band] || centre >= edges[band + 1] {
                        continue;
                    }
                    let db = BAND_SPECTRUM_FLOOR_DB * (1.0 - f32::from(level) / 255.0);
                    let top = y_of(plot, db);
                    let (x0, x1) = (x_of(plot, from), x_of(plot, to));
                    frame.fill_rectangle(
                        Point::new(x0, top),
                        Size::new((x1 - x0).max(1.0), (bottom - top).max(0.0)),
                        th::with_alpha(color, 0.30 + 0.45 * f32::from(level) / 255.0),
                    );
                }
            }
            // The threshold, dashed across the band.
            let threshold = value(self.params, THRESHOLD_PARAMS[band]);
            let y = y_of(plot, threshold);
            frame.stroke(
                &line(Point::new(left, y), Point::new(right, y)),
                canvas::Stroke {
                    line_dash: canvas::LineDash {
                        segments: &[4.0, 3.0],
                        offset: 0,
                    },
                    ..stroke(th::with_alpha(color, 0.85))
                },
            );
            if labels && width >= 44.0 {
                text(
                    &mut frame,
                    format!("{}: {threshold:.0}", BAND_LABELS[band]),
                    Point::new(right - 4.0, (y - 7.0).max(plot.y + 6.0)),
                    Horizontal::Right,
                    th::with_alpha(color, 0.9),
                );
            }
        }
        for &hz in &edges[1..=2] {
            let x = x_of(plot, hz);
            frame.stroke(
                &line(Point::new(x, plot.y), Point::new(x, bottom)),
                stroke(th::with_alpha(th::text(), 0.55)),
            );
        }
        plot_points::draw(self, state, &mut frame, bounds, cursor, th::text());
        // The value of the point under the pointer, or dragged.
        let points = plot_points::points_for(self, bounds.size());
        let lit = state.dragging().or_else(|| {
            cursor
                .position_in(bounds)
                .and_then(|at| plot_points::nearest(&points, at))
        });
        if let (Some(index), true) = (lit, labels) {
            if let Some(point) = points.get(index) {
                let content = if index < 2 {
                    format!("{} Hz", edges[index + 1].round())
                } else {
                    format!("{:.1} dB", value(self.params, THRESHOLD_PARAMS[index - 2]))
                };
                let right_half = point.x > bounds.width * 0.5;
                text(
                    &mut frame,
                    content,
                    Point::new(
                        point.x + if right_half { -9.0 } else { 9.0 },
                        within(point.y, plot.y + 6.0, bottom - 6.0),
                    ),
                    if right_half {
                        Horizontal::Right
                    } else {
                        Horizontal::Left
                    },
                    th::text(),
                );
            }
        }
        vec![frame.into_geometry()]
    }
}

/// The two crossover handles at the top, then one threshold handle a band.
impl PlotPoints for SpectrumScope<'_> {
    fn edit(&self) -> Edit {
        self.edit
    }

    fn points(&self, size: Size) -> Vec<Point> {
        let plot = plot(size);
        let edges = edges(self.params);
        let mut points: Vec<Point> = (1..=2)
            .map(|edge| Point::new(x_of(plot, edges[edge]), plot.y + 5.0))
            .collect();
        for band in 0..BANDS {
            let centre = (edges[band] * edges[band + 1]).sqrt();
            points.push(Point::new(
                x_of(plot, centre),
                y_of(plot, value(self.params, THRESHOLD_PARAMS[band])),
            ));
        }
        points
    }

    fn dragged(&self, size: Size, index: usize, at: Point) -> Vec<(usize, f32)> {
        let plot = plot(size);
        if index < 2 {
            let parameter = param::XOVER_LOW_MID + index;
            let descriptor = &MULTIBAND_DYNAMICS_PARAMS[parameter];
            let edges = edges(self.params);
            // Kept apart from the other crossover.
            let (lowest, highest) = if index == 0 {
                (descriptor.min, descriptor.max.min(edges[2] / MIN_SPACING))
            } else {
                (descriptor.min.max(edges[1] * MIN_SPACING), descriptor.max)
            };
            if lowest > highest {
                return Vec::new();
            }
            return vec![(parameter, hz_at(plot, at.x).clamp(lowest, highest).round())];
        }
        let Some(&parameter) = THRESHOLD_PARAMS.get(index - 2) else {
            return Vec::new();
        };
        let db = FLOOR_DB * plot_points::fraction_y(plot, at.y);
        vec![(parameter, ((db * 10.0).round() / 10.0).clamp(FLOOR_DB, 0.0))]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> Vec<f32> {
        MULTIBAND_DYNAMICS_PARAMS
            .iter()
            .map(|p| p.default)
            .collect()
    }

    fn scope(params: &[f32]) -> SpectrumScope<'_> {
        SpectrumScope {
            edit: None,
            params,
            spectra: None,
            reduction_db: [0.0; BANDS],
            bypass: false,
            accent: iced::Color::WHITE,
        }
    }

    #[test]
    fn every_crossover_and_threshold_has_a_handle() {
        let params = defaults();
        let points = scope(&params).points(Size::new(420.0, 140.0));
        assert_eq!(points.len(), 2 + BANDS);
        assert!(points[0].x < points[1].x);
        assert!(points.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
    }

    #[test]
    fn crossovers_are_dragged_between_their_limits_and_each_other() {
        let params = defaults();
        let size = Size::new(420.0, 140.0);
        let scope = scope(&params);
        let set = scope.dragged(size, 0, Point::new(10_000.0, 5.0));
        assert_eq!(set[0].0, param::XOVER_LOW_MID);
        assert!(
            set[0].1 <= params[param::XOVER_MID_HIGH] / MIN_SPACING + 1.0,
            "{set:?}"
        );
        let set = scope.dragged(size, 1, Point::new(-10.0, 5.0));
        assert_eq!(set[0].0, param::XOVER_MID_HIGH);
        assert!(
            set[0].1 >= params[param::XOVER_LOW_MID] * MIN_SPACING - 1.0,
            "{set:?}"
        );
        // The handle read back is the frequency set.
        let at = scope.points(size)[0];
        let set = scope.dragged(size, 0, at);
        assert!(
            (set[0].1 - params[param::XOVER_LOW_MID]).abs() < 15.0,
            "{set:?}"
        );
    }

    #[test]
    fn a_threshold_handle_sets_the_level_of_its_band() {
        let params = defaults();
        let size = Size::new(420.0, 140.0);
        let scope = scope(&params);
        let plot = plot(size);
        let top = scope.dragged(size, 3, Point::new(0.0, plot.y - 50.0));
        assert_eq!(top, vec![(param::MID_THRESHOLD, 0.0)]);
        let low = scope.dragged(size, 4, Point::new(0.0, 9_999.0));
        assert_eq!(low, vec![(param::HIGH_THRESHOLD, -60.0)]);
        let here = scope.points(size)[2];
        let set = scope.dragged(size, 2, here);
        assert!(
            (set[0].1 - params[param::LOW_THRESHOLD]).abs() < 0.2,
            "{set:?}"
        );
        assert!(scope.dragged(size, 99, here).is_empty());
    }

    #[test]
    fn hostile_parameters_and_tiny_sizes_stay_finite() {
        let hostile = [f32::NAN, f32::INFINITY, -1.0];
        let scope = scope(&hostile);
        for size in [
            Size::new(0.0, 0.0),
            Size::new(3.0, 3.0),
            Size::new(30.0, 20.0),
        ] {
            assert!(scope
                .points(size)
                .iter()
                .all(|p| !p.x.is_nan() && !p.y.is_nan()));
            scope.dragged(size, 0, Point::new(1.0, 1.0));
        }
    }
}
