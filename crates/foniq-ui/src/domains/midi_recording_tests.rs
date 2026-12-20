//! Keys placed by the engine's stamps become the notes of one clip.

use super::*;

fn recording(start: f64, loop_region: Option<(f64, f64)>) -> (MidiRecordingState, TrackId) {
    let track = TrackId::new();
    let mut state = MidiRecordingState {
        armed: Some(track),
        ..Default::default()
    };
    assert!(state.begin(start, loop_region));
    (state, track)
}

fn key(state: &mut MidiRecordingState, track: TrackId, pitch: u8, down: bool, at: f64) {
    let velocity = down.then_some(90);
    let token = state.expect(track, pitch, velocity, 0.0).unwrap();
    state.stamped(token, at);
}

fn spans(landing: &Landing) -> Vec<(u8, f64, f64)> {
    landing
        .notes
        .iter()
        .map(|n| (n.pitch, n.start_beat, n.duration_beats))
        .collect()
}

#[test]
fn played_keys_make_a_clip_on_whole_beats() {
    let (mut state, track) = recording(4.0, None);
    key(&mut state, track, 60, true, 5.25);
    key(&mut state, track, 64, true, 5.5);
    key(&mut state, track, 60, false, 6.0);
    assert_eq!(state.note_count(), 2);
    let now = Instant::now();
    // The second key is still down when the take stops.
    state.stop(7.5, now);
    assert!(!state.is_recording());
    let landing = state.finish(now, None).unwrap().unwrap();
    assert_eq!((landing.position_beats, landing.duration_beats), (5.0, 3.0));
    assert_eq!(spans(&landing), [(60, 0.25, 0.75), (64, 0.5, 2.0)]);
    assert!(!state.is_busy());
}

#[test]
fn wheel_moves_are_written_in_the_clip_with_the_notes() {
    use foniq_core::midi_expression::{ControllerEvent, MidiExpression};
    let (mut state, track) = recording(4.0, None);
    let gesture = |state: &mut MidiRecordingState, value, at| {
        let token = state
            .expect_gesture(track, MidiExpression::ModWheel(value), 0.0)
            .unwrap();
        state.stamped(token, at);
    };
    key(&mut state, track, 60, true, 4.0);
    // At rest before it ever moved: nothing to write.
    gesture(&mut state, 0, 4.1);
    gesture(&mut state, 40, 4.5);
    // The same hundredth of a beat: the later value takes its place.
    gesture(&mut state, 50, 4.505);
    gesture(&mut state, 0, 5.5);
    key(&mut state, track, 60, false, 6.0);
    let now = Instant::now();
    state.stop(6.0, now);
    let landing = state.finish(now, None).unwrap().unwrap();
    let written = |beat, value| ControllerEvent {
        beat,
        expression: MidiExpression::ModWheel(value),
    };
    assert_eq!(landing.controllers, [written(0.5, 50), written(1.5, 0)]);
}

#[test]
fn a_wheel_moved_again_on_the_next_loop_pass_replaces_the_first() {
    use foniq_core::midi_expression::MidiExpression;
    let (mut state, track) = recording(0.0, Some((0.0, 4.0)));
    for (value, at) in [(10, 1.0), (20, 2.0), (30, 3.0), (40, 0.5), (50, 2.5)] {
        let token = state
            .expect_gesture(track, MidiExpression::ModWheel(value), 0.0)
            .unwrap();
        state.stamped(token, at);
    }
    let now = Instant::now();
    state.stop(4.0, now);
    let landing = state.finish(now, None).unwrap().unwrap();
    let written: Vec<_> = landing
        .controllers
        .iter()
        .map(|event| (landing.position_beats + event.beat, event.expression))
        .collect();
    let wheel = MidiExpression::ModWheel;
    assert_eq!(
        written,
        [(0.5, wheel(40)), (2.5, wheel(50)), (3.0, wheel(30))]
    );
}

#[test]
fn the_lead_moves_a_key_back_to_when_it_sounded() {
    let (mut state, track) = recording(4.0, None);
    let down = state.expect(track, 60, Some(100), 0.5).unwrap();
    let up = state.expect(track, 60, None, 0.5).unwrap();
    state.stamped(down, 6.0);
    state.stamped(up, 7.0);
    // And never before the take began.
    let early = state.expect(track, 62, Some(100), 0.5).unwrap();
    state.stamped(early, 4.1);
    let now = Instant::now();
    state.stop(8.0, now);
    let landing = state.finish(now, None).unwrap().unwrap();
    assert_eq!(spans(&landing), [(62, 0.0, 4.0), (60, 1.5, 1.0)]);
}

#[test]
fn round_a_loop_passes_pile_up_and_a_key_held_across_ends_with_it() {
    let (mut state, track) = recording(0.0, Some((0.0, 4.0)));
    key(&mut state, track, 36, true, 3.0);
    // The song has turned round before the release.
    key(&mut state, track, 36, false, 0.5);
    key(&mut state, track, 38, true, 1.0);
    key(&mut state, track, 38, false, 2.0);
    // Heard at the end of the pass, stamped just after the turn.
    let late = state.expect(track, 40, Some(100), 0.25).unwrap();
    state.stamped(late, 0.1);
    let now = Instant::now();
    state.stop(3.99, now);
    let landing = state.finish(now, None).unwrap().unwrap();
    let spans = spans(&landing);
    assert_eq!(spans[0], (38, 0.0, 1.0));
    assert_eq!(spans[1], (36, 2.0, 1.0));
    assert!((spans[2].1 - 2.85).abs() < 1e-9, "{spans:?}");
}

#[test]
fn a_take_waits_for_its_last_stamps_but_not_for_ever() {
    let (mut state, track) = recording(0.0, None);
    key(&mut state, track, 60, true, 1.0);
    let release = state.expect(track, 60, None, 0.0).unwrap();
    let now = Instant::now();
    state.stop(3.0, now);
    assert!(state.finish(now, None).is_none());
    assert_eq!(state.expect(track, 61, Some(1), 0.0), None, "stopped");
    state.stamped(release, 2.0);
    let landing = state.finish(now, None).unwrap().unwrap();
    assert_eq!(spans(&landing), [(60, 0.0, 1.0)]);

    let (mut state, track) = recording(0.0, None);
    key(&mut state, track, 60, true, 1.0);
    state.expect(track, 60, None, 0.0).unwrap();
    state.stop(3.0, now);
    let landing = state.finish(now + PLACE_TIMEOUT, None).unwrap().unwrap();
    assert_eq!(spans(&landing), [(60, 0.0, 2.0)]);
}

#[test]
fn only_the_armed_track_records_and_silence_lands_nothing() {
    let mut state = MidiRecordingState::default();
    assert!(!state.begin(0.0, None), "nothing armed");
    let (mut state, _) = recording(0.0, None);
    assert_eq!(state.expect(TrackId::new(), 60, Some(1), 0.0), None);
    assert!(!state.begin(0.0, None), "one take at a time");
    let now = Instant::now();
    state.stop(4.0, now);
    assert_eq!(state.finish(now, None), Some(None));
}

#[test]
fn quantization_moves_starts_to_the_grid_and_keeps_lengths() {
    let (mut state, track) = recording(0.0, None);
    for (pitch, down, up) in [(60, 0.95, 1.2), (64, 2.1, 2.9), (67, 2.30, 2.4)] {
        key(&mut state, track, pitch, true, down);
        key(&mut state, track, pitch, false, up);
    }
    let now = Instant::now();
    state.stop(4.0, now);
    let landing = state
        .finish(now, Some(RecordGrid::Quarter))
        .unwrap()
        .unwrap();
    assert_eq!(landing.position_beats, 1.0);
    let spans = spans(&landing);
    for (got, want) in spans
        .iter()
        .zip([(60, 0.0, 0.25), (64, 1.0, 0.8), (67, 1.0, 0.1)])
    {
        assert_eq!(got.0, want.0);
        assert!((got.1 - want.1).abs() < 1e-9, "{spans:?}");
        assert!((got.2 - want.2).abs() < 1e-9, "{spans:?}");
    }
}

#[test]
fn quantized_notes_of_a_pitch_never_overlap_and_the_loop_s_end_wraps() {
    let (mut state, track) = recording(0.0, Some((0.0, 4.0)));
    // Two strikes that fall on one step, a long note under a later one, and
    // one played just before the loop turns.
    for (pitch, down, up) in [
        (36, 0.9, 1.0),
        (36, 1.1, 1.8),
        (38, 2.0, 3.8),
        (38, 3.05, 3.2),
        (40, 3.9, 3.99),
    ] {
        key(&mut state, track, pitch, true, down);
        key(&mut state, track, pitch, false, up);
    }
    let now = Instant::now();
    state.stop(3.99, now);
    let landing = state
        .finish(now, Some(RecordGrid::Quarter))
        .unwrap()
        .unwrap();
    let spans = spans(&landing);
    assert_eq!(spans.len(), 4, "{spans:?}");
    assert_eq!(spans[0].0, 40, "wrapped to the loop's start: {spans:?}");
    assert!((spans[1].2 - 0.7).abs() < 1e-9, "{spans:?}");
    // The long note stops where the next of its pitch begins.
    assert_eq!((spans[2].0, spans[2].1, spans[2].2), (38, 2.0, 1.0));
}

#[test]
fn every_grid_steps_a_whole_number_of_times_in_a_beat() {
    for grid in RecordGrid::ALL {
        let per_beat = 1.0 / grid.beats();
        assert!((per_beat - per_beat.round()).abs() < 1e-9, "{grid}");
    }
}
