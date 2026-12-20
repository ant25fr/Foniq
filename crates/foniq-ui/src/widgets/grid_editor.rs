//! The Grid's patching surface: modules dragged about, cables pulled from an
//! output to an input, knobs dragged up and down, and the envelope's points
//! dragged on its curve. [`grid_art`](crate::widgets::grid_art) draws what is
//! inside a module.

use std::time::{Duration, Instant};

use foniq_core::grid::{Cable, GridPatch, Module, ModuleKind};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::canvas::{self, event, Event, Frame, Path, Stroke, Text};
use iced::{mouse, Color, Point, Rectangle, Renderer, Size, Theme, Vector};

use crate::domains::grid::{GridEdit, GridMsg, GridTarget, Pick, Wire};
use crate::domains::view::{ViewMsg, AT_POINTER};
use crate::message::Message;
use crate::shortcuts::GridGestures;
use crate::state::ContextMenuTarget;
use crate::state::UndoGestureId;
use crate::theme as th;
use crate::widgets::double_click::DoubleClick;
use crate::widgets::grid_art::{self, module_color};

pub const MODULE_W: f32 = 148.0;
const HEADER_H: f32 = 22.0;
const ROW_H: f32 = 15.0;
const SCREEN_H: f32 = 48.0;
/// A Wavetable's screen, tall enough for its table to show its depth.
const TABLE_SCREEN_H: f32 = 80.0;
const CHOICE_H: f32 = 21.0;
/// A knob with its name and value under it.
const KNOB_H: f32 = 50.0;
const RADIUS: f32 = 10.0;
const PORT_R: f32 = 4.5;
/// How near a press must be to a port or a curve point.
const REACH: f32 = 8.0;
/// Pixels of vertical drag that cross a parameter's whole range.
const DRAG_SPAN: f32 = 160.0;
/// The dot of a modulated parameter, and how near a press must be to it.
const DOT_R: f32 = 3.5;
const DOT_REACH: f32 = 6.0;
const ENVELOPE_MAX_MS: f32 = 5_000.0;
/// The spacing of the surface's dots.
const DOT_STEP: f32 = 20.0;
const ZOOM_MIN: f32 = 0.4;
const ZOOM_MAX: f32 = 2.5;
/// How much one notch of the wheel zooms.
const ZOOM_NOTCH: f32 = 1.1;
/// How far from the patch's origin the view can be slid, in patch units.
const PAN_REACH: f32 = 4_000.0;
/// The room left around a patch framed whole.
const FIT_MARGIN: f32 = 12.0;


#[path = "grid_editor_geometry.rs"]
mod geometry;
pub use geometry::module_rect;
use geometry::*;

#[path = "grid_editor_draw.rs"]
mod draw;
use draw::*;

/// What the pointer is on.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Hit {
    Close(u8),
    Output(u8, u8),
    Input(u8, u8),
    Point(u8, usize),
    Param(u8, usize),
    Module(u8),
    Marker(u8),
    File(u8),
    /// The dot of a modulated parameter.
    Depth(u8, usize),
    /// A cable, away from every module.
    Wire(Wire),
}

fn near(a: Point, b: Point) -> bool {
    a.distance(b) <= REACH
}

fn hit(patch: &GridPatch, at: Point) -> Option<Hit> {
    // The module drawn last is on top; a cable passes behind them.
    let on_module = patch.modules.iter().rev().find_map(|module| {
        let id = module.id;
        if module.kind != ModuleKind::Output && close_rect(module).contains(at) {
            return Some(Hit::Close(id));
        }
        if let Some(port) =
            (0..module.kind.outputs().len()).find(|&index| near(output_port(module, index), at))
        {
            return Some(Hit::Output(id, port as u8));
        }
        if let Some(port) =
            (0..module.kind.inputs().len()).find(|&index| near(input_port(module, index), at))
        {
            return Some(Hit::Input(id, port as u8));
        }
        if module.kind == ModuleKind::Envelope {
            if let Some(which) = envelope_points(module).iter().position(|&p| near(p, at)) {
                return Some(Hit::Point(id, which));
            }
        }
        if has_marker(module.kind) && screen_rect(module).contains(at) {
            return Some(Hit::Marker(id));
        }
        if module.kind == ModuleKind::Sampler && file_rect(module).contains(at) {
            return Some(Hit::File(id));
        }
        if let Some(param) = (0..module.kind.params().len()).find(|&i| {
            patch.modulation(id, i).is_some() && depth_point(module, i).distance(at) <= DOT_REACH
        }) {
            return Some(Hit::Depth(id, param));
        }
        if let Some(param) =
            (0..module.kind.params().len()).find(|&i| param_rect(module, i).contains(at))
        {
            return Some(Hit::Param(id, param));
        }
        module_rect(module).contains(at).then_some(Hit::Module(id))
    });
    on_module.or_else(|| wire_at(patch, at).map(Hit::Wire))
}

#[derive(Debug, Clone, Copy)]
enum Drag {
    Module {
        id: u8,
        grab: Vector,
        gesture: UndoGestureId,
    },
    Cable {
        from: u8,
        output: u8,
        /// Groups unplugging with plugging back in, as one undo step.
        gesture: UndoGestureId,
    },
    Param {
        id: u8,
        param: usize,
        from_y: f32,
        start: f32,
        gesture: UndoGestureId,
        moved: bool,
    },
    Point {
        id: u8,
        which: usize,
        gesture: UndoGestureId,
    },
    Pan {
        from: Point,
        start: Vector,
        button: mouse::Button,
    },
    Marker {
        id: u8,
        gesture: UndoGestureId,
    },
    Depth {
        id: u8,
        param: usize,
        from_y: f32,
        start: f32,
        gesture: UndoGestureId,
    },
}

impl Drag {
    /// The button whose release ends the drag.
    fn button(&self) -> mouse::Button {
        match self {
            Self::Pan { button, .. } => *button,
            _ => mouse::Button::Left,
        }
    }
}

/// Where the surface is looked at from: a patch point is on screen at
/// `point * zoom + pan`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct View {
    pan: Vector,
    zoom: f32,
}

impl Default for View {
    fn default() -> Self {
        Self {
            pan: Vector::new(0.0, 0.0),
            zoom: 1.0,
        }
    }
}

impl View {
    fn patch_point(self, screen: Point) -> Point {
        let slid = screen - self.pan;
        Point::new(slid.x / self.zoom, slid.y / self.zoom)
    }

    /// The whole of `patch` in the middle of `size`, never larger than life.
    fn fitting(patch: &GridPatch, size: Size) -> Self {
        let Some(area) = patch
            .modules
            .iter()
            .map(module_rect)
            .reduce(|all, module| all.union(&module))
        else {
            return Self::default();
        };
        let zoom = (size.width / (area.width + 2.0 * FIT_MARGIN))
            .min(size.height / (area.height + 2.0 * FIT_MARGIN))
            .clamp(ZOOM_MIN, 1.0);
        let middle = area.center();
        let pan = Vector::new(
            size.width / 2.0 - middle.x * zoom,
            size.height / 2.0 - middle.y * zoom,
        );
        Self {
            zoom,
            ..Self::default()
        }
        .slid_to(pan, size)
    }

    /// The view that showed `area` of a patch on a surface `size` large.
    fn showing(area: Rectangle, size: Size) -> Option<Self> {
        let zoom = size.width / area.width;
        let kept = zoom.is_finite() && zoom > 0.0 && area.x.is_finite() && area.y.is_finite();
        kept.then(|| {
            let zoom = zoom.clamp(ZOOM_MIN, ZOOM_MAX);
            Self {
                pan: Vector::new(-area.x * zoom, -area.y * zoom),
                zoom,
            }
        })
    }

    /// The patch never slides out of reach.
    fn slid_to(self, pan: Vector, size: Size) -> Self {
        let far = PAN_REACH * self.zoom;
        Self {
            pan: Vector::new(
                pan.x.clamp(-far, (size.width - MODULE_W).max(0.0)),
                pan.y.clamp(-far, (size.height - HEADER_H).max(0.0)),
            ),
            ..self
        }
    }

    /// Zoomed by `notches` of the wheel, the point under `at` staying there.
    fn zoomed(self, notches: f32, at: Point, size: Size) -> Self {
        if !notches.is_finite() {
            return self;
        }
        let zoom =
            (self.zoom * ZOOM_NOTCH.powf(notches.clamp(-5.0, 5.0))).clamp(ZOOM_MIN, ZOOM_MAX);
        let under = self.patch_point(at);
        let pan = Vector::new(at.x - under.x * zoom, at.y - under.y * zoom);
        Self { zoom, ..self }.slid_to(pan, size)
    }
}

#[derive(Debug, Default)]
pub struct GridState {
    drag: Option<Drag>,
    /// How the surface was slid and zoomed, and for which patch.
    view: View,
    /// The surface's size when last acted on.
    size: Size,
    shown: Option<GridTarget>,
    /// The last "Fit" this surface has answered.
    fits: u32,
    double_click: DoubleClick,
}

pub struct GridCanvas<'a> {
    pub patch: &'a GridPatch,
    pub target: GridTarget,
    pub gestures: GridGestures,
    /// Told what the surface shows, for the place a new module takes.
    pub seen: Option<crate::domains::grid::SeenArea>,
    /// The cable picked, which the Delete key takes out.
    pub selected: Option<Pick>,
}

impl GridCanvas<'_> {
    fn edit(&self, edit: GridEdit) -> Message {
        Message::Grid(GridMsg::Edit(self.target, edit))
    }

    fn params_edit(&self, id: u8, values: Vec<(usize, f32)>) -> Message {
        self.edit(GridEdit::SetParams { id, values })
    }

    /// How this patch's surface is looked at: another patch's view is not its
    /// own.
    fn view_of(&self, state: &GridState) -> View {
        self.view_in(state, state.size)
    }

    /// [`Self::view_of`] on a surface `size` large. An editor just opened
    /// looks where this patch was last looked at.
    fn view_in(&self, state: &GridState, size: Size) -> View {
        let looked = self.looked();
        let shown = state.shown == Some(self.target);
        if shown {
            return match looked {
                Some(looked) if looked.fits != state.fits => View::fitting(self.patch, size),
                _ => state.view,
            };
        }
        looked
            .and_then(|looked| View::showing(looked.area, size))
            .unwrap_or_default()
    }

    /// What is kept of the last look at this patch.
    fn looked(&self) -> Option<crate::domains::grid::Looked> {
        let seen = self.seen.as_ref()?.lock().ok()?;
        seen.iter().find(|kept| kept.target == self.target).copied()
    }

    fn take_view(&self, state: &mut GridState) {
        state.view = self.view_of(state);
        state.shown = Some(self.target);
        state.fits = self.looked().map_or(0, |looked| looked.fits);
    }

    fn start_pan(&self, state: &mut GridState, screen: Point, button: mouse::Button) {
        self.take_view(state);
        state.drag = Some(Drag::Pan {
            from: screen,
            start: state.view.pan,
            button,
        });
    }

    fn wheel(&self, state: &mut GridState, delta: mouse::ScrollDelta, at: Point) -> bool {
        let held = self.gestures.held();
        let (notches, touchpad) = match delta {
            mouse::ScrollDelta::Lines { y, .. } => (y, false),
            // Two fingers move the view; a modifier makes them zoom.
            mouse::ScrollDelta::Pixels { x, y } if held.is_empty() => {
                if !(x.is_finite() && y.is_finite()) || (x == 0.0 && y == 0.0) {
                    return false;
                }
                self.take_view(state);
                let slid = state.view.pan + Vector::new(x, y);
                state.view = state.view.slid_to(slid, state.size);
                return true;
            }
            mouse::ScrollDelta::Pixels { y, .. } => (y / 50.0, true),
        };
        if notches == 0.0 {
            return false;
        }
        let up = notches > 0.0;
        let bound = self.gestures.zoom(up, cfg!(target_os = "macos"));
        let Some(closer) = bound.or_else(|| (touchpad && held.command()).then_some(up)) else {
            return false;
        };
        self.take_view(state);
        let notches = if closer {
            notches.abs()
        } else {
            -notches.abs()
        };
        state.view = state.view.zoomed(notches, at, state.size);
        true
    }

    fn press(&self, state: &mut GridState, screen: Point) -> Option<Message> {
        self.take_view(state);
        let at = state.view.patch_point(screen);
        let double = state.double_click.press(
            Instant::now(),
            screen,
            Duration::from_millis(400),
            Some(6.0),
        );
        let Some(found) = hit(self.patch, at) else {
            // The bare surface clicked twice shows the whole patch.
            if double {
                state.double_click.clear();
                state.view = View::fitting(self.patch, state.size);
                return None;
            }
            self.start_pan(state, screen, mouse::Button::Left);
            // The bare surface drops the cable picked.
            return self
                .selected
                .map(|_| Message::Grid(GridMsg::Select(None)));
        };
        match found {
            Hit::Wire(wire) => Some(Message::Grid(GridMsg::Select(Some((
                self.target,
                Pick::Wire(wire),
            ))))),
            Hit::Close(id) => Some(self.edit(GridEdit::Remove(id))),
            Hit::Output(from, output) => {
                state.drag = Some(Drag::Cable {
                    from,
                    output,
                    gesture: UndoGestureId::new(),
                });
                None
            }
            // Pulling a plug takes the cable along to another input.
            Hit::Input(to, input) => {
                let cable = self.patch.cable_into(to, input)?;
                let gesture = UndoGestureId::new();
                state.drag = Some(Drag::Cable {
                    from: cable.from,
                    output: cable.output,
                    gesture,
                });
                let unplug = self.edit(GridEdit::Disconnect { to, input });
                Some(unplug.in_undo_gesture(gesture))
            }
            Hit::Point(id, which) => {
                state.drag = Some(Drag::Point {
                    id,
                    which,
                    gesture: UndoGestureId::new(),
                });
                None
            }
            Hit::Param(id, param) => {
                let module = self.patch.module(id)?;
                // A choice drops its list down, under the pointer.
                if is_choice(module.kind, param) {
                    state.double_click.clear();
                    return Some(Message::View(ViewMsg::ShowContextMenu {
                        x: AT_POINTER,
                        y: AT_POINTER,
                        target: ContextMenuTarget::GridChoice {
                            target: self.target,
                            module: id,
                            param,
                        },
                    }));
                }
                if double {
                    state.double_click.clear();
                    let value = module.kind.params().get(param)?.default;
                    return Some(self.params_edit(id, vec![(param, value)]));
                }
                state.drag = Some(Drag::Param {
                    id,
                    param,
                    from_y: screen.y,
                    start: module.params[param],
                    gesture: UndoGestureId::new(),
                    moved: false,
                });
                None
            }
            Hit::Depth(id, param) => {
                // The dot clicked twice unplugs.
                if double {
                    state.double_click.clear();
                    return Some(self.edit(GridEdit::Unmodulate { to: id, param }));
                }
                state.drag = Some(Drag::Depth {
                    id,
                    param,
                    from_y: screen.y,
                    start: self.patch.modulation(id, param)?.amount,
                    gesture: UndoGestureId::new(),
                });
                None
            }
            Hit::File(id) => Some(Message::Grid(GridMsg::PickSample(self.target, id))),
            // The point jumps to the press and follows the drag.
            Hit::Marker(id) => {
                let gesture = UndoGestureId::new();
                state.drag = Some(Drag::Marker { id, gesture });
                let share = marker_share(self.patch.module(id)?, at.x);
                let set = self.params_edit(id, vec![(1, share)]);
                Some(set.in_undo_gesture(gesture))
            }
            Hit::Module(id) => {
                let module = self.patch.module(id)?;
                state.drag = Some(Drag::Module {
                    id,
                    grab: at - Point::new(module.x, module.y),
                    gesture: UndoGestureId::new(),
                });
                // Pressed, the module is the one Delete takes out.
                (self.selected != Some(Pick::Module(id)))
                    .then(|| Message::Grid(GridMsg::Select(Some((self.target, Pick::Module(id))))))
            }
        }
    }

    fn moved(&self, state: &mut GridState, screen: Point) -> Option<Message> {
        let at = state.view.patch_point(screen);
        match state.drag.as_mut() {
            Some(Drag::Module { id, grab, gesture }) => {
                let to = at - *grab;
                let edit = GridEdit::Move {
                    id: *id,
                    x: to.x,
                    y: to.y,
                };
                Some(self.edit(edit).in_undo_gesture(*gesture))
            }
            Some(Drag::Param {
                id,
                param,
                from_y,
                start,
                gesture,
                moved,
            }) => {
                let module = self.patch.module(*id)?;
                let up = *from_y - screen.y;
                *moved |= up.abs() > 2.0;
                if !*moved {
                    return None;
                }
                let value = dragged_value(module.kind, *param, *start, up);
                let edit = self.params_edit(*id, vec![(*param, value)]);
                Some(edit.in_undo_gesture(*gesture))
            }
            Some(Drag::Point { id, which, gesture }) => {
                let module = self.patch.module(*id)?;
                let edit = self.params_edit(*id, envelope_drag(module, *which, at));
                Some(edit.in_undo_gesture(*gesture))
            }
            Some(Drag::Pan { from, start, .. }) => {
                let slid = *start + (screen - *from);
                state.view = state.view.slid_to(slid, state.size);
                None
            }
            Some(Drag::Marker { id, gesture }) => {
                let share = marker_share(self.patch.module(*id)?, at.x);
                let edit = self.params_edit(*id, vec![(1, share)]);
                Some(edit.in_undo_gesture(*gesture))
            }
            Some(Drag::Depth {
                id,
                param,
                from_y,
                start,
                gesture,
            }) => {
                let amount = (*start + (*from_y - screen.y) / DRAG_SPAN).clamp(-1.0, 1.0);
                let edit = self.edit(GridEdit::SetDepth {
                    to: *id,
                    param: *param,
                    amount,
                });
                Some(edit.in_undo_gesture(*gesture))
            }
            Some(Drag::Cable { .. }) | None => None,
        }
    }

    fn release(&self, state: &mut GridState, screen: Option<Point>) -> Option<Message> {
        let drag = state.drag.take()?;
        let at = state.view.patch_point(screen?);
        match drag {
            Drag::Cable {
                from,
                output,
                gesture,
            } => match hit(self.patch, at)? {
                Hit::Input(to, input) => {
                    let plug = self.edit(GridEdit::Connect(Cable {
                        from,
                        output,
                        to,
                        input,
                    }));
                    Some(plug.in_undo_gesture(gesture))
                }
                // Dropped on a setting, the cable modulates it.
                Hit::Param(to, param) | Hit::Depth(to, param) => {
                    let plug = self.edit(GridEdit::Modulate {
                        from,
                        output,
                        to,
                        param,
                    });
                    Some(plug.in_undo_gesture(gesture))
                }
                _ => None,
            },
            _ => None,
        }
    }

}


impl canvas::Program<Message> for GridCanvas<'_> {
    type State = GridState;

    fn update(
        &self,
        state: &mut GridState,
        event: Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (event::Status, Option<Message>) {
        state.size = bounds.size();
        let on_macos = cfg!(target_os = "macos");
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(button)) => {
                let Some(at) = cursor.position_in(bounds) else {
                    return (event::Status::Ignored, None);
                };
                // A drag in hand keeps the mouse until its button lets go.
                if state.drag.is_some() {
                    return (event::Status::Captured, None);
                }
                if self.gestures.pans(button, on_macos) {
                    self.start_pan(state, at, button);
                    return (event::Status::Captured, None);
                }
                if button != mouse::Button::Left {
                    return (event::Status::Ignored, None);
                }
                (event::Status::Captured, self.press(state, at))
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                match cursor.position_in(bounds) {
                    Some(at) if state.drag.is_none() && self.wheel(state, delta, at) => {
                        (event::Status::Captured, None)
                    }
                    _ => (event::Status::Ignored, None),
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.drag.is_some() => {
                // A drag goes on past the edge.
                let Some(at) = cursor.position_from(bounds.position()) else {
                    return (event::Status::Ignored, None);
                };
                (event::Status::Captured, self.moved(state, at))
            }
            Event::Mouse(mouse::Event::ButtonReleased(button))
                if state.drag.is_some_and(|drag| drag.button() == button) =>
            {
                let at = cursor.position_from(bounds.position());
                (event::Status::Captured, self.release(state, at))
            }
            _ => (event::Status::Ignored, None),
        }
    }

    fn mouse_interaction(
        &self,
        state: &GridState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        match state.drag {
            Some(Drag::Param { .. } | Drag::Depth { .. }) => {
                return mouse::Interaction::ResizingVertically
            }
            Some(Drag::Marker { .. }) => return mouse::Interaction::ResizingHorizontally,
            Some(_) => return mouse::Interaction::Grabbing,
            None => {}
        }
        let Some(at) = cursor.position_in(bounds) else {
            return mouse::Interaction::default();
        };
        match hit(self.patch, self.view_of(state).patch_point(at)) {
            Some(Hit::Close(_) | Hit::Output(..) | Hit::Input(..) | Hit::Wire(_)) => {
                mouse::Interaction::Pointer
            }
            Some(Hit::Param(id, param))
                if self
                    .patch
                    .module(id)
                    .is_some_and(|module| is_choice(module.kind, param)) =>
            {
                mouse::Interaction::Pointer
            }
            Some(Hit::Param(..) | Hit::Depth(..)) => mouse::Interaction::ResizingVertically,
            Some(Hit::Marker(_)) => mouse::Interaction::ResizingHorizontally,
            Some(Hit::File(_)) => mouse::Interaction::Pointer,
            Some(Hit::Point(..) | Hit::Module(_)) => mouse::Interaction::Grab,
            None => mouse::Interaction::default(),
        }
    }

    fn draw(
        &self,
        state: &GridState,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), th::bg_dark());
        let view = self.view_in(state, bounds.size());
        if let Some(seen) = &self.seen {
            if let Ok(mut seen) = seen.lock() {
                let top_left = view.patch_point(Point::ORIGIN);
                let area = Rectangle::new(
                    top_left,
                    Size::new(bounds.width / view.zoom, bounds.height / view.zoom),
                );
                match seen.iter_mut().find(|kept| kept.target == self.target) {
                    Some(looked) => looked.area = area,
                    None => seen.push(crate::domains::grid::Looked {
                        target: self.target,
                        area,
                        fits: 0,
                    }),
                }
            }
        }
        dots(&mut frame, bounds.size(), view);
        frame.translate(view.pan);
        frame.scale(view.zoom);
        let turning = match state.drag {
            Some(Drag::Depth { id, param, .. }) => Some((id, param)),
            _ => None,
        };
        for module in &self.patch.modules {
            self.draw_module(&mut frame, module, turning);
            if self.selected == Some(Pick::Module(module.id)) {
                let rect = module_rect(module);
                frame.stroke(
                    &Path::rounded_rectangle(rect.position(), rect.size(), RADIUS.into()),
                    Stroke::default().with_color(th::text()).with_width(2.0),
                );
            }
        }
        for held in &self.patch.mods {
            let ends = self.patch.module(held.from).zip(self.patch.module(held.to));
            if let Some((from, to)) = ends {
                if self.selected
                    == Some(Pick::Wire(Wire::Modulation {
                        to: held.to,
                        param: usize::from(held.param),
                    }))
                {
                    highlight(
                        &mut frame,
                        output_port(from, usize::from(held.output)),
                        depth_point(to, usize::from(held.param)),
                    );
                }
                // Thinner than a signal's cable: it moves a setting.
                frame.stroke(
                    &cable_path(
                        output_port(from, usize::from(held.output)),
                        depth_point(to, usize::from(held.param)),
                    ),
                    Stroke::default()
                        .with_color(th::with_alpha(module_color(from.kind), 0.55))
                        .with_width(1.5),
                );
            }
        }
        for cable in &self.patch.cables {
            let ends = self
                .patch
                .module(cable.from)
                .zip(self.patch.module(cable.to));
            if let Some((from, to)) = ends {
                if self.selected
                    == Some(Pick::Wire(Wire::Cable {
                        to: cable.to,
                        input: cable.input,
                    }))
                {
                    highlight(
                        &mut frame,
                        output_port(from, usize::from(cable.output)),
                        input_port(to, usize::from(cable.input)),
                    );
                }
                draw_cable(
                    &mut frame,
                    output_port(from, usize::from(cable.output)),
                    input_port(to, usize::from(cable.input)),
                    module_color(from.kind),
                );
            }
        }
        if let Some(Drag::Cable { from, output, .. }) = state.drag {
            if let (Some(module), Some(at)) = (
                self.patch.module(from),
                cursor.position_from(bounds.position()),
            ) {
                let at = view.patch_point(at);
                draw_cable(
                    &mut frame,
                    output_port(module, usize::from(output)),
                    at,
                    module_color(module.kind),
                );
                // The setting the cable would take is framed.
                if let Some(Hit::Param(id, param) | Hit::Depth(id, param)) = hit(self.patch, at) {
                    if let Some(target) = self.patch.module(id) {
                        let area = param_rect(target, param);
                        let outline =
                            Path::rounded_rectangle(area.position(), area.size(), 6.0.into());
                        frame.stroke(
                            &outline,
                            Stroke::default()
                                .with_color(module_color(module.kind))
                                .with_width(1.5),
                        );
                    }
                }
            }
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
#[path = "grid_editor_tests.rs"]
mod tests;
