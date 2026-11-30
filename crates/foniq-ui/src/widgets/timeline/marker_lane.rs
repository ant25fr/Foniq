//! The strip of cue markers under the Arrange ruler.

use std::time::Instant;

use foniq_core::cue_marker::CueMarker;
use iced::widget::canvas;
use iced::{keyboard, mouse, Point, Rectangle, Renderer, Size, Theme};

use super::ruler_draw::draw_label;
use crate::domains::cue_markers::CueMarkerMsg;
use crate::message::Message;
use crate::state::{GridConfig, UndoGestureId};
use crate::theme;
use crate::timeline_geometry::TimelineGeometry;
use crate::widgets::double_click::DoubleClick;
use crate::widgets::drag_phase::DragPhase;

pub const MARKER_LANE_HEIGHT: f32 = 20.0;

/// How far right of its line a marker's flag takes clicks.
const FLAG_WIDTH_PX: f32 = 56.0;
const FLAG_STEM_PX: f32 = 2.0;
const DOUBLE_CLICK_WINDOW: std::time::Duration = std::time::Duration::from_millis(400);
const CLICK_SLOP_PX: f32 = 4.0;

/// Canvas widget: click a marker to go there, drag it to move it (Alt leaves
/// the grid), right-click it to remove it, double-click an empty place to add
/// one.
pub struct MarkerLaneWidget {
    pub markers: Vec<CueMarker>,
    pub selected: Option<u32>,
    pub zoom_level: f32,
    pub scroll_offset_beats: f64,
    pub grid: GridConfig,
}

impl MarkerLaneWidget {
    fn geometry(&self) -> TimelineGeometry {
        TimelineGeometry::from_zoom(self.zoom_level, self.scroll_offset_beats)
    }

    /// The marker whose flag is under `x`, the last drawn first.
    fn marker_at(&self, x: f32) -> Option<u32> {
        let geometry = self.geometry();
        self.markers
            .iter()
            .rev()
            .find(|marker| {
                let left = geometry.beat_to_x(marker.beat);
                (left - FLAG_STEM_PX..left + FLAG_WIDTH_PX).contains(&x)
            })
            .map(|marker| marker.id)
    }

    /// Where a marker put at `x` goes: on the grid, unless `free`.
    fn beat_at(&self, x: f32, free: bool) -> f64 {
        let geometry = self.geometry();
        let beat = geometry.x_to_beat(x);
        if free {
            beat.max(0.0)
        } else {
            self.grid
                .snap_beat(beat, geometry.pixels_per_beat())
                .max(0.0)
        }
    }

    /// The message a press, a drag or a release stands for.
    fn pointer(
        &self,
        state: &mut MarkerLaneState,
        event: mouse::Event,
        inside: Option<Point>,
        anywhere: Option<Point>,
    ) -> (canvas::event::Status, Option<Message>) {
        let ignored = (canvas::event::Status::Ignored, None);
        let captured = |message| (canvas::event::Status::Captured, message);
        let cue = |msg| Some(Message::CueMarker(msg));
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                let Some(position) = inside else {
                    return ignored;
                };
                if let Some(id) = self.marker_at(position.x) {
                    let Some(marker) = self.markers.iter().find(|m| m.id == id) else {
                        return ignored;
                    };
                    state.drag = Some(MarkerDrag {
                        id,
                        start: position,
                        grab_px: position.x - self.geometry().beat_to_x(marker.beat),
                        phase: DragPhase::Pending,
                        gesture: UndoGestureId::new(),
                    });
                    return captured(None);
                }
                let double = state.double_click.press(
                    Instant::now(),
                    position,
                    DOUBLE_CLICK_WINDOW,
                    Some(CLICK_SLOP_PX),
                );
                if !double {
                    return captured(None);
                }
                state.double_click.clear();
                captured(cue(CueMarkerMsg::Add(
                    self.beat_at(position.x, state.alt_held),
                )))
            }
            mouse::Event::CursorMoved { .. } => {
                let (Some(drag), Some(position)) = (state.drag.as_mut(), anywhere) else {
                    return ignored;
                };
                if !drag.phase.follow(drag.start, position) {
                    return captured(None);
                }
                // The flag keeps its place under the pointer.
                let beat = self.beat_at(position.x - drag.grab_px, state.alt_held);
                let message = Message::CueMarker(CueMarkerMsg::Move { id: drag.id, beat })
                    .in_undo_gesture(drag.gesture);
                captured(Some(message))
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => match state.drag.take() {
                // A press that never moved is a click: go there.
                Some(MarkerDrag {
                    id,
                    phase: DragPhase::Pending,
                    ..
                }) => captured(cue(CueMarkerMsg::Jump(id))),
                Some(_) => captured(None),
                None => ignored,
            },
            mouse::Event::ButtonPressed(mouse::Button::Right) => {
                if let Some(drag) = state.drag.take() {
                    return captured(Some(Message::CancelUndoGesture(drag.gesture)));
                }
                match inside.and_then(|position| self.marker_at(position.x)) {
                    Some(id) => captured(cue(CueMarkerMsg::Remove(id))),
                    None => ignored,
                }
            }
            _ => ignored,
        }
    }
}

/// A marker held by the pointer.
#[derive(Debug, Clone, Copy)]
pub struct MarkerDrag {
    id: u32,
    start: Point,
    /// How far right of the marker's line it was grabbed.
    grab_px: f32,
    phase: DragPhase,
    gesture: UndoGestureId,
}

#[derive(Debug, Default)]
pub struct MarkerLaneState {
    double_click: DoubleClick,
    drag: Option<MarkerDrag>,
    alt_held: bool,
}

impl canvas::Program<Message> for MarkerLaneWidget {
    type State = MarkerLaneState;

    fn update(
        &self,
        state: &mut Self::State,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        match event {
            canvas::Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                state.alt_held = modifiers.alt();
                (canvas::event::Status::Ignored, None)
            }
            canvas::Event::Mouse(event) => {
                // A drag goes on past the lane's edges.
                let anywhere = cursor
                    .position()
                    .map(|at| Point::new(at.x - bounds.x, at.y - bounds.y));
                self.pointer(state, event, cursor.position_in(bounds), anywhere)
            }
            _ => (canvas::event::Status::Ignored, None),
        }
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.drag.is_some() {
            return mouse::Interaction::Grabbing;
        }
        cursor
            .position_in(bounds)
            .and_then(|position| self.marker_at(position.x))
            .map_or(mouse::Interaction::default(), |_| mouse::Interaction::Grab)
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), theme::ruler_bg());
        let geometry = self.geometry();
        for marker in &self.markers {
            let x = geometry.beat_to_x(marker.beat).round();
            if x + FLAG_WIDTH_PX < 0.0 || x > bounds.width {
                continue;
            }
            let color = if self.selected == Some(marker.id) {
                theme::accent()
            } else {
                theme::ruler_tick()
            };
            frame.fill_rectangle(
                Point::new(x, 0.0),
                Size::new(FLAG_STEM_PX, bounds.height),
                color,
            );
            draw_label(&mut frame, x, 2.0, marker.name.clone(), false);
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::SnapGrid;

    fn lane() -> MarkerLaneWidget {
        let marker = |id, beat| CueMarker {
            id,
            beat,
            name: String::new(),
        };
        MarkerLaneWidget {
            markers: vec![marker(1, 0.0), marker(2, 1.0)],
            selected: None,
            zoom_level: 1.0,
            scroll_offset_beats: 0.0,
            grid: GridConfig::new(SnapGrid::QUARTER, true, false, 0),
        }
    }

    fn send(
        lane: &MarkerLaneWidget,
        state: &mut MarkerLaneState,
        event: mouse::Event,
        x: f32,
    ) -> Option<Message> {
        let at = Some(Point::new(x, 5.0));
        lane.pointer(state, event, at, at).1
    }

    const PRESS: mouse::Event = mouse::Event::ButtonPressed(mouse::Button::Left);
    const RELEASE: mouse::Event = mouse::Event::ButtonReleased(mouse::Button::Left);

    fn moved(x: f32) -> mouse::Event {
        mouse::Event::CursorMoved {
            position: Point::new(x, 5.0),
        }
    }

    #[test]
    fn a_click_jumps_on_release_and_a_drag_moves_without_jumping() {
        let lane = lane();
        let mut state = MarkerLaneState::default();
        let line = lane.geometry().beat_to_x(1.0);
        assert!(send(&lane, &mut state, PRESS, line + 3.0).is_none());
        // A wobble within the click slop is still a click.
        assert!(send(&lane, &mut state, moved(line + 4.0), line + 4.0).is_none());
        assert!(matches!(
            send(&lane, &mut state, RELEASE, line + 4.0),
            Some(Message::CueMarker(CueMarkerMsg::Jump(2)))
        ));

        send(&lane, &mut state, PRESS, line + 3.0);
        let far = lane.geometry().beat_to_x(5.0) + 3.0;
        let Some(Message::UndoGesture { edit, .. }) = send(&lane, &mut state, moved(far), far)
        else {
            panic!("a drag edits within one undo gesture");
        };
        assert!(matches!(
            *edit,
            Message::CueMarker(CueMarkerMsg::Move { id: 2, beat }) if beat == 5.0
        ));
        assert!(send(&lane, &mut state, RELEASE, far).is_none());
    }

    #[test]
    fn a_right_click_cancels_the_drag_rather_than_removing_the_marker() {
        let lane = lane();
        let mut state = MarkerLaneState::default();
        send(&lane, &mut state, PRESS, 1.0);
        send(&lane, &mut state, moved(300.0), 300.0);
        let right = mouse::Event::ButtonPressed(mouse::Button::Right);
        assert!(matches!(
            send(&lane, &mut state, right, 300.0),
            Some(Message::CancelUndoGesture(_))
        ));
    }

    #[test]
    fn a_flag_takes_clicks_to_the_right_of_its_line() {
        let lane = lane();
        let second = lane.geometry().beat_to_x(1.0);
        assert_eq!(lane.marker_at(0.0), Some(1));
        // Where flags overlap, the later one is on top.
        assert_eq!(lane.marker_at(second + 1.0), Some(2));
        assert_eq!(lane.marker_at(second + FLAG_WIDTH_PX + 1.0), None);
    }
}
