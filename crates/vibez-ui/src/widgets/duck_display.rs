//! The Duck card's plot: the gain the effect applies over one synced cycle,
//! or over one sidechain hit, drawn from the effect's own curve.

use iced::alignment::Horizontal;
use iced::mouse;
use iced::widget::canvas;
use iced::{Point, Rectangle, Renderer, Theme};
use vibez_dsp::duck::{self, param, trigger, DUCK_PARAMS, RATE_BEATS};

use crate::message::Message;
use crate::theme as th;
use crate::widgets::phaser_display::{area, grid, label, panel, time_label, LABEL_H, LABEL_W};

pub struct DuckPlot<'a> {
    pub params: &'a [f32],
    pub bpm: f64,
    pub accent: iced::Color,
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

impl canvas::Program<Message> for DuckPlot<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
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
