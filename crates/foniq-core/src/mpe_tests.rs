use super::*;

#[test]
fn only_channels_two_to_sixteen_are_members() {
    assert!(!MpeTracker::is_member(0));
    assert!((1..16).all(MpeTracker::is_member));
    assert!(!MpeTracker::is_member(16));
}

#[test]
fn a_gesture_belongs_to_the_note_held_on_its_channel() {
    let mut tracker = MpeTracker::default();
    assert_eq!(tracker.note_on(1, 60), [None; 3]);
    assert_eq!(tracker.note_on(2, 64), [None; 3]);
    // Full wheel up on channel 3 (the second note) bends only that note.
    let gesture = tracker.bend(2, 8191, 48.0).unwrap();
    assert_eq!(gesture.pitch, 64);
    assert_eq!(gesture.expression, NoteExpression::Bend(48.0));
    assert_eq!(tracker.bend(1, -8192, 24.0).unwrap().pitch, 60);
    assert_eq!(
        tracker.bend(1, -8192, 24.0).unwrap().expression,
        NoteExpression::Bend(-24.0)
    );
    assert_eq!(
        tracker.pressure(2, 127).unwrap().expression,
        NoteExpression::Pressure(1.0)
    );
    assert_eq!(
        tracker.slide(1, 0).unwrap(),
        NoteGesture {
            pitch: 60,
            expression: NoteExpression::Slide(0.0)
        }
    );
}

#[test]
fn a_gesture_on_a_channel_without_a_note_says_nothing_yet() {
    let mut tracker = MpeTracker::default();
    assert_eq!(tracker.bend(3, 1000, 48.0), None);
    assert_eq!(tracker.pressure(3, 50), None);
    assert_eq!(tracker.slide(3, 100), None);
    assert_eq!(tracker.pitch_on(3), None);
}

#[test]
fn what_was_said_before_the_note_comes_with_it() {
    let mut tracker = MpeTracker::default();
    let _ = tracker.bend(4, 4096, 48.0);
    let _ = tracker.slide(4, 100);
    let _ = tracker.pressure(4, 20);
    let initial = tracker.note_on(4, 72);
    let said: Vec<_> = initial.iter().flatten().map(|g| g.expression).collect();
    assert_eq!(said.len(), 3);
    assert!(said
        .iter()
        .all(|_| initial.iter().flatten().all(|g| g.pitch == 72)));
    assert!(matches!(said[0], NoteExpression::Bend(b) if (b - 24.0).abs() < 0.01));
    assert!(matches!(said[1], NoteExpression::Slide(s) if (s - 100.0 / 127.0).abs() < 1e-6));
    assert!(matches!(said[2], NoteExpression::Pressure(p) if (p - 20.0 / 127.0).abs() < 1e-6));
}

#[test]
fn a_note_that_goes_up_leaves_its_channel_at_rest() {
    let mut tracker = MpeTracker::default();
    let _ = tracker.note_on(5, 50);
    let _ = tracker.bend(5, 8191, 48.0);
    tracker.note_off(5, 50);
    assert_eq!(tracker.pitch_on(5), None);
    // The next note on that channel starts at rest, with nothing to apply.
    assert_eq!(tracker.note_on(5, 52), [None; 3]);
}

#[test]
fn releasing_the_older_of_two_notes_leaves_the_newer_one_its_gestures() {
    let mut tracker = MpeTracker::default();
    let _ = tracker.note_on(5, 50);
    // A controller out of channels plays a second note on the same one.
    let _ = tracker.note_on(5, 62);
    tracker.note_off(5, 50);
    assert_eq!(tracker.pitch_on(5), Some(62));
    assert_eq!(tracker.bend(5, 8191, 48.0).unwrap().pitch, 62);
}

#[test]
fn values_outside_midi_range_and_broken_channels_do_nothing_wrong() {
    let mut tracker = MpeTracker::default();
    let _ = tracker.note_on(1, 60);
    assert_eq!(
        tracker.slide(1, 255).unwrap().expression,
        NoteExpression::Slide(1.0)
    );
    assert_eq!(tracker.note_on(40, 60), [None; 3]);
    assert_eq!(tracker.bend(40, 0, 48.0), None);
    assert_eq!(
        NoteExpression::Bend(f32::NAN).clamped(),
        NoteExpression::Bend(0.0)
    );
    assert_eq!(
        NoteExpression::Slide(7.0).clamped(),
        NoteExpression::Slide(1.0)
    );
}

#[test]
fn the_wheel_range_is_the_controllers_and_stays_sane() {
    let settings = MpeSettings {
        enabled: true,
        bend_semitones: f32::NAN,
    }
    .clamped();
    assert_eq!(settings.bend_semitones, DEFAULT_MEMBER_BEND_SEMITONES);
    let shared = SharedMpe::new(MpeSettings {
        enabled: true,
        bend_semitones: 1000.0,
    });
    assert_eq!(shared.get().bend_semitones, 96.0);
    shared.set(MpeSettings::default());
    assert!(!shared.get().enabled);
    assert!(serde_json::from_str::<MpeSettings>("{}").unwrap() == MpeSettings::default());
}
