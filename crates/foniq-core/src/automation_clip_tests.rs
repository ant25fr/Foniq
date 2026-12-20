//! Moving, copying and repeating stretches of a lane.

use super::*;
use crate::automation::AutomationTarget;

/// A lane rising from 0 at beat 0 to 1 at beat 4, then holding.
fn ramp() -> AutomationLane {
    let mut lane = AutomationLane::new(AutomationTarget::TrackGain);
    for (beat, value) in [(0.0, 0.0), (4.0, 1.0)] {
        lane.insert_point(AutomationPoint {
            beat,
            value,
            curve: 0.0,
        });
    }
    lane
}

fn value(lane: &AutomationLane, beat: f64) -> f32 {
    lane.value_at(beat).unwrap()
}

fn close(left: f32, right: f32) {
    assert!((left - right).abs() < 1e-3, "{left} {right}");
}

#[test]
fn making_a_clip_changes_nothing_that_plays() {
    let mut lane = ramp();
    assert!(lane.make_clip(1.0, 3.0));

    for beat in [0.0, 0.5, 1.0, 2.0, 2.99, 3.0, 4.0, 6.0] {
        close(value(&lane, beat), value(&ramp(), beat));
    }
    assert_eq!(lane.clips.len(), 1);
    assert!(!AutomationLane::new(AutomationTarget::TrackGain).make_clip(0.0, 4.0));
    assert!(!lane.make_clip(1.0, 1.1));
}

#[test]
fn a_repeated_clip_plays_its_first_pass_again() {
    let mut lane = ramp();
    lane.make_clip(0.0, 2.0);
    assert!(lane.resize_clip(0, 5.0));

    for pass in [0.0, 2.0] {
        close(value(&lane, pass + 0.5), 0.125);
        close(value(&lane, pass + 1.5), 0.375);
    }
    // The last pass is cut a beat in.
    close(value(&lane, 4.5), 0.125);
    close(value(&lane, 4.999), 0.25);

    // Shortened, the repeats go; never below one pass.
    assert!(lane.resize_clip(0, 1.0));
    assert_eq!(lane.clips[0].length_beats, 2.0);
}

#[test]
fn an_edit_of_the_first_pass_reaches_its_repeats() {
    let mut lane = ramp();
    lane.make_clip(0.0, 2.0);
    lane.resize_clip(0, 6.0);

    lane.insert_point(AutomationPoint {
        beat: 1.0,
        value: 0.9,
        curve: 0.0,
    });
    lane.repeat_clips();

    for pass in [0.0, 2.0, 4.0] {
        close(value(&lane, pass + 1.0), 0.9);
    }
}

#[test]
fn a_moved_clip_takes_its_points_and_a_copy_leaves_them() {
    let mut lane = ramp();
    lane.make_clip(0.0, 2.0);

    assert!(lane.move_clip(0, 8.0, true));
    close(value(&lane, 9.0), 0.25);
    close(value(&lane, 1.0), 0.25);
    assert_eq!(lane.clips.len(), 2);

    assert!(lane.move_clip(1, 12.0, false));
    close(value(&lane, 13.0), 0.25);
    let starts: Vec<f64> = lane.clips.iter().map(|clip| clip.start_beat).collect();
    assert_eq!(starts, [0.0, 12.0]);
    assert!(!lane.points.iter().any(|p| (8.0..10.0).contains(&p.beat)));

    // A Clip dropped on another takes its place.
    assert!(lane.move_clip(1, 1.0, false));
    assert_eq!(lane.clips.len(), 1);
    assert_eq!(lane.clips[0].start_beat, 1.0);
}

#[test]
fn a_deleted_clip_takes_what_it_held() {
    let mut lane = ramp();
    lane.make_clip(1.0, 3.0);

    assert!(lane.delete_clip(0));

    assert!(lane.clips.is_empty());
    assert!(!lane.points.iter().any(|p| (1.0..3.0).contains(&p.beat)));
    assert!(!lane.delete_clip(0));
}

#[test]
fn a_lane_without_clips_is_saved_as_before() {
    let lane = ramp();
    let json = serde_json::to_string(&lane).unwrap();
    assert!(!json.contains("clips"));
    let mut held = ramp();
    held.make_clip(0.0, 2.0);
    let read: AutomationLane =
        serde_json::from_str(&serde_json::to_string(&held).unwrap()).unwrap();
    assert_eq!(read, held);
}

#[test]
fn a_duplicate_follows_its_clip_and_repeats_what_it_held() {
    let mut lane = ramp();
    assert!(lane.make_clip(0.0, 4.0));
    assert!(lane.duplicate_clip(0));
    assert_eq!(lane.clips.len(), 2);
    assert_eq!(lane.clips[1].start_beat, 4.0);
    close(value(&lane, 4.0), 0.0);
    close(value(&lane, 6.0), 0.5);
    close(value(&lane, 0.0), 0.0);
    assert!(!lane.duplicate_clip(5));
}

#[test]
fn a_clip_copied_into_another_lane_leaves_its_own_alone() {
    let mut source = ramp();
    assert!(source.make_clip(0.0, 4.0));
    let before = source.clone();
    let mut other = AutomationLane::new(AutomationTarget::TrackGain);
    other.insert_point(AutomationPoint {
        beat: 0.0,
        value: 0.9,
        curve: 0.0,
    });
    assert!(source.copy_clip_into(0, &mut other, 8.0));
    assert_eq!(source, before);
    assert_eq!(other.clips.len(), 1);
    assert_eq!(other.clips[0].start_beat, 8.0);
    close(value(&other, 10.0), 0.5);
    // What the other lane held before the copy still plays before it.
    close(value(&other, 0.0), 0.9);
    assert!(!source.copy_clip_into(3, &mut other, 0.0));
}

#[test]
fn a_clip_of_absurd_length_neither_hangs_nor_floods_the_lane() {
    let mut lane = ramp();
    assert!(lane.make_clip(0.0, 1.0));
    assert!(lane.resize_clip(0, f64::INFINITY));
    assert!(lane.clips[0].length_beats <= crate::midi::NOTE_CONTENT_END_BEATS);
    assert!(lane.points.len() <= 200_000);
    lane.clips[0].length_beats = 1e300;
    lane.repeat_clips();
    assert!(lane.points.len() <= 200_000);
}

#[test]
fn a_change_to_a_repeat_is_made_on_the_first_pass_and_erasing_stays_erased() {
    let mut lane = AutomationLane::new(crate::automation::AutomationTarget::TrackGain);
    for (beat, value) in [(0.0, 0.2), (1.0, 0.8), (2.0, 0.4)] {
        lane.insert_point(AutomationPoint {
            beat,
            value,
            curve: 0.0,
        });
    }
    assert!(lane.make_clip(0.0, 2.0));
    assert!(lane.resize_clip(0, 6.0));
    let repeat = lane.points.iter().position(|p| p.beat == 3.0).unwrap();
    let source = lane.source_point(repeat).unwrap();
    assert_eq!(lane.points[source].beat, 1.0);
    assert_eq!(lane.first_pass_beat(5.5), 1.5);
    assert_eq!(lane.first_pass_beat(7.0), 7.0, "past the clip");

    assert!(lane.erase(2.5, 3.5) > 0);
    lane.repeat_clips();
    assert!(lane.clips.is_empty());
    assert!(!lane.points.iter().any(|p| (2.5..=3.5).contains(&p.beat)));
}

#[test]
fn a_beat_that_is_not_a_number_neither_panics_nor_breaks_the_order() {
    let mut lane = AutomationLane::new(AutomationTarget::TrackGain);
    for beat in [0.0, 4.0] {
        lane.insert_point(AutomationPoint {
            beat,
            value: 0.5,
            curve: 0.0,
        });
    }
    lane.insert_point(AutomationPoint {
        beat: f64::NAN,
        value: 0.9,
        curve: 0.0,
    });
    assert_eq!(lane.points.len(), 2);
    assert_eq!(lane.value_at(f64::NAN), None);
    assert!(!lane.make_clip(0.0, f64::INFINITY));
    assert!(!lane.make_clip(0.0, f64::NAN));
    assert!(lane.clips.is_empty());
}
