//! The Mallets card's pictures, each computed by the instrument's own
//! `modes` and each with its points to drag:
//!
//! - **Modes**: the resonator's partials as lines, height for level, place
//!   for frequency. The highest mode's head is the Inharmonic point.
//! - **Decay**: how each mode dies away, on a dB scale. The fundamental's
//!   end is the Decay point, the highest mode's end the Material point.
//! - **Strike**: the body struck, with the mallet where Position puts it.
//!   A press plays a note there, a drag moves the mallet.

use foniq_core::id::TrackId;
use foniq_instruments::mallets::{self, param, Body, Mode, MALLETS_PARAMS, MODES};
use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

use crate::message::Message;
use crate::state::UndoGestureId;
use crate::theme as th;

/// How close the pointer must come to a point to take it.
const REACH: f32 = 9.0;
const DOT: f32 = 3.5;
/// The note a press on the Strike picture plays.
pub const STRIKE_NOTE: u8 = 72;

fn value(params: &[f32], index: usize) -> f32 {
    params
        .get(index)
        .copied()
        .filter(|value| value.is_finite())
        .unwrap_or(MALLETS_PARAMS[index].default)
}

fn clamp(index: usize, value: f32) -> f32 {
    let range = &MALLETS_PARAMS[index];
    value.clamp(range.min, range.max)
}

fn plot_rect(size: Size) -> Rectangle {
    Rectangle::new(
        Point::new(6.0, 4.0),
        Size::new((size.width - 12.0).max(1.0), (size.height - 10.0).max(1.0)),
    )
}

fn grid(frame: &mut canvas::Frame, plot: Rectangle) {
    for level in [0.25, 0.5, 0.75] {
        let y = plot.y + level * plot.height;
        frame.stroke(
            &canvas::Path::line(Point::new(plot.x, y), Point::new(plot.x + plot.width, y)),
            canvas::Stroke::default()
                .with_color(th::with_alpha(th::border(), 0.4))
                .with_width(1.0),
        );
    }
}

fn dot(frame: &mut canvas::Frame, at: Point, accent: Color, lit: bool) {
    let path = canvas::Path::circle(at, if lit { DOT + 1.0 } else { DOT });
    frame.fill(&path, if lit { accent } else { th::bg_dark() });
    frame.stroke(
        &path,
        canvas::Stroke::default().with_color(accent).with_width(1.5),
    );
}

/// The mode with the highest ratio: the last a body lists.
fn top(modes: &[Mode; MODES]) -> Mode {
    modes[MODES - 1]
}

/// The edit a drag makes and the gesture it belongs to.
#[derive(Debug, Default)]
pub struct DragState {
    held: Option<(usize, UndoGestureId, f32)>,
}

fn drag_update(
    state: &mut DragState,
    event: &canvas::Event,
    bounds: Rectangle,
    cursor: mouse::Cursor,
    pick: impl Fn(Point) -> Option<(usize, f32)>,
    value_at: impl Fn(usize, f32, Point) -> f32,
    track_id: TrackId,
) -> (canvas::event::Status, Option<Message>) {
    match event {
        canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
            let Some((handle, frozen)) = cursor.position_in(bounds).and_then(&pick) else {
                return (canvas::event::Status::Ignored, None);
            };
            state.held = Some((handle, UndoGestureId::new(), frozen));
            (canvas::event::Status::Captured, None)
        }
        canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
            let (Some((handle, gesture, frozen)), Some(at)) = (state.held, cursor.position())
            else {
                return (canvas::event::Status::Ignored, None);
            };
            let local = Point::new(at.x - bounds.x, at.y - bounds.y);
            let index = handle;
            (
                canvas::event::Status::Captured,
                Some(
                    Message::set_instrument_param(track_id, index, value_at(index, frozen, local))
                        .in_undo_gesture(gesture),
                ),
            )
        }
        canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            if state.held.take().is_some() =>
        {
            (canvas::event::Status::Captured, None)
        }
        _ => (canvas::event::Status::Ignored, None),
    }
}

/// The partials as lines on a log frequency axis.
pub struct ModesPlot<'a> {
    pub track_id: TrackId,
    pub params: &'a [f32],
    pub accent: Color,
}

/// The ratios the Modes axis spans.
const LOWEST_RATIO: f32 = 0.4;
const HIGHEST_RATIO: f32 = 200.0;

impl ModesPlot<'_> {
    fn x_of(plot: Rectangle, ratio: f32) -> f32 {
        let place =
            (ratio.max(LOWEST_RATIO) / LOWEST_RATIO).ln() / (HIGHEST_RATIO / LOWEST_RATIO).ln();
        plot.x + place.clamp(0.0, 1.0) * plot.width
    }

    fn ratio_at(plot: Rectangle, x: f32) -> f32 {
        let place = ((x - plot.x) / plot.width).clamp(0.0, 1.0);
        LOWEST_RATIO * (HIGHEST_RATIO / LOWEST_RATIO).powf(place)
    }

    fn head(&self, plot: Rectangle, mode: Mode) -> Point {
        Point::new(
            Self::x_of(plot, mode.ratio),
            plot.y + (1.0 - mode.level.clamp(0.0, 1.0)) * plot.height,
        )
    }

    /// The Inharmonic that puts the highest mode at `ratio`.
    pub fn inharmonic_for(&self, ratio: f32) -> f32 {
        let body = Body::from_param(value(self.params, param::TYPE));
        let plain = body.ratios()[MODES - 1];
        if plain <= 1.0 || ratio <= 1.0 {
            return value(self.params, param::INHARMONIC);
        }
        clamp(param::INHARMONIC, (ratio.ln() / plain.ln() - 1.0) / 0.15)
    }

    fn near_handle(&self, at: Point, size: Size) -> bool {
        let plot = plot_rect(size);
        self.head(plot, top(&mallets::modes(self.params)))
            .distance(at)
            <= REACH
    }
}

impl canvas::Program<Message> for ModesPlot<'_> {
    type State = DragState;

    fn update(
        &self,
        state: &mut Self::State,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        let size = bounds.size();
        drag_update(
            state,
            &event,
            bounds,
            cursor,
            |at| {
                self.near_handle(at, size)
                    .then_some((param::INHARMONIC, 0.0))
            },
            |_, _, at| self.inharmonic_for(Self::ratio_at(plot_rect(size), at.x)),
            self.track_id,
        )
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.held.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor
            .position_in(bounds)
            .is_some_and(|at| self.near_handle(at, bounds.size()))
        {
            mouse::Interaction::ResizingHorizontally
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), th::bg_dark());
        let plot = plot_rect(bounds.size());
        grid(&mut frame, plot);
        let modes = mallets::modes(self.params);
        let longest = modes.iter().map(|mode| mode.decay).fold(0.0, f32::max);
        let floor = plot.y + plot.height;
        for mode in modes {
            let head = self.head(plot, mode);
            // A mode that rings longer is drawn stronger.
            let strength = 0.35 + 0.65 * (mode.decay / longest.max(1e-3)).sqrt();
            frame.stroke(
                &canvas::Path::line(Point::new(head.x, floor), head),
                canvas::Stroke::default()
                    .with_color(th::with_alpha(self.accent, strength))
                    .with_width(2.0),
            );
        }
        let lit = state.held.is_some()
            || cursor
                .position_in(bounds)
                .is_some_and(|at| self.near_handle(at, bounds.size()));
        dot(&mut frame, self.head(plot, top(&modes)), self.accent, lit);
        vec![frame.into_geometry()]
    }
}

/// Each mode's fall on a dB scale over the fundamental's decay.
pub struct DecayCurves<'a> {
    pub track_id: TrackId,
    pub params: &'a [f32],
    pub accent: Color,
}

const FLOOR_DB: f32 = -60.0;

impl DecayCurves<'_> {
    /// The seconds the plot spans.
    fn span(&self) -> f32 {
        mallets::modes(self.params)
            .iter()
            .map(|mode| mode.decay)
            .fold(0.0, f32::max)
            .max(0.05)
            * 1.15
    }

    fn x_of(plot: Rectangle, seconds: f32, span: f32) -> f32 {
        plot.x + (seconds / span).clamp(0.0, 1.0) * plot.width
    }

    /// The fundamental's and the highest mode's ends, as (parameter, point).
    fn handles(&self, plot: Rectangle, span: f32) -> [(usize, Point); 2] {
        let modes = mallets::modes(self.params);
        let floor = plot.y + plot.height;
        [
            (
                param::DECAY,
                Point::new(Self::x_of(plot, modes[0].decay, span), floor),
            ),
            (
                param::MATERIAL,
                Point::new(Self::x_of(plot, top(&modes).decay, span), floor),
            ),
        ]
    }

    fn pick(&self, at: Point, size: Size) -> Option<(usize, f32)> {
        let span = self.span();
        self.handles(plot_rect(size), span)
            .into_iter()
            .map(|(index, point)| (index, point.distance(at)))
            .filter(|(_, distance)| *distance <= REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| (index, span))
    }

    /// The value a drag of `index`'s point to `seconds` gives.
    pub fn value_for(&self, index: usize, seconds: f32) -> f32 {
        let body = Body::from_param(value(self.params, param::TYPE));
        let modes = mallets::modes(self.params);
        if index == param::DECAY {
            clamp(param::DECAY, seconds / body.sustain())
        } else {
            // decay_top = decay_0 * ratio^(-1.5 material)
            let ratio = top(&modes).ratio.max(1.0001);
            let shorter = (seconds / modes[0].decay.max(1e-3)).clamp(1e-6, 1.0);
            clamp(param::MATERIAL, -shorter.ln() / (1.5 * ratio.ln()))
        }
    }
}

impl canvas::Program<Message> for DecayCurves<'_> {
    type State = DragState;

    fn update(
        &self,
        state: &mut Self::State,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        let size = bounds.size();
        drag_update(
            state,
            &event,
            bounds,
            cursor,
            |at| self.pick(at, size),
            |index, span, at| {
                let plot = plot_rect(size);
                let seconds = ((at.x - plot.x) / plot.width).clamp(0.0, 1.0) * span;
                self.value_for(index, seconds)
            },
            self.track_id,
        )
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.held.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor
            .position_in(bounds)
            .and_then(|at| self.pick(at, bounds.size()))
            .is_some()
        {
            mouse::Interaction::ResizingHorizontally
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), th::bg_dark());
        let plot = plot_rect(bounds.size());
        grid(&mut frame, plot);
        // While a point is held, the span the drag started on.
        let span = state.held.map_or(self.span(), |(.., span)| span);
        let modes = mallets::modes(self.params);
        let loudest = modes.iter().map(|mode| mode.level).fold(0.0, f32::max);
        let y_of = |db: f32| plot.y + (db.clamp(FLOOR_DB, 0.0) / FLOOR_DB) * plot.height;
        for (index, mode) in modes.iter().enumerate() {
            let start = 20.0 * (mode.level / loudest.max(1e-6)).max(1e-3).log10();
            let path = canvas::Path::new(|builder| {
                let steps = 32;
                for step in 0..=steps {
                    let seconds = span * step as f32 / steps as f32;
                    let db = start - 60.0 * seconds / mode.decay.max(1e-3);
                    let point = Point::new(Self::x_of(plot, seconds, span), y_of(db));
                    if step == 0 {
                        builder.move_to(point);
                    } else {
                        builder.line_to(point);
                    }
                    if db <= FLOOR_DB {
                        break;
                    }
                }
            });
            let main = index == 0 || index == MODES - 1;
            frame.stroke(
                &path,
                canvas::Stroke::default()
                    .with_color(th::with_alpha(self.accent, if main { 1.0 } else { 0.4 }))
                    .with_width(if main { 2.0 } else { 1.0 }),
            );
        }
        let held = state.held.map(|(index, ..)| index);
        let hovered = cursor
            .position_in(bounds)
            .and_then(|at| self.pick(at, bounds.size()))
            .map(|(index, _)| index);
        for (index, point) in self.handles(plot, span) {
            let lit = held == Some(index) || (held.is_none() && hovered == Some(index));
            dot(&mut frame, point, self.accent, lit);
        }
        vec![frame.into_geometry()]
    }
}

/// The body struck, and the mallet on it.
pub struct StrikePicture<'a> {
    pub track_id: TrackId,
    pub params: &'a [f32],
    pub accent: Color,
}

#[derive(Debug, Default)]
pub struct StrikeState {
    /// The gesture of a press, while the note it played sounds.
    held: Option<UndoGestureId>,
    /// The side of the body the mallet was last put on.
    right: bool,
}

impl StrikePicture<'_> {
    fn body_rect(size: Size) -> Rectangle {
        let inset = 10.0;
        Rectangle::new(
            Point::new(inset, inset * 0.6),
            Size::new(
                (size.width - 2.0 * inset).max(1.0),
                (size.height - 1.2 * inset).max(1.0),
            ),
        )
    }

    /// The Position a pointer at `x` gives: 0 at either edge, 0.5 in the
    /// middle; and whether it is on the right half.
    pub fn position_at(x: f32, width: f32) -> (f32, bool) {
        let body = Self::body_rect(Size::new(width, 1.0));
        let place = ((x - body.x) / body.width).clamp(0.0, 1.0);
        (
            clamp(param::POSITION, 0.5 - (place - 0.5).abs()),
            place > 0.5,
        )
    }

    fn mallet_x(&self, body: Rectangle, right: bool) -> f32 {
        let position = value(self.params, param::POSITION);
        let place = if right { 1.0 - position } else { position };
        body.x + place * body.width
    }
}

impl canvas::Program<Message> for StrikePicture<'_> {
    type State = StrikeState;

    fn update(
        &self,
        state: &mut Self::State,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(at) = cursor.position_in(bounds) else {
                    return (canvas::event::Status::Ignored, None);
                };
                let gesture = UndoGestureId::new();
                state.held = Some(gesture);
                let (position, right) = Self::position_at(at.x, bounds.width);
                state.right = right;
                // The mallet moves there first, then strikes.
                (
                    canvas::event::Status::Captured,
                    Some(Message::Batch(vec![
                        Message::set_instrument_param(self.track_id, param::POSITION, position)
                            .in_undo_gesture(gesture),
                        Message::audition_note(self.track_id, STRIKE_NOTE, true),
                    ])),
                )
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (Some(gesture), Some(at)) = (state.held, cursor.position()) else {
                    return (canvas::event::Status::Ignored, None);
                };
                let (position, right) = Self::position_at(at.x - bounds.x, bounds.width);
                state.right = right;
                (
                    canvas::event::Status::Captured,
                    Some(
                        Message::set_instrument_param(self.track_id, param::POSITION, position)
                            .in_undo_gesture(gesture),
                    ),
                )
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.held.take().is_some() =>
            {
                (
                    canvas::event::Status::Captured,
                    Some(Message::release_audition_notes(
                        self.track_id,
                        vec![STRIKE_NOTE],
                    )),
                )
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
        if state.held.is_some() || cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), th::bg_dark());
        let area = Self::body_rect(bounds.size());
        let body = Body::from_param(value(self.params, param::TYPE));
        let material = th::blend(th::bg_elevated(), self.accent, 0.35);
        let edge = canvas::Stroke::default()
            .with_color(th::with_alpha(self.accent, 0.8))
            .with_width(1.5);
        let middle = area.center_y();
        let struck = if state.held.is_some() { 1.0 } else { 0.0 };
        match body {
            Body::Membrane | Body::Plate | Body::Bell => {
                // Seen from above: a round head, a square plate or a bell's
                // mouth, as wide as the picture allows.
                let height = area.height;
                let path = match body {
                    Body::Membrane => canvas::Path::new(|b| {
                        b.ellipse(iced::widget::canvas::path::arc::Elliptical {
                            center: Point::new(area.center_x(), middle),
                            radii: iced::Vector::new(area.width / 2.0, height / 2.0),
                            rotation: iced::Radians(0.0),
                            start_angle: iced::Radians(0.0),
                            end_angle: iced::Radians(std::f32::consts::TAU),
                        })
                    }),
                    Body::Plate => {
                        canvas::Path::rounded_rectangle(area.position(), area.size(), 2.0.into())
                    }
                    _ => canvas::Path::new(|b| {
                        // A bell's profile: narrow crown, flaring lip.
                        let (left, right) = (area.x, area.x + area.width);
                        let crown = area.width * 0.18;
                        b.move_to(Point::new(area.center_x() - crown, area.y));
                        b.line_to(Point::new(area.center_x() + crown, area.y));
                        b.quadratic_curve_to(
                            Point::new(right - area.width * 0.12, middle),
                            Point::new(right, area.y + area.height),
                        );
                        b.line_to(Point::new(left, area.y + area.height));
                        b.quadratic_curve_to(
                            Point::new(left + area.width * 0.12, middle),
                            Point::new(area.center_x() - crown, area.y),
                        );
                        b.close();
                    }),
                };
                frame.fill(&path, material);
                frame.stroke(&path, edge);
            }
            Body::Marimba | Body::Vibes | Body::Glock | Body::Tine => {
                // A bar side on, thinner for metal, a tine clamped at one end.
                let thickness = match body {
                    Body::Marimba => 0.55,
                    Body::Vibes => 0.4,
                    Body::Glock => 0.3,
                    _ => 0.18,
                } * area.height;
                let bar = Rectangle::new(
                    Point::new(area.x, middle - thickness / 2.0),
                    Size::new(area.width, thickness),
                );
                let path = canvas::Path::rounded_rectangle(bar.position(), bar.size(), 2.0.into());
                frame.fill(&path, material);
                frame.stroke(&path, edge);
                if body == Body::Tine {
                    frame.fill_rectangle(
                        Point::new(area.x - 4.0, area.y),
                        Size::new(8.0, area.height),
                        th::text_muted(),
                    );
                } else {
                    // The bar rests on cords at its nodes, 22 % from each end.
                    for place in [0.224, 0.776] {
                        let x = area.x + place * area.width;
                        frame.fill(
                            &canvas::Path::circle(
                                Point::new(x, middle + thickness / 2.0 + 2.0),
                                2.0,
                            ),
                            th::text_muted(),
                        );
                    }
                }
            }
        }
        // The mallet: a shaft and a head, lower while it strikes.
        let x = self.mallet_x(area, state.right);
        let head_y = area.y + 4.0 + struck * 3.0;
        let hardness = value(self.params, param::HARDNESS);
        let head = canvas::Path::circle(Point::new(x, head_y), 4.0 + 2.0 * (1.0 - hardness));
        frame.stroke(
            &canvas::Path::line(
                Point::new(x, head_y),
                Point::new(x + 14.0, (head_y - 18.0).max(0.0)),
            ),
            canvas::Stroke::default()
                .with_color(th::text_dim())
                .with_width(1.5),
        );
        frame.fill(&head, self.accent);
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> Vec<f32> {
        MALLETS_PARAMS.iter().map(|d| d.default).collect()
    }

    #[test]
    fn dragging_a_point_back_to_where_it_is_keeps_its_value() {
        let mut params = defaults();
        params[param::INHARMONIC] = 0.4;
        params[param::MATERIAL] = 0.3;
        params[param::DECAY] = 2.0;
        let modes = mallets::modes(&params);
        let plot = ModesPlot {
            track_id: TrackId::new(),
            params: &params,
            accent: Color::WHITE,
        };
        assert!((plot.inharmonic_for(top(&modes).ratio) - 0.4).abs() < 1e-3);
        let curves = DecayCurves {
            track_id: TrackId::new(),
            params: &params,
            accent: Color::WHITE,
        };
        assert!((curves.value_for(param::DECAY, modes[0].decay) - 2.0).abs() < 1e-3);
        assert!((curves.value_for(param::MATERIAL, top(&modes).decay) - 0.3).abs() < 1e-3);
    }

    #[test]
    fn the_strike_picture_maps_both_halves_to_the_same_positions() {
        let (edge, _) = StrikePicture::position_at(10.0, 220.0);
        let (middle, _) = StrikePicture::position_at(110.0, 220.0);
        let (left, left_side) = StrikePicture::position_at(60.0, 220.0);
        let (right, right_side) = StrikePicture::position_at(160.0, 220.0);
        assert!(edge < 0.01);
        assert!((middle - 0.5).abs() < 0.01);
        assert!((left - right).abs() < 1e-4);
        assert!(!left_side && right_side);
    }
}
