//! The Wavetable Synth's table plot, as the concept draws it: every frame a
//! thin wave of two cycles across the full width, stacked down the plot
//! from the first to the last, the frame Position plays drawn bold where it
//! sits in the stack as Warp bends it, and Position marked across with a
//! dot where it meets that wave.

use foniq_instruments::wavetable::Warp;
use foniq_instruments::wavetables::{tables, FRAMES, LEVELS};
use iced::alignment::Horizontal;
use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

use crate::domains::device_params::DeviceSlot;
use crate::message::Message;
use crate::theme as th;
use crate::widgets::device_controls::LABEL_SIZE;

const LABEL_H: f32 = 14.0;
/// Each wave swings this share of the plot's height either way of its
/// place in the stack, enough for neighbours to cross.
const SWING: f32 = 0.2;
const CYCLES: f32 = 2.0;
/// The stack behind the played frame reads from a level of few harmonics,
/// so the hard edges of saws and squares do not line up into a wall; the
/// played frame keeps every harmonic.
const STACK_LEVEL: usize = LEVELS - 2;
/// The thinnest the stack lines get apart before some are left out.
const LINE_SPACING: f32 = 6.0;

pub struct WavetablePlot {
    /// The track and the Position parameter a drag of the dot sets.
    pub edit: Option<(foniq_core::id::TrackId, DeviceSlot, usize)>,
    pub table: usize,
    pub position: f32,
    pub warp: f32,
    pub accent: Color,
}

fn table_area(size: Size) -> Rectangle {
    let bottom = if size.height >= 80.0 { LABEL_H } else { 4.0 };
    Rectangle::new(
        Point::new(6.0, 6.0),
        Size::new(
            (size.width - 12.0).max(1.0),
            (size.height - bottom - 10.0).max(1.0),
        ),
    )
}

/// The dot where Position meets the played wave moves across, as Position
/// turns.
impl crate::widgets::plot_points::PlotPoints for WavetablePlot {
    fn edit(&self) -> crate::widgets::plot_points::Edit {
        None
    }

    fn slot(&self) -> Option<(foniq_core::id::TrackId, DeviceSlot)> {
        self.edit.map(|(track_id, slot, _)| (track_id, slot))
    }

    fn points(&self, size: Size) -> Vec<Point> {
        let Some(table) = tables().get(self.table) else {
            return Vec::new();
        };
        let plot = table_area(size);
        let swing = plot.height * SWING;
        let span = (plot.height - 2.0 * swing).max(1.0);
        let position = self.position.clamp(0.0, 1.0);
        let warp = Warp::new(self.warp);
        let phase = warp.apply((position * CYCLES).fract()).min(0.9999);
        let y = plot.y + swing + span * position - swing * table.read(position, phase, 0);
        vec![Point::new(plot.x + plot.width * position, y)]
    }

    fn dragged(&self, size: Size, _index: usize, at: Point) -> Vec<(usize, f32)> {
        let Some((_, _, index)) = self.edit else {
            return Vec::new();
        };
        let plot = table_area(size);
        vec![(index, crate::widgets::plot_points::fraction_x(plot, at.x))]
    }
}

impl canvas::Program<Message> for WavetablePlot {
    type State = crate::widgets::plot_points::PointDrag;

    fn update(
        &self,
        state: &mut crate::widgets::plot_points::PointDrag,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        crate::widgets::plot_points::update(self, state, event, bounds, cursor)
    }

    fn mouse_interaction(
        &self,
        state: &crate::widgets::plot_points::PointDrag,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        crate::widgets::plot_points::interaction(self, state, bounds, cursor)
    }

    fn draw(
        &self,
        state: &crate::widgets::plot_points::PointDrag,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill(
            &canvas::Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 3.0.into()),
            th::bg_dark(),
        );
        let Some(table) = tables().get(self.table) else {
            return vec![frame.into_geometry()];
        };
        let labels = bounds.height >= 80.0;
        let bottom = if labels { LABEL_H } else { 4.0 };
        let plot = Rectangle::new(
            Point::new(6.0, 6.0),
            Size::new(
                (bounds.width - 12.0).max(1.0),
                (bounds.height - bottom - 10.0).max(1.0),
            ),
        );
        let grid = th::with_alpha(th::border(), 0.3);
        for step in 1..4 {
            let x = plot.x + plot.width * step as f32 / 4.0;
            let y = plot.y + plot.height * step as f32 / 4.0;
            frame.stroke(
                &canvas::Path::line(Point::new(x, plot.y), Point::new(x, plot.y + plot.height)),
                canvas::Stroke::default().with_color(grid).with_width(1.0),
            );
            frame.stroke(
                &canvas::Path::line(Point::new(plot.x, y), Point::new(plot.x + plot.width, y)),
                canvas::Stroke::default().with_color(grid).with_width(1.0),
            );
        }
        // The stack runs from the first frame at the top to the last at
        // the bottom, inset so the outer waves keep their swing inside.
        let swing = plot.height * SWING;
        let top = plot.y + swing;
        let span = (plot.height - 2.0 * swing).max(1.0);
        let place = |through: f32| top + span * through;
        let columns = (plot.width as usize / 2).max(16);
        let warp = Warp::new(self.warp);
        let phase_at = |across: f32| warp.apply((across * CYCLES).fract()).min(0.9999);
        let wave = |through: f32, read: &dyn Fn(f32) -> f32| {
            canvas::Path::new(|builder| {
                for column in 0..=columns {
                    let across = column as f32 / columns as f32;
                    let at = Point::new(
                        plot.x + plot.width * across,
                        place(through) - swing * read(phase_at(across)),
                    );
                    if column == 0 {
                        builder.move_to(at);
                    } else {
                        builder.line_to(at);
                    }
                }
            })
        };
        let shown = ((span / LINE_SPACING) as usize).clamp(2, FRAMES);
        for line in 0..shown {
            let through = line as f32 / (shown - 1) as f32;
            let frames = table.at(through, STACK_LEVEL);
            let read = |phase: f32| frames.read(phase);
            frame.stroke(
                &wave(through, &read),
                canvas::Stroke::default()
                    .with_color(th::with_alpha(self.accent, 0.28))
                    .with_width(1.0),
            );
        }
        let position = self.position.clamp(0.0, 1.0);
        let read = |phase: f32| table.read(position, phase, 0);
        let played = wave(position, &read);
        frame.stroke(
            &played,
            canvas::Stroke::default()
                .with_color(th::with_alpha(self.accent, 0.22))
                .with_width(7.0),
        );
        frame.stroke(
            &played,
            canvas::Stroke::default()
                .with_color(self.accent)
                .with_width(2.5),
        );
        let across = plot.x + plot.width * position;
        frame.stroke(
            &canvas::Path::line(
                Point::new(across, plot.y),
                Point::new(across, plot.y + plot.height),
            ),
            canvas::Stroke::default()
                .with_color(self.accent)
                .with_width(1.5),
        );
        let meeting = place(position) - swing * read(phase_at(position));
        if self.edit.is_none() {
            frame.fill(
                &canvas::Path::circle(Point::new(across, meeting), 4.5),
                self.accent,
            );
        }
        if labels {
            let y = plot.y + plot.height + LABEL_H / 2.0 + 2.0;
            for (text, x, align) in [
                ("0%", plot.x, Horizontal::Left),
                ("Position", plot.x + plot.width / 2.0, Horizontal::Center),
                ("100%", plot.x + plot.width, Horizontal::Right),
            ] {
                frame.fill_text(canvas::Text {
                    content: text.into(),
                    position: Point::new(x, y),
                    color: th::text_dim(),
                    size: LABEL_SIZE.into(),
                    horizontal_alignment: align,
                    vertical_alignment: iced::alignment::Vertical::Center,
                    ..canvas::Text::default()
                });
            }
        }
        crate::widgets::plot_points::draw(self, state, &mut frame, bounds, cursor, self.accent);
        vec![frame.into_geometry()]
    }
}
