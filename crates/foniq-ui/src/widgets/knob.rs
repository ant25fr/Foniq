use std::time::{Duration, Instant};

use iced::keyboard;
use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Rectangle, Renderer, Theme};

use crate::message::Message;
use crate::state::UndoGestureId;
use crate::theme;
use crate::widgets::double_click::DoubleClick;
use crate::widgets::drag::ValueDrag;
use foniq_core::id::TrackId;

/// 270° arc sweep matching DAW standards.
/// Start at 135° (bottom-left), end at 405° (bottom-right).
const ARC_START: f32 = std::f32::consts::FRAC_PI_4 * 3.0; // 135° = 3π/4
const ARC_END: f32 = ARC_START + std::f32::consts::FRAC_PI_2 * 3.0; // 135° + 270° = 405° = 9π/4
const ARC_CENTER: f32 = (ARC_START + ARC_END) / 2.0; // 270° = 3π/2

/// Sensitivity: full 0→1 range over ~150px of vertical drag.
const BASE_SENSITIVITY: f32 = 1.0 / 150.0;
/// Shift modifier makes it 5x finer.
const FINE_DIVISOR: f32 = 5.0;
/// Double-click window in milliseconds.
const DOUBLE_CLICK_MS: u64 = 300;

/// What a [`KnobWidget`] sets on its track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKnob {
    Pan,
    /// Track Delay, `0..=MAX_TRACK_DELAY_MS` over the whole sweep.
    Delay,
}

/// Rotary knob widget for a track's pan or delay.
pub struct KnobWidget {
    pub track_id: TrackId,
    /// Current value, 0..1 over the sweep (pan: 0.5 = center).
    pub value: f32,
    /// Arc color (track color).
    pub arc_color: Color,
    pub target: TrackKnob,
    /// Draws the value to the right of the dial, for a wide canvas.
    pub readout: bool,
}

impl KnobWidget {
    pub fn new(track_id: TrackId, value: f32, arc_color: Color) -> Self {
        Self {
            track_id,
            value,
            arc_color,
            target: TrackKnob::Pan,
            readout: false,
        }
    }

    /// The Track Delay knob; `milliseconds` is the track's delay.
    pub fn delay(track_id: TrackId, milliseconds: f32, arc_color: Color) -> Self {
        Self {
            track_id,
            value: delay_to_value(milliseconds),
            arc_color,
            target: TrackKnob::Delay,
            readout: false,
        }
    }

    pub fn with_readout(mut self) -> Self {
        self.readout = true;
        self
    }

    /// The message that sets `value` (0..1 over the sweep) on the track.
    fn set(&self, value: f32) -> Message {
        match self.target {
            TrackKnob::Pan => Message::set_track_pan(self.track_id, value),
            TrackKnob::Delay => Message::set_track_delay(self.track_id, value_to_delay(value)),
        }
    }

    /// What one wheel notch moves, as a share of the sweep: two points of
    /// pan, or a millisecond of delay.
    fn wheel_step(&self) -> f32 {
        match self.target {
            TrackKnob::Pan => 0.01,
            TrackKnob::Delay => 1.0 / foniq_core::track::MAX_TRACK_DELAY_MS,
        }
    }

    /// The value a double-click puts back: centre for pan, no delay.
    fn rest(&self) -> f32 {
        match self.target {
            TrackKnob::Pan => 0.5,
            TrackKnob::Delay => 0.0,
        }
    }
}

fn delay_to_value(milliseconds: f32) -> f32 {
    (foniq_core::track::clamp_track_delay_ms(milliseconds) / foniq_core::track::MAX_TRACK_DELAY_MS)
        .clamp(0.0, 1.0)
}

fn value_to_delay(value: f32) -> f32 {
    foniq_core::track::clamp_track_delay_ms(value * foniq_core::track::MAX_TRACK_DELAY_MS)
}

/// A Track Delay as the strips write it: "0 ms", "3.2 ms", "100 ms".
pub fn format_delay_ms(milliseconds: f32) -> String {
    let milliseconds = foniq_core::track::clamp_track_delay_ms(milliseconds);
    if milliseconds < 0.05 {
        "0 ms".to_string()
    } else if milliseconds < 99.95 {
        format!("{milliseconds:.1} ms")
    } else {
        "100 ms".to_string()
    }
}

/// State for mouse interaction.
#[derive(Debug, Default)]
pub struct KnobState {
    drag: ValueDrag,
    undo_gesture: Option<UndoGestureId>,
    /// The wheel keeps one undo gesture while the scrolling lasts; a pause
    /// or a click ends the adjustment, like Live's single undo step per
    /// parameter change.
    wheel_gesture: Option<(UndoGestureId, Instant)>,
    /// Where the wheel has taken the knob in this gesture; the view lags the
    /// notches, so turns within one frame would all start from the old value.
    wheel_value: Option<f32>,
    /// The value the knob showed at the last notch; another one since means
    /// the view caught up or something else moved it.
    wheel_shown: Option<f32>,
    shift_held: bool,
    double_click: DoubleClick,
}

/// Without a scroll for this long, the next notch opens a new undo step.
const WHEEL_GESTURE_TIMEOUT: Duration = Duration::from_secs(1);

impl canvas::Program<Message> for KnobWidget {
    type State = KnobState;

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        // With a readout the dial is the square at the left.
        let h = bounds.height;
        let w = if self.readout { h } else { bounds.width };
        let center = iced::Point::new(w / 2.0, h / 2.0);
        let margin = if h < 20.0 { 1.0 } else { 3.0 };
        let radius = (w.min(h) / 2.0 - margin).max(4.0);
        let stroke = if radius < 8.0 {
            1.5
        } else if radius < 12.0 {
            2.2
        } else {
            3.0
        };

        // Background circle
        let bg_circle = canvas::Path::circle(center, radius);
        frame.fill(&bg_circle, theme::knob_bg());

        let arc_radius = radius - 2.0;

        // Background arc (full 270° range)
        let bg_arc = build_arc(center, arc_radius, ARC_START, ARC_END);
        frame.stroke(
            &bg_arc,
            canvas::Stroke::default()
                .with_color(theme::knob_track())
                .with_width(stroke),
        );

        // Value arc (filled portion) using track color
        // A value off the sweep is drawn at its end: the arc builder panics
        // on a point that is no number.
        let value = if self.value.is_finite() {
            self.value.clamp(0.0, 1.0)
        } else {
            self.rest()
        };
        let value_angle = ARC_START + value * (ARC_END - ARC_START);
        if value > 0.005 {
            let value_arc = build_arc(center, arc_radius, ARC_START, value_angle);
            frame.stroke(
                &value_arc,
                canvas::Stroke::default()
                    .with_color(self.arc_color)
                    .with_width(stroke),
            );
        }

        // Pointer line from center toward current value angle
        let pointer_inner = radius * 0.25;
        let pointer_outer = radius - 3.0;
        let pointer = canvas::Path::line(
            iced::Point::new(
                center.x + pointer_inner * value_angle.cos(),
                center.y + pointer_inner * value_angle.sin(),
            ),
            iced::Point::new(
                center.x + pointer_outer * value_angle.cos(),
                center.y + pointer_outer * value_angle.sin(),
            ),
        );
        frame.stroke(
            &pointer,
            canvas::Stroke::default()
                .with_color(theme::text())
                .with_width(2.0),
        );

        if self.readout {
            frame.fill_text(canvas::Text {
                content: format_delay_ms(value_to_delay(self.value)),
                position: iced::Point::new(h + 4.0, h / 2.0),
                color: theme::text_dim(),
                size: iced::Pixels((h * 0.6).clamp(9.5, 13.0)),
                horizontal_alignment: iced::alignment::Horizontal::Left,
                vertical_alignment: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });
        }

        if self.target == TrackKnob::Delay {
            return vec![frame.into_geometry()];
        }

        // Center tick mark at bottom (270° / 3π/2)
        let tick_inner = radius - 1.0;
        let tick_outer = radius + 2.0;
        let tick = canvas::Path::line(
            iced::Point::new(
                center.x + tick_inner * ARC_CENTER.cos(),
                center.y + tick_inner * ARC_CENTER.sin(),
            ),
            iced::Point::new(
                center.x + tick_outer * ARC_CENTER.cos(),
                center.y + tick_outer * ARC_CENTER.sin(),
            ),
        );
        frame.stroke(
            &tick,
            canvas::Stroke::default()
                .with_color(theme::text_dim())
                .with_width(1.0),
        );

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.drag.is_active() {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }

    fn update(
        &self,
        state: &mut Self::State,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        match event {
            // Track modifier keys
            canvas::Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                state.shift_held = modifiers.shift();
                return (canvas::event::Status::Ignored, None);
            }

            // Click: start drag or double-click to reset
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if cursor.is_over(bounds) {
                    if let Some(pos) = cursor.position() {
                        if state.double_click.press(
                            Instant::now(),
                            pos,
                            Duration::from_millis(DOUBLE_CLICK_MS),
                            None,
                        ) {
                            state.double_click.clear();
                            return (canvas::event::Status::Captured, Some(self.set(self.rest())));
                        }
                    }

                    if state.drag.grab(cursor, bounds, self.value) {
                        state.undo_gesture = Some(UndoGestureId::new());
                        state.wheel_gesture = None;
                        state.wheel_value = None;
                    }
                    return (canvas::event::Status::Captured, None);
                }
            }

            // Release
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.drag.release() {
                    state.undo_gesture = None;
                    return (canvas::event::Status::Captured, None);
                }
            }

            // Drag: vertical movement adjusts value (up = positive).
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let sensitivity = if state.shift_held {
                    BASE_SENSITIVITY / FINE_DIVISOR
                } else {
                    BASE_SENSITIVITY
                };
                if let Some(pan) = state.drag.drag_to(cursor, 0.0, -sensitivity, 0.0..=1.0) {
                    return (
                        canvas::event::Status::Captured,
                        Some(self.set(pan).in_undo_gesture(
                            *state.undo_gesture.get_or_insert_with(UndoGestureId::new),
                        )),
                    );
                }
            }

            // Scroll wheel
            canvas::Event::Mouse(mouse::Event::WheelScrolled { delta })
                if cursor.is_over(bounds) =>
            {
                let scroll_y = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / 20.0,
                };

                let step = if state.shift_held {
                    self.wheel_step() / FINE_DIVISOR
                } else {
                    self.wheel_step()
                };

                let gesture = match state.wheel_gesture {
                    Some((gesture, at)) if at.elapsed() < WHEEL_GESTURE_TIMEOUT => Some(gesture),
                    _ => None,
                };
                let base = match (gesture, state.wheel_value) {
                    (Some(_), Some(last)) if state.wheel_shown == Some(self.value) => last,
                    _ => self.value,
                };
                state.wheel_shown = Some(self.value);
                let new_pan = (base + scroll_y * step).clamp(0.0, 1.0);
                state.wheel_value = Some(new_pan);
                let gesture = gesture.unwrap_or_else(UndoGestureId::new);
                state.wheel_gesture = Some((gesture, Instant::now()));

                return (
                    canvas::event::Status::Captured,
                    Some(self.set(new_pan).in_undo_gesture(gesture)),
                );
            }

            _ => {}
        }

        (canvas::event::Status::Ignored, None)
    }
}

fn build_arc(center: iced::Point, radius: f32, start: f32, end: f32) -> canvas::Path {
    // Native arc geometry: true curves stay antialiased at any size,
    // unlike the segment polylines that caused visible stair-step
    // artifacting on small knobs.
    canvas::Path::new(|builder| {
        builder.arc(canvas::path::Arc {
            center,
            radius,
            start_angle: iced::Radians(start),
            end_angle: iced::Radians(end),
        });
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::canvas::Program;

    #[test]
    fn the_delay_knob_spans_zero_to_the_longest_delay() {
        assert_eq!(delay_to_value(0.0), 0.0);
        assert_eq!(delay_to_value(foniq_core::track::MAX_TRACK_DELAY_MS), 1.0);
        assert_eq!(delay_to_value(f32::NAN), 0.0);
        assert_eq!(delay_to_value(1.0e9), 1.0);
        assert!((value_to_delay(0.5) - 50.0).abs() < 1.0e-4);
        assert_eq!(value_to_delay(-1.0), 0.0);
    }

    #[test]
    fn delays_read_in_milliseconds() {
        assert_eq!(format_delay_ms(0.0), "0 ms");
        assert_eq!(format_delay_ms(0.01), "0 ms");
        assert_eq!(format_delay_ms(3.24), "3.2 ms");
        assert_eq!(format_delay_ms(99.99), "100 ms");
        assert_eq!(format_delay_ms(f32::NAN), "0 ms");
    }

    #[test]
    fn a_double_click_puts_the_delay_back_to_nothing_and_the_pan_to_centre() {
        let id = TrackId::new();
        let delay = KnobWidget::delay(id, 40.0, Color::WHITE);
        assert!(matches!(
            delay.set(delay.rest()),
            Message::Arrangement(crate::domains::arrangement::ArrangementMsg::SetTrackDelay(t, ms))
                if t == id && ms == 0.0
        ));
        let pan = KnobWidget::new(id, 0.9, Color::WHITE);
        assert!(matches!(
            pan.set(pan.rest()),
            Message::Arrangement(crate::domains::arrangement::ArrangementMsg::SetTrackPan(t, p))
                if t == id && p == 0.5
        ));
    }

    #[test]
    fn the_wheel_starts_from_a_pan_changed_between_two_notches() {
        let id = TrackId::new();
        let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(40.0, 40.0));
        let cursor = mouse::Cursor::Available(iced::Point::new(20.0, 20.0));
        let mut state = KnobState::default();
        let mut turn = |shown: f32| {
            let scroll = canvas::Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
            });
            let knob = KnobWidget::new(id, shown, Color::WHITE);
            let Some(Message::UndoGesture { edit, .. }) =
                knob.update(&mut state, scroll, bounds, cursor).1
            else {
                panic!("a notch carries an undo gesture");
            };
            let Message::Arrangement(crate::domains::arrangement::ArrangementMsg::SetTrackPan(
                _,
                pan,
            )) = *edit
            else {
                panic!("a pan");
            };
            pan
        };
        turn(0.5);
        let after = turn(0.2);
        assert!((after - 0.21).abs() < 1e-5, "{after}");
    }

    #[test]
    fn wheel_notches_share_one_undo_gesture_until_a_click_ends_it() {
        let knob = KnobWidget::new(TrackId::new(), 0.5, Color::WHITE);
        let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(40.0, 40.0));
        let cursor = mouse::Cursor::Available(iced::Point::new(20.0, 20.0));
        let scroll = || {
            canvas::Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
            })
        };
        let gesture_of = |message: Option<Message>| match message {
            Some(Message::UndoGesture { id, .. }) => id,
            other => panic!("a wheel notch must carry an undo gesture, got {other:?}"),
        };

        let mut state = KnobState::default();
        let first = gesture_of(knob.update(&mut state, scroll(), bounds, cursor).1);
        let second = gesture_of(knob.update(&mut state, scroll(), bounds, cursor).1);
        assert_eq!(
            first, second,
            "successive wheel notches merge into one undo step"
        );

        let pressed = knob.update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            bounds,
            cursor,
        );
        assert_eq!(pressed.0, canvas::event::Status::Captured);

        let after_click = gesture_of(knob.update(&mut state, scroll(), bounds, cursor).1);
        assert_ne!(first, after_click, "a click ends the wheel adjustment");
    }
}
