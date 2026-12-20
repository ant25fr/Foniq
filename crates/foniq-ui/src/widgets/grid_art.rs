//! How the Grid looks: each module family's colour, the small screen showing
//! what a module does, its knobs, and the miniature of a patch on a card.
//!
//! The family colours are the one exception to the graphic charter: as in
//! Bitwig's Grid, a patch reads by colour.

use std::f32::consts::{FRAC_PI_2, TAU};

use foniq_core::grid::{GridPatch, Module, ModuleKind};
use foniq_core::grid_voice::lfo_value;
use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::{mouse, Color, Point, Radians, Rectangle, Renderer, Size, Theme};

use crate::message::Message;
use crate::theme as th;
use crate::widgets::wavetable_display::{draw_stack, Stack};

/// The text over a module's coloured header.
pub const INK: Color = Color::from_rgb(0.07, 0.07, 0.09);
const SCREEN_RADIUS: f32 = 6.0;
const KNOB_RADIUS: f32 = 11.0;
/// Where a knob's travel starts, clockwise from the right, and how far it goes.
const KNOB_START: f32 = FRAC_PI_2 * 1.5;
const KNOB_SWEEP: f32 = FRAC_PI_2 * 3.0;

pub fn module_color(kind: ModuleKind) -> Color {
    let [r, g, b] = match kind {
        ModuleKind::NoteIn | ModuleKind::AudioIn => [0x5f, 0xd0, 0x7a],
        ModuleKind::Oscillator
        | ModuleKind::Noise
        | ModuleKind::Wavetable
        | ModuleKind::Sampler => [0xff, 0x9a, 0x3d],
        ModuleKind::Filter => [0x45, 0xc4, 0xf0],
        ModuleKind::Amp | ModuleKind::Mixer => [0xf2, 0xd0, 0x4f],
        ModuleKind::Shaper | ModuleKind::Delay => [0xf4, 0x6d, 0xa8],
        ModuleKind::Envelope | ModuleKind::Adsr | ModuleKind::Lfo => [0xa9, 0x8b, 0xff],
        ModuleKind::Math => [0x4f, 0xd6, 0xc0],
        ModuleKind::Steps => [0xa8, 0x8b, 0xfa],
        ModuleKind::Clock | ModuleKind::Random => [0xc3, 0x8d, 0xff],
        ModuleKind::Slew | ModuleKind::Pan | ModuleKind::Split | ModuleKind::Merge | ModuleKind::Width => [0x7a, 0xe0, 0x9a],
        ModuleKind::Folder | ModuleKind::Crusher => [0xff, 0x7f, 0x8f],
        ModuleKind::Output => [0xff, 0x6b, 0x61],
    };
    Color::from_rgb8(r, g, b)
}

/// Whether a module has a screen over its controls.
pub fn has_screen(kind: ModuleKind) -> bool {
    matches!(
        kind,
        ModuleKind::Oscillator
            | ModuleKind::Noise
            | ModuleKind::Filter
            | ModuleKind::Shaper
            | ModuleKind::Delay
            | ModuleKind::Envelope
            | ModuleKind::Lfo
            | ModuleKind::Steps
            | ModuleKind::Clock
            | ModuleKind::Folder
            | ModuleKind::Wavetable
            | ModuleKind::Sampler
    )
}

/// The curve a module's screen traces, as heights from 0 (bottom) to 1 (top)
/// across its width. Empty for the modules drawn another way.
fn trace(module: &Module) -> Vec<f32> {
    const STEPS: usize = 96;
    let p = module.params;
    let at = |step: usize| step as f32 / STEPS as f32;
    let bipolar = |value: f32| (0.5 + value * 0.42).clamp(0.02, 0.98);
    (0..=STEPS)
        .map(|step| {
            let x = at(step);
            match module.kind {
                // Two cycles, as tall as the level.
                ModuleKind::Oscillator => bipolar(lfo_value(p[0], x * 2.0) * (0.35 + 0.65 * p[3])),
                ModuleKind::Noise => {
                    // The same scatter at every redraw.
                    let hash = (step as u32 + 7).wrapping_mul(2_654_435_761) >> 16;
                    bipolar((hash as f32 / 32_767.5 - 1.0) * p[0])
                }
                // A faster LFO shows more cycles.
                ModuleKind::Lfo => {
                    let cycles = 1.0 + (p[0] / 0.01).ln() / (4_000.0f32).ln() * 5.0;
                    bipolar(p[3] + p[2] * lfo_value(p[1], x * cycles))
                }
                ModuleKind::Filter => response(p, 20.0 * 900.0f32.powf(x)),
                ModuleKind::Shaper => {
                    let input = x * 2.0 - 1.0;
                    bipolar((input * p[0]).tanh() / p[0].tanh() * p[1])
                }
                // Two pulses, as wide as the width says.
                ModuleKind::Clock => {
                    let phase = (x * 2.0).fract();
                    if phase < p[1] {
                        0.9
                    } else {
                        0.1
                    }
                }
                ModuleKind::Folder => {
                    let input = x * 2.0 - 1.0;
                    bipolar(((input * p[0] + p[1]) * std::f32::consts::FRAC_PI_2).sin() * p[2])
                }
                _ => 0.0,
            }
        })
        .filter(|_| {
            matches!(
                module.kind,
                ModuleKind::Oscillator
                    | ModuleKind::Noise
                    | ModuleKind::Lfo
                    | ModuleKind::Filter
                    | ModuleKind::Shaper
                    | ModuleKind::Clock
                    | ModuleKind::Folder
            )
        })
        .collect()
}

/// The filter's gain at `hz`, from -36 dB at the bottom to +24 dB at the top.
fn response(p: [f32; 4], hz: f32) -> f32 {
    let w = hz / p[1].max(20.0);
    let k = 2.0 - 1.96 * p[2];
    let below = ((1.0 - w * w).powi(2) + (k * w).powi(2)).sqrt().max(1.0e-6);
    let above = match p[0] as u8 {
        1 => w,
        2 => w * w,
        _ => 1.0,
    };
    let db = 20.0 * (above / below).max(1.0e-6).log10();
    ((db + 36.0) / 60.0).clamp(0.0, 1.0)
}

/// A dark rounded screen with its middle line.
pub fn screen_back(frame: &mut Frame, area: Rectangle) {
    let back = Path::rounded_rectangle(area.position(), area.size(), SCREEN_RADIUS.into());
    frame.fill(&back, th::bg_dark());
    frame.fill_rectangle(
        Point::new(area.x + 3.0, area.center_y()),
        Size::new(area.width - 6.0, 1.0),
        th::with_alpha(th::border(), 0.5),
    );
}

/// A curve through `points`, lit from `floor` up to it.
pub fn glow_curve(frame: &mut Frame, points: &[Point], floor: f32, color: Color) {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return;
    };
    let line = |path: &mut canvas::path::Builder| {
        for point in &points[1..] {
            path.line_to(*point);
        }
    };
    let under = Path::new(|path| {
        path.move_to(Point::new(first.x, floor));
        path.line_to(*first);
        line(path);
        path.line_to(Point::new(last.x, floor));
        path.close();
    });
    frame.fill(&under, th::with_alpha(color, 0.16));
    let curve = Path::new(|path| {
        path.move_to(*first);
        line(path);
    });
    frame.stroke(&curve, Stroke::default().with_color(color).with_width(1.6));
}

/// Where a point of [`screen`]'s content sits across it: a Wavetable's
/// Position or a Sampler's Start.
pub fn marker_x(area: Rectangle, share: f32) -> f32 {
    area.x + 3.0 + (area.width - 6.0) * share.clamp(0.0, 1.0)
}

/// The point dragged across the screen, on a line down it.
fn marker(frame: &mut Frame, area: Rectangle, share: f32) {
    let x = marker_x(area, share);
    frame.stroke(
        &Path::line(
            Point::new(x, area.y + 2.0),
            Point::new(x, area.y + area.height - 2.0),
        ),
        Stroke::default()
            .with_color(th::with_alpha(th::text(), 0.6))
            .with_width(1.0),
    );
    grip(frame, area, share);
}

/// The point itself, at the foot of the screen.
fn grip(frame: &mut Frame, area: Rectangle, share: f32) {
    frame.fill(
        &Path::circle(
            Point::new(marker_x(area, share), area.y + area.height - 5.0),
            3.5,
        ),
        th::text(),
    );
}

/// A Wavetable's table seen in an orthogonal projection, its frames stacked
/// from front to back and the one at Position in the module's colour.
fn wavetable(frame: &mut Frame, module: &Module, area: Rectangle) {
    let back = Path::rounded_rectangle(area.position(), area.size(), SCREEN_RADIUS.into());
    frame.fill(&back, th::bg_dark());
    let [table, position, ..] = module.params;
    let tables = foniq_core::wavetables::tables();
    let table = &tables[(table as usize).min(tables.len() - 1)];
    let position = if position.is_finite() {
        position.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let look = Stack {
        accent: module_color(module.kind),
        line: 0.7,
        played: 1.8,
        fewest: 9,
    };
    draw_stack(frame, area, table, position, &|phase| phase, look);
    grip(frame, area, position);
}

/// A Sampler's sample: its outline, dimmed before Start.
pub fn waveform(frame: &mut Frame, module: &Module, area: Rectangle, peaks: &[f32]) {
    screen_back(frame, area);
    let color = module_color(module.kind);
    let start = module.params[1];
    let width = (area.width - 6.0) / peaks.len().max(1) as f32;
    for (index, peak) in peaks.iter().enumerate() {
        let height = (peak * (area.height - 6.0)).max(1.0);
        let played = (index as f32 + 0.5) / peaks.len() as f32 >= start;
        frame.fill_rectangle(
            Point::new(
                area.x + 3.0 + index as f32 * width,
                area.center_y() - height / 2.0,
            ),
            Size::new((width - 0.3).max(0.5), height),
            th::with_alpha(color, if played { 1.0 } else { 0.3 }),
        );
    }
    marker(frame, area, start);
}

/// What `module` does, drawn inside `area`. The envelope's curve is the
/// editor's, which also drags it.
pub fn screen(frame: &mut Frame, module: &Module, area: Rectangle) {
    if module.kind == ModuleKind::Wavetable {
        wavetable(frame, module, area);
        return;
    }
    screen_back(frame, area);
    let color = module_color(module.kind);
    let inner = Rectangle::new(
        Point::new(area.x + 3.0, area.y + 2.0),
        Size::new(area.width - 6.0, area.height - 4.0),
    );
    let bottom = inner.y + inner.height;
    if module.kind == ModuleKind::Sampler {
        // With no sample there is nothing to outline.
        marker(frame, area, module.params[1]);
        return;
    }
    if module.kind == ModuleKind::Steps {
        let step = inner.width / module.params.len() as f32;
        for (index, value) in module.params.iter().enumerate() {
            // From the middle line, up or down by the step's pitch.
            let height = value / 24.0 * (inner.height / 2.0 - 2.0);
            let top = inner.center_y() - height.max(0.0);
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(inner.x + step * index as f32 + 2.0, top),
                    Size::new(step - 4.0, height.abs().max(2.0)),
                    1.5.into(),
                ),
                color,
            );
        }
        return;
    }
    if module.kind == ModuleKind::Delay {
        let [time, feedback, mix, _] = module.params;
        let gap = 4.0 + (time / 1_000.0).sqrt() * inner.width / 4.0;
        let mut level = 1.0;
        let mut x = inner.x + 2.0;
        while x < inner.x + inner.width - 2.0 && level > 0.04 {
            let height = inner.height * level;
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(x, bottom - height),
                    Size::new(3.0, height),
                    1.5.into(),
                ),
                color,
            );
            level *= if x < inner.x + 3.0 { mix } else { feedback };
            x += gap;
        }
        return;
    }
    let values = trace(module);
    let last = values.len().saturating_sub(1).max(1) as f32;
    let points: Vec<Point> = values
        .iter()
        .enumerate()
        .map(|(step, value)| {
            Point::new(
                inner.x + inner.width * step as f32 / last,
                bottom - inner.height * value,
            )
        })
        .collect();
    let floor = match module.kind {
        ModuleKind::Filter => bottom,
        _ => inner.center_y(),
    };
    glow_curve(frame, &points, floor, color);
}

fn arc(center: Point, from: f32, to: f32) -> Path {
    Path::new(|path| {
        path.arc(canvas::path::Arc {
            center,
            radius: KNOB_RADIUS,
            start_angle: Radians(from),
            end_angle: Radians(to),
        });
    })
}

/// A knob turned `share` of its travel, lit from `origin`: the start of its
/// range, or the middle for one that goes both ways.
pub fn knob(frame: &mut Frame, center: Point, share: f32, origin: f32, color: Color) {
    let angle = |share: f32| KNOB_START + KNOB_SWEEP * share.clamp(0.0, 1.0);
    let ring = Stroke::default().with_width(2.5);
    frame.stroke(
        &arc(center, angle(0.0), angle(1.0)),
        ring.with_color(th::border()),
    );
    let (from, to) = (
        angle(share).min(angle(origin)),
        angle(share).max(angle(origin)),
    );
    if to - from > 0.01 {
        frame.stroke(&arc(center, from, to), ring.with_color(color));
    }
    frame.fill(&Path::circle(center, KNOB_RADIUS - 3.5), th::bg_dark());
    let pointer = angle(share) % TAU;
    let tip = |radius: f32| {
        Point::new(
            center.x + radius * pointer.cos(),
            center.y + radius * pointer.sin(),
        )
    };
    frame.stroke(
        &Path::line(tip(2.0), tip(KNOB_RADIUS - 3.5)),
        Stroke::default().with_color(th::text()).with_width(1.5),
    );
}

/// The stretch of its ring a modulated knob sweeps, between two shares.
pub fn sweep(frame: &mut Frame, center: Point, from: f32, to: f32, color: Color) {
    let angle = |share: f32| KNOB_START + KNOB_SWEEP * share.clamp(0.0, 1.0);
    let (low, high) = (from.min(to), from.max(to));
    if high - low > 0.005 {
        let path = Path::new(|path| {
            path.arc(canvas::path::Arc {
                center,
                radius: KNOB_RADIUS + 2.5,
                start_angle: iced::Radians(angle(low)),
                end_angle: iced::Radians(angle(high)),
            });
        });
        frame.stroke(&path, Stroke::default().with_color(color).with_width(1.5));
    }
}

/// The patch in miniature, each module a tile of its colour; a press opens
/// the editor.
pub struct PatchMap {
    pub patch: GridPatch,
    pub open: Message,
}

impl canvas::Program<Message> for PatchMap {
    type State = ();

    fn update(
        &self,
        _state: &mut (),
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if cursor.is_over(bounds) =>
            {
                (canvas::event::Status::Captured, Some(self.open.clone()))
            }
            _ => (canvas::event::Status::Ignored, None),
        }
    }

    fn mouse_interaction(
        &self,
        _state: &(),
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let whole = Path::rounded_rectangle(Point::ORIGIN, bounds.size(), SCREEN_RADIUS.into());
        frame.fill(&whole, th::bg_dark());
        let rects: Vec<(u8, ModuleKind, Rectangle)> = self
            .patch
            .modules
            .iter()
            .map(|m| (m.id, m.kind, crate::widgets::grid_editor::module_rect(m)))
            .collect();
        let Some(all) = rects.iter().map(|r| r.2).reduce(|a, b| a.union(&b)) else {
            return vec![frame.into_geometry()];
        };
        let room = Size::new(
            (bounds.width - 12.0).max(1.0),
            (bounds.height - 12.0).max(1.0),
        );
        let scale = (room.width / all.width)
            .min(room.height / all.height)
            .min(0.5);
        let left = (bounds.width - all.width * scale) / 2.0;
        let top = (bounds.height - all.height * scale) / 2.0;
        let place = |r: &Rectangle| {
            Rectangle::new(
                Point::new(left + (r.x - all.x) * scale, top + (r.y - all.y) * scale),
                Size::new(r.width * scale, r.height * scale),
            )
        };
        let of = |id: u8| rects.iter().find(|r| r.0 == id).map(|r| place(&r.2));
        let cables = self.patch.cables.iter().map(|c| (c.from, c.to));
        let mods = self.patch.mods.iter().map(|m| (m.from, m.to));
        for (source, target) in cables.chain(mods) {
            let kind = rects.iter().find(|r| r.0 == source).map(|r| r.1);
            if let (Some(kind), Some(from), Some(to)) = (kind, of(source), of(target)) {
                let start = Point::new(from.x + from.width, from.center_y());
                let end = Point::new(to.x, to.center_y());
                frame.stroke(
                    &Path::line(start, end),
                    Stroke::default().with_color(module_color(kind)),
                );
            }
        }
        for (_, kind, rect) in &rects {
            let tile = place(rect);
            frame.fill(
                &Path::rounded_rectangle(tile.position(), tile.size(), 3.0.into()),
                module_color(*kind),
            );
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_screen_traces_finite_heights_inside_it() {
        for kind in ModuleKind::ADDABLE {
            let mut patch = GridPatch::default();
            let id = patch.add(kind, 0.0, 0.0).unwrap();
            for pick in [0, 1] {
                for (param, d) in kind.params().iter().enumerate() {
                    patch.set_param(id, param, if pick == 0 { d.min } else { d.max });
                }
                let values = trace(patch.module(id).unwrap());
                assert!(
                    values.iter().all(|v| (0.0..=1.0).contains(v)),
                    "{}",
                    kind.name()
                );
            }
        }
    }

    #[test]
    fn the_filter_screen_falls_above_a_low_pass_cutoff() {
        let low_pass = [0.0, 1_000.0, 0.2, 0.0];
        assert!(response(low_pass, 100.0) > response(low_pass, 10_000.0));
        let high_pass = [2.0, 1_000.0, 0.2, 0.0];
        assert!(response(high_pass, 100.0) < response(high_pass, 10_000.0));
    }
}
