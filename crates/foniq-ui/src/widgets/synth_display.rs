//! The Subtractive Synth's plots, each drawn from the synth itself: an
//! oscillator's wave, the filter's response, an envelope's shape and the
//! LFO.

use foniq_instruments::synth::{lfo, svf_response_db, Waveform};
use foniq_instruments::synth_oscillator::sample;
use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

use crate::message::Message;
use crate::spectrum::{freq_to_norm, norm_to_freq};
use crate::theme as th;

const LABEL_W: f32 = 26.0;
const LABEL_H: f32 = 14.0;
const DISPLAY_RATE: f32 = 48_000.0;

fn grid() -> Color {
    Color {
        a: 0.35,
        ..th::border()
    }
}

fn label(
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

fn panel(frame: &mut canvas::Frame, size: Size) {
    frame.fill(
        &canvas::Path::rounded_rectangle(Point::ORIGIN, size, 3.0.into()),
        th::bg_dark(),
    );
}

/// Axis labels need this much height to sit apart.
const LABELS_MIN_H: f32 = 80.0;

/// The plot's area, with room for axis labels when asked for and tall
/// enough for them.
fn area(size: Size, axes: bool) -> (Rectangle, bool) {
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

fn stroke(frame: &mut canvas::Frame, points: impl Iterator<Item = Point>, color: Color) {
    let path = canvas::Path::new(|builder| {
        for (index, point) in points.enumerate() {
            if index == 0 {
                builder.move_to(point);
            } else {
                builder.line_to(point);
            }
        }
    });
    frame.stroke(
        &path,
        canvas::Stroke::default().with_color(color).with_width(2.0),
    );
}

/// Two cycles of an oscillator's wave.
pub struct WavePlot {
    pub waveform: Waveform,
    pub accent: Color,
}

impl canvas::Program<Message> for WavePlot {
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
        let (plot, _) = area(bounds.size(), false);
        let y = |value: f32| plot.y + plot.height * 0.5 * (1.0 - value * 0.9);
        frame.stroke(
            &canvas::Path::line(
                Point::new(plot.x, y(0.0)),
                Point::new(plot.x + plot.width, y(0.0)),
            ),
            canvas::Stroke::default().with_color(grid()).with_width(1.0),
        );
        let steps = (plot.width as usize).max(8);
        stroke(
            &mut frame,
            (0..=steps).map(|step| {
                let position = step as f32 / steps as f32;
                // A slow enough note that the edge corrections do not show.
                let value = sample(self.waveform, f64::from(2.0 * position).fract(), 1e-4);
                Point::new(plot.x + position * plot.width, y(value))
            }),
            self.accent,
        );
        vec![frame.into_geometry()]
    }
}

/// A filter's gain from 20 Hz to 20 kHz, flat while it is off.
pub struct FilterPlot {
    /// One of the synth's filter types, or `None` when off.
    pub filter_type: Option<usize>,
    pub cutoff: f32,
    pub resonance: f32,
    pub accent: Color,
    /// Where a drag of the cutoff point goes; `None` draws no point.
    pub edit: Option<CutoffEdit>,
}

/// The device parameter the cutoff point sets.
#[derive(Debug, Clone, Copy)]
pub struct CutoffEdit {
    pub track_id: foniq_core::id::TrackId,
    pub slot: crate::domains::device_params::DeviceSlot,
    pub index: usize,
    pub min: f32,
    pub max: f32,
}

impl CutoffEdit {
    pub fn of(
        track_id: foniq_core::id::TrackId,
        device: crate::domains::device_params::DeviceParams<'_>,
        index: usize,
    ) -> Option<Self> {
        let descriptor = device.descriptors.get(index)?;
        Some(Self {
            track_id,
            slot: device.slot,
            index,
            min: descriptor.min,
            max: descriptor.max,
        })
    }
}

/// How close the pointer must come to the cutoff point to take it.
const CUTOFF_REACH: f32 = 9.0;
const FLOOR_DB: f32 = -48.0;

/// A drag of the cutoff point: its undo step.
#[derive(Debug, Default)]
pub struct FilterPlotState {
    drag: Option<crate::state::UndoGestureId>,
}

impl FilterPlot {
    fn response(&self, hz: f32) -> f32 {
        self.filter_type.map_or(0.0, |kind| {
            svf_response_db(kind, self.cutoff, self.resonance, hz, DISPLAY_RATE)
        })
    }

    /// The plot area, and the axis top of the response drawn in it.
    fn axis(&self, size: Size) -> (Rectangle, bool, f32) {
        let (plot, labels) = area(size, true);
        let peak = (0..=160)
            .map(|step| self.response(norm_to_freq(step as f32 / 160.0)))
            .fold(f32::MIN, f32::max);
        (plot, labels, axis_top_db(peak))
    }

    /// The cutoff point, on the curve, when it can be dragged.
    fn cutoff_point(&self, size: Size) -> Option<Point> {
        self.edit?;
        self.filter_type?;
        let (plot, _, top_db) = self.axis(size);
        let x = plot.x + freq_to_norm(self.cutoff).clamp(0.0, 1.0) * plot.width;
        let db = self.response(self.cutoff).clamp(FLOOR_DB, top_db);
        let y = plot.y + plot.height * (top_db - db) / (top_db - FLOOR_DB);
        Some(Point::new(x, y))
    }

    fn near_cutoff(&self, size: Size, at: Point) -> bool {
        self.cutoff_point(size)
            .is_some_and(|point| point.distance(at) <= CUTOFF_REACH)
    }

    /// The cutoff a drag to `x` gives.
    pub fn dragged_cutoff(&self, size: Size, x: f32) -> Option<(CutoffEdit, f32)> {
        let edit = self.edit?;
        let (plot, _, _) = self.axis(size);
        let position = ((x - plot.x) / plot.width.max(1.0)).clamp(0.0, 1.0);
        let hz = norm_to_freq(position);
        let (low, high) = (edit.min.min(edit.max), edit.max.max(edit.min));
        hz.is_finite().then(|| (edit, hz.clamp(low, high)))
    }
}

/// The top of a filter plot's axis: 0 dB, as in the concept, unless a
/// resonant peak rises above it, then the next 6 dB up.
fn axis_top_db(peak_db: f32) -> f32 {
    if peak_db <= 0.25 {
        0.0
    } else {
        ((peak_db / 6.0).ceil() * 6.0).min(24.0)
    }
}

impl canvas::Program<Message> for FilterPlot {
    type State = FilterPlotState;

    fn update(
        &self,
        state: &mut FilterPlotState,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                match cursor.position_in(bounds) {
                    Some(at) if self.near_cutoff(bounds.size(), at) => {
                        state.drag = Some(crate::state::UndoGestureId::new());
                        (canvas::event::Status::Captured, None)
                    }
                    _ => (canvas::event::Status::Ignored, None),
                }
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (Some(gesture), Some(at)) = (state.drag, cursor.position()) else {
                    return (canvas::event::Status::Ignored, None);
                };
                let Some((edit, hz)) = self.dragged_cutoff(bounds.size(), at.x - bounds.x) else {
                    return (canvas::event::Status::Captured, None);
                };
                (
                    canvas::event::Status::Captured,
                    Some(
                        Message::Devices(edit.slot.set_all(edit.track_id, vec![(edit.index, hz)]))
                            .in_undo_gesture(gesture),
                    ),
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
        state: &FilterPlotState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.drag.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor
            .position_in(bounds)
            .is_some_and(|at| self.near_cutoff(bounds.size(), at))
        {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        state: &FilterPlotState,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        panel(&mut frame, bounds.size());
        let (plot, labels) = area(bounds.size(), true);
        let steps = 160;
        let response: Vec<f32> = (0..=steps)
            .map(|step| {
                let position = step as f32 / steps as f32;
                self.filter_type.map_or(0.0, |kind| {
                    svf_response_db(
                        kind,
                        self.cutoff,
                        self.resonance,
                        norm_to_freq(position),
                        DISPLAY_RATE,
                    )
                })
            })
            .collect();
        let top_db = axis_top_db(response.iter().copied().fold(f32::MIN, f32::max));
        let y = |db: f32| {
            plot.y + plot.height * (top_db - db.clamp(FLOOR_DB, top_db)) / (top_db - FLOOR_DB)
        };
        let mut levels = vec![0.0f32, -12.0, -24.0, -36.0, -48.0];
        if top_db > 0.0 {
            levels.insert(0, top_db);
        }
        for db in levels {
            frame.stroke(
                &canvas::Path::line(
                    Point::new(plot.x, y(db)),
                    Point::new(plot.x + plot.width, y(db)),
                ),
                canvas::Stroke::default().with_color(grid()).with_width(1.0),
            );
            if labels {
                let text = if db > 0.0 {
                    format!("+{db:.0}")
                } else {
                    format!("{db:.0}")
                };
                label(
                    &mut frame,
                    text,
                    Point::new(LABEL_W - 4.0, y(db)),
                    iced::alignment::Horizontal::Right,
                );
            }
        }
        for (hz, text) in [
            (20.0, "20"),
            (100.0, "100"),
            (1_000.0, "1k"),
            (10_000.0, "10k"),
        ] {
            let x = plot.x + freq_to_norm(hz) * plot.width;
            frame.stroke(
                &canvas::Path::line(Point::new(x, plot.y), Point::new(x, plot.y + plot.height)),
                canvas::Stroke::default().with_color(grid()).with_width(1.0),
            );
            if labels {
                label(
                    &mut frame,
                    text.into(),
                    Point::new(x, plot.y + plot.height + LABEL_H / 2.0 + 1.0),
                    iced::alignment::Horizontal::Center,
                );
            }
        }
        let points: Vec<Point> = response
            .iter()
            .enumerate()
            .map(|(step, db)| Point::new(plot.x + plot.width * step as f32 / steps as f32, y(*db)))
            .collect();
        if self.filter_type.is_none() {
            // Off passes everything: a quiet flat line, named.
            stroke(&mut frame, points.into_iter(), th::text_muted());
            frame.fill_text(canvas::Text {
                content: "Off".into(),
                position: Point::new(plot.x + plot.width / 2.0, plot.y + plot.height * 0.55),
                color: th::text_muted(),
                size: 11.0.into(),
                horizontal_alignment: iced::alignment::Horizontal::Center,
                vertical_alignment: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });
            return vec![frame.into_geometry()];
        }
        let area = canvas::Path::new(|builder| {
            builder.move_to(Point::new(plot.x, plot.y + plot.height));
            for point in &points {
                builder.line_to(*point);
            }
            builder.line_to(Point::new(plot.x + plot.width, plot.y + plot.height));
            builder.close();
        });
        frame.fill(
            &area,
            Color {
                a: 0.1,
                ..self.accent
            },
        );
        stroke(&mut frame, points.into_iter(), self.accent);
        if let Some(point) = self.cutoff_point(bounds.size()) {
            let hovered = state.drag.is_some()
                || cursor
                    .position_in(bounds)
                    .is_some_and(|at| point.distance(at) <= CUTOFF_REACH);
            frame.fill(
                &canvas::Path::circle(point, if hovered { 6.0 } else { 5.0 }),
                self.accent,
            );
        }
        vec![frame.into_geometry()]
    }
}

/// Two cycles of the LFO, -1 to 1.
pub struct LfoPlot {
    pub shape: usize,
    pub accent: Color,
}

impl canvas::Program<Message> for LfoPlot {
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
        let (plot, _) = area(bounds.size(), false);
        let y = |value: f32| plot.y + plot.height * 0.5 * (1.0 - value * 0.9);
        frame.stroke(
            &canvas::Path::line(
                Point::new(plot.x, y(0.0)),
                Point::new(plot.x + plot.width, y(0.0)),
            ),
            canvas::Stroke::default().with_color(grid()).with_width(1.0),
        );
        let steps = (plot.width as usize).max(8);
        stroke(
            &mut frame,
            (0..=steps).map(|step| {
                let position = step as f32 / steps as f32;
                let value = lfo(self.shape, f64::from(2.0 * position));
                Point::new(plot.x + position * plot.width, y(value))
            }),
            self.accent,
        );
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filter_axis_tops_out_at_zero_unless_a_peak_rises_above() {
        assert_eq!(axis_top_db(-3.0), 0.0);
        assert_eq!(axis_top_db(0.1), 0.0, "a Butterworth corner is flat");
        assert_eq!(axis_top_db(1.3), 6.0);
        assert_eq!(axis_top_db(13.0), 18.0);
        assert_eq!(axis_top_db(40.0), 24.0);
    }

    fn filter(edit: bool) -> FilterPlot {
        FilterPlot {
            filter_type: Some(0),
            cutoff: 1_000.0,
            resonance: 0.7,
            accent: Color::WHITE,
            edit: edit.then_some(CutoffEdit {
                track_id: foniq_core::id::TrackId::new(),
                slot: crate::domains::device_params::DeviceSlot::DrumPad(2),
                index: 7,
                min: 20.0,
                max: 20_000.0,
            }),
        }
    }

    #[test]
    fn the_cutoff_point_sits_on_the_curve_and_drags_along_the_frequency_axis() {
        let size = Size::new(300.0, 120.0);
        let plot = filter(true);
        let point = plot.cutoff_point(size).expect("a point to drag");
        assert!(plot.near_cutoff(size, point));
        assert!(!plot.near_cutoff(size, Point::new(point.x + 40.0, point.y)));
        let (rect, _, _) = plot.axis(size);
        let (edit, hz) = plot.dragged_cutoff(size, point.x).unwrap();
        assert_eq!(edit.index, 7);
        assert!((hz / 1_000.0 - 1.0).abs() < 0.01, "{hz}");
        // Past either end the cutoff stops at its range.
        assert_eq!(plot.dragged_cutoff(size, rect.x - 50.0).unwrap().1, 20.0);
        let top = plot
            .dragged_cutoff(size, rect.x + rect.width + 50.0)
            .unwrap()
            .1;
        assert!((top - 20_000.0).abs() < 1.0, "{top}");
    }

    #[test]
    fn a_filter_that_is_off_or_read_only_has_no_point() {
        let size = Size::new(300.0, 120.0);
        assert!(filter(false).cutoff_point(size).is_none());
        let mut off = filter(true);
        off.filter_type = None;
        assert!(off.cutoff_point(size).is_none());
    }
}
