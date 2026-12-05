//! The Duck card's plot: the gain the effect applies over one synced cycle,
//! or over one sidechain hit, drawn from the effect's own curve over the input
//! heard along the same span, faint as it came and brighter as it leaves.

use foniq_core::effect::{ScopeMeter, SCOPE_SLICES};
use foniq_dsp::duck::{self, band, param, trigger, DUCK_PARAMS, RATE_BEATS};
use iced::alignment::Horizontal;
use iced::mouse;
use iced::widget::canvas;
use iced::{Point, Rectangle, Renderer, Theme};

use crate::message::Message;
use crate::theme as th;
use crate::widgets::phaser_display::{area, grid, label, panel, time_label, LABEL_H, LABEL_W};

pub struct DuckPlot<'a> {
    /// The device a drag of the plot's points edits.
    pub edit: crate::widgets::plot_points::Edit,
    pub params: &'a [f32],
    pub bpm: f64,
    pub accent: iced::Color,
    pub scope: Option<ScopeMeter>,
}

fn value(params: &[f32], index: usize) -> f32 {
    params
        .get(index)
        .copied()
        .unwrap_or(DUCK_PARAMS[index].default)
}

/// Seconds the plot spans: one synced cycle, or a hit from its attack to
/// the end of its release.
fn span_seconds(params: &[f32], bpm: f64) -> f32 {
    if value(params, param::TRIGGER).round() as usize == trigger::SYNC {
        let rate = (value(params, param::RATE).round() as usize).min(RATE_BEATS.len() - 1);
        (RATE_BEATS[rate] * 60.0 / bpm.max(1.0)) as f32
    } else {
        (value(params, param::ATTACK) + value(params, param::HOLD) + value(params, param::RELEASE))
            * 0.001
    }
}

/// The applied gain, from 0 to 1, a share `position` of the way across.
fn gain_at(params: &[f32], bpm: f64, position: f32) -> f32 {
    let curve = value(params, param::CURVE).round() as usize;
    let attack = value(params, param::ATTACK) * 0.001;
    let span = span_seconds(params, bpm);
    let level = if value(params, param::TRIGGER).round() as usize == trigger::SYNC {
        duck::cycle_recovery(curve, position, value(params, param::LENGTH), attack, span)
    } else {
        let at = position * span;
        let held = attack + value(params, param::HOLD) * 0.001;
        if at < attack {
            1.0 - at / attack
        } else if at < held {
            0.0
        } else {
            let release = (value(params, param::RELEASE) * 0.001).max(1e-4);
            duck::recovery(curve, (at - held) / release)
        }
    };
    1.0 - value(params, param::AMOUNT) * (1.0 - level)
}

/// Each slice of the input as it came and as the full band leaves it, both
/// from 0 to 1. On the low band only part of it is lowered, which one level
/// cannot say, so only the input is given.
fn waveform(params: &[f32], bpm: f64, scope: &ScopeMeter) -> [(f32, Option<f32>); SCOPE_SLICES] {
    let full_band = value(params, param::BAND).round() as usize == band::FULL;
    std::array::from_fn(|slice| {
        let heard = f32::from(scope.peaks[slice]) / 255.0;
        let middle = (slice as f32 + 0.5) / SCOPE_SLICES as f32;
        (
            heard,
            full_band.then(|| heard * gain_at(params, bpm, middle)),
        )
    })
}

/// The bottom of the dip sets Amount (up and down); synced, the end of the
/// recovery sets Length (across), as their knobs do.
impl crate::widgets::plot_points::PlotPoints for DuckPlot<'_> {
    fn edit(&self) -> crate::widgets::plot_points::Edit {
        self.edit
    }

    fn points(&self, size: iced::Size) -> Vec<Point> {
        let (plot, _) = area(size);
        let y = |gain: f32| plot.y + plot.height * (1.0 - gain.clamp(0.0, 1.0));
        let (position, gain) = (0..=200)
            .map(|step| {
                let position = step as f32 / 200.0;
                (position, gain_at(self.params, self.bpm, position))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((0.0, 1.0));
        let mut points = vec![Point::new(plot.x + plot.width * position, y(gain))];
        if value(self.params, param::TRIGGER).round() as usize == trigger::SYNC {
            let length = value(self.params, param::LENGTH).clamp(0.0, 1.0);
            points.push(Point::new(plot.x + plot.width * length, plot.y));
        }
        points
    }

    fn dragged(&self, size: iced::Size, index: usize, at: Point) -> Vec<(usize, f32)> {
        use crate::widgets::plot_points::{fraction_x, fraction_y};
        let (plot, _) = area(size);
        if index == 0 {
            vec![(param::AMOUNT, fraction_y(plot, at.y))]
        } else {
            let range = &DUCK_PARAMS[param::LENGTH];
            vec![(
                param::LENGTH,
                fraction_x(plot, at.x).clamp(range.min, range.max),
            )]
        }
    }
}

impl canvas::Program<Message> for DuckPlot<'_> {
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
        let y = |gain: f32| plot.y + plot.height * (1.0 - gain.clamp(0.0, 1.0));
        for percent in [0, 50, 100] {
            let level = y(percent as f32 / 100.0);
            frame.stroke(
                &canvas::Path::line(
                    Point::new(plot.x, level),
                    Point::new(plot.x + plot.width, level),
                ),
                canvas::Stroke::default().with_color(grid()).with_width(1.0),
            );
            if labels {
                label(
                    &mut frame,
                    format!("{percent}"),
                    Point::new(LABEL_W - 4.0, level),
                    Horizontal::Right,
                );
            }
        }
        if let Some(scope) = &self.scope {
            let width = plot.width / SCOPE_SLICES as f32;
            let middle = plot.y + plot.height / 2.0;
            for (slice, (heard, left)) in waveform(self.params, self.bpm, scope)
                .into_iter()
                .enumerate()
            {
                let x = plot.x + slice as f32 * width;
                let mut bar = |level: f32, color: iced::Color| {
                    let height = level * plot.height;
                    if height >= 0.5 {
                        frame.fill_rectangle(
                            Point::new(x, middle - height / 2.0),
                            iced::Size::new((width - 0.5).max(1.0), height),
                            color,
                        );
                    }
                };
                bar(heard, th::with_alpha(th::text_dim(), 0.28));
                if let Some(left) = left {
                    bar(left, th::with_alpha(self.accent, 0.45));
                }
            }
        }
        let span = span_seconds(self.params, self.bpm);
        if labels {
            for (position, horizontal) in [
                (0.0f32, Horizontal::Left),
                (0.5, Horizontal::Center),
                (1.0, Horizontal::Right),
            ] {
                label(
                    &mut frame,
                    time_label(span * position, position == 1.0),
                    Point::new(
                        plot.x + plot.width * position,
                        plot.y + plot.height + LABEL_H / 2.0 + 1.0,
                    ),
                    horizontal,
                );
            }
        }
        const STEPS: usize = 240;
        let point = |step: usize| {
            let position = step as f32 / STEPS as f32;
            // The last point stays inside the cycle, which wraps at 1.
            let inside = position.min(0.999_9);
            Point::new(
                plot.x + position * plot.width,
                y(gain_at(self.params, self.bpm, inside)),
            )
        };
        let trace = |builder: &mut canvas::path::Builder| {
            builder.move_to(point(0));
            for step in 1..=STEPS {
                builder.line_to(point(step));
            }
        };
        frame.fill(
            &canvas::Path::new(|builder| {
                trace(builder);
                builder.line_to(Point::new(plot.x + plot.width, y(0.0)));
                builder.line_to(Point::new(plot.x, y(0.0)));
                builder.close();
            }),
            th::with_alpha(self.accent, 0.18),
        );
        frame.stroke(
            &canvas::Path::new(trace),
            canvas::Stroke::default()
                .with_color(self.accent)
                .with_width(2.0),
        );
        crate::widgets::plot_points::draw(self, state, &mut frame, bounds, cursor, self.accent);
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> Vec<f32> {
        DUCK_PARAMS.iter().map(|d| d.default).collect()
    }

    #[test]
    fn a_synced_plot_spans_the_chosen_note_at_the_tempo() {
        let mut params = params();
        assert!((span_seconds(&params, 120.0) - 0.5).abs() < 1e-6);
        params[param::RATE] = 0.0;
        assert!((span_seconds(&params, 120.0) - 2.0).abs() < 1e-6);
    }

    #[test]
    fn the_waveform_is_lowered_by_the_curve_over_the_full_band_only() {
        let scope = ScopeMeter {
            peaks: [255; SCOPE_SLICES],
            head: 0,
        };
        let mut params = params();
        let drawn = waveform(&params, 120.0, &scope);
        assert!(drawn.iter().all(|&(heard, _)| heard == 1.0));
        assert!(drawn[2].1.unwrap() < drawn[SCOPE_SLICES - 1].1.unwrap());
        params[param::BAND] = band::LOW as f32;
        assert!(waveform(&params, 120.0, &scope)
            .iter()
            .all(|&(_, left)| left.is_none()));
    }

    #[test]
    fn the_gain_bottoms_out_at_what_the_amount_leaves_and_comes_back() {
        for trigger in [trigger::SYNC, trigger::SIDECHAIN] {
            let mut params = params();
            params[param::TRIGGER] = trigger as f32;
            let attack_end = params[param::ATTACK] * 0.001 / span_seconds(&params, 120.0);
            let floor = gain_at(&params, 120.0, attack_end);
            assert!((floor - 0.2).abs() < 0.01, "{trigger}: {floor}");
            assert!(gain_at(&params, 120.0, 0.999) > 0.99, "{trigger}");
        }
    }
}
