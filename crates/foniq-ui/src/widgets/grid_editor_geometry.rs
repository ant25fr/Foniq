//! Where each part of a module lies, and how its values read.

use super::*;

pub(super) fn port_rows(kind: ModuleKind) -> usize {
    kind.inputs().len().max(kind.outputs().len())
}

pub(super) fn screen_height(kind: ModuleKind) -> f32 {
    if kind == ModuleKind::Wavetable {
        TABLE_SCREEN_H
    } else if grid_art::has_screen(kind) {
        SCREEN_H
    } else {
        0.0
    }
}

pub(super) fn is_choice(kind: ModuleKind, param: usize) -> bool {
    kind.choices(param).is_some()
}

/// How many of a module's parameters are choices, and how many knobs.
pub(super) fn controls_of(kind: ModuleKind) -> (usize, usize) {
    let choices = (0..kind.params().len())
        .filter(|&i| is_choice(kind, i))
        .count();
    (choices, kind.params().len() - choices)
}

/// The row naming a Sampler's file, under its screen.
pub(super) fn file_height(kind: ModuleKind) -> f32 {
    if kind == ModuleKind::Sampler {
        CHOICE_H
    } else {
        0.0
    }
}

pub(super) fn file_rect(module: &Module) -> Rectangle {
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
pub(super) fn has_marker(kind: ModuleKind) -> bool {
    matches!(kind, ModuleKind::Wavetable | ModuleKind::Sampler)
}

/// The share across the screen a pointer at `x` is.
pub(super) fn marker_share(module: &Module, x: f32) -> f32 {
    let area = screen_rect(module);
    ((x - area.x - 3.0) / (area.width - 6.0)).clamp(0.0, 1.0)
}

/// Where the screen starts, under the ports.
pub(super) fn screen_top(module: &Module) -> f32 {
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

pub(super) fn input_port(module: &Module, index: usize) -> Point {
    Point::new(module.x, module.y + HEADER_H + (index as f32 + 0.5) * ROW_H)
}

pub(super) fn output_port(module: &Module, index: usize) -> Point {
    Point::new(
        module.x + MODULE_W,
        module.y + HEADER_H + (index as f32 + 0.5) * ROW_H,
    )
}

pub(super) fn screen_rect(module: &Module) -> Rectangle {
    Rectangle::new(
        Point::new(module.x + 8.0, screen_top(module) + 3.0),
        Size::new(MODULE_W - 16.0, screen_height(module.kind) - 7.0),
    )
}

/// The envelope's curve, inside its screen so its points stay on it.
pub(super) fn curve_rect(module: &Module) -> Rectangle {
    let screen = screen_rect(module);
    Rectangle::new(
        Point::new(screen.x + 4.0, screen.y + 4.0),
        Size::new(screen.width - 8.0, screen.height - 8.0),
    )
}

/// Where a parameter is set: a choice's pill, or its knob's cell.
pub(super) fn param_rect(module: &Module, index: usize) -> Rectangle {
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

/// Where a modulated parameter shows its dot, whose drag sets the depth.
pub(super) fn depth_point(module: &Module, index: usize) -> Point {
    let area = param_rect(module, index);
    if is_choice(module.kind, index) {
        Point::new(area.x + 9.0, area.center_y())
    } else {
        Point::new(area.x + area.width - 5.0, area.y + 5.0)
    }
}

pub(super) fn close_rect(module: &Module) -> Rectangle {
    Rectangle::new(
        Point::new(module.x + MODULE_W - HEADER_H, module.y),
        Size::new(HEADER_H, HEADER_H),
    )
}

/// How near a press must be to a cable to pick it.
const WIRE_REACH: f32 = 6.0;

fn segment_distance(a: Point, b: Point, at: Point) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let share = if length <= f32::EPSILON {
        0.0
    } else {
        (((at.x - a.x) * dx + (at.y - a.y) * dy) / length).clamp(0.0, 1.0)
    };
    at.distance(Point::new(a.x + dx * share, a.y + dy * share))
}

/// Whether `at` is on the cable drawn from `from` to `to`, as
/// [`cable_path`] bends it.
fn on_cable(from: Point, to: Point, at: Point) -> bool {
    let reach = ((to.x - from.x).abs() * 0.5).max(30.0);
    let (c1, c2) = (
        Point::new(from.x + reach, from.y),
        Point::new(to.x - reach, to.y),
    );
    const STEPS: usize = 32;
    let point = |step: usize| {
        let t = step as f32 / STEPS as f32;
        let u = 1.0 - t;
        let blend = |a: f32, b: f32, c: f32, d: f32| {
            u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
        };
        Point::new(
            blend(from.x, c1.x, c2.x, to.x),
            blend(from.y, c1.y, c2.y, to.y),
        )
    };
    (0..STEPS).any(|step| segment_distance(point(step), point(step + 1), at) <= WIRE_REACH)
}

/// The cable under `at`, a cable of a signal before one of a modulation.
pub(super) fn wire_at(patch: &GridPatch, at: Point) -> Option<Wire> {
    let cable = patch.cables.iter().rev().find(|cable| {
        let ends = patch.module(cable.from).zip(patch.module(cable.to));
        ends.is_some_and(|(from, to)| {
            on_cable(
                output_port(from, usize::from(cable.output)),
                input_port(to, usize::from(cable.input)),
                at,
            )
        })
    });
    if let Some(cable) = cable {
        return Some(Wire::Cable {
            to: cable.to,
            input: cable.input,
        });
    }
    patch
        .mods
        .iter()
        .rev()
        .find(|held| {
            let ends = patch.module(held.from).zip(patch.module(held.to));
            ends.is_some_and(|(from, to)| {
                on_cable(
                    output_port(from, usize::from(held.output)),
                    depth_point(to, usize::from(held.param)),
                    at,
                )
            })
        })
        .map(|held| Wire::Modulation {
            to: held.to,
            param: usize::from(held.param),
        })
}

/// The share of its segment a time takes on the envelope's curve.
pub(super) fn time_share(ms: f32) -> f32 {
    (ms.max(0.0) / ENVELOPE_MAX_MS).sqrt().min(1.0)
}

pub(super) fn share_time(share: f32) -> f32 {
    share.clamp(0.0, 1.0).powi(2) * ENVELOPE_MAX_MS
}

/// The envelope's three draggable points: the attack's peak, where the decay
/// meets the sustain, and the release's end.
pub(super) fn envelope_points(module: &Module) -> [Point; 3] {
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
pub(super) fn envelope_drag(module: &Module, which: usize, to: Point) -> Vec<(usize, f32)> {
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

/// `start` moved by a drag of `up` pixels.
pub(super) fn dragged_value(kind: ModuleKind, param: usize, start: f32, up: f32) -> f32 {
    let Some(d) = kind.params().get(param) else {
        return start;
    };
    if kind.is_ratio(param) {
        return (start * (d.max / d.min).powf(up / DRAG_SPAN)).clamp(d.min, d.max);
    }
    (start + up / DRAG_SPAN * (d.max - d.min)).clamp(d.min, d.max)
}

pub(super) fn shown_value(kind: ModuleKind, param: usize, value: f32) -> String {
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
pub(super) fn short_name(name: &str) -> String {
    const MOST: usize = 18;
    if name.chars().count() <= MOST {
        name.to_string()
    } else {
        let head: String = name.chars().take(MOST - 1).collect();
        format!("{head}…")
    }
}
