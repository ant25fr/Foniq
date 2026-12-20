//! Drawing the modules, ports and cables.

use super::*;

impl GridCanvas<'_> {
    /// `turning` is the modulation whose depth is being dragged.
    pub(super) fn draw_module(&self, frame: &mut Frame, module: &Module, turning: Option<(u8, usize)>) {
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
            self.draw_param(frame, module, index, turning == Some((module.id, index)));
        }
    }

    /// A Sampler's waveform, and the row that loads its file.
    pub(super) fn draw_sampler(&self, frame: &mut Frame, module: &Module) {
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

    /// The colour of what modulates a parameter.
    pub(super) fn source_color(&self, module: &Module, index: usize) -> Option<Color> {
        let held = self.patch.modulation(module.id, index)?;
        let from = self.patch.module(held.from)?;
        Some(module_color(from.kind))
    }

    pub(super) fn draw_param(&self, frame: &mut Frame, module: &Module, index: usize, turning: bool) {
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
            if let Some(source) = self.source_color(module, index) {
                frame.fill(&Path::circle(depth_point(module, index), DOT_R), source);
            }
            return;
        }
        let share_of = |value: f32| {
            if module.kind.is_ratio(index) {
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
        let held = self.patch.modulation(module.id, index);
        let source = self.source_color(module, index);
        let mut shown = shown;
        if let (Some(held), Some(source)) = (held, source) {
            // What a signal from -1 to 1 sweeps the knob through.
            let end = |swing: f32| share_of(module.kind.modulated(index, value, swing));
            grid_art::sweep(
                frame,
                Point::new(x, area.y + 15.0),
                end(-held.amount),
                end(held.amount),
                source,
            );
            frame.fill(&Path::circle(depth_point(module, index), DOT_R), source);
            if turning {
                shown = format!("{:+.0} %", held.amount * 100.0);
            }
        }
        small_label(
            frame,
            descriptor.name,
            Point::new(x, area.y + 33.0),
            th::text_dim(),
        );
        small_label(frame, &shown, Point::new(x, area.y + 43.0), th::text());
    }
}

pub(super) fn port(frame: &mut Frame, at: Point, color: Color) {
    frame.fill(&Path::circle(at, PORT_R + 1.5), th::bg_dark());
    frame.fill(&Path::circle(at, PORT_R), color);
}

pub(super) fn label(frame: &mut Frame, content: &str, at: Point, color: Color, align: Horizontal) {
    text_at(frame, content, at, color, align, 10.0);
}

pub(super) fn small_label(frame: &mut Frame, content: &str, at: Point, color: Color) {
    text_at(frame, content, at, color, Horizontal::Center, 8.5);
}

pub(super) fn text_at(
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
pub(super) fn dots(frame: &mut Frame, size: Size, view: View) {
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

pub(super) fn draw_cable(frame: &mut Frame, from: Point, to: Point, color: Color) {
    let path = cable_path(from, to);
    let wire = |width: f32, alpha: f32| {
        Stroke::default()
            .with_color(th::with_alpha(color, alpha))
            .with_width(width)
    };
    frame.stroke(&path, wire(6.0, 0.2));
    frame.stroke(&path, wire(2.0, 0.95));
}

/// The halo of a cable picked.
pub(super) fn highlight(frame: &mut Frame, from: Point, to: Point) {
    frame.stroke(
        &cable_path(from, to),
        Stroke::default()
            .with_color(th::with_alpha(th::text(), 0.55))
            .with_width(8.0),
    );
}

pub(super) fn cable_path(from: Point, to: Point) -> Path {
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
