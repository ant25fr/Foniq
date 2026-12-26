//! The guitar amplifier the Cabinet card shows: a combo for the small
//! cabinets, a head on its cabinet for the large ones, with the speakers
//! seen through the grille cloth. The model is drawn from nothing: no
//! maker's shape, badge or name.

use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, Vector};

use crate::message::Message;
use crate::theme as th;

const TOLEX: Color = Color::from_rgb(0.09, 0.085, 0.09);
const TOLEX_EDGE: Color = Color::from_rgb(0.17, 0.16, 0.17);
const PIPING: Color = Color::from_rgb(0.88, 0.84, 0.70);
const PANEL: Color = Color::from_rgb(0.78, 0.62, 0.30);
const PANEL_SHADE: Color = Color::from_rgb(0.60, 0.46, 0.20);
const CLOTH: Color = Color::from_rgb(0.23, 0.19, 0.14);
const THREAD: Color = Color::from_rgb(0.52, 0.44, 0.30);
const METAL: Color = Color::from_rgb(0.72, 0.73, 0.76);

pub struct Cabinet {
    pub model: usize,
    pub accent: Color,
}

/// Speakers across and down, their size against a 12-inch one, and whether
/// the amplifier sits in the cabinet (a combo) or on it.
fn build(model: usize) -> (usize, usize, f32, bool) {
    match model {
        0 => (1, 1, 1.0, true),
        1 => (2, 1, 1.0, true),
        2 => (2, 2, 1.0, false),
        3 => (1, 1, 0.83, true),
        _ => (2, 4, 0.83, false),
    }
}

/// The parts of the amplifier in a plot of `size`.
struct Layout {
    /// The amplifier head, of a stack only.
    head: Option<Rectangle>,
    body: Rectangle,
    /// The control panel: on the head, or along the top of a combo.
    panel: Rectangle,
    grille: Rectangle,
}

impl Layout {
    fn of(model: usize, size: Size) -> Self {
        let (across, down, _, combo) = build(model);
        // Width and height in units of one speaker's cell.
        let width = across as f32 + 0.3;
        let top = if combo { 0.34 } else { 0.55 };
        let height = down as f32 + 0.3 + top;
        // A stack is as wide as its cabinet, at least a head's width.
        let width = if combo { width } else { width.max(2.3) };
        let unit =
            ((size.height - 16.0).max(20.0) / height).min((size.width - 24.0).max(20.0) / width);
        let (box_w, box_h) = (width * unit, height * unit);
        let origin = Point::new((size.width - box_w) / 2.0, (size.height - box_h) / 2.0);
        let margin = (unit * 0.09).max(3.0);
        let head_h = top * unit;
        let (head, body) = if combo {
            (None, Rectangle::new(origin, Size::new(box_w, box_h)))
        } else {
            (
                Some(Rectangle::new(
                    origin + Vector::new(box_w * 0.02, 0.0),
                    Size::new(box_w * 0.96, head_h - 2.0),
                )),
                Rectangle::new(
                    origin + Vector::new(0.0, head_h),
                    Size::new(box_w, box_h - head_h),
                ),
            )
        };
        let panel = match head {
            Some(head) => Rectangle::new(
                Point::new(head.x + margin, head.y + head.height * 0.45),
                Size::new(head.width - 2.0 * margin, head.height * 0.42),
            ),
            None => Rectangle::new(
                Point::new(body.x + margin, body.y + margin),
                Size::new(body.width - 2.0 * margin, head_h * 0.75),
            ),
        };
        let grille_top = if combo {
            panel.y + panel.height + margin * 0.6
        } else {
            body.y + margin
        };
        let grille = Rectangle::new(
            Point::new(body.x + margin, grille_top),
            Size::new(
                body.width - 2.0 * margin,
                (body.y + body.height - margin - grille_top).max(1.0),
            ),
        );
        Self {
            head,
            body,
            panel,
            grille,
        }
    }
}

/// A box covered in tolex, with its piping and metal corners.
fn covered(frame: &mut canvas::Frame, area: Rectangle) {
    let path = canvas::Path::rounded_rectangle(area.position(), area.size(), 7.0.into());
    frame.fill(&path, TOLEX);
    frame.stroke(
        &path,
        canvas::Stroke::default()
            .with_color(TOLEX_EDGE)
            .with_width(3.0),
    );
    let corner = (area.height.min(area.width) * 0.07).clamp(4.0, 11.0);
    for (x, dx) in [(area.x, 1.0), (area.x + area.width, -1.0)] {
        for (y, dy) in [(area.y, 1.0), (area.y + area.height, -1.0)] {
            let guard = canvas::Path::new(|builder| {
                builder.move_to(Point::new(x, y));
                builder.line_to(Point::new(x + dx * corner, y));
                builder.line_to(Point::new(x, y + dy * corner));
                builder.close();
            });
            frame.fill(&guard, METAL);
        }
    }
}

/// The gold control panel: inputs, knobs and the pilot lamp.
fn control_panel(frame: &mut canvas::Frame, panel: Rectangle, accent: Color) {
    let plate = canvas::Path::rounded_rectangle(panel.position(), panel.size(), 3.0.into());
    frame.fill(&plate, PANEL);
    frame.fill_rectangle(
        Point::new(panel.x, panel.y + panel.height * 0.7),
        Size::new(panel.width, panel.height * 0.3),
        PANEL_SHADE,
    );
    let middle = panel.y + panel.height / 2.0;
    let radius = (panel.height * 0.3).clamp(2.0, 9.0);
    // The input jack.
    let jack = Point::new(panel.x + radius * 2.0, middle);
    frame.fill(&canvas::Path::circle(jack, radius * 0.8), METAL);
    frame.fill(&canvas::Path::circle(jack, radius * 0.35), Color::BLACK);
    let knobs = ((panel.width - radius * 10.0) / (radius * 3.2)).clamp(2.0, 6.0) as usize;
    for knob in 0..knobs {
        let at = Point::new(jack.x + radius * 3.4 + knob as f32 * radius * 3.2, middle);
        frame.fill(&canvas::Path::circle(at, radius), TOLEX);
        let turn = -2.2 + 1.1 * ((knob * 3 + 1) % 5) as f32;
        frame.stroke(
            &canvas::Path::line(at, at + Vector::new(turn.sin(), -turn.cos()) * radius),
            canvas::Stroke::default().with_color(PIPING).with_width(1.5),
        );
    }
    let lamp = Point::new(panel.x + panel.width - radius * 2.0, middle);
    frame.fill(
        &canvas::Path::circle(lamp, radius * 1.7),
        th::with_alpha(accent, 0.3),
    );
    frame.fill(&canvas::Path::circle(lamp, radius * 0.85), accent);
}

/// One speaker behind the cloth: frame, surround, ribbed cone and dust cap.
fn speaker(frame: &mut canvas::Frame, centre: Point, radius: f32) {
    let ring = |frame: &mut canvas::Frame, share: f32, color: Color| {
        frame.fill(&canvas::Path::circle(centre, radius * share), color);
    };
    ring(frame, 1.0, Color::from_rgb(0.13, 0.12, 0.11));
    ring(frame, 0.9, Color::from_rgb(0.05, 0.045, 0.04));
    ring(frame, 0.78, Color::from_rgb(0.12, 0.105, 0.09));
    for share in [0.66, 0.54, 0.42] {
        frame.stroke(
            &canvas::Path::circle(centre, radius * share),
            canvas::Stroke::default()
                .with_color(Color::from_rgb(0.19, 0.17, 0.14))
                .with_width(1.0),
        );
    }
    ring(frame, 0.28, Color::from_rgb(0.2, 0.19, 0.18));
    frame.fill(
        &canvas::Path::circle(
            centre + Vector::new(-radius * 0.08, -radius * 0.08),
            radius * 0.09,
        ),
        th::with_alpha(Color::WHITE, 0.18),
    );
    // The four screws of its frame.
    for quarter in 0..4 {
        let turn = std::f32::consts::FRAC_PI_4 + quarter as f32 * std::f32::consts::FRAC_PI_2;
        let at = centre + Vector::new(turn.cos(), turn.sin()) * (radius * 0.95);
        frame.fill(&canvas::Path::circle(at, (radius * 0.05).max(1.0)), METAL);
    }
}

/// The woven grille cloth, drawn over the speakers so they show through.
fn weave(frame: &mut canvas::Frame, grille: Rectangle) {
    for (slant, alpha) in [(1.0, 0.22), (-1.0, 0.14)] {
        let color = th::with_alpha(THREAD, alpha);
        let mut x = -grille.height;
        while x < grille.width {
            let top = (-x).max(0.0);
            let bottom = (grille.width - x).min(grille.height);
            if bottom > top {
                let at = |down: f32| {
                    let across = x + down;
                    let across = if slant > 0.0 {
                        across
                    } else {
                        grille.width - across
                    };
                    Point::new(grille.x + across, grille.y + down)
                };
                frame.stroke(
                    &canvas::Path::line(at(top), at(bottom)),
                    canvas::Stroke::default().with_color(color).with_width(1.0),
                );
            }
            x += 4.0;
        }
    }
}

impl canvas::Program<Message> for Cabinet {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), th::bg_dark());
        let (across, down, scale, _) = build(self.model);
        let layout = Layout::of(self.model, bounds.size());
        if let Some(head) = layout.head {
            covered(&mut frame, head);
        }
        covered(&mut frame, layout.body);
        control_panel(&mut frame, layout.panel, self.accent);
        let grille = layout.grille;
        let cloth = canvas::Path::rounded_rectangle(grille.position(), grille.size(), 4.0.into());
        frame.fill(&cloth, CLOTH);
        let cell = Size::new(grille.width / across as f32, grille.height / down as f32);
        let radius = cell.width.min(cell.height) * 0.44 * scale;
        for row in 0..down {
            for column in 0..across {
                let centre = Point::new(
                    grille.x + cell.width * (column as f32 + 0.5),
                    grille.y + cell.height * (row as f32 + 0.5),
                );
                speaker(&mut frame, centre, radius);
            }
        }
        weave(&mut frame, grille);
        frame.stroke(
            &cloth,
            canvas::Stroke::default().with_color(PIPING).with_width(2.0),
        );
        // The nameplate on the cloth, with the model's name.
        let name = foniq_dsp::cabinet::MODELS
            .get(self.model)
            .copied()
            .unwrap_or_default();
        let text_size = (grille.height * 0.075).clamp(8.0, 12.0);
        let plate = Size::new(name.len() as f32 * text_size * 0.68 + 12.0, text_size + 7.0);
        let corner = Point::new(
            grille.x + (grille.width - plate.width) / 2.0,
            grille.y + 4.0,
        );
        let badge = canvas::Path::rounded_rectangle(corner, plate, 3.0.into());
        frame.fill(&badge, TOLEX);
        frame.stroke(
            &badge,
            canvas::Stroke::default().with_color(PANEL).with_width(1.0),
        );
        frame.fill_text(canvas::Text {
            content: name.to_uppercase(),
            position: Point::new(corner.x + plate.width / 2.0, corner.y + plate.height / 2.0),
            color: PIPING,
            size: iced::Pixels(text_size),
            horizontal_alignment: iced::alignment::Horizontal::Center,
            vertical_alignment: iced::alignment::Vertical::Center,
            ..Default::default()
        });
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_model_fits_its_plot_at_any_size() {
        for model in 0..foniq_dsp::cabinet::MODELS.len() {
            for size in [
                Size::new(200.0, 60.0),
                Size::new(500.0, 270.0),
                Size::new(900.0, 400.0),
            ] {
                let layout = Layout::of(model, size);
                let inside = |part: Rectangle| {
                    part.x >= 0.0
                        && part.y >= -0.5
                        && part.x + part.width <= size.width + 0.5
                        && part.y + part.height <= size.height + 0.5
                };
                assert!(inside(layout.body), "{model} {size:?}");
                assert!(layout.head.is_none_or(inside), "{model} {size:?}");
                assert_eq!(layout.head.is_none(), build(model).3);
            }
        }
    }
}
