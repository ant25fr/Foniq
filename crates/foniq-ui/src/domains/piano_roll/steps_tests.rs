use super::*;

fn note(pitch: u8, start_beat: f64, duration_beats: f64) -> MidiNote {
    MidiNote {
        pitch,
        velocity: STEP_VELOCITY,
        start_beat,
        duration_beats,
        play: Default::default(),
    }
}

#[test]
fn a_nudged_note_keeps_its_step_and_no_other() {
    let notes = [note(36, 0.25 + 0.25 * MOST_OFFSET, 0.25)];
    assert_eq!(notes_in_step(&notes, 36, 0.25, 0.25), [0]);
    assert!(notes_in_step(&notes, 36, 0.5, 0.25).is_empty());
    assert!(notes_in_step(&notes, 38, 0.25, 0.25).is_empty());
}

#[test]
fn a_span_counts_its_steps_without_a_rounding_step_more() {
    assert_eq!(step_count(&(0.0..4.0), 0.25), 16);
    assert_eq!(step_count(&(0.0..4.0), 1.0 / 3.0), 12);
    assert_eq!(step_count(&(0.0..4.1), 0.25), 17);
    assert_eq!(step_count(&(2.0..2.0), 0.25), 0);
}

#[test]
fn the_octave_of_rows_stays_in_the_keyboard() {
    let mut state = StepSequencerState::default();
    for _ in 0..20 {
        state.apply(StepMsg::OctaveUp);
    }
    assert_eq!(state.base_pitch, 108);
    for _ in 0..20 {
        state.apply(StepMsg::OctaveDown);
    }
    assert_eq!(state.base_pitch, 0);
}
