//! A parameter's value that is dragged: held with the left button, moving the
//! pointer up raises it and down lowers it. A click that does not move types a
//! new value instead.

use iced::widget::canvas;
use iced::{mouse, Color, Point, Rectangle, Renderer, Theme};

use crate::domains::device_params::DeviceSlot;
use crate::message::Message;
use crate::state::UndoGestureId;
use crate::theme as th;
use foniq_core::id::TrackId;

/// Pointer travel that covers the whole range.
const RANGE_PX: f32 = 150.0;
/// Travel under this is still a click.
const CLICK_PX: f32 = 3.0;

pub struct DragValue {
    pub track_id: TrackId,
    pub slot: DeviceSlot,
    pub index: usize,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    /// Whether it only takes whole numbers.
    pub whole: bool,
    /// The value as it reads, with its unit.
    pub label: String,
    pub size: f32,
    pub accent: Color,
    /// What a click without a drag asks for.
    pub click: Message,
}

#[derive(Debug, Default)]
pub struct DragState {
    held: Option<Held>,
}

#[derive(Debug)]
struct Held {
    from_y: f32,
    from_value: f32,
    dragged: bool,
    gesture: UndoGestureId,
}

/// `from` moved by `up` pixels of travel, within the range.
fn dragged_value(from: f32, up: f32, min: f32, max: f32) -> f32 {
    (from + up / RANGE_PX * (max - min)).clamp(min, max)
}

impl canvas::Program<Message> for DragValue {
    type State = DragState;

    fn update(
        &self,
        state: &mut DragState,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        use canvas::event::Status;
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(at) = cursor.position_over(bounds) {
                    state.held = Some(Held {
                        from_y: at.y,
                        from_value: self.value,
                        dragged: false,
                        gesture: UndoGestureId::new(),
                    });
                    return (Status::Captured, None);
                }
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let (Some(held), Some(at)) = (state.held.as_mut(), cursor.position()) {
                    let up = held.from_y - at.y;
                    held.dragged |= up.abs() >= CLICK_PX;
                    if !held.dragged {
                        return (Status::Captured, None);
                    }
                    let mut value = dragged_value(held.from_value, up, self.min, self.max);
                    if self.whole {
                        value = value.round();
                    }
                    let message = self
                        .slot
                        .set(self.track_id, self.index, value)
                        .in_undo_gesture(held.gesture);
                    return (Status::Captured, Some(message));
                }
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(held) = state.held.take() {
                    let click = (!held.dragged).then(|| self.click.clone());
                    return (Status::Captured, click);
                }
            }
            _ => {}
        }
        (Status::Ignored, None)
    }

    fn mouse_interaction(
        &self,
        state: &DragState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.held.is_some() || cursor.is_over(bounds) {
            mouse::Interaction::ResizingVertically
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        state: &DragState,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let lit = state.held.is_some() || cursor.is_over(bounds);
        frame.fill_text(canvas::Text {
            content: self.label.clone(),
            position: Point::new(bounds.width / 2.0, bounds.height / 2.0),
            color: if lit { self.accent } else { th::text() },
            size: self.size.into(),
            font: crate::typography::PERFORM_TECH,
            horizontal_alignment: iced::alignment::Horizontal::Center,
            vertical_alignment: iced::alignment::Vertical::Center,
            ..canvas::Text::default()
        });
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::canvas::Program;
    use iced::Size;

    #[test]
    fn up_raises_down_lowers_and_the_range_holds() {
        assert_eq!(dragged_value(0.5, 0.0, 0.0, 1.0), 0.5);
        assert!(dragged_value(0.5, 30.0, 0.0, 1.0) > 0.5);
        assert!(dragged_value(0.5, -30.0, 0.0, 1.0) < 0.5);
        assert_eq!(dragged_value(0.5, 1e6, 0.0, 1.0), 1.0);
        assert_eq!(dragged_value(0.5, -1e6, 0.0, 1.0), 0.0);
    }

    fn widget() -> DragValue {
        DragValue {
            track_id: TrackId::new(),
            slot: DeviceSlot::Instrument,
            index: 0,
            value: 0.5,
            min: 0.0,
            max: 1.0,
            whole: false,
            label: "50 %".into(),
            size: 11.0,
            accent: Color::WHITE,
            click: Message::OpenSettings,
        }
    }

    /// What a press at the middle, a move to `y` and a release publish.
    fn gesture(y: f32) -> (Option<Message>, Option<Message>) {
        let widget = widget();
        let mut state = DragState::default();
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(60.0, 16.0));
        let mut send = |event, y| {
            let cursor = mouse::Cursor::Available(Point::new(30.0, y));
            widget
                .update(&mut state, canvas::Event::Mouse(event), bounds, cursor)
                .1
        };
        send(mouse::Event::ButtonPressed(mouse::Button::Left), 8.0);
        let moved = send(
            mouse::Event::CursorMoved {
                position: Point::new(30.0, y),
            },
            y,
        );
        let released = send(mouse::Event::ButtonReleased(mouse::Button::Left), y);
        (moved, released)
    }

    #[test]
    fn a_drag_sets_the_value_and_a_still_click_types_one() {
        let (moved, released) = gesture(-50.0);
        assert!(matches!(moved, Some(Message::UndoGesture { .. })));
        assert!(released.is_none());

        let (moved, released) = gesture(9.0);
        assert!(moved.is_none());
        assert!(matches!(released, Some(Message::OpenSettings)));
    }
}
