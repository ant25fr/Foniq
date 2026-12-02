//! The visual mixer: every channel a dot on a stage, left to right by its
//! pan and bottom to top by its fader, glowing with its level. Dragging a dot
//! moves both at once; a double-click puts it back in the centre at unity.
//! The wheel zooms in round the pointer, a drag on the empty stage moves the
//! view, and a double-click there shows the whole stage again.

use std::time::{Duration, Instant};

use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

use crate::message::Message;
use crate::state::UndoGestureId;
use crate::theme;
use crate::widgets::double_click::DoubleClick;
use crate::widgets::fader::{fader_gain, fader_position};
use foniq_core::id::TrackId;

/// The room kept round the stage for labels.
const MARGIN: f32 = 18.0;
const DOT_RADIUS: f32 = 7.0;
/// How far a dot's glow reaches at full scale.
const GLOW: f32 = 12.0;
const DOUBLE_CLICK: Duration = Duration::from_millis(300);
/// The levels marked across the stage, in dB.
const MARKS: [f32; 9] = [6.0, 3.0, 0.0, -3.0, -6.0, -10.0, -20.0, -30.0, -40.0];
/// The closest view, and each wheel notch's step towards it.
pub const MAX_ZOOM: f32 = 8.0;
const ZOOM_STEP: f32 = 1.25;

/// One channel on the stage.
#[derive(Debug, Clone)]
pub struct Channel {
    pub id: TrackId,
    pub name: String,
    pub color: Color,
    /// Fader gain, 0 to 2, and pan, 0 (left) to 1 (right).
    pub gain: f32,
    pub pan: f32,
    /// The louder side's peak, 0 to 1.
    pub level: f32,
    pub selected: bool,
}

pub struct VisualMixer {
    pub channels: Vec<Channel>,
}

/// The part of the stage in view: its magnification, and the point of the
/// whole stage at the centre of the view, each axis from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub zoom: f32,
    pub centre: (f32, f32),
}

impl Default for View {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            centre: (0.5, 0.5),
        }
    }
}

impl View {
    /// The whole stage, laid out larger than `stage` round the centre.
    pub fn whole(self, stage: Rectangle) -> Rectangle {
        let size = Size::new(stage.width * self.zoom, stage.height * self.zoom);
        Rectangle::new(
            Point::new(
                stage.center_x() - self.centre.0 * size.width,
                stage.center_y() - self.centre.1 * size.height,
            ),
            size,
        )
    }

    /// The view `notches` of the wheel closer, keeping `pointer` where it is.
    pub fn zoomed(self, stage: Rectangle, pointer: Point, notches: f32) -> Self {
        let zoom = (self.zoom * ZOOM_STEP.powf(notches)).clamp(1.0, MAX_ZOOM);
        let whole = self.whole(stage);
        let under = (
            (pointer.x - whole.x) / whole.width,
            (pointer.y - whole.y) / whole.height,
        );
        let centre = (
            under.0 + (stage.center_x() - pointer.x) / (stage.width * zoom),
            under.1 + (stage.center_y() - pointer.y) / (stage.height * zoom),
        );
        Self { zoom, centre }.kept_in()
    }

    /// The view moved by `by` pixels of the screen.
    pub fn moved(self, stage: Rectangle, by: iced::Vector) -> Self {
        Self {
            centre: (
                self.centre.0 - by.x / (stage.width * self.zoom),
                self.centre.1 - by.y / (stage.height * self.zoom),
            ),
            ..self
        }
        .kept_in()
    }

    /// The view without anything past the stage's edges in it.
    fn kept_in(self) -> Self {
        let half = 0.5 / self.zoom;
        let keep = |centre: f32| centre.clamp(half, 1.0 - half);
        Self {
            centre: (keep(self.centre.0), keep(self.centre.1)),
            ..self
        }
    }
}

#[derive(Default)]
pub struct VisualMixerState {
    /// The channel in hand, its gesture, and the pointer's offset from it.
    drag: Option<(TrackId, UndoGestureId, iced::Vector)>,
    /// The view in hand: where the pointer took it, and the view then.
    panning: Option<(Point, View)>,
    view: View,
    double_click: DoubleClick,
}

/// The stage inside `size`, without its margins.
fn stage(size: Size) -> Rectangle {
    Rectangle::new(
        Point::new(MARGIN + 6.0, MARGIN / 2.0),
        Size::new(
            (size.width - 2.0 * MARGIN - 6.0).max(1.0),
            (size.height - 1.5 * MARGIN).max(1.0),
        ),
    )
}

/// Where a channel of `gain` and `pan` sits on the whole stage `whole`.
pub fn place(whole: Rectangle, gain: f32, pan: f32) -> Point {
    Point::new(
        whole.x + pan.clamp(0.0, 1.0) * whole.width,
        whole.y + (1.0 - fader_position(gain)) * whole.height,
    )
}

/// The gain and pan of a point on `whole`; the inverse of [`place`].
pub fn read(whole: Rectangle, point: Point) -> (f32, f32) {
    let pan = ((point.x - whole.x) / whole.width).clamp(0.0, 1.0);
    let position = 1.0 - ((point.y - whole.y) / whole.height).clamp(0.0, 1.0);
    (fader_gain(position), pan)
}

impl VisualMixer {
    /// The channel under `point`, the topmost drawn first.
    fn hit(&self, stage: Rectangle, view: View, point: Point) -> Option<&Channel> {
        if !stage.contains(point) {
            return None;
        }
        let whole = view.whole(stage);
        self.channels.iter().rev().find(|channel| {
            place(whole, channel.gain, channel.pan).distance(point) <= DOT_RADIUS + 3.0
        })
    }
}

impl canvas::Program<Message> for VisualMixer {
    type State = VisualMixerState;

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let stage = stage(bounds.size());
        let whole = state.view.whole(stage);
        frame.fill_rectangle(stage.position(), stage.size(), theme::bg_dark());
        let label = |frame: &mut canvas::Frame, content: String, at: Point, align| {
            frame.fill_text(canvas::Text {
                content,
                position: at,
                color: theme::text_dim(),
                size: iced::Pixels(9.0),
                horizontal_alignment: align,
                vertical_alignment: iced::alignment::Vertical::Center,
                ..Default::default()
            });
        };
        // The scale beside the stage, for the lines in view.
        let marks: Vec<(f32, f32)> = MARKS
            .iter()
            .map(|db| {
                (
                    *db,
                    place(whole, foniq_core::level::db_to_amplitude(*db), 0.5).y,
                )
            })
            .filter(|(db, y)| {
                (stage.y..=stage.y + stage.height).contains(y)
                    && (state.view.zoom > 1.5 || [6.0, 0.0, -10.0, -20.0, -40.0].contains(db))
            })
            .collect();
        for &(db, y) in &marks {
            label(
                &mut frame,
                format!("{db:+.0}"),
                Point::new(stage.x - 3.0, y),
                iced::alignment::Horizontal::Right,
            );
        }
        let pans = [(0.0, "L"), (0.25, ""), (0.5, "C"), (0.75, ""), (1.0, "R")];
        for (fraction, name) in pans {
            let x = whole.x + fraction * whole.width;
            if !name.is_empty() && (stage.x - 1.0..=stage.x + stage.width + 1.0).contains(&x) {
                label(
                    &mut frame,
                    name.into(),
                    Point::new(x, stage.y + stage.height + MARGIN / 2.0),
                    iced::alignment::Horizontal::Center,
                );
            }
        }
        if state.view.zoom > 1.01 {
            frame.fill_text(canvas::Text {
                content: format!("{:.0} %", state.view.zoom * 100.0),
                position: Point::new(stage.x + stage.width - 4.0, stage.y + 8.0),
                color: theme::text_dim(),
                size: iced::Pixels(9.0),
                horizontal_alignment: iced::alignment::Horizontal::Right,
                vertical_alignment: iced::alignment::Vertical::Center,
                ..Default::default()
            });
        }
        // Drawn on the canvas itself, what lies past the stage left out by
        // hand: a clipped area drew the dots without their colours on some
        // renderers.
        let inside_x = |x: f32| (stage.x..=stage.x + stage.width).contains(&x);
        let inside_y = |y: f32| (stage.y..=stage.y + stage.height).contains(&y);
        let rule = |frame: &mut canvas::Frame, from: Point, size: Size, color: Color| {
            frame.fill_rectangle(from, size, color);
        };
        for &(db, y) in &marks {
            let color = if db == 0.0 {
                theme::text_dim()
            } else {
                theme::border()
            };
            rule(
                &mut frame,
                Point::new(stage.x, y),
                Size::new(stage.width, 1.0),
                color,
            );
        }
        for (fraction, _) in pans {
            let x = whole.x + fraction * whole.width;
            if !inside_x(x) {
                continue;
            }
            let color = if fraction == 0.5 {
                theme::text_dim()
            } else {
                theme::border()
            };
            rule(
                &mut frame,
                Point::new(x, stage.y),
                Size::new(1.0, stage.height),
                color,
            );
        }
        // The crosshair on the channel in hand or selected: where it sits on
        // the level scale and across the stereo field.
        let focus = state
            .drag
            .map(|(id, _, _)| id)
            .or_else(|| self.channels.iter().find(|c| c.selected).map(|c| c.id));
        if let Some(channel) = focus.and_then(|id| self.channels.iter().find(|c| c.id == id)) {
            let dot = place(whole, channel.gain, channel.pan);
            if inside_x(dot.x) && inside_y(dot.y) {
                let guide = Color {
                    a: 0.7,
                    ..channel.color
                };
                let dashes = |frame: &mut canvas::Frame, horizontal: bool| {
                    let (from, to) = if horizontal {
                        (stage.x, dot.x)
                    } else {
                        (dot.y, stage.y + stage.height)
                    };
                    let mut at = from;
                    while at < to {
                        let end = (at + 4.0).min(to);
                        if horizontal {
                            frame.fill_rectangle(
                                Point::new(at, dot.y),
                                Size::new(end - at, 1.0),
                                guide,
                            );
                        } else {
                            frame.fill_rectangle(
                                Point::new(dot.x, at),
                                Size::new(1.0, end - at),
                                guide,
                            );
                        }
                        at += 7.0;
                    }
                };
                dashes(&mut frame, true);
                dashes(&mut frame, false);
                let db = foniq_core::level::amplitude_to_db(channel.gain.max(1e-6));
                let pan = (channel.pan - 0.5) * 200.0;
                let side = if pan.abs() < 0.5 {
                    "C".to_string()
                } else if pan < 0.0 {
                    format!("L{:.0}", -pan)
                } else {
                    format!("R{pan:.0}")
                };
                let level = if db <= -60.0 {
                    "-inf dB".to_string()
                } else {
                    format!("{db:+.1} dB")
                };
                // The values where the lines meet the scales.
                for (content, position, align) in [
                    (
                        level,
                        Point::new(stage.x + 3.0, dot.y - 7.0),
                        iced::alignment::Horizontal::Left,
                    ),
                    (
                        side,
                        Point::new(dot.x, stage.y + stage.height - 7.0),
                        iced::alignment::Horizontal::Center,
                    ),
                ] {
                    frame.fill_text(canvas::Text {
                        content,
                        position,
                        color: channel.color,
                        size: iced::Pixels(10.0),
                        font: crate::typography::PERFORM_TECH,
                        horizontal_alignment: align,
                        vertical_alignment: iced::alignment::Vertical::Center,
                        ..Default::default()
                    });
                }
            }
        }
        for channel in &self.channels {
            let dot = place(whole, channel.gain, channel.pan);
            if !inside_x(dot.x) || !inside_y(dot.y) {
                continue;
            }
            if channel.level > 0.001 {
                let glow = Color {
                    a: 0.25,
                    ..channel.color
                };
                frame.fill(
                    &canvas::Path::circle(dot, DOT_RADIUS + GLOW * channel.level.min(1.0).sqrt()),
                    glow,
                );
            }
            frame.fill(&canvas::Path::circle(dot, DOT_RADIUS), channel.color);
            if channel.selected {
                frame.stroke(
                    &canvas::Path::circle(dot, DOT_RADIUS + 2.5),
                    canvas::Stroke::default()
                        .with_color(theme::text())
                        .with_width(1.5),
                );
            }
            frame.fill_text(canvas::Text {
                content: channel.name.clone(),
                position: Point::new(dot.x + DOT_RADIUS + 4.0, dot.y),
                color: theme::text(),
                size: iced::Pixels(10.0),
                vertical_alignment: iced::alignment::Vertical::Center,
                shaping: iced::widget::text::Shaping::Advanced,
                ..Default::default()
            });
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.drag.is_some() || state.panning.is_some() {
            return mouse::Interaction::Grabbing;
        }
        let over = cursor
            .position_in(bounds)
            .and_then(|point| self.hit(stage(bounds.size()), state.view, point));
        if over.is_some() {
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
        let stage = stage(bounds.size());
        let whole = state.view.whole(stage);
        match event {
            canvas::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let Some(point) = cursor.position_in(bounds).filter(|p| stage.contains(*p)) else {
                    return (canvas::event::Status::Ignored, None);
                };
                let notches = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / 60.0,
                };
                state.view = state.view.zoomed(stage, point, notches);
                return (canvas::event::Status::Captured, None);
            }
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(point) = cursor.position_in(bounds) else {
                    return (canvas::event::Status::Ignored, None);
                };
                let twice = state
                    .double_click
                    .press(Instant::now(), point, DOUBLE_CLICK, None);
                let Some(channel) = self.hit(stage, state.view, point) else {
                    if !stage.contains(point) {
                        return (canvas::event::Status::Ignored, None);
                    }
                    // The empty stage: a double-click shows it all, a drag
                    // moves a closer view.
                    if twice {
                        state.double_click.clear();
                        state.view = View::default();
                    } else if state.view.zoom > 1.0 {
                        state.panning = Some((point, state.view));
                    }
                    return (canvas::event::Status::Captured, None);
                };
                let gesture = UndoGestureId::new();
                if twice {
                    state.double_click.clear();
                    return (
                        canvas::event::Status::Captured,
                        Some(Message::PlaceChannel {
                            track_id: channel.id,
                            gain: 1.0,
                            pan: 0.5,
                            gesture,
                        }),
                    );
                }
                let at = place(whole, channel.gain, channel.pan);
                state.drag = Some((channel.id, gesture, at - point));
                return (
                    canvas::event::Status::Captured,
                    Some(Message::select_track(channel.id)),
                );
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let Some(point) = cursor.position_in(bounds) else {
                    return (canvas::event::Status::Ignored, None);
                };
                if let Some((from, view)) = state.panning {
                    state.double_click.clear();
                    state.view = view.moved(stage, point - from);
                    return (canvas::event::Status::Captured, None);
                }
                if let Some((id, gesture, offset)) = state.drag {
                    state.double_click.clear();
                    let (gain, pan) = read(whole, point + offset);
                    return (
                        canvas::event::Status::Captured,
                        Some(Message::PlaceChannel {
                            track_id: id,
                            gain,
                            pan,
                            gesture,
                        }),
                    );
                }
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.drag.is_some() || state.panning.is_some() =>
            {
                state.drag = None;
                state.panning = None;
                return (canvas::event::Status::Captured, None);
            }
            // Escape puts the dot back where the drag began.
            canvas::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                ..
            }) => {
                if let Some((_, gesture, _)) = state.drag.take() {
                    return (
                        canvas::event::Status::Captured,
                        Some(Message::CancelUndoGesture(gesture)),
                    );
                }
            }
            _ => {}
        }
        (canvas::event::Status::Ignored, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage() -> Rectangle {
        Rectangle::new(Point::new(10.0, 5.0), Size::new(400.0, 200.0))
    }

    #[test]
    fn a_place_reads_back_as_its_gain_and_pan() {
        let whole = View::default().whole(stage());
        for (gain, pan) in [(1.0, 0.5), (0.25, 0.0), (1.8, 1.0), (0.5, 0.3)] {
            let (read_gain, read_pan) = read(whole, place(whole, gain, pan));
            assert!((read_gain - gain).abs() < 1e-3, "{gain} {read_gain}");
            assert!((read_pan - pan).abs() < 1e-5);
        }
        // Unity sits three quarters up, as on the faders.
        assert!((place(whole, 1.0, 0.5).y - (5.0 + 50.0)).abs() < 1e-3);
    }

    #[test]
    fn the_wheel_zooms_round_the_pointer_and_the_view_stays_on_the_stage() {
        let stage = stage();
        let pointer = Point::new(110.0, 60.0);
        let before = read(View::default().whole(stage), pointer);

        let closer = View::default().zoomed(stage, pointer, 4.0);

        assert!((closer.zoom - ZOOM_STEP.powi(4)).abs() < 1e-4);
        let after = read(closer.whole(stage), pointer);
        assert!((after.0 - before.0).abs() < 1e-3 && (after.1 - before.1).abs() < 1e-4);
        // Zoomed in, a channel twice as far right of the pointer moves twice
        // as far on the screen.
        let wide = place(View::default().whole(stage), 1.0, 0.6).x
            - place(View::default().whole(stage), 1.0, 0.5).x;
        let near = place(closer.whole(stage), 1.0, 0.6).x - place(closer.whole(stage), 1.0, 0.5).x;
        assert!((near / wide - closer.zoom).abs() < 1e-3);

        // Moved past an edge, the view stops at it; out it shows everything.
        let pushed = closer.moved(stage, iced::Vector::new(10_000.0, 0.0));
        assert!((pushed.whole(stage).x - stage.x).abs() < 1e-3);
        let back = closer.zoomed(stage, pointer, -40.0);
        assert_eq!(back.whole(stage), stage);
    }
}
