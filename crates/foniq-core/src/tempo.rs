//! Tempo automation: the master lane that moves the Arrange tempo.
//!
//! Timeline positions stay counted at the project tempo, so one beat is always
//! the same number of positions. The lane changes how fast the transport moves
//! through them, and audio follows by re-pitching, like Ableton's Re-Pitch.

use crate::automation::{AutomationLane, AutomationTarget};

/// Range of a tempo lane, whose values are normalized 0..1.
pub const MIN_AUTOMATED_BPM: f64 = 40.0;
pub const MAX_AUTOMATED_BPM: f64 = 240.0;

/// How far into the song the tempo lane is summed beat by beat. A point
/// placed further out (a broken file can hold any beat) would make every
/// conversion walk billions of steps and freeze the interface; past this the
/// tempo holds at what it reached.
pub const MAX_TEMPO_SPAN_BEATS: f64 = 65_536.0;

/// The last beat of the drawn lane, held to [`MAX_TEMPO_SPAN_BEATS`].
fn drawn_span(lane: &AutomationLane) -> f64 {
    lane.points
        .last()
        .map_or(0.0, |point| point.beat)
        .min(MAX_TEMPO_SPAN_BEATS)
}

pub fn bpm_from_normalized(value: f32) -> f64 {
    MIN_AUTOMATED_BPM + f64::from(value.clamp(0.0, 1.0)) * (MAX_AUTOMATED_BPM - MIN_AUTOMATED_BPM)
}

pub fn normalized_from_bpm(bpm: f64) -> f32 {
    ((bpm - MIN_AUTOMATED_BPM) / (MAX_AUTOMATED_BPM - MIN_AUTOMATED_BPM)).clamp(0.0, 1.0) as f32
}

/// The tempo lane among the master channel's lanes, if it draws anything.
pub fn tempo_lane(lanes: &[AutomationLane]) -> Option<&AutomationLane> {
    lanes
        .iter()
        .find(|lane| lane.target == AutomationTarget::Tempo && !lane.points.is_empty())
}

/// The tempo at `beat`: the lane's, or `project_bpm` without one.
pub fn bpm_at(lanes: &[AutomationLane], beat: f64, project_bpm: f64) -> f64 {
    tempo_lane(lanes)
        .and_then(|lane| lane.value_at(beat))
        .map_or(project_bpm, bpm_from_normalized)
}

/// Seconds from the song start to `beat`, through the tempo lane.
pub fn seconds_at(lanes: &[AutomationLane], beat: f64, project_bpm: f64) -> f64 {
    let beat = beat.max(0.0);
    let Some(lane) = tempo_lane(lanes) else {
        return beat * 60.0 / project_bpm;
    };
    // Past the last point the tempo holds, so only the drawn span is summed.
    let drawn = drawn_span(lane).min(beat);
    let steps = (drawn * 4.0).ceil() as usize;
    let mut seconds = 0.0;
    for step in 0..steps {
        let from = step as f64 * 0.25;
        let to = (from + 0.25).min(drawn);
        seconds += (to - from) * 60.0 / bpm_at(lanes, (from + to) * 0.5, project_bpm);
    }
    seconds + (beat - drawn) * 60.0 / bpm_at(lanes, beat.min(MAX_TEMPO_SPAN_BEATS), project_bpm)
}

/// The beat reached `seconds` after the song start: [`seconds_at`] reversed.
pub fn beat_at(lanes: &[AutomationLane], seconds: f64, project_bpm: f64) -> f64 {
    let seconds = seconds.max(0.0);
    let Some(lane) = tempo_lane(lanes) else {
        return seconds * project_bpm / 60.0;
    };
    let drawn = drawn_span(lane);
    let steps = (drawn * 4.0).ceil() as usize;
    let mut elapsed = 0.0;
    for step in 0..steps {
        let from = step as f64 * 0.25;
        let to = (from + 0.25).min(drawn);
        let bpm = bpm_at(lanes, (from + to) * 0.5, project_bpm);
        let span = (to - from) * 60.0 / bpm;
        if elapsed + span >= seconds {
            return from + (seconds - elapsed) * bpm / 60.0;
        }
        elapsed += span;
    }
    let drawn = drawn.max(0.0);
    drawn + (seconds - elapsed) * bpm_at(lanes, drawn, project_bpm) / 60.0
}

/// The tempo as playback steps through it, from the song start to `end`:
/// each `(beat, bpm)` holds until the next. The steps are those of
/// [`seconds_at`], so a file written from them keeps every note where it
/// plays; equal neighbours are merged.
pub fn tempo_steps(lanes: &[AutomationLane], end: f64, project_bpm: f64) -> Vec<(f64, f64)> {
    let Some(lane) = tempo_lane(lanes) else {
        return vec![(0.0, project_bpm)];
    };
    let drawn = drawn_span(lane).max(0.0);
    let steps = (drawn.min(end.max(0.0)) * 4.0).ceil() as usize;
    let mut tempos: Vec<(f64, f64)> = Vec::new();
    let mut push = |beat: f64, bpm: f64| {
        if tempos.last().is_none_or(|&(_, last)| last != bpm) {
            tempos.push((beat, bpm));
        }
    };
    for step in 0..steps {
        let from = step as f64 * 0.25;
        let to = (from + 0.25).min(drawn);
        push(from, bpm_at(lanes, (from + to) * 0.5, project_bpm));
    }
    // Past the last point the tempo holds.
    if end > drawn || steps == 0 {
        push(
            drawn.min(end.max(0.0)),
            bpm_at(lanes, drawn.max(end.min(MAX_TEMPO_SPAN_BEATS)), project_bpm),
        );
    }
    tempos
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::AutomationPoint;

    #[test]
    fn tempo_steps_time_every_beat_as_playback_does() {
        let mut lane = AutomationLane::new(AutomationTarget::Tempo);
        for (beat, bpm) in [(0.0, 80.0), (6.0, 150.0), (6.0, 100.0), (13.3, 172.0)] {
            lane.insert_point(AutomationPoint {
                beat,
                value: normalized_from_bpm(bpm),
                curve: 0.3,
            });
        }
        let lanes = std::slice::from_ref(&lane);
        let steps = tempo_steps(lanes, 20.0, 120.0);
        // Seconds to `beat` through the written steps, as a MIDI player
        // reads them.
        let through_steps = |beat: f64| {
            let mut seconds = 0.0;
            for (index, &(from, bpm)) in steps.iter().enumerate() {
                let to = steps
                    .get(index + 1)
                    .map_or(f64::INFINITY, |next| next.0)
                    .min(beat);
                if to > from {
                    seconds += (to - from) * 60.0 / bpm;
                }
            }
            seconds
        };
        for beat in [0.5, 3.0, 6.0, 9.25, 13.3, 17.0, 20.0] {
            let played = seconds_at(lanes, beat, 120.0);
            assert!((through_steps(beat) - played).abs() < 1e-9, "beat {beat}");
        }
        // Inside a step the two part by far less than a millisecond.
        let inside = seconds_at(lanes, 9.125, 120.0);
        assert!((through_steps(9.125) - inside).abs() < 1e-3);
        assert!(steps
            .windows(2)
            .all(|pair| pair[0].0 < pair[1].0 && pair[0].1 != pair[1].1));
    }

    #[test]
    fn a_lane_moves_the_tempo_and_its_absence_leaves_the_project_tempo() {
        let mut lane = AutomationLane::new(AutomationTarget::Tempo);
        assert_eq!(bpm_at(std::slice::from_ref(&lane), 0.0, 128.0), 128.0);
        for (beat, bpm) in [(0.0, 90.0), (8.0, 130.0)] {
            lane.insert_point(AutomationPoint {
                beat,
                value: normalized_from_bpm(bpm),
                curve: 0.0,
            });
        }
        let lanes = [lane];
        assert!((bpm_at(&lanes, 4.0, 128.0) - 110.0).abs() < 1e-3);
        assert!((bpm_at(&lanes, 20.0, 128.0) - 130.0).abs() < 1e-3);
    }

    #[test]
    fn elapsed_time_follows_the_lane() {
        let mut lane = AutomationLane::new(AutomationTarget::Tempo);
        lane.insert_point(AutomationPoint {
            beat: 0.0,
            value: normalized_from_bpm(60.0),
            curve: 0.0,
        });
        assert!((seconds_at(std::slice::from_ref(&lane), 8.0, 120.0) - 8.0).abs() < 1e-3);
        assert_eq!(seconds_at(&[], 8.0, 120.0), 4.0);
    }

    #[test]
    fn a_time_finds_the_beat_that_reaches_it() {
        let mut lane = AutomationLane::new(AutomationTarget::Tempo);
        for (beat, bpm) in [(0.0, 60.0), (16.0, 180.0)] {
            lane.insert_point(AutomationPoint {
                beat,
                value: normalized_from_bpm(bpm),
                curve: 0.0,
            });
        }
        let lanes = [lane];
        for beat in [0.0, 3.1, 15.9, 16.0, 40.0] {
            let seconds = seconds_at(&lanes, beat, 120.0);
            // Within the quarter-beat steps both walk by.
            assert!((beat_at(&lanes, seconds, 120.0) - beat).abs() < 1e-3);
        }
        assert_eq!(beat_at(&[], 4.0, 120.0), 8.0);
    }

    #[test]
    fn the_range_clamps() {
        assert_eq!(bpm_from_normalized(2.0), MAX_AUTOMATED_BPM);
        assert_eq!(normalized_from_bpm(1.0), 0.0);
    }

    #[test]
    fn a_point_far_beyond_the_song_cannot_freeze_the_conversions() {
        let mut lane = AutomationLane::new(AutomationTarget::Tempo);
        for (beat, bpm) in [(0.0, 90.0), (1.0e12, 150.0)] {
            lane.insert_point(AutomationPoint {
                beat,
                value: normalized_from_bpm(bpm),
                curve: 0.0,
            });
        }
        let lanes = std::slice::from_ref(&lane);
        let started = std::time::Instant::now();
        let seconds = seconds_at(lanes, 1.0e13, 120.0);
        let beat = beat_at(lanes, seconds, 120.0);
        let steps = tempo_steps(lanes, 1.0e13, 120.0);
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        assert!(seconds.is_finite() && beat.is_finite());
        assert!(steps.len() <= (MAX_TEMPO_SPAN_BEATS as usize) * 4 + 2);
        // Inside the summed span nothing changes.
        assert!((beat_at(lanes, seconds_at(lanes, 100.0, 120.0), 120.0) - 100.0).abs() < 1e-6);
    }
}
