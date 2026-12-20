//! Automation Clips, as Bitwig has them: a stretch of a lane moved, copied
//! and repeated as one object.
//!
//! The lane's points stay what plays. A Clip only says which stretch of them
//! it holds: its first pass, `cycle_beats` long, repeated over its length.
//! Playback, export and the project's older readers need nothing new.

use serde::{Deserialize, Serialize};

use crate::automation::{AutomationLane, AutomationPoint};

/// How far short of a pass's end its closing point sits, so that it does not
/// meet the next pass's opening one.
const SEAM: f64 = 1e-4;
/// The most points repeating Clips may write into one lane: a file asking for
/// more would freeze the editor.
const MOST_REPEATED_POINTS: usize = 100_000;
/// The shortest stretch a Clip holds, in beats.
pub const SHORTEST_CLIP: f64 = 0.25;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AutomationClip {
    pub start_beat: f64,
    /// The length of one pass.
    pub cycle_beats: f64,
    /// The whole length, at least one pass.
    pub length_beats: f64,
}

impl AutomationClip {
    pub fn end_beat(&self) -> f64 {
        self.start_beat + self.length_beats
    }

    pub fn contains(&self, beat: f64) -> bool {
        (self.start_beat..self.end_beat()).contains(&beat)
    }

    fn overlaps(&self, start: f64, end: f64) -> bool {
        self.start_beat < end - SEAM && start < self.end_beat() - SEAM
    }
}

impl AutomationLane {
    fn point_at(&self, beat: f64, at: f64) -> Option<AutomationPoint> {
        let value = self.value_at(at)?;
        Some(AutomationPoint {
            beat,
            value,
            curve: 0.0,
        })
    }

    /// The points of `start..end`, counted from `start`.
    fn stretch(&self, start: f64, end: f64) -> Vec<AutomationPoint> {
        self.points
            .iter()
            .filter(|point| point.beat >= start - SEAM / 2.0 && point.beat < end - SEAM / 2.0)
            .map(|point| AutomationPoint {
                beat: (point.beat - start).max(0.0),
                ..*point
            })
            .collect()
    }

    fn clear(&mut self, start: f64, end: f64) {
        self.points
            .retain(|point| point.beat < start - SEAM / 2.0 || point.beat >= end - SEAM / 2.0);
    }

    fn put(&mut self, at: f64, points: &[AutomationPoint]) {
        for point in points {
            self.insert_point(AutomationPoint {
                beat: at + point.beat,
                ..*point
            });
        }
    }

    /// Drops the Clips lying over `start..end`; their points stay or go with
    /// whatever takes their place.
    fn give_way(&mut self, start: f64, end: f64) {
        self.clips.retain(|clip| !clip.overlaps(start, end));
    }

    fn sort_clips(&mut self) {
        self.clips
            .sort_by(|a, b| a.start_beat.total_cmp(&b.start_beat));
    }

    /// Makes `start..end` a Clip, closing it with a point at each end so that
    /// it sounds the same wherever it goes. False when the lane holds nothing
    /// or the stretch is too short.
    pub fn make_clip(&mut self, start: f64, end: f64) -> bool {
        let start = start.max(0.0);
        if !start.is_finite() || !end.is_finite() || end - start < SHORTEST_CLIP {
            return false;
        }
        let (Some(opening), Some(closing)) = (
            self.point_at(start, start),
            self.point_at(end - SEAM, end - SEAM),
        ) else {
            return false;
        };
        for point in [opening, closing] {
            if !self
                .points
                .iter()
                .any(|held| (held.beat - point.beat).abs() < SEAM / 2.0)
            {
                self.insert_point(point);
            }
        }
        self.give_way(start, end);
        self.clips.push(AutomationClip {
            start_beat: start,
            cycle_beats: end - start,
            length_beats: end - start,
        });
        self.sort_clips();
        true
    }

    /// Moves Clip `index` to `start`, or with `copy` places a second one
    /// there, over whatever the lane held.
    pub fn move_clip(&mut self, index: usize, start: f64, copy: bool) -> bool {
        let Some(&clip) = self.clips.get(index) else {
            return false;
        };
        let start = start.max(0.0);
        if (start - clip.start_beat).abs() < SEAM {
            return false;
        }
        let held = self.stretch(clip.start_beat, clip.end_beat());
        if !copy {
            self.clear(clip.start_beat, clip.end_beat());
            self.clips.remove(index);
        }
        let end = start + clip.length_beats;
        self.clear(start, end);
        self.give_way(start, end);
        self.put(start, &held);
        self.clips.push(AutomationClip {
            start_beat: start,
            ..clip
        });
        self.sort_clips();
        true
    }

    /// Places a copy of Clip `index` right after it, over whatever the lane
    /// held there.
    pub fn duplicate_clip(&mut self, index: usize) -> bool {
        let Some(&clip) = self.clips.get(index) else {
            return false;
        };
        self.move_clip(index, clip.end_beat(), true)
    }

    /// Places a copy of Clip `index` at `start` of `other`, over whatever
    /// that lane held there. `self` is left as it is.
    pub fn copy_clip_into(&self, index: usize, other: &mut AutomationLane, start: f64) -> bool {
        let Some(&clip) = self.clips.get(index) else {
            return false;
        };
        let start = start.max(0.0);
        let held = self.stretch(clip.start_beat, clip.end_beat());
        let end = start + clip.length_beats;
        other.clear(start, end);
        other.give_way(start, end);
        other.put(start, &held);
        other.clips.push(AutomationClip {
            start_beat: start,
            ..clip
        });
        other.sort_clips();
        true
    }

    /// Makes Clip `index` last `length` beats, repeating its first pass.
    pub fn resize_clip(&mut self, index: usize, length: f64) -> bool {
        let Some(&clip) = self.clips.get(index) else {
            return false;
        };
        let room = crate::midi::NOTE_CONTENT_END_BEATS - clip.start_beat;
        let length = length.min(room).max(clip.cycle_beats);
        if (length - clip.length_beats).abs() < SEAM {
            return false;
        }
        let old_end = clip.end_beat();
        let end = clip.start_beat + length;
        self.clear(clip.start_beat + clip.cycle_beats, old_end.max(end));
        self.clips.remove(index);
        self.give_way(clip.start_beat, end);
        self.clips.push(AutomationClip {
            length_beats: length,
            ..clip
        });
        self.sort_clips();
        self.repeat_clips();
        true
    }

    /// Removes Clip `index` and what it held.
    pub fn delete_clip(&mut self, index: usize) -> bool {
        if index >= self.clips.len() {
            return false;
        }
        let clip = self.clips.remove(index);
        self.clear(clip.start_beat, clip.end_beat());
        true
    }

    /// Where `beat` falls in the first pass of the Clip that repeats over it:
    /// what is edited in a later pass is edited there, so every pass keeps it.
    pub fn first_pass_beat(&self, beat: f64) -> f64 {
        self.clips
            .iter()
            .find(|clip| {
                // A damaged file's pass of no length repeats nothing.
                clip.cycle_beats >= SHORTEST_CLIP
                    && clip.contains(beat)
                    && beat >= clip.start_beat + clip.cycle_beats - SEAM
            })
            .map_or(beat, |clip| {
                clip.start_beat + (beat - clip.start_beat).rem_euclid(clip.cycle_beats)
            })
    }

    /// The point a change to point `index` is made on: the one of the first
    /// pass it repeats, or itself.
    pub fn source_point(&self, index: usize) -> Option<usize> {
        let beat = self.points.get(index)?.beat;
        let at = self.first_pass_beat(beat);
        if (at - beat).abs() < SEAM {
            return Some(index);
        }
        self.points
            .iter()
            .position(|point| (point.beat - at).abs() < SEAM)
            .or(Some(index))
    }

    /// Frees the points of `start..end` from the Clips lying there, for what
    /// writes over them: the Clips would write their own back.
    pub fn release_clips(&mut self, start: f64, end: f64) {
        self.give_way(start, end);
    }

    /// Removes the points of `start..=end`. A Clip reaching into the stretch
    /// is let go of, or its next repeat would bring them back. Says how many
    /// points left.
    pub fn erase(&mut self, start: f64, end: f64) -> usize {
        let before = self.points.len();
        self.points
            .retain(|point| point.beat < start || point.beat > end);
        let removed = before - self.points.len();
        if removed > 0 {
            self.give_way(start, end);
        }
        removed
    }

    /// Writes each Clip's first pass over the rest of its length again, as
    /// after that pass was edited.
    pub fn repeat_clips(&mut self) {
        for index in 0..self.clips.len() {
            let clip = self.clips[index];
            if clip.length_beats - clip.cycle_beats < SEAM || clip.cycle_beats < SHORTEST_CLIP {
                continue;
            }
            let pass = self.stretch(clip.start_beat, clip.start_beat + clip.cycle_beats);
            let end = clip.end_beat().min(crate::midi::NOTE_CONTENT_END_BEATS);
            self.clear(clip.start_beat + clip.cycle_beats, end);
            let mut at = clip.start_beat + clip.cycle_beats;
            while at < end - SEAM && self.points.len() < MOST_REPEATED_POINTS {
                let room = end - at;
                let fitting: Vec<AutomationPoint> = pass
                    .iter()
                    .copied()
                    .filter(|point| point.beat < room - SEAM / 2.0)
                    .collect();
                self.put(at, &fitting);
                // A pass cut short closes on the value it had reached.
                if fitting.len() < pass.len() {
                    let reached = clip.start_beat + room - SEAM;
                    let mut first = AutomationLane::new(self.target);
                    first.points = pass.clone();
                    if let Some(value) = first.value_at(reached - clip.start_beat) {
                        self.insert_point(AutomationPoint {
                            beat: end - SEAM,
                            value,
                            curve: 0.0,
                        });
                    }
                }
                at += clip.cycle_beats;
            }
        }
    }
}

#[cfg(test)]
#[path = "automation_clip_tests.rs"]
mod tests;
