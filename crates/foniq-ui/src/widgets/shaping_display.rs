//! Plots for the Tremolo, DeEsser and Transient Shaper cards, each drawn
//! from the effect's own maths: the level over one second, the band the
//! DeEsser cuts at its full Range, and the gain a drum hit is given. Their
//! points move as the knobs do.

use iced::alignment::Horizontal;
use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

use crate::message::Message;
use crate::spectrum::{freq_to_norm, norm_to_freq};
use crate::theme as th;
use crate::widgets::phaser_display::{area, grid, label, panel};
use crate::widgets::plot_points::{self, fraction_x, fraction_y, Edit, PlotPoints, PointDrag};

fn value(params: &[f32], descriptors: &[foniq_core::effect::ParamDescriptor], i: usize) -> f32 {
    params.get(i).copied().unwrap_or(descriptors[i].default)
}

fn stroke(color: Color, width: f32) -> canvas::Stroke<'static> {
    canvas::Stroke::default()
        .with_color(color)
        .with_width(width)
        .with_line_join(canvas::LineJoin::Round)
}

fn line_through(points: &[Point]) -> canvas::Path {
    canvas::Path::new(|builder| {
        for (index, point) in points.iter().enumerate() {
            if index == 0 {
                builder.move_to(*point);
            } else {
                builder.line_to(*point);
            }
        }
    })
}

/// A filled area under `points` down to `base`.
fn area_under(points: &[Point], base: f32) -> canvas::Path {
    canvas::Path::new(|builder| {
        if let (Some(first), Some(last)) = (points.first(), points.last()) {
            builder.move_to(Point::new(first.x, base));
            for point in points {
                builder.line_to(*point);
            }
            builder.line_to(Point::new(last.x, base));
            builder.close();
        }
    })
}

/// The canvas plumbing every plot here shares.
macro_rules! plot_program {
    ($plot:ty) => {
        impl canvas::Program<Message> for $plot {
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
                panel(&mut frame, bounds.size());
                self.paint(&mut frame, bounds.size());
                plot_points::draw(self, state, &mut frame, bounds, cursor, self.accent);
                vec![frame.into_geometry()]
            }
        }
    };
}

/// The Tremolo's level over one second, the right channel dimmer.
pub struct TremoloPlot<'a> {
    pub edit: Edit,
    pub params: &'a [f32],
    pub accent: Color,
    /// The song's tempo, for a Sync that locks the cycle to it.
    pub bpm: f64,
}

const TREMOLO_SPAN: f32 = 1.0;

impl TremoloPlot<'_> {
    fn get(&self, index: usize) -> f32 {
        value(self.params, foniq_dsp::tremolo::TREMOLO_PARAMS, index)
    }

    fn paint(&self, frame: &mut canvas::Frame, size: Size) {
        let (plot, labels) = area(size);
        let y = |level: f32| plot.y + plot.height * (1.0 - level.clamp(0.0, 1.0));
        for level in [0.0, 0.5, 1.0] {
            let at = y(level);
            frame.stroke(
                &canvas::Path::line(Point::new(plot.x, at), Point::new(plot.x + plot.width, at)),
                stroke(grid(), 1.0),
            );
            if labels {
                label(
                    frame,
                    format!("{:.0}", level * 100.0),
                    Point::new(plot.x - 4.0, at),
                    Horizontal::Right,
                );
            }
        }
        if labels {
            for (seconds, text) in [(0.5, "0.5"), (1.0, "1 s")] {
                let x = plot.x + plot.width * seconds / TREMOLO_SPAN;
                label(
                    frame,
                    text.into(),
                    Point::new(
                        x - if seconds == 1.0 { 8.0 } else { 0.0 },
                        plot.y + plot.height + 8.0,
                    ),
                    Horizontal::Center,
                );
            }
        }
        let steps = (plot.width as usize).clamp(64, 600);
        let curve = |channel: usize| -> Vec<Point> {
            (0..=steps)
                .map(|step| {
                    let seconds = TREMOLO_SPAN * step as f32 / steps as f32;
                    let levels = foniq_dsp::tremolo::levels_at(self.params, self.bpm, seconds);
                    Point::new(
                        plot.x + plot.width * step as f32 / steps as f32,
                        y(levels[channel]),
                    )
                })
                .collect()
        };
        let left = curve(0);
        frame.stroke(
            &line_through(&curve(1)),
            stroke(th::with_alpha(th::text_dim(), 0.7), 1.0),
        );
        frame.fill(
            &area_under(&left, plot.y + plot.height),
            th::with_alpha(self.accent, 0.16),
        );
        frame.stroke(&line_through(&left), stroke(self.accent, 1.5));
    }
}

/// The end of the first cycle sets Rate; its dip sets Depth.
impl PlotPoints for TremoloPlot<'_> {
    fn edit(&self) -> Edit {
        self.edit
    }

    fn points(&self, size: Size) -> Vec<Point> {
        use foniq_dsp::tremolo::param;
        let (plot, _) = area(size);
        let cycle =
            ((1.0 / foniq_dsp::tremolo::rate_hz(self.params, self.bpm)) as f32).min(TREMOLO_SPAN);
        vec![
            Point::new(plot.x + plot.width * cycle / TREMOLO_SPAN, plot.y),
            Point::new(
                plot.x + plot.width * 0.5 * cycle / TREMOLO_SPAN,
                plot.y + plot.height * self.get(param::DEPTH),
            ),
        ]
    }

    fn dragged(&self, size: Size, index: usize, at: Point) -> Vec<(usize, f32)> {
        use foniq_dsp::tremolo::{param, TREMOLO_PARAMS};
        let (plot, _) = area(size);
        if index == 0 {
            // Locked to the song, the cycle's length is Sync's, not Rate's.
            if self.get(param::SYNC) >= 0.5 {
                return Vec::new();
            }
            let cycle = (fraction_x(plot, at.x) * TREMOLO_SPAN).max(0.01);
            let range = &TREMOLO_PARAMS[param::RATE];
            vec![(param::RATE, (1.0 / cycle).clamp(range.min, range.max))]
        } else {
            vec![(param::DEPTH, fraction_y(plot, at.y))]
        }
    }
}

plot_program!(TremoloPlot<'_>);

/// The band the DeEsser takes off at its full Range.
pub struct DeEsserPlot<'a> {
    pub edit: Edit,
    pub params: &'a [f32],
    pub accent: Color,
    /// What the device is taking off now, in dB, for the live bar.
    pub reduction_db: f32,
}

const DE_ESSER_FLOOR: f32 = -24.0;

impl DeEsserPlot<'_> {
    fn y(plot: Rectangle, db: f32) -> f32 {
        plot.y + plot.height * ((db - 3.0) / (DE_ESSER_FLOOR - 3.0)).clamp(0.0, 1.0)
    }

    fn paint(&self, frame: &mut canvas::Frame, size: Size) {
        let (plot, labels) = area(size);
        for hz in [100.0, 1_000.0, 10_000.0] {
            let x = plot.x + plot.width * freq_to_norm(hz);
            frame.stroke(
                &canvas::Path::line(Point::new(x, plot.y), Point::new(x, plot.y + plot.height)),
                stroke(grid(), 1.0),
            );
            if labels {
                let text = if hz >= 1_000.0 {
                    format!("{}k", hz as u32 / 1_000)
                } else {
                    format!("{hz:.0}")
                };
                label(
                    frame,
                    text,
                    Point::new(x, plot.y + plot.height + 8.0),
                    Horizontal::Center,
                );
            }
        }
        for db in [0.0, -12.0, -24.0] {
            let y = Self::y(plot, db);
            frame.stroke(
                &canvas::Path::line(Point::new(plot.x, y), Point::new(plot.x + plot.width, y)),
                stroke(if db == 0.0 { th::text_muted() } else { grid() }, 1.0),
            );
            if labels {
                label(
                    frame,
                    format!("{db:.0}"),
                    Point::new(plot.x - 4.0, y),
                    Horizontal::Right,
                );
            }
        }
        let steps = (plot.width as usize).clamp(64, 400);
        let curve: Vec<Point> = (0..=steps)
            .map(|step| {
                let t = step as f32 / steps as f32;
                let db = foniq_dsp::de_esser::reduction_db(self.params, norm_to_freq(t));
                Point::new(plot.x + plot.width * t, Self::y(plot, db))
            })
            .collect();
        frame.fill(
            &area_under(&curve, Self::y(plot, 0.0)),
            th::with_alpha(self.accent, 0.16),
        );
        frame.stroke(&line_through(&curve), stroke(self.accent, 1.5));
        // What it takes off right now, as a bar at the band's centre.
        if self.reduction_db.is_finite() && self.reduction_db > 0.05 {
            let hz = value(
                self.params,
                foniq_dsp::de_esser::DE_ESSER_PARAMS,
                foniq_dsp::de_esser::param::FREQUENCY,
            );
            let x = plot.x + plot.width * freq_to_norm(hz);
            let (top, bottom) = (Self::y(plot, 0.0), Self::y(plot, -self.reduction_db));
            frame.fill_rectangle(
                Point::new(x - 4.0, top),
                Size::new(8.0, (bottom - top).max(0.0)),
                th::with_alpha(th::text(), 0.55),
            );
        }
    }
}

/// The band's centre: across sets Frequency, down sets Range.
impl PlotPoints for DeEsserPlot<'_> {
    fn edit(&self) -> Edit {
        self.edit
    }

    fn points(&self, size: Size) -> Vec<Point> {
        use foniq_dsp::de_esser::{param, DE_ESSER_PARAMS};
        let (plot, _) = area(size);
        let hz = value(self.params, DE_ESSER_PARAMS, param::FREQUENCY);
        let range = value(self.params, DE_ESSER_PARAMS, param::RANGE);
        vec![Point::new(
            plot.x + plot.width * freq_to_norm(hz),
            Self::y(plot, -range),
        )]
    }

    fn dragged(&self, size: Size, _index: usize, at: Point) -> Vec<(usize, f32)> {
        use foniq_dsp::de_esser::{param, DE_ESSER_PARAMS};
        let (plot, _) = area(size);
        let hz = norm_to_freq(fraction_x(plot, at.x));
        let db = 3.0 + fraction_y(plot, at.y) * (DE_ESSER_FLOOR - 3.0);
        let (f, r) = (
            &DE_ESSER_PARAMS[param::FREQUENCY],
            &DE_ESSER_PARAMS[param::RANGE],
        );
        vec![
            (param::FREQUENCY, hz.clamp(f.min, f.max)),
            (param::RANGE, (-db).clamp(r.min, r.max)),
        ]
    }
}

plot_program!(DeEsserPlot<'_>);

/// A drum hit (grey) and the gain the Transient Shaper gives it, on a dB
/// scale whose top half is boost.
pub struct TransientPlot<'a> {
    pub edit: Edit,
    pub params: &'a [f32],
    pub accent: Color,
}

const HIT_SECONDS: f32 = 0.4;
const HIT_RATE: f32 = 2_000.0;
const GAIN_TOP: f32 = 24.0;
const GAIN_FLOOR: f32 = -48.0;
/// Where along the span the Sustain point sits.
const SUSTAIN_AT: f32 = 0.75;

impl TransientPlot<'_> {
    fn get(&self, index: usize) -> f32 {
        value(
            self.params,
            foniq_dsp::transient_shaper::TRANSIENT_SHAPER_PARAMS,
            index,
        )
    }

    fn y(plot: Rectangle, db: f32) -> f32 {
        plot.y + plot.height * ((GAIN_TOP - db) / (GAIN_TOP - GAIN_FLOOR)).clamp(0.0, 1.0)
    }

    fn db_at(plot: Rectangle, y: f32) -> f32 {
        GAIN_TOP - fraction_y(plot, y) * (GAIN_TOP - GAIN_FLOOR)
    }

    /// Where the hit starts, as [`foniq_dsp::transient_shaper::shaped_hit`]
    /// places it.
    fn onset() -> f32 {
        HIT_SECONDS / 10.0
    }

    fn paint(&self, frame: &mut canvas::Frame, size: Size) {
        let (plot, labels) = area(size);
        for db in [GAIN_TOP, 0.0, -24.0] {
            let y = Self::y(plot, db);
            frame.stroke(
                &canvas::Path::line(Point::new(plot.x, y), Point::new(plot.x + plot.width, y)),
                stroke(if db == 0.0 { th::text_muted() } else { grid() }, 1.0),
            );
            if labels {
                label(
                    frame,
                    format!("{db:+.0}"),
                    Point::new(plot.x - 4.0, y),
                    Horizontal::Right,
                );
            }
        }
        let frames = (HIT_SECONDS * HIT_RATE) as usize;
        let hit = foniq_dsp::transient_shaper::shaped_hit(self.params, HIT_RATE, frames);
        let x = |frame: usize| plot.x + plot.width * frame as f32 / frames as f32;
        let db = |level: f32| 20.0 * level.max(1e-4).log10();
        let dry: Vec<Point> = hit
            .iter()
            .enumerate()
            .map(|(f, (l, _))| Point::new(x(f), Self::y(plot, db(*l))))
            .collect();
        let shaped: Vec<Point> = hit
            .iter()
            .enumerate()
            .map(|(f, (l, g))| Point::new(x(f), Self::y(plot, db(*l) + g)))
            .collect();
        let gain: Vec<Point> = hit
            .iter()
            .enumerate()
            .map(|(f, (_, g))| Point::new(x(f), Self::y(plot, *g)))
            .collect();
        let floor = plot.y + plot.height;
        frame.fill(
            &area_under(&dry, floor),
            th::with_alpha(th::text_muted(), 0.14),
        );
        frame.fill(
            &area_under(&shaped, floor),
            th::with_alpha(self.accent, 0.16),
        );
        frame.stroke(&line_through(&shaped), stroke(self.accent, 1.5));
        frame.stroke(
            &line_through(&gain),
            stroke(th::with_alpha(th::text_dim(), 0.8), 1.0),
        );
        if labels {
            label(
                frame,
                "Gain".into(),
                Point::new(plot.x + plot.width - 2.0, Self::y(plot, 0.0) - 7.0),
                Horizontal::Right,
            );
        }
    }
}

/// Attack at the end of its Length, Sustain on the tail; up and down set
/// each gain, across sets Length.
impl PlotPoints for TransientPlot<'_> {
    fn edit(&self) -> Edit {
        self.edit
    }

    fn points(&self, size: Size) -> Vec<Point> {
        use foniq_dsp::transient_shaper::param;
        let (plot, _) = area(size);
        let length = self.get(param::LENGTH) / 1_000.0;
        let attack_x = plot.x + plot.width * ((Self::onset() + length) / HIT_SECONDS).min(1.0);
        vec![
            Point::new(attack_x, Self::y(plot, self.get(param::ATTACK))),
            Point::new(
                plot.x + plot.width * SUSTAIN_AT,
                Self::y(plot, self.get(param::SUSTAIN)),
            ),
        ]
    }

    fn dragged(&self, size: Size, index: usize, at: Point) -> Vec<(usize, f32)> {
        use foniq_dsp::transient_shaper::{param, TRANSIENT_SHAPER_PARAMS};
        let (plot, _) = area(size);
        let clamp = |index: usize, value: f32| {
            let range = &TRANSIENT_SHAPER_PARAMS[index];
            (index, value.clamp(range.min, range.max))
        };
        let db = Self::db_at(plot, at.y);
        if index == 0 {
            let length = (fraction_x(plot, at.x) * HIT_SECONDS - Self::onset()) * 1_000.0;
            vec![clamp(param::ATTACK, db), clamp(param::LENGTH, length)]
        } else {
            vec![clamp(param::SUSTAIN, db)]
        }
    }
}

plot_program!(TransientPlot<'_>);

#[cfg(test)]
mod tests {
    use super::*;

    fn edit() -> Edit {
        Some((
            foniq_core::id::TrackId::new(),
            foniq_core::id::EffectId::new(),
        ))
    }

    /// Dragging each point to where it already sits sets what it shows.
    fn round_trip<P: PlotPoints>(plot: &P, params: &[f32]) {
        let size = Size::new(320.0, 120.0);
        for (index, point) in plot.points(size).into_iter().enumerate() {
            for (param, value) in plot.dragged(size, index, point) {
                let tolerance = 0.02 * params[param].abs().max(1.0);
                assert!(
                    (value - params[param]).abs() < tolerance,
                    "point {index} param {param}: {value} vs {}",
                    params[param]
                );
            }
        }
    }

    #[test]
    fn every_point_reads_back_its_own_settings() {
        let mut tremolo: Vec<f32> = foniq_dsp::tremolo::TREMOLO_PARAMS
            .iter()
            .map(|d| d.default)
            .collect();
        tremolo[foniq_dsp::tremolo::param::RATE] = 3.0;
        round_trip(
            &TremoloPlot {
                edit: edit(),
                params: &tremolo,
                accent: Color::WHITE,
                bpm: 120.0,
            },
            &tremolo,
        );
        let de_esser: Vec<f32> = foniq_dsp::de_esser::DE_ESSER_PARAMS
            .iter()
            .map(|d| d.default)
            .collect();
        round_trip(
            &DeEsserPlot {
                edit: edit(),
                params: &de_esser,
                accent: Color::WHITE,
                reduction_db: 3.0,
            },
            &de_esser,
        );
        let mut shaper: Vec<f32> = foniq_dsp::transient_shaper::TRANSIENT_SHAPER_PARAMS
            .iter()
            .map(|d| d.default)
            .collect();
        shaper[0] = 8.0;
        shaper[2] = -6.0;
        round_trip(
            &TransientPlot {
                edit: edit(),
                params: &shaper,
                accent: Color::WHITE,
            },
            &shaper,
        );
        let mut tape: Vec<f32> = foniq_dsp::tape::TAPE_PARAMS
            .iter()
            .map(|d| d.default)
            .collect();
        tape[foniq_dsp::tape::param::WOW] = 0.4;
        tape[foniq_dsp::tape::param::FLUTTER] = 0.7;
        let drift = crate::widgets::color_fx_display::DriftPlot {
            edit: edit(),
            params: &tape,
            accent: Color::WHITE,
        };
        round_trip(&drift, &tape);
    }
}
