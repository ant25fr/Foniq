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
const MARGIN: f32 = 24.0;
const DOT_RADIUS: f32 = 11.0;
/// How far a dot's glow reaches at full scale.
const GLOW: f32 = 18.0;
/// How far a dot sharing its place with earlier ones is drawn from it, and
/// how many fit round one ring before the next, wider ring.
const FAN_RADIUS: f32 = 2.0 * DOT_RADIUS + 2.0;
const FAN_STEPS: f32 = 6.0;
const DOUBLE_CLICK: Duration = Duration::from_millis(300);
/// The levels marked across the stage, in dB.
const MARKS: [f32; 9] = [6.0, 3.0, 0.0, -3.0, -6.0, -10.0, -20.0, -30.0, -40.0];
/// The fader's travel at -20 dB: under it a mix has little to place.
const FLOOR_POSITION: f32 = 0.35;
/// The share of the stage's height that the travel under -20 dB, down to
/// silence, is squeezed into. The levels where mixes live get the rest, so
/// the stage reads bigger than the fader's own law would draw it.
const SILENCE_ZONE: f32 = 0.06;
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
    /// The mouse buttons, with what is held, that move the view
    /// (Settings > Shortcuts, the wheel button by default).
    pub pan_with: Vec<crate::shortcuts::KeyCombo>,
    pub held: iced::keyboard::Modifiers,
    /// The view the application keeps, so a tab or a view switched away
    /// and back shows the stage as it was left.
    pub kept: View,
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
    /// The view in hand: where the pointer took it, the view then, and the
    /// button that holds it.
    panning: Option<(Point, View, mouse::Button)>,
    /// The view since this canvas last changed it; until then, the kept one.
    view: Option<View>,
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

/// Where a point of the fader's travel (0 at the bottom, 1 at the top) sits
/// on the stage's height, with the silent end squeezed.
fn stage_position(travel: f32) -> f32 {
    let travel = travel.clamp(0.0, 1.0);
    if travel < FLOOR_POSITION {
        SILENCE_ZONE * travel / FLOOR_POSITION
    } else {
        SILENCE_ZONE + (travel - FLOOR_POSITION) / (1.0 - FLOOR_POSITION) * (1.0 - SILENCE_ZONE)
    }
}

/// The point of the fader's travel at `position` of the stage's height; the
/// inverse of [`stage_position`].
fn travel_position(position: f32) -> f32 {
    let position = position.clamp(0.0, 1.0);
    if position < SILENCE_ZONE {
        FLOOR_POSITION * position / SILENCE_ZONE
    } else {
        FLOOR_POSITION + (position - SILENCE_ZONE) / (1.0 - SILENCE_ZONE) * (1.0 - FLOOR_POSITION)
    }
}

/// Where a channel of `gain` and `pan` sits on the whole stage `whole`.
pub fn place(whole: Rectangle, gain: f32, pan: f32) -> Point {
    Point::new(
        whole.x + pan.clamp(0.0, 1.0) * whole.width,
        whole.y + (1.0 - stage_position(fader_position(gain))) * whole.height,
    )
}

/// The gain and pan of a point on `whole`; the inverse of [`place`].
pub fn read(whole: Rectangle, point: Point) -> (f32, f32) {
    let pan = ((point.x - whole.x) / whole.width).clamp(0.0, 1.0);
    let position = 1.0 - ((point.y - whole.y) / whole.height).clamp(0.0, 1.0);
    (fader_gain(travel_position(position)), pan)
}

impl VisualMixer {
    /// The view shown: this canvas's own once changed, else the kept one.
    fn view(&self, state: &VisualMixerState) -> View {
        state.view.unwrap_or(self.kept)
    }

    /// Takes `view` and has the application keep it.
    fn change_view(state: &mut VisualMixerState, view: View) -> Option<Message> {
        state.view = Some(view);
        Some(Message::KeepVisualMixView(view))
    }

    /// Where each channel's dot is drawn. Dots at the same place fan out
    /// round it, each later one a step further round, so every channel
    /// stays visible and can be picked; a drag still moves the real value.
    fn dots(&self, whole: Rectangle) -> Vec<Point> {
        let places: Vec<Point> = self
            .channels
            .iter()
            .map(|channel| place(whole, channel.gain, channel.pan))
            .collect();
        places
            .iter()
            .enumerate()
            .map(|(index, &at)| {
                let earlier = places[..index]
                    .iter()
                    .filter(|other| other.distance(at) < 1.0)
                    .count();
                if earlier == 0 {
                    return at;
                }
                let angle = (earlier - 1) as f32 * std::f32::consts::TAU / FAN_STEPS
                    - std::f32::consts::FRAC_PI_2;
                let ring = FAN_RADIUS * (1.0 + ((earlier - 1) as f32 / FAN_STEPS).floor());
                Point::new(at.x + ring * angle.cos(), at.y + ring * angle.sin())
            })
            .collect()
    }

    /// The channel under `point`, the topmost drawn first.
    fn hit(&self, stage: Rectangle, view: View, point: Point) -> Option<&Channel> {
        if !stage.contains(point) {
            return None;
        }
        let dots = self.dots(view.whole(stage));
        self.channels
            .iter()
            .zip(dots)
            .rev()
            .find(|(_, dot)| dot.distance(point) <= DOT_RADIUS + 3.0)
            .map(|(channel, _)| channel)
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
        let whole = self.view(state).whole(stage);
        frame.fill_rectangle(stage.position(), stage.size(), theme::bg_dark());
        let label = |frame: &mut canvas::Frame, content: String, at: Point, align| {
            frame.fill_text(canvas::Text {
                content,
                position: at,
                color: theme::text_dim(),
                size: iced::Pixels(12.0),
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
                    && (self.view(state).zoom > 1.5 || [6.0, 0.0, -10.0, -20.0].contains(db))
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
        if self.view(state).zoom > 1.01 {
            frame.fill_text(canvas::Text {
                content: format!("{:.0} %", self.view(state).zoom * 100.0),
                position: Point::new(stage.x + stage.width - 4.0, stage.y + 8.0),
                color: theme::text_dim(),
                size: iced::Pixels(12.0),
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
                        size: iced::Pixels(13.0),
                        font: crate::typography::PERFORM_TECH,
                        horizontal_alignment: align,
                        vertical_alignment: iced::alignment::Vertical::Center,
                        ..Default::default()
                    });
                }
            }
        }
        for (channel, dot) in self.channels.iter().zip(self.dots(whole)) {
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
                size: iced::Pixels(13.0),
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
            .and_then(|point| self.hit(stage(bounds.size()), self.view(state), point));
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
        let whole = self.view(state).whole(stage);
        match event {
            canvas::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let Some(point) = cursor.position_in(bounds).filter(|p| stage.contains(*p)) else {
                    return (canvas::event::Status::Ignored, None);
                };
                let notches = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / 60.0,
                };
                let view = self.view(state).zoomed(stage, point, notches);
                return (
                    canvas::event::Status::Captured,
                    Self::change_view(state, view),
                );
            }
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(point) = cursor.position_in(bounds) else {
                    return (canvas::event::Status::Ignored, None);
                };
                let twice = state
                    .double_click
                    .press(Instant::now(), point, DOUBLE_CLICK, None);
                let Some(channel) = self.hit(stage, self.view(state), point) else {
                    if !stage.contains(point) {
                        return (canvas::event::Status::Ignored, None);
                    }
                    // The empty stage: a double-click shows it all, a drag
                    // moves a closer view.
                    let view = self.view(state);
                    if twice {
                        state.double_click.clear();
                        return (
                            canvas::event::Status::Captured,
                            Self::change_view(state, View::default()),
                        );
                    } else if view.zoom > 1.0 {
                        state.panning = Some((point, view, mouse::Button::Left));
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
                if let Some((from, view, _)) = state.panning {
                    state.double_click.clear();
                    let view = view.moved(stage, point - from);
                    return (
                        canvas::event::Status::Captured,
                        Self::change_view(state, view),
                    );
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
                if state.drag.is_some()
                    || state
                        .panning
                        .is_some_and(|(_, _, button)| button == mouse::Button::Left) =>
            {
                state.drag = None;
                state.panning = None;
                return (canvas::event::Status::Captured, None);
            }
            // The pan gesture: anywhere on the stage, over a dot or not.
            canvas::Event::Mouse(mouse::Event::ButtonPressed(button))
                if state.drag.is_none()
                    && crate::shortcuts::pointer_bound(
                        &self.pan_with,
                        button,
                        self.held,
                        cfg!(target_os = "macos"),
                    ) =>
            {
                let Some(point) = cursor.position_in(bounds).filter(|p| stage.contains(*p)) else {
                    return (canvas::event::Status::Ignored, None);
                };
                state.panning = Some((point, self.view(state), button));
                return (canvas::event::Status::Captured, None);
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(button))
                if state.panning.is_some_and(|(_, _, held)| held == button) =>
            {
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
        // Unity keeps its place on the faders' law (0.75 of the travel), but
        // the travel under -20 dB is squeezed, so it sits a little lower on
        // the stage than three quarters up: the levels in use spread wider.
        let unity = (1.0 - stage_position(0.75)) * 200.0;
        assert!((place(whole, 1.0, 0.5).y - (5.0 + unity)).abs() < 1e-3);
        assert!(
            stage_position(0.75) < 0.75,
            "unity reads lower on the stage"
        );
    }

    #[test]
    fn the_stage_gives_the_levels_in_use_more_room_and_silence_stays_reachable() {
        // The marked floor is the fader's -20 dB.
        let floor = fader_position(foniq_core::level::db_to_amplitude(-20.0));
        assert!((floor - FLOOR_POSITION).abs() < 1e-3, "{floor}");
        // The same 6 dB step takes more of the stage's height than on the
        // fader's own law.
        let step = |from: f32, to: f32| {
            fader_position(foniq_core::level::db_to_amplitude(from))
                - fader_position(foniq_core::level::db_to_amplitude(to))
        };
        let shown = |from: f32, to: f32| {
            stage_position(fader_position(foniq_core::level::db_to_amplitude(from)))
                - stage_position(fader_position(foniq_core::level::db_to_amplitude(to)))
        };
        assert!(shown(0.0, -6.0) > step(0.0, -6.0));
        // The ends and the join are kept, and every position reads back.
        assert_eq!(stage_position(0.0), 0.0);
        assert_eq!(stage_position(1.0), 1.0);
        assert!((stage_position(FLOOR_POSITION) - SILENCE_ZONE).abs() < 1e-6);
        for travel in [0.0, 0.01, 0.1, 0.15, 0.4, 0.75, 1.0] {
            assert!((travel_position(stage_position(travel)) - travel).abs() < 1e-5);
        }
        // The bottom of the stage is still silence, the top still +6 dB.
        let whole = View::default().whole(stage());
        assert_eq!(
            read(whole, Point::new(whole.x, whole.y + whole.height)).0,
            0.0
        );
        let top = read(whole, Point::new(whole.x, whole.y)).0;
        assert!((top - 2.0).abs() < 1e-3, "{top}");
        // And a silent channel sits on the bottom edge.
        assert!((place(whole, 0.0, 0.5).y - (whole.y + whole.height)).abs() < 1e-3);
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

    /// The view after a press of `button` with `held`, a move and a
    /// release, on a stage zoomed in first.
    fn panned(mixer: &VisualMixer, button: mouse::Button) -> (View, View) {
        use canvas::Program;
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(500.0, 300.0));
        let at = |x, y| mouse::Cursor::Available(Point::new(x, y));
        let mut state = VisualMixerState::default();
        let wheel = canvas::Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0.0, y: 6.0 },
        });
        let _ = mixer.update(&mut state, wheel, bounds, at(250.0, 150.0));
        let zoomed = mixer.view(&state);
        let events = [
            canvas::Event::Mouse(mouse::Event::ButtonPressed(button)),
            canvas::Event::Mouse(mouse::Event::CursorMoved {
                position: Point::new(150.0, 100.0),
            }),
            canvas::Event::Mouse(mouse::Event::ButtonReleased(button)),
        ];
        let cursors = [at(250.0, 150.0), at(150.0, 100.0), at(150.0, 100.0)];
        for (event, cursor) in events.into_iter().zip(cursors) {
            let _ = mixer.update(&mut state, event, bounds, cursor);
        }
        (zoomed, mixer.view(&state))
    }

    #[test]
    fn the_wheel_button_moves_a_closer_view_and_another_binding_replaces_it() {
        use crate::shortcuts::{KeyCombo, ShortcutAction, Shortcuts};
        let mut shortcuts = Shortcuts::default();
        let mixer = |shortcuts: &Shortcuts, held| VisualMixer {
            channels: Vec::new(),
            pan_with: shortcuts.combos_for(ShortcutAction::VisualMixPan),
            held,
            kept: View::default(),
        };
        let plain = iced::keyboard::Modifiers::empty();

        let (zoomed, moved) = panned(&mixer(&shortcuts, plain), mouse::Button::Middle);
        assert!(zoomed.zoom > 1.0);
        assert!(
            moved.centre.0 > zoomed.centre.0,
            "dragged left, the view goes right"
        );

        let alt_left =
            KeyCombo::pointer(mouse::Button::Left, iced::keyboard::Modifiers::ALT, false).unwrap();
        shortcuts.set_binding(ShortcutAction::VisualMixPan, vec![alt_left]);
        let (zoomed, unmoved) = panned(&mixer(&shortcuts, plain), mouse::Button::Middle);
        assert_eq!(zoomed, unmoved, "the wheel button no longer pans");
        let (zoomed, moved) = panned(
            &mixer(&shortcuts, iced::keyboard::Modifiers::ALT),
            mouse::Button::Left,
        );
        assert_ne!(zoomed, moved);
    }

    #[test]
    fn a_zoom_is_kept_by_the_application_and_shown_by_a_new_canvas() {
        use canvas::Program;
        let mixer = VisualMixer {
            channels: Vec::new(),
            pan_with: Vec::new(),
            held: iced::keyboard::Modifiers::empty(),
            kept: View::default(),
        };
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(500.0, 300.0));
        let mut state = VisualMixerState::default();
        let wheel = canvas::Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0.0, y: 4.0 },
        });
        let (_, message) = mixer.update(
            &mut state,
            wheel,
            bounds,
            mouse::Cursor::Available(Point::new(250.0, 150.0)),
        );
        let Some(Message::KeepVisualMixView(kept)) = message else {
            panic!("a zoom is handed to the application");
        };
        assert!(kept.zoom > 1.0);
        // Another tab, then back: a new canvas state, the kept view.
        let back = VisualMixer { kept, ..mixer };
        assert_eq!(back.view(&VisualMixerState::default()), kept);
    }

    #[test]
    fn the_wheel_button_alone_is_a_gesture_to_bind() {
        use crate::shortcuts::KeyCombo;
        let plain = iced::keyboard::Modifiers::empty();
        let middle = KeyCombo::pointer(mouse::Button::Middle, plain, false).unwrap();
        assert_eq!(middle.label(false), "Wheel button");
        assert!(KeyCombo::pointer(mouse::Button::Left, plain, false).is_none());
    }

    #[test]
    fn dots_at_one_place_fan_out_and_each_can_be_picked() {
        let channel = |name: &str| Channel {
            id: TrackId::new(),
            name: name.into(),
            color: Color::WHITE,
            gain: 1.0,
            pan: 0.5,
            level: 0.0,
            selected: false,
        };
        let mixer = VisualMixer {
            channels: vec![channel("Master"), channel("Bass"), channel("Keys")],
            pan_with: Vec::new(),
            held: iced::keyboard::Modifiers::empty(),
            kept: View::default(),
        };
        let view = View::default();
        let dots = mixer.dots(view.whole(stage()));

        assert_eq!(
            dots[0],
            place(view.whole(stage()), 1.0, 0.5),
            "the first keeps its place"
        );
        for (a, b) in [(0, 1), (0, 2), (1, 2)] {
            assert!(
                dots[a].distance(dots[b]) >= 2.0 * DOT_RADIUS,
                "{a} and {b} overlap"
            );
        }
        for (index, dot) in dots.iter().enumerate() {
            let picked = mixer
                .hit(stage(), view, *dot)
                .map(|channel| channel.name.as_str());
            assert_eq!(picked, Some(mixer.channels[index].name.as_str()));
        }
    }
}
