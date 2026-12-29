use crate::{ProjectSession, Transport, TransportCommand, TransportError};

const RATE: u32 = 48_000;

fn project_with_melody() -> foniq_project::Project {
    let mut s = ProjectSession::default();
    for json in [
        r#"{"command":"add_midi_track","name":"Lead"}"#,
        r#"{"command":"add_note_clip","index":0,"name":"A","position_beats":0,"duration_beats":16}"#,
        r#"{"command":"generate_notes","clip":0,"kind":"melody","seed":3}"#,
    ] {
        s.apply_json(json).unwrap();
    }
    s.project
}

fn loudest(audio: &[f32]) -> f32 {
    audio
        .iter()
        .fold(0.0, |peak, sample| peak.max(sample.abs()))
}

#[test]
fn a_stopped_transport_is_silent_and_a_playing_one_sounds_and_moves() {
    let mut transport = Transport::new(&project_with_melody(), None, RATE).unwrap();
    assert_eq!(loudest(&transport.pump(RATE as usize / 2).unwrap()), 0.0);
    assert!(!transport.state().playing);
    assert_eq!(transport.state().position_seconds, 0.0);

    transport.apply(TransportCommand::Play).unwrap();
    let audio = transport.pump(RATE as usize * 2).unwrap();
    assert!(loudest(&audio) > 0.001, "the melody was not heard");
    assert!(audio.iter().all(|sample| sample.is_finite()));
    let state = transport.state();
    assert!(state.playing);
    assert!((state.position_seconds - 2.0).abs() < 0.05, "{state:?}");
    // 120 bpm: two seconds are four beats.
    assert!((state.position_beats - 4.0).abs() < 0.1, "{state:?}");

    transport.apply(TransportCommand::Stop).unwrap();
    transport.pump(RATE as usize).unwrap();
    let held = transport.state().position_seconds;
    transport.pump(RATE as usize).unwrap();
    assert_eq!(
        transport.state().position_seconds,
        held,
        "a stopped playhead stays"
    );
    assert!((2.0..3.2).contains(&held), "{held}");
}

#[test]
fn seek_moves_the_playhead_playing_or_not() {
    let mut transport = Transport::new(&project_with_melody(), None, RATE).unwrap();
    let state = transport
        .apply(TransportCommand::Seek { beats: 8.0 })
        .unwrap();
    assert!((state.position_beats - 8.0).abs() < 0.01);
    transport.pump(1024).unwrap();
    assert!((transport.state().position_beats - 8.0).abs() < 0.05);
    transport.apply(TransportCommand::Play).unwrap();
    transport.pump(RATE as usize).unwrap();
    // One second later, two beats on.
    assert!(
        (transport.state().position_beats - 10.0).abs() < 0.15,
        "{:?}",
        transport.state()
    );
}

#[test]
fn a_loop_keeps_the_playhead_inside_it() {
    let mut transport = Transport::new(&project_with_melody(), None, RATE).unwrap();
    transport
        .apply(TransportCommand::SetLoop {
            start: 0.0,
            end: 2.0,
        })
        .unwrap();
    assert!(transport.state().looping);
    transport.apply(TransportCommand::Play).unwrap();
    for _ in 0..8 {
        transport.pump(RATE as usize / 2).unwrap();
        let beats = transport.state().position_beats;
        assert!(beats <= 2.1, "left the loop: {beats}");
    }
    transport.apply(TransportCommand::ClearLoop).unwrap();
    transport.pump(RATE as usize * 2).unwrap();
    assert!(transport.state().position_beats > 2.5);
}

#[test]
fn a_project_with_nothing_in_it_still_has_a_transport() {
    let mut transport = Transport::new(&foniq_project::Project::default(), None, RATE).unwrap();
    transport.apply(TransportCommand::Play).unwrap();
    assert_eq!(loudest(&transport.pump(RATE as usize / 4).unwrap()), 0.0);
    assert!(transport.state().position_seconds > 0.1);
}

#[test]
fn the_metronome_clicks_on_a_playing_transport() {
    let mut transport = Transport::new(&foniq_project::Project::default(), None, RATE).unwrap();
    transport
        .apply(TransportCommand::Metronome { on: true })
        .unwrap();
    transport.apply(TransportCommand::Play).unwrap();
    assert!(loudest(&transport.pump(RATE as usize).unwrap()) > 0.001);
}

#[test]
fn wrong_commands_are_errors_never_panics() {
    let mut transport = Transport::new(&project_with_melody(), None, RATE).unwrap();
    for json in [
        "",
        "{",
        r#"{"command":"rewind"}"#,
        r#"{"command":"seek"}"#,
        r#"{"command":"seek","beats":-1}"#,
        r#"{"command":"seek","beats":1e300}"#,
        r#"{"command":"set_loop","start":4,"end":2}"#,
        r#"{"command":"set_loop","start":0,"end":0}"#,
    ] {
        assert!(transport.apply_json(json).is_err(), "{json}");
    }
    assert_eq!(
        transport.pump(usize::MAX / 4),
        Err(TransportError::OutOfRange("the length to pump"))
    );
    assert!(Transport::new(&project_with_melody(), None, 100).is_err());
    assert!(
        transport
            .apply_json(r#"{"command":"play"}"#)
            .unwrap()
            .playing
    );
}

#[test]
fn a_flood_of_commands_is_busy_not_a_block() {
    let mut transport = Transport::new(&project_with_melody(), None, RATE).unwrap();
    let mut busy = false;
    for _ in 0..100_000 {
        if transport.apply(TransportCommand::Play) == Err(TransportError::Busy) {
            busy = true;
            break;
        }
    }
    assert!(busy, "the ring has a bound");
    transport.pump(1024).unwrap();
    assert!(
        transport.apply(TransportCommand::Stop).is_ok(),
        "the engine took the commands in"
    );
}

#[test]
fn a_tempo_change_leaves_the_stopped_playhead_and_the_loop_on_their_beats() {
    let mut transport = Transport::new(&project_with_melody(), None, RATE).unwrap();
    transport
        .apply(TransportCommand::SetLoop {
            start: 4.0,
            end: 8.0,
        })
        .unwrap();
    transport
        .apply(TransportCommand::Seek { beats: 6.0 })
        .unwrap();
    transport.pump(1024).unwrap();
    transport.set_tempo(60.0).unwrap();
    transport.pump(1024).unwrap();
    let state = transport.state();
    assert!((state.position_beats - 6.0).abs() < 0.01, "{state:?}");
    transport.apply(TransportCommand::Play).unwrap();
    // Four seconds at 60 bpm: past the old loop end, still inside it.
    for _ in 0..8 {
        transport.pump(RATE as usize / 2).unwrap();
        let beats = transport.state().position_beats;
        assert!((3.9..8.1).contains(&beats), "left the loop: {beats}");
    }
}

#[test]
fn a_rebuild_at_another_tempo_keeps_the_playhead_on_its_beat() {
    let mut project = project_with_melody();
    let mut transport = Transport::new(&project, None, RATE).unwrap();
    transport
        .apply(TransportCommand::Seek { beats: 6.0 })
        .unwrap();
    transport.pump(1024).unwrap();
    project.bpm = 60.0;
    transport.rebuild(&project, None).unwrap();
    transport.pump(1024).unwrap();
    let state = transport.state();
    assert!((state.position_beats - 6.0).abs() < 0.01, "{state:?}");
}
