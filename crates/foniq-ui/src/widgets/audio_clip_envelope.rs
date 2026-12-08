//! The gain envelope on the audio editor's waveform: its line and points are
//! drawn over the clip's played stretch, and edited there. The envelope gesture (Alt+click by default, rebindable in Settings > Shortcuts) adds a
//! point or removes the one under the pointer, a press on a point drags it, a
//! press on a segment bends it.
//!
//! A looping clip plays its content again and again while the envelope runs
//! along the clip, so the two cannot share one axis: it is neither shown nor
//! edited there.

use iced::widget::canvas;
use iced::{Point, Rectangle};

use super::audio_clip_detail::{AudioClipDetailWidget, AUDIO_RULER_HEIGHT};
use super::timeline::envelope_edit::{
    amplitude_y_in, hit, level_y_in, EnvelopeDrag, EnvelopeHit, Plot, SAMPLE_SCALE,
};
use crate::domains::arrangement::ArrangementMsg;
use crate::message::Message;
use crate::theme;

const TOP_GAP: f32 = 8.0;
const BOTTOM_ROOM: f32 = 18.0;
const POINT_RADIUS: f32 = 4.0;

/// Where the envelope sits on the waveform: its left, its width, whether
/// the clip is shown turned round, and the vertical range of its scale.
#[derive(Debug, Clone, Copy)]
struct Span {
    left: f32,
    width: f32,
    turned: bool,
    top: f32,
    height: f32,
}

impl Span {
    fn plot(&self) -> Plot {
        Plot {
            width: self.width,
            top: self.top,
            height: self.height,
        }
    }

    /// `position` on the envelope's own axis, which runs along the clip.
    fn local(&self, position: Point) -> Point {
        let along = position.x - self.left;
        Point::new(
            if self.turned {
                self.width - along
            } else {
                along
            },
            position.y,
        )
    }

    fn x_of(&self, fraction: f32) -> f32 {
        let along = fraction * self.width;
        self.left
            + if self.turned {
                self.width - along
            } else {
                along
            }
    }
}

/// What a press or a move does to the envelope, kept by the widget's state.
#[derive(Debug, Default)]
pub(super) struct EnvelopeEdit {
    drag: Option<EnvelopeDrag>,
}

impl EnvelopeEdit {
    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Lets go of the gesture, saying whether there was one.
    pub(super) fn take_drag(&mut self) -> bool {
        self.drag.take().is_some()
    }
}

impl AudioClipDetailWidget {
    fn envelope_span(&self, bounds: &Rectangle) -> Option<Span> {
        if self.location != foniq_project::TimelineLocation::Arrange
            || self.duration_samples == 0
            || self.is_looping()
        {
            return None;
        }
        let start = self.timeline_to_x(self.mirrored_frame(self.start_marker), bounds);
        let end = self.timeline_to_x(self.mirrored_frame(self.played_end_frame()), bounds);
        let width = (end - start).abs();
        (width >= 4.0).then(|| Span {
            left: start.min(end),
            width,
            turned: end < start,
            top: AUDIO_RULER_HEIGHT + TOP_GAP,
            height: (bounds.height - BOTTOM_ROOM).max(AUDIO_RULER_HEIGHT + TOP_GAP + 20.0),
        })
    }

    fn envelope_message(&self, envelope: foniq_core::track::GainEnvelope) -> Message {
        Message::Arrangement(ArrangementMsg::SetClipGainEnvelope {
            track_id: self.track_id,
            clip_id: self.clip_id,
            envelope,
        })
    }

    /// The press at `position` when it takes the envelope: its message and
    /// the gesture it starts. `alt` adds or removes a point; without it
    /// only a point or a segment under the pointer is taken.
    pub(super) fn press_envelope(
        &self,
        edit: &mut EnvelopeEdit,
        position: Point,
        bounds: &Rectangle,
        alt: bool,
    ) -> Option<Option<Message>> {
        let span = self.envelope_span(bounds)?;
        if position.x < span.left - 6.0
            || position.x > span.left + span.width + 6.0
            || position.y < AUDIO_RULER_HEIGHT
        {
            return None;
        }
        let local = span.local(position);
        let found = hit(&self.gain_envelope, span.plot(), local, alt)?;
        Some(match found {
            EnvelopeHit::Add(drag, envelope) => {
                let message = self
                    .envelope_message(envelope)
                    .in_undo_gesture(drag.undo_gesture);
                edit.drag = Some(drag);
                Some(message)
            }
            EnvelopeHit::Remove { envelope } => Some(self.envelope_message(envelope)),
            EnvelopeHit::Drag(drag) => {
                edit.drag = Some(drag);
                None
            }
        })
    }

    pub(super) fn drag_envelope(
        &self,
        edit: &mut EnvelopeEdit,
        position: Point,
        bounds: &Rectangle,
    ) -> Option<Message> {
        let span = self.envelope_span(bounds)?;
        let local = span.local(position);
        let drag = edit.drag.as_mut()?;
        let envelope = drag.drag_to(local)?;
        Some(
            self.envelope_message(envelope)
                .in_undo_gesture(drag.undo_gesture),
        )
    }

    pub(super) fn draw_envelope(&self, frame: &mut canvas::Frame, bounds: &Rectangle) {
        let Some(span) = self.envelope_span(bounds) else {
            return;
        };
        let points = self.gain_envelope.points();
        if points.is_empty() {
            return;
        }
        let steps = ((span.width / 2.0).ceil() as usize).clamp(2, 2_000);
        let line = canvas::Path::new(|builder| {
            for step in 0..=steps {
                let fraction = step as f32 / steps as f32;
                let gain = self.gain_envelope.gain_at(
                    (f64::from(fraction) * SAMPLE_SCALE as f64) as u64,
                    SAMPLE_SCALE,
                );
                let at = Point::new(
                    span.x_of(fraction),
                    amplitude_y_in(gain, span.top, span.height),
                );
                if step == 0 {
                    builder.move_to(at);
                } else {
                    builder.line_to(at);
                }
            }
        });
        frame.stroke(
            &line,
            canvas::Stroke::default()
                .with_color(theme::accent())
                .with_width(1.8),
        );
        for point in points {
            let at = Point::new(
                span.x_of(point.at),
                level_y_in(point.db, span.top, span.height),
            );
            frame.fill(&canvas::Path::circle(at, POINT_RADIUS), theme::accent());
            frame.stroke(
                &canvas::Path::circle(at, POINT_RADIUS),
                canvas::Stroke::default()
                    .with_color(theme::bg_dark())
                    .with_width(1.0),
            );
        }
    }
}
