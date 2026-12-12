//! The Grid's patching surface: modules dragged about, cables pulled from an
//! output to an input, knobs dragged up and down, and the envelope's points
//! dragged on its curve. [`grid_art`](crate::widgets::grid_art) draws what is
//! inside a module.

use std::time::{Duration, Instant};

use foniq_core::grid::{Cable, GridPatch, Module, ModuleKind};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::canvas::{self, event, Event, Frame, Path, Stroke, Text};
use iced::{mouse, Color, Point, Rectangle, Renderer, Size, Theme, Vector};

use crate::domains::grid::{GridEdit, GridMsg, GridTarget};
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

fn port_rows(kind: ModuleKind) -> usize {
    kind.inputs().len().max(kind.outputs().len())
}

fn screen_height(kind: ModuleKind) -> f32 {
    if kind == ModuleKind::Wavetable {
        TABLE_SCREEN_H
    } else if grid_art::has_screen(kind) {
        SCREEN_H
    } else {
        0.0
    }
}

fn is_choice(kind: ModuleKind, param: usize) -> bool {
    kind.choices(param).is_some()
}

/// How many of a module's parameters are choices, and how many knobs.
fn controls_of(kind: ModuleKind) -> (usize, usize) {
    let choices = (0..kind.params().len())
        .filter(|&i| is_choice(kind, i))
        .count();
    (choices, kind.params().len() - choices)
}

/// The row naming a Sampler's file, under its screen.
fn file_height(kind: ModuleKind) -> f32 {
    if kind == ModuleKind::Sampler {
        CHOICE_H
    } else {
        0.0
    }
}

fn file_rect(module: &Module) -> Rectangle {
    Rectangle::new(
        Point::new(
            module.x + 8.0,
            screen_top(module) + screen_height(module.kind) + 1.0,
        ),
        Size::new(MODULE_W - 16.0, CHOICE_H - 3.0),
    )
}

/// Whether a module's screen carries a point dragged across it, which sets
/// its second parameter.
fn has_marker(kind: ModuleKind) -> bool {
    matches!(kind, ModuleKind::Wavetable | ModuleKind::Sampler)
}

/// The share across the screen a pointer at `x` is.
fn marker_share(module: &Module, x: f32) -> f32 {
    let area = screen_rect(module);
    ((x - area.x - 3.0) / (area.width - 6.0)).clamp(0.0, 1.0)
}

/// Where the screen starts, under the ports.
fn screen_top(module: &Module) -> f32 {
    module.y + HEADER_H + port_rows(module.kind) as f32 * ROW_H
}

pub fn module_rect(module: &Module) -> Rectangle {
    let (choices, knobs) = controls_of(module.kind);
    let height = screen_top(module) - module.y
        + screen_height(module.kind)
        + file_height(module.kind)
        + choices as f32 * CHOICE_H
        + if knobs > 0 { KNOB_H } else { 0.0 }
        + 6.0;
    Rectangle::new(Point::new(module.x, module.y), Size::new(MODULE_W, height))
}

fn input_port(module: &Module, index: usize) -> Point {
    Point::new(module.x, module.y + HEADER_H + (index as f32 + 0.5) * ROW_H)
}

fn output_port(module: &Module, index: usize) -> Point {
    Point::new(
        module.x + MODULE_W,
        module.y + HEADER_H + (index as f32 + 0.5) * ROW_H,
    )
}

fn screen_rect(module: &Module) -> Rectangle {
    Rectangle::new(
        Point::new(module.x + 8.0, screen_top(module) + 3.0),
        Size::new(MODULE_W - 16.0, screen_height(module.kind) - 7.0),
    )
}

/// The envelope's curve, inside its screen so its points stay on it.
fn curve_rect(module: &Module) -> Rectangle {
    let screen = screen_rect(module);
    Rectangle::new(
        Point::new(screen.x + 4.0, screen.y + 4.0),
        Size::new(screen.width - 8.0, screen.height - 8.0),
    )
}

/// Where a parameter is set: a choice's pill, or its knob's cell.
fn param_rect(module: &Module, index: usize) -> Rectangle {
    let kind = module.kind;
    let (choices, knobs) = controls_of(kind);
    let before = (0..index).filter(|&i| is_choice(kind, i)).count();
    let top = screen_top(module) + screen_height(kind) + file_height(kind);
    if is_choice(kind, index) {
        return Rectangle::new(
            Point::new(module.x + 8.0, top + before as f32 * CHOICE_H + 1.0),
            Size::new(MODULE_W - 16.0, CHOICE_H - 3.0),
        );
    }
    let width = (MODULE_W - 4.0) / knobs.max(1) as f32;
    Rectangle::new(
        Point::new(
            module.x + 2.0 + (index - before) as f32 * width,
            top + choices as f32 * CHOICE_H,
        ),
        Size::new(width, KNOB_H),
    )
}

fn close_rect(module: &Module) -> Rectangle {
    Rectangle::new(
        Point::new(module.x + MODULE_W - HEADER_H, module.y),
        Size::new(HEADER_H, HEADER_H),
    )
}

/// The share of its segment a time takes on the envelope's curve.
fn time_share(ms: f32) -> f32 {
    (ms.max(0.0) / ENVELOPE_MAX_MS).sqrt().min(1.0)
}

fn share_time(share: f32) -> f32 {
    share.clamp(0.0, 1.0).powi(2) * ENVELOPE_MAX_MS
}

/// The envelope's three draggable points: the attack's peak, where the decay
/// meets the sustain, and the release's end.
fn envelope_points(module: &Module) -> [Point; 3] {
    let area = curve_rect(module);
    let segment = area.width / 4.0;
    let [attack, decay, sustain, release] = module.params;
    let peak = Point::new(area.x + time_share(attack) * segment, area.y);
    let held = Point::new(
        peak.x + time_share(decay) * segment,
        area.y + area.height * (1.0 - sustain),
    );
    let end = Point::new(
        held.x + segment * 0.5 + time_share(release) * segment,
        area.y + area.height,
    );
    [peak, held, end]
}

/// The parameters a drag of envelope point `which` to `to` sets.
fn envelope_drag(module: &Module, which: usize, to: Point) -> Vec<(usize, f32)> {
    let area = curve_rect(module);
    let segment = area.width / 4.0;
    let [peak, held, _] = envelope_points(module);
    match which {
        0 => vec![(0, share_time((to.x - area.x) / segment))],
        1 => vec![
            (1, share_time((to.x - peak.x) / segment)),
            (2, 1.0 - ((to.y - area.y) / area.height).clamp(0.0, 1.0)),
        ],
        _ => vec![(3, share_time((to.x - held.x - segment * 0.5) / segment))],
    }
}

/// Whether a parameter is dragged by ratio, as frequencies and times are.
fn is_ratio(kind: ModuleKind, param: usize) -> bool {
    kind.params()
        .get(param)
        .is_some_and(|d| d.min > 0.0 && d.max / d.min >= 100.0)
}

/// `start` moved by a drag of `up` pixels.
fn dragged_value(kind: ModuleKind, param: usize, start: f32, up: f32) -> f32 {
    let Some(d) = kind.params().get(param) else {
        return start;
    };
    if is_ratio(kind, param) {
        return (start * (d.max / d.min).powf(up / DRAG_SPAN)).clamp(d.min, d.max);
    }
    (start + up / DRAG_SPAN * (d.max - d.min)).clamp(d.min, d.max)
}

fn shown_value(kind: ModuleKind, param: usize, value: f32) -> String {
    if let Some(names) = kind.choices(param) {
        return names
            .get(value as usize)
            .copied()
            .unwrap_or_default()
            .to_string();
    }
    let unit = kind.params().get(param).map_or("", |d| d.unit);
    // Short enough to sit under a knob.
    if unit == "Hz" && value >= 1_000.0 {
        return format!("{:.1} kHz", value / 1_000.0);
    }
    if unit == "ms" && value >= 1_000.0 {
        return format!("{:.2} s", value / 1_000.0);
    }
    let number = if value.abs() >= 100.0 {
        format!("{value:.0}")
    } else if value.abs() >= 10.0 {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    };
    if unit.is_empty() {
        number
    } else {
        format!("{number} {unit}")
    }
}

/// A file name short enough for a module.
fn short_name(name: &str) -> String {
    const MOST: usize = 18;
    if name.chars().count() <= MOST {
        name.to_string()
    } else {
        let head: String = name.chars().take(MOST - 1).collect();
        format!("{head}…")
    }
}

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
}

fn near(a: Point, b: Point) -> bool {
    a.distance(b) <= REACH
}

fn hit(patch: &GridPatch, at: Point) -> Option<Hit> {
    // The module drawn last is on top.
    patch.modules.iter().rev().find_map(|module| {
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
        if let Some(param) =
            (0..module.kind.params().len()).find(|&i| param_rect(module, i).contains(at))
        {
            return Some(Hit::Param(id, param));
        }
        module_rect(module).contains(at).then_some(Hit::Module(id))
    })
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
            return None;
        };
        match found {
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
                None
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
                _ => None,
            },
            _ => None,
        }
    }

    fn draw_module(&self, frame: &mut Frame, module: &Module) {
        let rect = module_rect(module);
        let color = module_color(module.kind);
        let shadow = Path::rounded_rectangle(
            rect.position() + Vector::new(0.0, 3.0),
            rect.size(),
            RADIUS.into(),
        );
        frame.fill(&shadow, th::with_alpha(Color::BLACK, 0.25));
        let body = Path::rounded_rectangle(rect.position(), rect.size(), RADIUS.into());
        frame.fill(&body, th::bg_elevated());
        let header = Path::rounded_rectangle(
            rect.position(),
            Size::new(rect.width, HEADER_H),
            iced::border::Radius {
                top_left: RADIUS,
                top_right: RADIUS,
                bottom_right: 0.0,
                bottom_left: 0.0,
            },
        );
        frame.fill(&header, color);
        frame.stroke(
            &body,
            Stroke::default().with_color(th::with_alpha(color, 0.7)),
        );
        label(
            frame,
            module.kind.name(),
            Point::new(rect.x + 10.0, rect.y + HEADER_H / 2.0),
            grid_art::INK,
            Horizontal::Left,
        );
        if module.kind != ModuleKind::Output {
            let close = close_rect(module).center();
            label(frame, "×", close, grid_art::INK, Horizontal::Center);
        }
        for (index, name) in module.kind.inputs().iter().enumerate() {
            let at = input_port(module, index);
            // A wired input takes the colour of what feeds it.
            let source = self
                .patch
                .cable_into(module.id, index as u8)
                .and_then(|cable| self.patch.module(cable.from))
                .map(|from| module_color(from.kind));
            port(frame, at, source.unwrap_or_else(th::text_muted));
            label(
                frame,
                name,
                Point::new(at.x + 9.0, at.y),
                th::text_dim(),
                Horizontal::Left,
            );
        }
        for (index, name) in module.kind.outputs().iter().enumerate() {
            let at = output_port(module, index);
            port(frame, at, color);
            label(
                frame,
                name,
                Point::new(at.x - 9.0, at.y),
                th::text_dim(),
                Horizontal::Right,
            );
        }
        if module.kind == ModuleKind::Envelope {
            grid_art::screen_back(frame, screen_rect(module));
            let area = curve_rect(module);
            let points = envelope_points(module);
            let [peak, held, end] = points;
            let release_from = Point::new(held.x + area.width / 8.0, held.y);
            let floor = area.y + area.height;
            let curve = [Point::new(area.x, floor), peak, held, release_from, end];
            grid_art::glow_curve(frame, &curve, floor, color);
            for point in points {
                frame.fill(&Path::circle(point, 3.0), th::text());
            }
        } else if module.kind == ModuleKind::Sampler {
            self.draw_sampler(frame, module);
        } else if grid_art::has_screen(module.kind) {
            grid_art::screen(frame, module, screen_rect(module));
        }
        for index in 0..module.kind.params().len() {
            self.draw_param(frame, module, index);
        }
    }

    /// A Sampler's waveform, and the row that loads its file.
    fn draw_sampler(&self, frame: &mut Frame, module: &Module) {
        let area = screen_rect(module);
        let sample = self.patch.sample(module.id);
        match sample.and_then(|sample| sample.audio.as_ref()) {
            Some(sound) => grid_art::waveform(frame, module, area, &sound.peaks),
            None => grid_art::screen(frame, module, area),
        }
        let color = module_color(module.kind);
        let row = file_rect(module);
        let pill = Path::rounded_rectangle(row.position(), row.size(), (row.height / 2.0).into());
        frame.fill(&pill, th::with_alpha(color, 0.18));
        frame.stroke(
            &pill,
            Stroke::default().with_color(th::with_alpha(color, 0.6)),
        );
        let name = match sample {
            None => "Load sample…".to_string(),
            Some(sample) => {
                let name = short_name(&sample.source.display_name());
                if sample.audio.is_some() {
                    name
                } else {
                    format!("Missing: {name}")
                }
            }
        };
        label(frame, &name, row.center(), th::text(), Horizontal::Center);
    }

    fn draw_param(&self, frame: &mut Frame, module: &Module, index: usize) {
        let Some(descriptor) = module.kind.params().get(index) else {
            return;
        };
        let color = module_color(module.kind);
        let area = param_rect(module, index);
        let value = module.params[index];
        let shown = shown_value(module.kind, index, value);
        if is_choice(module.kind, index) {
            let pill =
                Path::rounded_rectangle(area.position(), area.size(), (area.height / 2.0).into());
            frame.fill(&pill, th::with_alpha(color, 0.18));
            frame.stroke(
                &pill,
                Stroke::default().with_color(th::with_alpha(color, 0.6)),
            );
            label(frame, &shown, area.center(), th::text(), Horizontal::Center);
            // The arrow that says there are others to pick from.
            let at = Point::new(area.x + area.width - 11.0, area.center_y());
            let arrow = Path::new(|b| {
                b.move_to(Point::new(at.x - 4.0, at.y - 2.0));
                b.line_to(Point::new(at.x + 4.0, at.y - 2.0));
                b.line_to(Point::new(at.x, at.y + 3.0));
                b.close();
            });
            frame.fill(&arrow, th::text_dim());
            return;
        }
        let share_of = |value: f32| {
            if is_ratio(module.kind, index) {
                (value / descriptor.min).ln() / (descriptor.max / descriptor.min).ln()
            } else {
                (value - descriptor.min) / (descriptor.max - descriptor.min)
            }
        };
        // A knob that goes both ways lights from zero.
        let origin = if descriptor.min < 0.0 {
            share_of(0.0)
        } else {
            0.0
        };
        let x = area.center_x();
        grid_art::knob(
            frame,
            Point::new(x, area.y + 15.0),
            share_of(value),
            origin,
            color,
        );
        small_label(
            frame,
            descriptor.name,
            Point::new(x, area.y + 33.0),
            th::text_dim(),
        );
        small_label(frame, &shown, Point::new(x, area.y + 43.0), th::text());
    }
}

fn port(frame: &mut Frame, at: Point, color: Color) {
    frame.fill(&Path::circle(at, PORT_R + 1.5), th::bg_dark());
    frame.fill(&Path::circle(at, PORT_R), color);
}

fn label(frame: &mut Frame, content: &str, at: Point, color: Color, align: Horizontal) {
    text_at(frame, content, at, color, align, 10.0);
}

fn small_label(frame: &mut Frame, content: &str, at: Point, color: Color) {
    text_at(frame, content, at, color, Horizontal::Center, 8.5);
}

fn text_at(
    frame: &mut Frame,
    content: &str,
    at: Point,
    color: Color,
    align: Horizontal,
    size: f32,
) {
    frame.fill_text(Text {
        content: content.to_string(),
        position: at,
        color,
        size: size.into(),
        horizontal_alignment: align,
        vertical_alignment: Vertical::Center,
        ..Text::default()
    });
}

/// The surface's dots, which slide and zoom with the patch.
fn dots(frame: &mut Frame, size: Size, view: View) {
    let mut step = DOT_STEP * view.zoom;
    // Zoomed out, every other dot: they stay apart and few to draw.
    if step < 14.0 {
        step *= 2.0;
    }
    let first = |slide: f32| slide.rem_euclid(step);
    let pan = view.pan;
    let all = Path::new(|path| {
        let mut y = first(pan.y);
        while y < size.height {
            let mut x = first(pan.x);
            while x < size.width {
                path.rectangle(Point::new(x, y), Size::new(1.5, 1.5));
                x += step;
            }
            y += step;
        }
    });
    frame.fill(&all, th::with_alpha(th::text_muted(), 0.35));
}

fn draw_cable(frame: &mut Frame, from: Point, to: Point, color: Color) {
    let path = cable_path(from, to);
    let wire = |width: f32, alpha: f32| {
        Stroke::default()
            .with_color(th::with_alpha(color, alpha))
            .with_width(width)
    };
    frame.stroke(&path, wire(6.0, 0.2));
    frame.stroke(&path, wire(2.0, 0.95));
}

fn cable_path(from: Point, to: Point) -> Path {
    let reach = ((to.x - from.x).abs() * 0.5).max(30.0);
    Path::new(|path| {
        path.move_to(from);
        path.bezier_curve_to(
            Point::new(from.x + reach, from.y),
            Point::new(to.x - reach, to.y),
            to,
        );
    })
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
            Some(Drag::Param { .. }) => return mouse::Interaction::ResizingVertically,
            Some(Drag::Marker { .. }) => return mouse::Interaction::ResizingHorizontally,
            Some(_) => return mouse::Interaction::Grabbing,
            None => {}
        }
        let Some(at) = cursor.position_in(bounds) else {
            return mouse::Interaction::default();
        };
        match hit(self.patch, self.view_of(state).patch_point(at)) {
            Some(Hit::Close(_) | Hit::Output(..) | Hit::Input(..)) => mouse::Interaction::Pointer,
            Some(Hit::Param(id, param))
                if self
                    .patch
                    .module(id)
                    .is_some_and(|module| is_choice(module.kind, param)) =>
            {
                mouse::Interaction::Pointer
            }
            Some(Hit::Param(..)) => mouse::Interaction::ResizingVertically,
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
        for module in &self.patch.modules {
            self.draw_module(&mut frame, module);
        }
        for cable in &self.patch.cables {
            let ends = self
                .patch
                .module(cable.from)
                .zip(self.patch.module(cable.to));
            if let Some((from, to)) = ends {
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
                draw_cable(
                    &mut frame,
                    output_port(module, usize::from(output)),
                    view.patch_point(at),
                    module_color(module.kind),
                );
            }
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
#[path = "grid_editor_tests.rs"]
mod tests;
