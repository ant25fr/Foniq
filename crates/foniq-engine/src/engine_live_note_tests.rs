//! Notes sent straight from the MIDI driver are played at the next block.

use super::*;
use crate::live_midi::LiveNote;

fn notes_heard(events: &mut Consumer<EngineEvent>) -> usize {
    std::iter::from_fn(|| events.pop().ok())
        .filter(|event| matches!(event, EngineEvent::SourceNoteInput(_)))
        .count()
}

#[test]
fn a_live_note_is_played_at_the_next_block_without_a_command() {
    let (mut engine, _commands, mut events) = AudioEngine::new();
    let mut live = engine.take_live_note_sender().expect("the sender");
    assert!(engine.take_live_note_sender().is_none());
    let track = TrackId::new();
    engine.tracks.push(Box::new(EngineTrack::new(track)));
    engine.process(&mut [0.0; 8], 1);
    while events.pop().is_ok() {}

    live.push(LiveNote::on(track, 60, 100)).unwrap();
    live.push(LiveNote::off(track, 60)).unwrap();
    assert_eq!(
        crate::retirement::tests::allocations(|| engine.process(&mut [0.0; 1], 1)),
        (0, 0),
        "the audio thread allocates nothing for a live note"
    );
    assert_eq!(notes_heard(&mut events), 2, "the key down and the key up");
}

#[test]
fn a_live_note_for_a_track_that_is_gone_does_no_harm() {
    let (mut engine, _commands, mut events) = AudioEngine::new();
    let mut live = engine.take_live_note_sender().unwrap();
    engine.process(&mut [0.0; 8], 1);
    while events.pop().is_ok() {}
    live.push(LiveNote::on(TrackId::new(), 200, 0)).unwrap();
    engine.process(&mut [0.0; 8], 1);
    let _ = notes_heard(&mut events);
}

#[test]
fn a_velocity_of_zero_is_never_a_key_down() {
    assert_eq!(LiveNote::on(TrackId::new(), 60, 0).velocity, 1);
    assert_eq!(LiveNote::off(TrackId::new(), 60).velocity, 0);
}
