//! The handle in an Audio Clip's lower right corner that stretches or
//! compresses it, and the Clip drawn at its new length while it is dragged.

use iced::widget::canvas;
use iced::{Point, Rectangle};

use foniq_core::clip_stretch::ClipStretch;
use foniq_core::id::ClipId;

use super::fade_drag::HOVER_HANDLES_MIN_CLIP_PX;
use super::*;
use crate::domains::arrangement::ArrangementMsg;
use crate::message::Message;
use crate::theme;
use crate::widgets::drag_phase::DragPhase;

/// The side of the square the handle is grabbed by.
const HANDLE_SIZE: f32 = 12.0;

/// A stretch handle being dragged. Nothing changes until it is let go: the
/// lane draws the Clip at `length_beats` meanwhile.
#[derive(Debug, Clone)]
pub struct StretchDrag {
    pub clip_id: ClipId,
    pub stretch: ClipStretch,
    pub start_beats: f64,
    /// The Clip's length when it was grabbed.
    pub origin_beats: f64,
    /// The length it would take if let go now.
    pub length_beats: f64,
    pub start_local_x: f32,
    pub phase: DragPhase,
}

impl StretchDrag {
    /// The stretch giving the Clip its dragged length.
    pub(super) fn dragged_stretch(&self) -> ClipStretch {
        let factor = self.length_beats / self.origin_beats;
        self.stretch
            .with_ratio((f64::from(self.stretch.ratio()) * factor) as f32)
    }

    /// The lengths the stretch limits allow.
    fn lengths(&self) -> (f64, f64) {
        let natural = self.origin_beats / f64::from(self.stretch.ratio());
        (
            natural * f64::from(ClipStretch::MIN),
            natural * f64::from(ClipStretch::MAX),
        )
    }
}

/// The square at the lower right of a Clip drawn from `clip_x`, `clip_w`
/// wide, on a lane `lane_height` high. Narrow Clips have none.
pub(super) fn stretch_handle(clip_x: f32, clip_w: f32, lane_height: f32) -> Option<Rectangle> {
    let area = Rectangle {
        x: clip_x + clip_w - HANDLE_SIZE,
        y: lane_height - CLIP_Y - HANDLE_SIZE,
        width: HANDLE_SIZE,
        height: HANDLE_SIZE,
    };
    (clip_w >= HOVER_HANDLES_MIN_CLIP_PX).then_some(area)
}

/// The handle itself: a square with a double-headed arrow.
pub(super) fn draw_stretch_handle(frame: &mut canvas::Frame, area: Rectangle) {
    let inner = Rectangle {
        x: area.x + 1.0,
        y: area.y + 1.0,
        width: area.width - 3.0,
        height: area.height - 2.0,
    };
    let square = canvas::Path::new(|path| {
        path.rounded_rectangle(inner.position(), inner.size(), 2.5.into());
    });
    frame.fill(&square, theme::accent());
    let middle = inner.center_y();
    let (left, right) = (inner.x + 1.5, inner.x + inner.width - 1.5);
    let arrow = canvas::Path::new(|path| {
        path.move_to(Point::new(left, middle));
        path.line_to(Point::new(right, middle));
        for (tip, back) in [(left, 2.5), (right, -2.5)] {
            path.move_to(Point::new(tip + back, middle - 2.5));
            path.line_to(Point::new(tip, middle));
            path.line_to(Point::new(tip + back, middle + 2.5));
        }
    });
    frame.stroke(
        &arrow,
        canvas::Stroke::default()
            .with_color(theme::bg_dark())
            .with_width(1.2),
    );
}

impl TrackClipCanvas {
    /// A drag of the stretch handle under `pos`, the topmost Clip first.
    pub(super) fn stretch_handle_hit(&self, pos: Point, lane_height: f32) -> Option<StretchDrag> {
        let spb = self.spb();
        // Note Clips lie over the lane and take the pointer.
        if self.bpm <= 0.0 || self.is_instrument {
            return None;
        }
        let clip = self.clips.iter().rev().find(|clip| {
            let start = clip.position as f64 / spb;
            let x = self.beat_to_x(start);
            let width = self.geometry().width_for_beats(clip.duration as f64 / spb);
            stretch_handle(x, width, lane_height).is_some_and(|area| area.contains(pos))
        })?;
        let start_beats = clip.position as f64 / spb;
        let length_beats = clip.duration as f64 / spb;
        Some(StretchDrag {
            clip_id: clip.clip_id,
            stretch: clip.stretch,
            start_beats,
            origin_beats: length_beats,
            length_beats,
            start_local_x: pos.x,
            phase: DragPhase::Pending,
        })
    }

    /// Follows the pointer: the end snaps like any Clip end, unless `free`.
    pub(super) fn follow_stretch(&self, drag: &mut StretchDrag, local_x: f32, free: bool) {
        if !drag.phase.follow_x(drag.start_local_x, local_x) {
            return;
        }
        // The pointer keeps its place inside the handle.
        let travel = self
            .geometry()
            .beats_for_width(local_x - drag.start_local_x);
        let pointer = drag.start_beats + drag.origin_beats + travel;
        let end = self
            .snap_targets
            .span_end(drag.start_beats, pointer, self.snap_context(free));
        let (shortest, longest) = drag.lengths();
        drag.length_beats = (end.beat - drag.start_beats).clamp(shortest, longest);
    }

    /// The edit a released handle makes, or none when nothing changed.
    pub(super) fn stretch_message(&self, drag: &StretchDrag) -> Option<Message> {
        let stretch = drag.dragged_stretch();
        (drag.phase == DragPhase::Dragging && stretch != drag.stretch).then(|| {
            Message::Arrangement(ArrangementMsg::SetClipStretch {
                track_id: self.track_id,
                clip_id: drag.clip_id,
                stretch,
            })
        })
    }

    /// The dragged Clip as it would be, its waveform and fades following,
    /// with its stretch written beside the handle.
    pub(super) fn draw_stretch_preview(
        &self,
        frame: &mut canvas::Frame,
        drag: &StretchDrag,
        width: f32,
        height: f32,
    ) {
        if drag.phase != DragPhase::Dragging {
            return;
        }
        let Some(clip) = self.clips.iter().find(|clip| clip.clip_id == drag.clip_id) else {
            return;
        };
        let factor = drag.length_beats / drag.origin_beats;
        let scaled = |frames: u64| (frames as f64 * factor).round() as u64;
        let mut preview = clip.clone();
        preview.duration = scaled(clip.duration);
        preview.fade_in_frames = scaled(clip.fade_in_frames);
        preview.fade_out_frames = scaled(clip.fade_out_frames);
        preview.loop_start = scaled(clip.loop_start);
        preview.loop_end = scaled(clip.loop_end);

        // The resting Clip lies underneath, and shows past a shorter one.
        let x = self.beat_to_x(drag.start_beats);
        let resting = self.geometry().width_for_beats(drag.origin_beats);
        frame.fill_rectangle(
            Point::new(x, CLIP_Y),
            iced::Size::new(resting, height - 2.0 * CLIP_Y),
            theme::track_bg(),
        );
        self.draw_audio_clip(frame, &preview, false, width, height);

        let end = x + self.geometry().width_for_beats(drag.length_beats);
        frame.fill_text(canvas::Text {
            content: format!("{:.0} %", drag.dragged_stretch().percent()),
            position: Point::new(end - HANDLE_SIZE - 4.0, height - CLIP_Y - HANDLE_SIZE),
            color: theme::text(),
            size: 10.0.into(),
            font: crate::typography::PERFORM_TECH,
            horizontal_alignment: iced::alignment::Horizontal::Right,
            ..canvas::Text::default()
        });
    }
}
