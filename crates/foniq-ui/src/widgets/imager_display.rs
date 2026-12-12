//! The Imager's plot: above, the width of each band as a stepped curve whose
//! points the mouse moves (a band's plateau sets its Width, a crossover's
//! handle sets its frequency); below, one scope per band, each drawn under
//! its own stretch of the curve, with the spectrum of that band after the
//! effect as the engine measured it.

use foniq_core::effect::{
    band_spectrum_edge, BandSpectraMeter, BAND_SPECTRUM_BANDS, BAND_SPECTRUM_BINS,
    BAND_SPECTRUM_HIGH_HZ, BAND_SPECTRUM_LOW_HZ,
};
use foniq_dsp::imager::{crossovers, param, IMAGER_PARAMS, WIDTH_PARAMS};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::canvas;
use iced::{mouse, Color, Point, Rectangle, Renderer, Size, Theme};

use crate::message::Message;
use crate::theme as th;
use crate::widgets::plot_points::{self, Edit, PlotPoints, PointDrag};

/// The widest a band can be set, as the DSP does.
const MAX_WIDTH: f32 = 2.0;
/// Share of the plot's height the width curve takes.
const CURVE_SHARE: f32 = 0.34;
/// Room under the curve for the band names.
const NAME_H: f32 = 13.0;
/// The narrowest a scope can be and still carry its name.
const NAME_MIN_W: f32 = 44.0;
/// Within this of 1 a dragged width snaps to it.
const SNAP: f32 = 0.04;
/// The sample rate the crossovers are read at when drawn.
const DISPLAY_RATE: f32 = 48_000.0;
const BAND_NAMES: [&str; BAND_SPECTRUM_BANDS] = ["Low", "Low-Mid", "High-Mid", "High"];

pub struct ImagerPlot<'a> {
    pub edit: Edit,
    pub params: &'a [f32],
    pub accent: Color,
    pub spectra: Option<&'a BandSpectraMeter>,
}

/// Where the plot's two parts sit in `size`.
struct Layout {
    curve: Rectangle,
    scopes: Rectangle,
}

fn layout(size: Size) -> Layout {
    let inner = Rectangle::new(
        Point::new(8.0, 4.0),
        Size::new((size.width - 16.0).max(1.0), (size.height - 8.0).max(1.0)),
    );
    let curve_h = (inner.height * CURVE_SHARE)
        .max(14.0)
        .min(inner.height * 0.6);
    Layout {
        curve: Rectangle::new(inner.position(), Size::new(inner.width, curve_h)),
        scopes: Rectangle::new(
            Point::new(inner.x, inner.y + curve_h + 4.0),
            Size::new(inner.width, (inner.height - curve_h - 4.0).max(1.0)),
        ),
    }
}

fn value(params: &[f32], index: usize) -> f32 {
    params
        .get(index)
        .copied()
        .filter(|value| value.is_finite())
        .unwrap_or(IMAGER_PARAMS[index].default)
}

/// Where `hz` falls across `area`, on the log axis the bins share.
fn x_of(area: Rectangle, hz: f32) -> f32 {
    let fraction = (hz.clamp(BAND_SPECTRUM_LOW_HZ, BAND_SPECTRUM_HIGH_HZ) / BAND_SPECTRUM_LOW_HZ)
        .ln()
        / (BAND_SPECTRUM_HIGH_HZ / BAND_SPECTRUM_LOW_HZ).ln();
    area.x + area.width * fraction
}

fn hz_at(area: Rectangle, x: f32) -> f32 {
    let fraction = plot_points::fraction_x(area, x);
    BAND_SPECTRUM_LOW_HZ * (BAND_SPECTRUM_HIGH_HZ / BAND_SPECTRUM_LOW_HZ).powf(fraction)
}

/// The edges of the four bands, in hertz: the plot's ends and the three
/// crossovers.
fn edges(params: &[f32]) -> [f32; BAND_SPECTRUM_BANDS + 1] {
    let [first, second, third] = crossovers(params, DISPLAY_RATE);
    [
        BAND_SPECTRUM_LOW_HZ,
        first,
        second,
        third,
        BAND_SPECTRUM_HIGH_HZ,
    ]
}

fn width_y(curve: Rectangle, width: f32) -> f32 {
    curve.y + curve.height * (1.0 - (width / MAX_WIDTH).clamp(0.0, 1.0))
}

fn hz_label(hz: f32) -> String {
    if hz >= 1_000.0 {
        format!("{:.1}k", hz / 1_000.0)
    } else {
        format!("{hz:.0}")
    }
}

/// What the scopes say while they have nothing to show (a bypassed device, a
/// track other than the chosen one, or nothing heard yet), so an empty scope
/// is not taken for a silent signal. Nothing on a plot too narrow for it.
fn scope_note(has_reading: bool, width: f32) -> Option<&'static str> {
    const NOTE: &str = "No reading: bypassed, not the selected track, or nothing heard yet";
    (!has_reading && width >= 330.0).then_some(NOTE)
}

fn text(
    frame: &mut canvas::Frame,
    content: String,
    at: Point,
    color: Color,
    horizontal: Horizontal,
) {
    frame.fill_text(canvas::Text {
        content,
        position: at,
        color,
        size: 9.0.into(),
        horizontal_alignment: horizontal,
        vertical_alignment: Vertical::Center,
        ..canvas::Text::default()
    });
}

impl canvas::Program<Message> for ImagerPlot<'_> {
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
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), th::bg_dark());
        let Layout { curve, scopes } = layout(bounds.size());
        let edges = edges(self.params);
        let grid = th::with_alpha(th::border(), 0.45);

        // The unity line of the curve.
        let unity = width_y(curve, 1.0);
        frame.stroke(
            &canvas::Path::line(
                Point::new(curve.x, unity),
                Point::new(curve.x + curve.width, unity),
            ),
            canvas::Stroke::default().with_color(grid).with_width(1.0),
        );

        // The stepped curve: a plateau per band at its width.
        for band in 0..BAND_SPECTRUM_BANDS {
            let (left, right) = (x_of(curve, edges[band]), x_of(curve, edges[band + 1]));
            let y = width_y(curve, value(self.params, WIDTH_PARAMS[band]));
            let base = curve.y + curve.height;
            frame.fill_rectangle(
                Point::new(left, y),
                Size::new((right - left).max(0.0), (base - y).max(0.0)),
                th::with_alpha(self.accent, 0.16),
            );
            frame.stroke(
                &canvas::Path::line(Point::new(left, y), Point::new(right, y)),
                canvas::Stroke::default()
                    .with_color(self.accent)
                    .with_width(1.5),
            );
        }

        // The scopes, one under each plateau.
        let base = scopes.y + scopes.height;
        let floor_y = |fraction: f32| base - (scopes.height - NAME_H).max(1.0) * fraction;
        for band in 0..BAND_SPECTRUM_BANDS {
            let (left, right) = (x_of(scopes, edges[band]), x_of(scopes, edges[band + 1]));
            frame.stroke(
                &canvas::Path::rectangle(
                    Point::new(left, scopes.y),
                    Size::new((right - left).max(0.0), scopes.height),
                ),
                canvas::Stroke::default().with_color(grid).with_width(1.0),
            );
            for fraction in [0.25, 0.5, 0.75] {
                frame.stroke(
                    &canvas::Path::line(
                        Point::new(left, floor_y(fraction)),
                        Point::new(right, floor_y(fraction)),
                    ),
                    canvas::Stroke::default()
                        .with_color(th::with_alpha(grid, 0.5))
                        .with_width(1.0),
                );
            }
            if let Some(spectra) = self.spectra {
                self.draw_band(
                    &mut frame,
                    scopes,
                    spectra,
                    band,
                    (edges[band], edges[band + 1]),
                    floor_y,
                );
            }
            if right - left >= NAME_MIN_W {
                text(
                    &mut frame,
                    format!(
                        "{}  {}-{}",
                        BAND_NAMES[band],
                        hz_label(edges[band]),
                        hz_label(edges[band + 1])
                    ),
                    Point::new(left + 4.0, scopes.y + NAME_H / 2.0),
                    th::text_dim(),
                    Horizontal::Left,
                );
            }
        }
        if let Some(note) = scope_note(self.spectra.is_some(), scopes.width) {
            text(
                &mut frame,
                note.to_string(),
                Point::new(
                    scopes.x + scopes.width / 2.0,
                    scopes.y + NAME_H + (scopes.height - NAME_H) / 2.0,
                ),
                th::text_dim(),
                Horizontal::Center,
            );
        }
        // The crossovers run through both parts.
        for &hz in &edges[1..=3] {
            let x = x_of(curve, hz);
            frame.stroke(
                &canvas::Path::line(Point::new(x, curve.y), Point::new(x, base)),
                canvas::Stroke::default()
                    .with_color(th::with_alpha(self.accent, 0.55))
                    .with_width(1.0),
            );
        }
        plot_points::draw(self, state, &mut frame, bounds, cursor, self.accent);
        // The value under the pointer's point, or the dragged one.
        let points = plot_points::points_for(self, bounds.size());
        let lit = state.dragging().or_else(|| {
            cursor
                .position_in(bounds)
                .and_then(|at| plot_points::nearest(&points, at))
        });
        if let Some(index) = lit {
            let content = if index < 3 {
                format!("{} Hz", edges[index + 1].round())
            } else {
                format!("x{:.2}", value(self.params, WIDTH_PARAMS[index - 3]))
            };
            if let Some(point) = points.get(index) {
                let right_half = point.x > bounds.width * 0.5;
                text(
                    &mut frame,
                    content,
                    Point::new(
                        point.x + if right_half { -9.0 } else { 9.0 },
                        point.y.max(curve.y + 6.0),
                    ),
                    th::text(),
                    if right_half {
                        Horizontal::Right
                    } else {
                        Horizontal::Left
                    },
                );
            }
        }
        vec![frame.into_geometry()]
    }
}

impl ImagerPlot<'_> {
    /// The bars of `band` within its scope.
    fn draw_band(
        &self,
        frame: &mut canvas::Frame,
        scopes: Rectangle,
        spectra: &BandSpectraMeter,
        band: usize,
        (low, high): (f32, f32),
        floor_y: impl Fn(f32) -> f32,
    ) {
        let Some(levels) = spectra.levels.get(band) else {
            return;
        };
        let bottom = floor_y(0.0);
        for (bin, &level) in levels.iter().enumerate().take(BAND_SPECTRUM_BINS) {
            let (from, to) = (band_spectrum_edge(bin), band_spectrum_edge(bin + 1));
            // A bin belongs to the band its centre lies in.
            let centre = (from * to).sqrt();
            if level == 0 || centre < low || centre >= high {
                continue;
            }
            let (left, right) = (x_of(scopes, from), x_of(scopes, to));
            let top = floor_y(f32::from(level) / 255.0);
            frame.fill_rectangle(
                Point::new(left, top),
                Size::new((right - left).max(1.0), (bottom - top).max(0.0)),
                th::with_alpha(self.accent, 0.35 + 0.55 * f32::from(level) / 255.0),
            );
        }
    }
}

/// The three crossover handles, then the four width handles.
impl PlotPoints for ImagerPlot<'_> {
    fn edit(&self) -> Edit {
        self.edit
    }

    fn points(&self, size: Size) -> Vec<Point> {
        let Layout { curve, .. } = layout(size);
        let edges = edges(self.params);
        let mut points: Vec<Point> = (1..=3)
            .map(|edge| Point::new(x_of(curve, edges[edge]), curve.y + 5.0))
            .collect();
        for band in 0..BAND_SPECTRUM_BANDS {
            let centre = (edges[band] * edges[band + 1]).sqrt();
            points.push(Point::new(
                x_of(curve, centre),
                width_y(curve, value(self.params, WIDTH_PARAMS[band])),
            ));
        }
        points
    }

    fn dragged(&self, size: Size, index: usize, at: Point) -> Vec<(usize, f32)> {
        let Layout { curve, .. } = layout(size);
        if index < 3 {
            let parameter = param::XOVER_1 + index;
            let descriptor = &IMAGER_PARAMS[parameter];
            // Kept between its neighbours, as the DSP orders them.
            let edges = edges(self.params);
            let lowest = descriptor.min.max(edges[index] * 1.2);
            let highest = descriptor.max.min(edges[index + 2] / 1.2);
            if lowest > highest {
                return Vec::new();
            }
            let hz = hz_at(curve, at.x).clamp(lowest, highest);
            return vec![(parameter, hz.round())];
        }
        let Some(&parameter) = WIDTH_PARAMS.get(index - 3) else {
            return Vec::new();
        };
        let fraction = 1.0 - plot_points::fraction_y(curve, at.y);
        let width = fraction * MAX_WIDTH;
        let width = if (width - 1.0).abs() < SNAP {
            1.0
        } else {
            (width * 100.0).round() / 100.0
        };
        vec![(parameter, width.clamp(0.0, MAX_WIDTH))]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> Vec<f32> {
        IMAGER_PARAMS.iter().map(|p| p.default).collect()
    }

    fn plot(params: &[f32]) -> ImagerPlot<'_> {
        ImagerPlot {
            edit: None,
            params,
            accent: Color::WHITE,
            spectra: None,
        }
    }

    #[test]
    fn empty_scopes_say_why_and_scopes_with_a_reading_say_nothing() {
        assert!(scope_note(false, 500.0).is_some());
        assert_eq!(scope_note(true, 500.0), None);
        assert_eq!(scope_note(false, 200.0), None);
    }

    #[test]
    fn there_is_a_handle_for_every_crossover_and_band() {
        let params = defaults();
        let points = plot(&params).points(Size::new(500.0, 200.0));
        assert_eq!(points.len(), 3 + BAND_SPECTRUM_BANDS);
        assert!(points.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
        // Crossovers run left to right.
        assert!(points[0].x < points[1].x && points[1].x < points[2].x);
    }

    #[test]
    fn dragging_a_crossover_sets_its_frequency_between_its_neighbours() {
        let params = defaults();
        let size = Size::new(500.0, 200.0);
        let plot = plot(&params);
        // Far left: stopped by its own minimum and the plot's start.
        let set = plot.dragged(size, 0, Point::new(-50.0, 10.0));
        assert_eq!(set[0].0, param::XOVER_1);
        assert!(set[0].1 >= IMAGER_PARAMS[param::XOVER_1].min);
        // Far right: stopped below the next crossover.
        let set = plot.dragged(size, 0, Point::new(10_000.0, 10.0));
        assert!(set[0].1 <= params[param::XOVER_2] / 1.2 + 1.0, "{set:?}");
        // The point under a crossover reads back as that frequency.
        let at = plot.points(size)[1];
        let set = plot.dragged(size, 1, at);
        assert!((set[0].1 - params[param::XOVER_2]).abs() < 30.0, "{set:?}");
    }

    #[test]
    fn dragging_a_plateau_sets_its_width_and_snaps_to_one() {
        let params = defaults();
        let size = Size::new(500.0, 200.0);
        let plot = plot(&params);
        let top = layout(size).curve.y;
        let set = plot.dragged(size, 5, Point::new(0.0, top - 100.0));
        assert_eq!(set, vec![(param::WIDTH_HIGH_MID, 2.0)]);
        let set = plot.dragged(size, 3, Point::new(0.0, 5_000.0));
        assert_eq!(set, vec![(param::WIDTH_LOW, 0.0)]);
        let one = plot.points(size)[3];
        assert_eq!(plot.dragged(size, 3, one), vec![(param::WIDTH_LOW, 1.0)]);
        assert!(plot.dragged(size, 99, one).is_empty());
    }

    #[test]
    fn hostile_parameters_and_tiny_sizes_draw_nothing_wrong() {
        let hostile = [f32::NAN, f32::INFINITY, -1.0];
        let plot = plot(&hostile);
        for size in [
            Size::new(0.0, 0.0),
            Size::new(1.0, 1.0),
            Size::new(30.0, 20.0),
        ] {
            assert!(plot
                .points(size)
                .iter()
                .all(|p| !p.x.is_nan() && !p.y.is_nan()));
            plot.dragged(size, 0, Point::new(3.0, 3.0));
        }
    }
}
