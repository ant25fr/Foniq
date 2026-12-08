//! Points a device's plot lets the mouse move, as its knobs do: each plot
//! says where its points sit and what a drag of one sets, and this module
//! takes the press, the drag (one undo step per gesture), the hand cursor
//! and the drawing of the points.

use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Size};

use crate::domains::device_params::DeviceSlot;
use crate::message::Message;

/// How close the pointer must come to a point to take it.
pub const REACH: f32 = 9.0;

/// The device a drag edits.
pub type Edit = Option<(foniq_core::id::TrackId, foniq_core::id::EffectId)>;

/// A plot whose points the mouse moves.
pub trait PlotPoints {
    /// The effect a drag edits; `None` draws no point.
    fn edit(&self) -> Edit;
    /// The device a drag edits, an instrument's included; an effect's by
    /// default.
    fn slot(&self) -> Option<(foniq_core::id::TrackId, DeviceSlot)> {
        self.edit()
            .map(|(track_id, effect_id)| (track_id, DeviceSlot::Effect(effect_id)))
    }
    /// Where each point sits, in the plot's own coordinates.
    fn points(&self, size: Size) -> Vec<Point>;
    /// What a drag of point `index` to `at` sets: parameter and value.
    fn dragged(&self, size: Size, index: usize, at: Point) -> Vec<(usize, f32)>;
}

/// The point being dragged and the undo step its gesture makes.
#[derive(Debug, Default)]
pub struct PointDrag {
    drag: Option<(usize, crate::state::UndoGestureId)>,
}

impl PointDrag {
    pub fn dragging(&self) -> Option<usize> {
        self.drag.map(|(index, _)| index)
    }
}

/// The point within reach of `at`, the nearest when two are.
pub fn nearest(points: &[Point], at: Point) -> Option<usize> {
    points
        .iter()
        .enumerate()
        .map(|(index, point)| (index, point.distance(at)))
        .filter(|(_, distance)| distance.is_finite() && *distance <= REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(index, _)| index)
}

/// Where the points sit, none when the plot edits nothing.
pub fn points_for<P: PlotPoints>(plot: &P, size: Size) -> Vec<Point> {
    points_of(plot, size)
}

fn points_of<P: PlotPoints>(plot: &P, size: Size) -> Vec<Point> {
    if plot.slot().is_some() {
        plot.points(size)
    } else {
        Vec::new()
    }
}

/// A finite value, or nothing to send.
fn finite(changes: Vec<(usize, f32)>) -> Vec<(usize, f32)> {
    changes
        .into_iter()
        .filter(|(_, value)| value.is_finite())
        .collect()
}

pub fn update<P: PlotPoints>(
    plot: &P,
    state: &mut PointDrag,
    event: canvas::Event,
    bounds: Rectangle,
    cursor: mouse::Cursor,
) -> (canvas::event::Status, Option<Message>) {
    let ignored = (canvas::event::Status::Ignored, None);
    let Some((track_id, slot)) = plot.slot() else {
        return ignored;
    };
    match event {
        canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
            let taken = cursor
                .position_in(bounds)
                .and_then(|at| nearest(&points_of(plot, bounds.size()), at));
            match taken {
                Some(index) => {
                    state.drag = Some((index, crate::state::UndoGestureId::new()));
                    (canvas::event::Status::Captured, None)
                }
                None => ignored,
            }
        }
        canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
            let (Some((index, gesture)), Some(at)) = (state.drag, cursor.position()) else {
                return ignored;
            };
            let at = Point::new(at.x - bounds.x, at.y - bounds.y);
            let changes = finite(plot.dragged(bounds.size(), index, at));
            if changes.is_empty() {
                return (canvas::event::Status::Captured, None);
            }
            (
                canvas::event::Status::Captured,
                Some(Message::Devices(slot.set_all(track_id, changes)).in_undo_gesture(gesture)),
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

pub fn interaction<P: PlotPoints>(
    plot: &P,
    state: &PointDrag,
    bounds: Rectangle,
    cursor: mouse::Cursor,
) -> mouse::Interaction {
    if state.drag.is_some() {
        mouse::Interaction::Grabbing
    } else if cursor
        .position_in(bounds)
        .and_then(|at| nearest(&points_of(plot, bounds.size()), at))
        .is_some()
    {
        mouse::Interaction::Grab
    } else {
        mouse::Interaction::default()
    }
}

/// Draws the points, the one under the pointer or dragged a little larger.
pub fn draw<P: PlotPoints>(
    plot: &P,
    state: &PointDrag,
    frame: &mut canvas::Frame,
    bounds: Rectangle,
    cursor: mouse::Cursor,
    accent: Color,
) {
    let points = points_of(plot, bounds.size());
    let hovered = state.dragging().or_else(|| {
        cursor
            .position_in(bounds)
            .and_then(|at| nearest(&points, at))
    });
    for (index, point) in points.iter().enumerate() {
        if !point.x.is_finite() || !point.y.is_finite() {
            continue;
        }
        let lit = hovered == Some(index);
        frame.fill(
            &canvas::Path::circle(*point, if lit { 6.0 } else { 5.0 }),
            accent,
        );
        frame.stroke(
            &canvas::Path::circle(*point, if lit { 6.0 } else { 5.0 }),
            canvas::Stroke::default()
                .with_color(crate::theme::bg_dark())
                .with_width(1.0),
        );
    }
}

/// `fraction` of the way across `plot`, clamped to it: 0 at the left or top.
pub fn fraction_x(plot: Rectangle, x: f32) -> f32 {
    ((x - plot.x) / plot.width.max(1.0)).clamp(0.0, 1.0)
}

pub fn fraction_y(plot: Rectangle, y: f32) -> f32 {
    ((y - plot.y) / plot.height.max(1.0)).clamp(0.0, 1.0)
}

/// A value of `range` at `fraction` of the way from its minimum, on a log
/// scale when `log` (both ends must be above zero).
pub fn value_at(range: &foniq_core::effect::ParamDescriptor, fraction: f32, log: bool) -> f32 {
    let fraction = fraction.clamp(0.0, 1.0);
    let value = if log && range.min > 0.0 && range.max > range.min {
        range.min * (range.max / range.min).powf(fraction)
    } else {
        range.min + (range.max - range.min) * fraction
    };
    value.clamp(range.min.min(range.max), range.max.max(range.min))
}

/// Where `value` of `range` sits, from 0 to 1, as [`value_at`] reads it.
pub fn fraction_of(range: &foniq_core::effect::ParamDescriptor, value: f32, log: bool) -> f32 {
    let fraction = if log && range.min > 0.0 && range.max > range.min {
        (value.max(range.min) / range.min).ln() / (range.max / range.min).ln()
    } else if range.max > range.min {
        (value - range.min) / (range.max - range.min)
    } else {
        0.0
    };
    if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[cfg(test)]
#[path = "plot_points_tests.rs"]
mod tests;
