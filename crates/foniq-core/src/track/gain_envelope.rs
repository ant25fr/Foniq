//! A gain envelope drawn on an Audio Clip: points along the Clip, each with
//! a level and the curve of the segment that leaves it.
//!
//! Points sit at a fraction of the Clip's length, so the envelope follows the
//! Clip when it is resized, stretched or moved to another sample rate.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::fades::FadeCurve;

/// The level at and below which a point is silent.
pub const MIN_DB: f32 = -60.0;
/// The loudest level a point can ask for.
pub const MAX_DB: f32 = 12.0;
/// The most points one Clip keeps.
pub const MAX_POINTS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EnvelopePoint {
    /// Where along the Clip, from 0 (its start) to 1 (its end).
    pub at: f32,
    /// The level in dB, from [`MIN_DB`] (silence) to [`MAX_DB`].
    pub db: f32,
    /// The shape of the segment leaving this point, in percent: positive
    /// values rise early, negative ones late, zero is straight.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub curve: i8,
}

fn is_zero(value: &i8) -> bool {
    *value == 0
}

impl EnvelopePoint {
    pub fn new(at: f32, db: f32, curve: i8) -> Self {
        Self {
            at: if at.is_finite() {
                at.clamp(0.0, 1.0)
            } else {
                0.0
            },
            db: if db.is_finite() {
                db.clamp(MIN_DB, MAX_DB)
            } else {
                0.0
            },
            curve: curve.clamp(FadeCurve::MIN, FadeCurve::MAX),
        }
    }

    /// The point's level as an amplitude: nothing at the floor.
    pub fn amplitude(&self) -> f32 {
        if self.db <= MIN_DB {
            0.0
        } else {
            10.0_f32.powf(self.db / 20.0)
        }
    }
}

/// The points of a Clip's envelope, in order. Empty leaves the Clip as it is.
#[derive(Debug, Clone, PartialEq)]
pub struct GainEnvelope(Arc<[EnvelopePoint]>);

impl Default for GainEnvelope {
    fn default() -> Self {
        Self(Arc::from(Vec::new()))
    }
}

impl Serialize for GainEnvelope {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for GainEnvelope {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self::new(Vec::<EnvelopePoint>::deserialize(deserializer)?))
    }
}

impl GainEnvelope {
    /// An envelope of `points`: each clamped, sorted by position, the extra
    /// ones dropped.
    pub fn new(points: Vec<EnvelopePoint>) -> Self {
        let mut points: Vec<EnvelopePoint> = points
            .into_iter()
            .map(|p| EnvelopePoint::new(p.at, p.db, p.curve))
            .collect();
        points.sort_by(|a, b| a.at.total_cmp(&b.at));
        points.truncate(MAX_POINTS);
        Self(Arc::from(points))
    }

    pub fn points(&self) -> &[EnvelopePoint] {
        &self.0
    }

    pub fn is_neutral(value: &Self) -> bool {
        value.0.is_empty()
    }

    /// The amplitude at `clip_frame` of a Clip `duration` frames long. Before
    /// the first point and after the last it holds their level. Safe on the
    /// audio thread: nothing allocates.
    #[inline]
    pub fn gain_at(&self, clip_frame: u64, duration: u64) -> f32 {
        let points = &self.0;
        let (Some(first), Some(last)) = (points.first(), points.last()) else {
            return 1.0;
        };
        let at = if duration == 0 {
            0.0
        } else {
            (clip_frame as f64 / duration as f64) as f32
        };
        let next = points.partition_point(|p| p.at <= at);
        if next == 0 {
            return first.amplitude();
        }
        if next >= points.len() {
            return last.amplitude();
        }
        let (from, to) = (&points[next - 1], &points[next]);
        let span = to.at - from.at;
        let progress = if span > 0.0 {
            ((at - from.at) / span).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let shaped = FadeCurve::new(i16::from(from.curve)).gain(progress);
        let (a, b) = (from.amplitude(), to.amplitude());
        a + (b - a) * shaped
    }

    /// This envelope with a new point at `at`, and the point's index. A full
    /// envelope stays as it is and answers with the index of the point
    /// nearest `at`, so a caller that goes on to grab "the new point" grabs
    /// the one under the pointer, not the first one.
    #[must_use]
    pub fn with_point(&self, at: f32, db: f32) -> (Self, usize) {
        let mut points = self.0.to_vec();
        let new = EnvelopePoint::new(at, db, 0);
        if points.len() >= MAX_POINTS {
            let nearest = points
                .iter()
                .enumerate()
                .min_by(|a, b| (a.1.at - new.at).abs().total_cmp(&(b.1.at - new.at).abs()))
                .map_or(0, |(index, _)| index);
            return (self.clone(), nearest);
        }
        let index = points.partition_point(|p| p.at <= new.at);
        points.insert(index, new);
        (Self(Arc::from(points)), index)
    }

    /// This envelope with point `index` moved, kept between its neighbours.
    #[must_use]
    pub fn with_point_moved(&self, index: usize, at: f32, db: f32) -> Self {
        let mut points = self.0.to_vec();
        let Some(point) = points.get(index).copied() else {
            return self.clone();
        };
        let low = if index == 0 {
            0.0
        } else {
            points[index - 1].at
        };
        let high = points.get(index + 1).map_or(1.0, |p| p.at);
        let moved = EnvelopePoint::new(at, db, point.curve);
        points[index] = EnvelopePoint {
            at: moved.at.clamp(low, high),
            ..moved
        };
        Self(Arc::from(points))
    }

    /// This envelope without point `index`.
    #[must_use]
    pub fn without_point(&self, index: usize) -> Self {
        let mut points = self.0.to_vec();
        if index < points.len() {
            points.remove(index);
        }
        Self(Arc::from(points))
    }

    /// This envelope with the segment leaving point `index` shaped by `curve`.
    #[must_use]
    pub fn with_curve(&self, index: usize, curve: i8) -> Self {
        let mut points = self.0.to_vec();
        if let Some(point) = points.get_mut(index) {
            point.curve = curve.clamp(FadeCurve::MIN, FadeCurve::MAX);
        }
        Self(Arc::from(points))
    }

    /// The envelope of the part of the Clip from `from` to `to` (fractions of
    /// the Clip), as a Clip of its own: what a split or a trim leaves. The
    /// level at an end is kept with a point there when points lie beyond it;
    /// otherwise the envelope holds that level by itself.
    #[must_use]
    pub fn segment(&self, from: f32, to: f32) -> Self {
        if self.0.is_empty() || to.partial_cmp(&from) != Some(std::cmp::Ordering::Greater) {
            return self.clone();
        }
        let width = to - from;
        let amplitude_to_db = |amplitude: f32| {
            if amplitude <= 0.0 {
                MIN_DB
            } else {
                20.0 * amplitude.log10()
            }
        };
        let mut kept = Vec::new();
        if self.0.first().is_some_and(|p| p.at <= from) {
            kept.push(EnvelopePoint::new(
                0.0,
                amplitude_to_db(self.gain_at_fraction(from)),
                self.curve_at(from),
            ));
        }
        kept.extend(
            self.0
                .iter()
                .filter(|p| p.at > from && p.at < to)
                .map(|p| EnvelopePoint::new((p.at - from) / width, p.db, p.curve)),
        );
        if self.0.last().is_some_and(|p| p.at >= to) {
            kept.push(EnvelopePoint::new(
                1.0,
                amplitude_to_db(self.gain_at_fraction(to)),
                0,
            ));
        }
        Self::new(kept)
    }

    fn gain_at_fraction(&self, at: f32) -> f32 {
        // A fine grid: the fraction of a Clip of 2^24 frames.
        const GRID: u64 = 1 << 24;
        self.gain_at((f64::from(at.clamp(0.0, 1.0)) * GRID as f64) as u64, GRID)
    }

    fn curve_at(&self, at: f32) -> i8 {
        let next = self.0.partition_point(|p| p.at <= at);
        next.checked_sub(1).map_or(0, |index| self.0[index].curve)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp() -> GainEnvelope {
        GainEnvelope::new(vec![
            EnvelopePoint::new(0.0, MIN_DB, 0),
            EnvelopePoint::new(0.5, 0.0, 0),
            EnvelopePoint::new(1.0, MIN_DB, 0),
        ])
    }

    #[test]
    fn no_points_leave_the_clip_alone() {
        let none = GainEnvelope::default();
        assert!(GainEnvelope::is_neutral(&none));
        assert_eq!(none.gain_at(10, 100), 1.0);
    }

    #[test]
    fn the_level_runs_straight_between_points_and_holds_outside_them() {
        let envelope = ramp();
        assert_eq!(envelope.gain_at(0, 100), 0.0);
        assert!((envelope.gain_at(25, 100) - 0.5).abs() < 1e-5);
        assert!((envelope.gain_at(50, 100) - 1.0).abs() < 1e-5);
        assert!((envelope.gain_at(75, 100) - 0.5).abs() < 1e-5);
        let held = GainEnvelope::new(vec![EnvelopePoint::new(0.4, -6.0, 0)]);
        assert!((held.gain_at(0, 100) - 0.501_187).abs() < 1e-4);
        assert!((held.gain_at(99, 100) - 0.501_187).abs() < 1e-4);
    }

    #[test]
    fn a_curve_bends_its_segment_early_or_late() {
        let curved = |curve| {
            GainEnvelope::new(vec![
                EnvelopePoint::new(0.0, MIN_DB, curve),
                EnvelopePoint::new(1.0, 0.0, 0),
            ])
            .gain_at(50, 100)
        };
        assert!((curved(0) - 0.5).abs() < 1e-5);
        assert!(curved(60) > 0.5);
        assert!(curved(-60) < 0.5);
    }

    #[test]
    fn points_are_sorted_clamped_and_limited_and_hostile_values_are_harmless() {
        let envelope = GainEnvelope::new(vec![
            EnvelopePoint {
                at: 2.0,
                db: 99.0,
                curve: 127,
            },
            EnvelopePoint {
                at: f32::NAN,
                db: f32::INFINITY,
                curve: -128,
            },
        ]);
        let points = envelope.points();
        assert_eq!(
            (points[0].at, points[0].db, points[0].curve),
            (0.0, 0.0, -100)
        );
        assert_eq!(
            (points[1].at, points[1].db, points[1].curve),
            (1.0, MAX_DB, 100)
        );
        let many = GainEnvelope::new(vec![EnvelopePoint::new(0.5, 0.0, 0); MAX_POINTS + 50]);
        assert_eq!(many.points().len(), MAX_POINTS);
        assert!(many.gain_at(0, 0).is_finite());
        assert!(envelope.gain_at(u64::MAX, 1).is_finite());
    }

    #[test]
    fn editing_keeps_the_points_in_order() {
        let (envelope, index) = ramp().with_point(0.25, -6.0);
        assert_eq!(index, 1);
        assert_eq!(envelope.points().len(), 4);
        // A point cannot be dragged past its neighbours.
        let moved = envelope.with_point_moved(1, 0.9, -3.0);
        assert!((moved.points()[1].at - 0.5).abs() < 1e-6);
        assert_eq!(moved.without_point(1).points().len(), 3);
        assert_eq!(envelope.with_curve(1, 40).points()[1].curve, 40);
        assert_eq!(envelope.with_curve(9, 40), envelope);
    }

    #[test]
    fn a_full_envelope_answers_with_the_point_nearest_the_request() {
        let mut envelope = GainEnvelope::default();
        for step in 0..MAX_POINTS {
            envelope = envelope.with_point(step as f32 / MAX_POINTS as f32, 0.0).0;
        }
        assert_eq!(envelope.points().len(), MAX_POINTS);
        let (same, index) = envelope.with_point(0.9, -3.0);
        assert_eq!(same, envelope);
        assert!((envelope.points()[index].at - 0.9).abs() < 1.0 / MAX_POINTS as f32);
    }

    #[test]
    fn a_segment_keeps_the_level_the_clip_had_there() {
        let envelope = ramp();
        let right = envelope.segment(0.5, 1.0);
        assert_eq!(right.points().len(), 2);
        assert!((right.gain_at(0, 100) - 1.0).abs() < 1e-4);
        assert!((right.gain_at(50, 100) - 0.5).abs() < 1e-3);
        let middle = envelope.segment(0.25, 0.75);
        assert!((middle.gain_at(0, 100) - 0.5).abs() < 1e-3);
        assert!((middle.gain_at(50, 100) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn a_longer_segment_adds_no_point_and_keeps_the_levels() {
        let mut envelope = ramp();
        for _ in 0..10 {
            envelope = envelope.segment(0.0, 1.1);
        }
        assert_eq!(envelope.points().len(), 3);
        let held = GainEnvelope::new(vec![EnvelopePoint::new(0.5, -6.0, 0)]);
        assert_eq!(held.segment(0.0, 2.0).points().len(), 1);
        assert_eq!(held.segment(0.0, 0.25).points().len(), 1);
        assert_eq!(held.segment(0.75, 1.0).points().len(), 1);
    }

    #[test]
    fn it_roundtrips_and_an_empty_one_is_not_written() {
        let json = serde_json::to_string(&ramp()).unwrap();
        assert_eq!(serde_json::from_str::<GainEnvelope>(&json).unwrap(), ramp());
        assert_eq!(
            serde_json::to_string(&GainEnvelope::default()).unwrap(),
            "[]"
        );
    }
}
