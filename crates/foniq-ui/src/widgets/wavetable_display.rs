//! The Wavetable Synth's table plot: the frames as thin waves of one cycle
//! in an orthogonal (parallel) projection seen from above, the first frame
//! in front and the last at the back, up and to the right, none shrinking
//! with depth. The frame Position plays is drawn in the accent where it sits
//! in the stack, as Warp bends it. Dragging in the plot moves Position.

use foniq_instruments::wavetable::Warp;
use foniq_instruments::wavetables::{tables, TableRef};
use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, Vector};

use crate::domains::device_params::DeviceSlot;
use crate::message::Message;
use crate::theme as th;

/// The share of the plot the stack may fill; the rest is air round it.
const FILL: f32 = 0.9;
/// The stack is at most this tall for its width and this wide for its
/// height, so a tall plot does not tip it up nor a wide one flatten it.
const TALLEST: f32 = 0.5;
const LONGEST: f32 = 4.5;
/// Of the stack's width, how far the back frame sits right of the front one.
const DEPTH_ACROSS: f32 = 0.3;
/// Of the stack's height, how far a wave falls from its start to its end,
/// and how far it swings either way of that line.
const TILT: f32 = 0.07;
const SWING: f32 = 0.18;
/// The stack reads from a level of fewer harmonics, so hard edges stay
/// clean at this size; the played frame keeps every harmonic.
const STACK_LEVEL: usize = 4;
/// The room between the baselines of two stack lines, and how few and how
/// many lines are drawn.
const LINE_SPACING: f32 = 4.5;
const FEWEST_LINES: usize = 12;
const MOST_LINES: usize = 22;

pub struct WavetablePlot {
    /// The track and the Position parameter a drag of the dot sets.
    pub edit: Option<(foniq_core::id::TrackId, DeviceSlot, usize)>,
    pub table: usize,
    pub position: f32,
    pub warp: f32,
    pub accent: Color,
}

/// Where the stack sits on the plot. Every frame is the front one moved by
/// a share of `depth`: parallel lines stay parallel.
#[derive(Debug, Clone, Copy)]
struct Projection {
    /// The start of the front frame's baseline.
    origin: Point,
    /// From the start of a frame's baseline to its end.
    along: Vector,
    /// From the front frame to the back one.
    depth: Vector,
    swing: f32,
}

impl Projection {
    fn of(size: Size) -> Self {
        let room_w = (size.width - 12.0).max(1.0) * FILL;
        let room_h = (size.height - 12.0).max(1.0) * FILL;
        let height = room_h.min(room_w * TALLEST);
        let width = room_w.min(height * LONGEST);
        let across = width * DEPTH_ACROSS;
        let tilt = height * TILT;
        let swing = height * SWING;
        let rise = height - tilt - 2.0 * swing;
        Self {
            origin: Point::new(
                (size.width - width) / 2.0,
                (size.height - height) / 2.0 + swing + rise,
            ),
            along: Vector::new(width - across, tilt),
            depth: Vector::new(across, -rise),
            swing,
        }
    }

    /// The point `across` the cycle (0 to 1) of the frame `through` the
    /// table (0 to 1), at `sample` (-1 to 1; a band-limited level may
    /// overshoot, and is held inside the stack).
    fn at(&self, through: f32, across: f32, sample: f32) -> Point {
        Point::new(
            self.origin.x + self.depth.x * through + self.along.x * across,
            self.origin.y + self.depth.y * through + self.along.y * across
                - self.swing * sample.clamp(-1.0, 1.0),
        )
    }

    /// The share of the table a pointer move of `by` crosses, along the
    /// depth.
    fn crossed(&self, by: Vector) -> f32 {
        let Vector { x, y } = self.depth;
        (by.x * x + by.y * y) / (x * x + y * y).max(1.0)
    }
}

/// The drag moving Position: where it began, the value there, and the undo
/// step the gesture makes.
#[derive(Debug, Default)]
pub struct ScopeDrag {
    from: Option<(Point, f32, crate::state::UndoGestureId)>,
}

impl WavetablePlot {
    fn played(&self) -> f32 {
        if self.position.is_finite() {
            self.position.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

/// How a stack is inked: the played frame's colour, the widths of the other
/// frames' lines and of the played one, and the fewest lines drawn.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stack {
    pub accent: Color,
    pub line: f32,
    pub played: f32,
    pub fewest: usize,
}

/// The frames of `table` in `area`, the one at `position` in the accent.
/// `bend` moves the phase a column reads, as Warp does.
pub(crate) fn draw_stack(
    frame: &mut canvas::Frame,
    area: Rectangle,
    table: TableRef<'_>,
    position: f32,
    bend: &dyn Fn(f32) -> f32,
    look: Stack,
) {
    let view = Projection::of(area.size());
    let columns = (view.along.x as usize / 2).clamp(32, 256);
    let wave = |through: f32, read: &dyn Fn(f32) -> f32| {
        canvas::Path::new(|builder| {
            for column in 0..=columns {
                let across = column as f32 / columns as f32;
                let sample = read(bend(across.min(0.9999)).min(0.9999));
                let at = view.at(through, across, sample) + Vector::new(area.x, area.y);
                if column == 0 {
                    builder.move_to(at);
                } else {
                    builder.line_to(at);
                }
            }
        })
    };
    // Back to front.
    let shown = ((-view.depth.y / LINE_SPACING) as usize).clamp(look.fewest.max(2), MOST_LINES);
    let line = canvas::Stroke::default()
        .with_color(th::with_alpha(th::text(), 0.6))
        .with_width(look.line);
    for index in (0..shown).rev() {
        let through = index as f32 / (shown - 1) as f32;
        let frames = table.at(through, STACK_LEVEL);
        let read = |phase: f32| frames.read(phase);
        frame.stroke(&wave(through, &read), line);
    }
    let read = |phase: f32| table.read(position, phase, 0);
    frame.stroke(
        &wave(position, &read),
        canvas::Stroke::default()
            .with_color(look.accent)
            .with_width(look.played),
    );
}

impl canvas::Program<Message> for WavetablePlot {
    type State = ScopeDrag;

    fn update(
        &self,
        state: &mut ScopeDrag,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        let ignored = (canvas::event::Status::Ignored, None);
        let Some((track_id, slot, index)) = self.edit else {
            return ignored;
        };
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(at) = cursor.position_in(bounds) else {
                    return ignored;
                };
                state.from = Some((at, self.played(), crate::state::UndoGestureId::new()));
                (canvas::event::Status::Captured, None)
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (Some((from, start, gesture)), Some(at)) = (state.from, cursor.position())
                else {
                    return ignored;
                };
                let by = Point::new(at.x - bounds.x, at.y - bounds.y) - from;
                let value = (start + Projection::of(bounds.size()).crossed(by)).clamp(0.0, 1.0);
                if !value.is_finite() {
                    return (canvas::event::Status::Captured, None);
                }
                let message = Message::Devices(slot.set_all(track_id, vec![(index, value)]));
                (
                    canvas::event::Status::Captured,
                    Some(message.in_undo_gesture(gesture)),
                )
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.from.take().is_some() =>
            {
                (canvas::event::Status::Captured, None)
            }
            _ => ignored,
        }
    }

    fn mouse_interaction(
        &self,
        state: &ScopeDrag,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.from.is_some() {
            mouse::Interaction::Grabbing
        } else if self.edit.is_some() && cursor.is_over(bounds) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        _state: &ScopeDrag,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill(
            &canvas::Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 3.0.into()),
            th::bg_dark(),
        );
        let Some(table) = tables().get(self.table) else {
            return vec![frame.into_geometry()];
        };
        let warp = Warp::new(self.warp);
        let look = Stack {
            accent: self.accent,
            line: 1.2,
            played: 2.2,
            fewest: FEWEST_LINES,
        };
        draw_stack(
            &mut frame,
            Rectangle::with_size(bounds.size()),
            table.view(),
            self.played(),
            &|phase| warp.apply(phase),
            look,
        );
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
#[path = "wavetable_display_tests.rs"]
mod tests;
