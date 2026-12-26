use crate::{LiveReply, LiveSession, ProjectSession, TransportCommand};

const RATE: u32 = 48_000;

fn loudest(audio: &[f32]) -> f32 {
    audio
        .iter()
        .fold(0.0, |peak, sample| peak.max(sample.abs()))
}

fn json(live: &mut LiveSession, text: &str) {
    live.apply_json(text)
        .unwrap_or_else(|error| panic!("{text}: {error}"));
}

/// A live session playing a one-track project with a melody.
fn playing() -> LiveSession {
    let mut live = LiveSession::new(ProjectSession::default());
    for text in [
        r#"{"command":"add_midi_track","name":"Lead"}"#,
        r#"{"command":"add_note_clip","index":0,"name":"A","position_beats":0,"duration_beats":64}"#,
        r#"{"command":"generate_notes","clip":0,"kind":"melody","seed":3}"#,
    ] {
        json(&mut live, text);
    }
    live.start_transport(RATE).unwrap();
    live.apply_transport(TransportCommand::Play).unwrap();
    live
}

fn heard(live: &mut LiveSession, seconds: f64) -> f32 {
    let audio = live
        .transport()
        .unwrap()
        .pump((seconds * f64::from(RATE)) as usize)
        .unwrap();
    loudest(&audio)
}

#[test]
fn a_fader_mute_and_pan_are_heard_at_once_with_no_new_engine() {
    let mut live = playing();
    assert!(heard(&mut live, 1.0) > 0.001);
    let before = live.transport().unwrap().state().position_seconds;
    json(
        &mut live,
        r#"{"command":"set_track_mute","index":0,"mute":true}"#,
    );
    heard(&mut live, 0.2); // the mute's own fade-out
    assert!(heard(&mut live, 1.0) < 0.0005, "a muted track was heard");
    json(
        &mut live,
        r#"{"command":"set_track_mute","index":0,"mute":false}"#,
    );
    assert!(
        heard(&mut live, 1.0) > 0.001,
        "an unmuted track was not heard"
    );
    json(
        &mut live,
        r#"{"command":"set_track_gain","index":0,"gain":0}"#,
    );
    heard(&mut live, 0.2);
    assert!(heard(&mut live, 0.5) < 0.0005);
    // The playhead never jumped back: no new engine.
    assert!(live.transport().unwrap().state().position_seconds > before + 2.5);
}

#[test]
fn a_structural_edit_is_heard_and_the_playhead_stays() {
    let mut live = LiveSession::new(ProjectSession::default());
    live.start_transport(RATE).unwrap();
    live.apply_transport(TransportCommand::Play).unwrap();
    assert_eq!(heard(&mut live, 0.5), 0.0, "an empty project is silent");
    let at = live.transport().unwrap().state().position_seconds;

    for text in [
        r#"{"command":"add_midi_track","name":"Lead"}"#,
        r#"{"command":"add_note_clip","index":0,"name":"A","position_beats":0,"duration_beats":64}"#,
        r#"{"command":"generate_notes","clip":0,"kind":"bass","seed":1}"#,
    ] {
        json(&mut live, text);
    }
    assert!(heard(&mut live, 2.0) > 0.001, "the new track was not heard");
    let state = live.transport().unwrap().state();
    assert!(state.playing);
    assert!(state.position_seconds >= at + 2.0, "{state:?} from {at}");
}

#[test]
fn undo_takes_the_edit_out_of_what_is_heard() {
    let mut live = playing();
    assert!(heard(&mut live, 1.0) > 0.001);
    json(&mut live, r#"{"command":"clear_notes","clip":0}"#);
    heard(&mut live, 1.5); // notes already sounding ring out
    assert!(
        heard(&mut live, 1.0) < 0.0005,
        "a cleared clip still sounds"
    );
    json(&mut live, r#"{"command":"undo"}"#);
    assert!(heard(&mut live, 2.0) > 0.001, "the undo was not heard");
}

#[test]
fn the_tempo_is_heard_and_the_beats_follow_it() {
    let mut live = playing();
    heard(&mut live, 1.0);
    let before = live.transport().unwrap().state().position_beats; // 2 beats at 120
    json(&mut live, r#"{"command":"set_bpm","bpm":240}"#);
    heard(&mut live, 1.0);
    let after = live.transport().unwrap().state().position_beats;
    assert!((after - before - 4.0).abs() < 0.3, "{before} -> {after}");
}

#[test]
fn a_rebuild_keeps_the_loop_the_metronome_and_a_stop() {
    let mut live = playing();
    live.apply_transport(TransportCommand::SetLoop {
        start: 0.0,
        end: 2.0,
    })
    .unwrap();
    live.apply_transport(TransportCommand::Metronome { on: true })
        .unwrap();
    heard(&mut live, 0.3);
    json(&mut live, r#"{"command":"add_midi_track","name":"Second"}"#);
    let state = live.transport().unwrap().state();
    assert!(
        state.looping && state.metronome && state.playing,
        "{state:?}"
    );
    for _ in 0..6 {
        heard(&mut live, 0.5);
        assert!(live.transport().unwrap().state().position_beats <= 2.1);
    }
    live.apply_transport(TransportCommand::Stop).unwrap();
    heard(&mut live, 0.5);
    let held = live.transport().unwrap().state().position_seconds;
    json(&mut live, r#"{"command":"add_midi_track","name":"Third"}"#);
    heard(&mut live, 0.5);
    let state = live.transport().unwrap().state();
    assert!(
        !state.playing && (state.position_seconds - held).abs() < 0.02,
        "{state:?}"
    );
}

#[test]
fn a_refused_edit_changes_nothing_and_both_kinds_of_command_go_through_json() {
    let mut live = playing();
    heard(&mut live, 0.3);
    let at = live.transport().unwrap().state().position_seconds;
    assert!(live
        .apply_json(r#"{"command":"remove_track","index":9}"#)
        .is_err());
    assert!(live.apply_json(r#"{"command":"seek","beats":-4}"#).is_err());
    assert!(live.apply_json("garbage").is_err());
    heard(&mut live, 0.1);
    assert!(live.transport().unwrap().state().position_seconds > at);
    assert!(
        matches!(live.apply_json(r#"{"command":"stop"}"#), Ok(LiveReply::Transport(state)) if !state.playing)
    );
    assert!(matches!(
        live.apply_json(r#"{"command":"set_bpm","bpm":100}"#),
        Ok(LiveReply::Project(_))
    ));
    // Without a transport the project is still edited.
    let mut silent = LiveSession::new(ProjectSession::default());
    assert!(
        matches!(silent.apply_json(r#"{"command":"add_track","name":"x"}"#), Ok(LiveReply::Project(r)) if r.tracks == 1)
    );
    assert!(silent.apply_json(r#"{"command":"play"}"#).is_err());
}
