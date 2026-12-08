//! The gain envelope of an Audio Clip: where its points and segments sit,
//! and the gestures that add, move, bend and remove them.
//!
//! The Clip in Arrange only shows the line. The points are edited on the
//! waveform of the clip editor (`widgets::audio_clip_envelope`): a press on a
//! point drags it (Alt-click removes it), a press on a segment drags its
//! curve and an Alt-click elsewhere adds a point.

use iced::Point;

use crate::state::UndoGestureId;
use foniq_core::track::gain_envelope::{MAX_DB, MIN_DB};
use foniq_core::track::GainEnvelope;

use super::{CLIP_TITLE_HEIGHT, CLIP_Y};

/// Where the envelope's scale starts, under the title and the handles.
pub(crate) const SCALE_TOP: f32 = CLIP_Y + CLIP_TITLE_HEIGHT + 8.0;
const SCALE_BOTTOM_MARGIN: f32 = 6.0;
pub const POINT_HIT_RADIUS: f32 = 7.0;
const SEGMENT_HIT_HEIGHT: f32 = 5.0;
/// Percent of curve for each pixel the pointer moves.
const CURVE_PER_PIXEL: f32 = 1.5;
/// A level this near 0 dB lands on it.
const UNITY_SNAP_DB: f32 = 0.6;

/// The height of `db` in a lane `height` tall: the loudest level at the top.
#[cfg(test)]
pub(super) fn level_y(db: f32, height: f32) -> f32 {
    level_y_in(db, SCALE_TOP, height)
}

pub(crate) fn level_y_in(db: f32, top: f32, height: f32) -> f32 {
    let bottom = (height - SCALE_BOTTOM_MARGIN).max(top + 1.0);
    top + (MAX_DB - db.clamp(MIN_DB, MAX_DB)) / (MAX_DB - MIN_DB) * (bottom - top)
}

#[cfg(test)]
pub(super) fn y_level(y: f32, height: f32) -> f32 {
    y_level_in(y, SCALE_TOP, height)
}

pub(crate) fn y_level_in(y: f32, top: f32, height: f32) -> f32 {
    let bottom = (height - SCALE_BOTTOM_MARGIN).max(top + 1.0);
    let db = MAX_DB - (y - top) / (bottom - top) * (MAX_DB - MIN_DB);
    let db = db.clamp(MIN_DB, MAX_DB);
    if db.abs() < UNITY_SNAP_DB {
        0.0
    } else {
        (db * 10.0).round() / 10.0
    }
}

/// The height of the envelope's amplitude `gain`.
pub(super) fn amplitude_y(gain: f32, height: f32) -> f32 {
    amplitude_y_in(gain, SCALE_TOP, height)
}

pub(crate) fn amplitude_y_in(gain: f32, top: f32, height: f32) -> f32 {
    let db = if gain <= 0.0 {
        MIN_DB
    } else {
        20.0 * gain.log10()
    };
    level_y_in(db, top, height)
}

/// What a gesture on the envelope sets: point `index` moved, or the curve of
/// the segment leaving it.
#[derive(Debug, Clone, Copy)]
enum Grab {
    Point(usize),
    Curve {
        index: usize,
        start_y: f32,
        start: i8,
    },
}

#[derive(Debug, Clone)]
pub struct EnvelopeDrag {
    pub undo_gesture: UndoGestureId,
    base: GainEnvelope,
    grab: Grab,
    clip_x: f32,
    clip_width: f32,
    top: f32,
    height: f32,
    sent: Option<GainEnvelope>,
}

impl EnvelopeDrag {
    /// The envelope for the pointer at `pos`, when it changed.
    pub fn drag_to(&mut self, pos: Point) -> Option<GainEnvelope> {
        let next = match self.grab {
            Grab::Point(index) => {
                let at = (pos.x - self.clip_x) / self.clip_width.max(1.0);
                self.base
                    .with_point_moved(index, at, y_level_in(pos.y, self.top, self.height))
            }
            Grab::Curve {
                index,
                start_y,
                start,
            } => {
                let points = self.base.points();
                let rising = points
                    .get(index + 1)
                    .zip(points.get(index))
                    .is_none_or(|(to, from)| to.db >= from.db);
                let sign = if rising { 1.0 } else { -1.0 };
                let curve = f32::from(start) + (start_y - pos.y) * CURVE_PER_PIXEL * sign;
                self.base
                    .with_curve(index, curve.round().clamp(-100.0, 100.0) as i8)
            }
        };
        let changed = self.sent.as_ref().is_none_or(|sent| *sent != next);
        changed.then(|| {
            self.sent = Some(next.clone());
            next
        })
    }
}

/// What a press on the envelope of a selected Clip does.
pub enum EnvelopeHit {
    /// A point was added: send `envelope` first, then drag.
    Add(EnvelopeDrag, GainEnvelope),
    /// A point was removed.
    Remove {
        envelope: GainEnvelope,
    },
    Drag(EnvelopeDrag),
}

/// Where a lane of the envelope sits: `width` wide, from `top` to `height`.
#[derive(Debug, Clone, Copy)]
pub struct Plot {
    pub width: f32,
    pub top: f32,
    pub height: f32,
}

/// What a press at `pos` does to `envelope` drawn in `plot`: a point under
/// it is dragged (removed with `alt`), a segment under it is bent, and with
/// `alt` anywhere else adds a point.
pub fn hit(envelope: &GainEnvelope, plot: Plot, pos: Point, alt: bool) -> Option<EnvelopeHit> {
    let Plot { width, top, height } = plot;
    if width < 1.0 || !pos.x.is_finite() || !pos.y.is_finite() {
        return None;
    }
    let drag = |grab| EnvelopeDrag {
        undo_gesture: UndoGestureId::new(),
        base: envelope.clone(),
        grab,
        clip_x: 0.0,
        clip_width: width,
        top,
        height,
        sent: None,
    };
    let points = envelope.points();
    let near = points.iter().position(|point| {
        let at = Point::new(point.at * width, level_y_in(point.db, top, height));
        (at.x - pos.x).hypot(at.y - pos.y) <= POINT_HIT_RADIUS
    });
    if let Some(index) = near {
        return Some(if alt {
            EnvelopeHit::Remove {
                envelope: envelope.without_point(index),
            }
        } else {
            EnvelopeHit::Drag(drag(Grab::Point(index)))
        });
    }
    let fraction = (pos.x / width).clamp(0.0, 1.0);
    // A press on a segment bends it.
    let next = points.partition_point(|point| point.at <= fraction);
    if next > 0 && next < points.len() {
        let line = amplitude_y_in(
            envelope.gain_at((fraction as f64 * SAMPLE_SCALE as f64) as u64, SAMPLE_SCALE),
            top,
            height,
        );
        if !alt && (line - pos.y).abs() <= SEGMENT_HIT_HEIGHT {
            return Some(EnvelopeHit::Drag(drag(Grab::Curve {
                index: next - 1,
                start_y: pos.y,
                start: points[next - 1].curve,
            })));
        }
    }
    if !alt {
        return None;
    }
    let (added, index) = envelope.with_point(fraction, y_level_in(pos.y, top, height));
    if added == *envelope {
        return None;
    }
    let mut gesture = drag(Grab::Point(index));
    gesture.base = added.clone();
    Some(EnvelopeHit::Add(gesture, added))
}

/// The length the envelope is read at for drawing and hit testing.
pub(crate) const SAMPLE_SCALE: u64 = 1 << 20;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_runs_from_the_loudest_level_at_the_top_to_silence_at_the_bottom() {
        let height = 100.0;
        assert!(level_y(MAX_DB, height) < level_y(0.0, height));
        assert!(level_y(0.0, height) < level_y(MIN_DB, height));
        assert_eq!(y_level(level_y(-12.0, height), height), -12.0);
        // Near unity the level lands on 0 dB.
        assert_eq!(y_level(level_y(0.3, height), height), 0.0);
        assert_eq!(amplitude_y(0.0, height), level_y(MIN_DB, height));
    }

    #[test]
    fn dragging_a_point_keeps_it_between_its_neighbours() {
        let base = GainEnvelope::new(vec![
            foniq_core::track::EnvelopePoint::new(0.2, 0.0, 0),
            foniq_core::track::EnvelopePoint::new(0.8, 0.0, 0),
        ]);
        let mut drag = EnvelopeDrag {
            undo_gesture: UndoGestureId::new(),
            base,
            grab: Grab::Point(0),
            clip_x: 0.0,
            clip_width: 100.0,
            top: SCALE_TOP,
            height: 100.0,
            sent: None,
        };
        let moved = drag
            .drag_to(Point::new(95.0, level_y(-6.0, 100.0)))
            .unwrap();
        assert!((moved.points()[0].at - 0.8).abs() < 1e-6);
        assert_eq!(moved.points()[0].db, -6.0);
        // A still pointer sends nothing.
        assert!(drag
            .drag_to(Point::new(95.0, level_y(-6.0, 100.0)))
            .is_none());
    }

    #[test]
    fn dragging_a_segment_up_raises_a_rising_curve() {
        let base = GainEnvelope::new(vec![
            foniq_core::track::EnvelopePoint::new(0.0, MIN_DB, 0),
            foniq_core::track::EnvelopePoint::new(1.0, 0.0, 0),
        ]);
        let mut drag = EnvelopeDrag {
            undo_gesture: UndoGestureId::new(),
            base,
            grab: Grab::Curve {
                index: 0,
                start_y: 50.0,
                start: 0,
            },
            clip_x: 0.0,
            clip_width: 100.0,
            top: SCALE_TOP,
            height: 100.0,
            sent: None,
        };
        let bent = drag.drag_to(Point::new(50.0, 30.0)).unwrap();
        assert!(bent.points()[0].curve > 0);
    }

    fn plot() -> Plot {
        Plot {
            width: 200.0,
            top: 8.0,
            height: 108.0,
        }
    }

    #[test]
    fn a_press_on_empty_space_adds_a_point_and_on_a_point_with_alt_removes_it() {
        let empty = GainEnvelope::default();
        let added = match hit(&empty, plot(), Point::new(100.0, 40.0), true) {
            Some(EnvelopeHit::Add(_, envelope)) => envelope,
            _ => panic!("no point added"),
        };
        assert_eq!(added.points().len(), 1);
        let at = Point::new(
            added.points()[0].at * 200.0,
            level_y_in(added.points()[0].db, 8.0, 108.0),
        );
        assert!(hit(&added, plot(), Point::new(5.0, 100.0), false).is_none());
        assert!(matches!(
            hit(&added, plot(), at, false),
            Some(EnvelopeHit::Drag(_))
        ));
        match hit(&added, plot(), at, true) {
            Some(EnvelopeHit::Remove { envelope }) => assert!(envelope.points().is_empty()),
            _ => panic!("point not removed"),
        }
    }

    #[test]
    fn a_press_that_is_no_number_does_nothing() {
        let empty = GainEnvelope::default();
        assert!(hit(&empty, plot(), Point::new(f32::NAN, 10.0), false).is_none());
    }
}
