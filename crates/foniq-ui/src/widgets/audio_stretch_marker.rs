//! The audio editor's stretch marker: shown while Timestretch is on, it is
//! dragged along the waveform to stretch or compress the Clip.

use iced::widget::canvas;
use iced::{Point, Rectangle};

use foniq_core::clip_stretch::ClipStretch;

use super::audio_clip_detail::{AudioClipDetailWidget, AUDIO_RULER_HEIGHT};
use crate::domains::arrangement::ArrangementMsg;
use crate::message::Message;
use crate::theme;

/// How far from the marker's line a press still takes it.
const GRAB_RADIUS: f32 = 8.0;
const HANDLE_HALF_WIDTH: f32 = 9.0;
const HANDLE_HEIGHT: f32 = 14.0;
/// The room kept after the audio, as a share of it, for the marker to be
/// dragged later.
pub(super) const ROOM_AFTER_AUDIO: f64 = 0.25;

/// The marker being dragged. The waveform is drawn at the dragged length and
/// nothing is rendered until it is let go.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct MarkerDrag {
    /// The content frame the marker stood on when grabbed.
    pub from_frame: u64,
    /// The frame it stands on now, within the stretch limits.
    pub to_frame: u64,
}

impl MarkerDrag {
    /// How many times longer the audio is shown than it is.
    pub(super) fn factor(self) -> f64 {
        self.to_frame as f64 / self.from_frame.max(1) as f64
    }
}

impl AudioClipDetailWidget {
    /// Where the marker stands at rest: where the loop ends, or else the
    /// Clip.
    pub(super) fn stretch_marker_frame(&self) -> u64 {
        if self.loop_enabled && self.loop_end > self.loop_start {
            self.loop_end
        } else {
            self.source_offset.saturating_add(self.loop_range_frames())
        }
    }

    fn stretch_marker_x(&self, drag: Option<MarkerDrag>, bounds: &Rectangle) -> f32 {
        let frame = drag.map_or_else(|| self.stretch_marker_frame(), |drag| drag.to_frame);
        self.timeline_to_x(frame, bounds)
    }

    /// A drag of the marker when `position` is on it.
    pub(super) fn grab_stretch_marker(
        &self,
        position: Point,
        bounds: &Rectangle,
    ) -> Option<MarkerDrag> {
        self.stretch?;
        let frame = self.stretch_marker_frame();
        (position.y >= AUDIO_RULER_HEIGHT
            && (position.x - self.stretch_marker_x(None, bounds)).abs() <= GRAB_RADIUS)
            .then_some(MarkerDrag {
                from_frame: frame,
                to_frame: frame,
            })
    }

    /// `drag` moved under `x`, on the grid unless `free`.
    pub(super) fn drag_stretch_marker(
        &self,
        drag: MarkerDrag,
        x: f32,
        bounds: &Rectangle,
        free: bool,
    ) -> MarkerDrag {
        let Some(stretch) = self.stretch else {
            return drag;
        };
        let natural = drag.from_frame as f64 / f64::from(stretch.ratio());
        let shortest = (natural * f64::from(ClipStretch::MIN)).ceil().max(1.0);
        let longest = (natural * f64::from(ClipStretch::MAX)).floor();
        let frame = self.x_to_frame(x, bounds, free) as f64;
        MarkerDrag {
            to_frame: frame.clamp(shortest, longest.max(shortest)) as u64,
            ..drag
        }
    }

    /// The stretch a released marker asks for.
    fn dragged_stretch(&self, drag: MarkerDrag) -> Option<ClipStretch> {
        let stretch = self.stretch?;
        Some(stretch.with_ratio((f64::from(stretch.ratio()) * drag.factor()) as f32))
    }

    /// The edit a released marker makes, or none when it did not move.
    pub(super) fn stretch_marker_message(&self, drag: MarkerDrag) -> Option<Message> {
        if drag.from_frame == drag.to_frame {
            return None;
        }
        Some(Message::Arrangement(ArrangementMsg::SetClipStretch {
            track_id: self.track_id,
            clip_id: self.clip_id,
            stretch: self.dragged_stretch(drag)?,
        }))
    }

    pub(super) fn draw_stretch_marker(
        &self,
        frame: &mut canvas::Frame,
        drag: Option<MarkerDrag>,
        bounds: &Rectangle,
    ) {
        let Some(stretch) = self.stretch else {
            return;
        };
        let x = self.stretch_marker_x(drag, bounds).floor() + 0.5;
        let height = bounds.height;
        let line = canvas::Path::line(Point::new(x, AUDIO_RULER_HEIGHT), Point::new(x, height));
        frame.stroke(
            &line,
            canvas::Stroke::default()
                .with_color(theme::meter_yellow())
                .with_width(2.0),
        );
        let middle = height - HANDLE_HEIGHT / 2.0 - 2.0;
        let (left, right) = (x - HANDLE_HALF_WIDTH, x + HANDLE_HALF_WIDTH);
        let handle = canvas::Path::new(|path| {
            path.rounded_rectangle(
                Point::new(left, middle - HANDLE_HEIGHT / 2.0),
                iced::Size::new(HANDLE_HALF_WIDTH * 2.0, HANDLE_HEIGHT),
                3.0.into(),
            );
        });
        frame.fill(&handle, theme::meter_yellow());
        let arrow = canvas::Path::new(|path| {
            path.move_to(Point::new(left + 3.0, middle));
            path.line_to(Point::new(right - 3.0, middle));
            for (tip, back) in [(left + 3.0, 3.0), (right - 3.0, -3.0)] {
                path.move_to(Point::new(tip + back, middle - 3.0));
                path.line_to(Point::new(tip, middle));
                path.line_to(Point::new(tip + back, middle + 3.0));
            }
        });
        frame.stroke(
            &arrow,
            canvas::Stroke::default()
                .with_color(theme::bg_dark())
                .with_width(1.4),
        );
        let shown = drag.and_then(|drag| self.dragged_stretch(drag));
        frame.fill_text(canvas::Text {
            content: format!("{:.0} %", shown.unwrap_or(stretch).percent()),
            position: Point::new(left - 4.0, middle - 6.0),
            color: theme::text(),
            size: 10.0.into(),
            font: crate::typography::PERFORM_TECH,
            horizontal_alignment: iced::alignment::Horizontal::Right,
            ..canvas::Text::default()
        });
    }
}
