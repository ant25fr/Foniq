#![allow(clippy::unwrap_used)] // integration test: a failed unwrap is the test failing
//! Commands damaged by bytes must come back as errors or as edits that keep
//! the project sound, never as a panic. The file commands are left out of the
//! corpus: a damaged path must not write anywhere.

#[path = "../../foniq-project-file/tests/fuzz_support/mod.rs"]
mod fuzz_support;
use foniq_session::ProjectSession;
use fuzz_support::{damage_bytes, guard, report, rng_for, seed_count, seed_range};

const CORPUS: &[&str] = &[
    r#"{"command":"set_bpm","bpm":128}"#,
    r#"{"command":"add_midi_track","name":"Lead"}"#,
    r#"{"command":"add_track","name":"Audio"}"#,
    r#"{"command":"remove_track","index":0}"#,
    r#"{"command":"move_track","from":0,"to":1}"#,
    r#"{"command":"set_track_gain","index":0,"gain":1.5}"#,
    r#"{"command":"set_track_pan","index":0,"pan":0.25}"#,
    r#"{"command":"set_track_instrument","index":0,"instrument":"FmSynth"}"#,
    r#"{"command":"add_effect","index":0,"effect":"Reverb"}"#,
    r#"{"command":"set_effect_param","index":0,"effect_index":0,"param":1,"value":0.4}"#,
    r#"{"command":"remove_effect","index":0,"effect_index":0}"#,
    r#"{"command":"add_note_clip","index":0,"name":"A","position_beats":0,"duration_beats":8}"#,
    r#"{"command":"add_note","clip":0,"pitch":60,"velocity":100,"start_beat":1,"duration_beats":1}"#,
    r#"{"command":"remove_note","clip":0,"note":0}"#,
    r#"{"command":"generate_notes","clip":0,"kind":"bass","seed":9}"#,
    r#"{"command":"undo"}"#,
    r#"{"command":"redo"}"#,
];

#[test]
fn damaged_commands_are_errors_or_sound_edits() {
    let seeds = seed_count() * 4;
    let failures: Vec<_> = seed_range(seeds)
        .filter_map(|seed| {
            let mut rng = rng_for(seed);
            guard(seed, "commands", || {
                let mut session = ProjectSession::default();
                for step in 0..24usize {
                    let base = CORPUS[(seed as usize + step * 7) % CORPUS.len()];
                    let text = if step % 3 == 0 {
                        base.to_string()
                    } else {
                        String::from_utf8_lossy(&damage_bytes(base.as_bytes(), &mut rng))
                            .into_owned()
                    };
                    let _ = session.apply_json(&text);
                    let project = &session.project;
                    assert!(project.bpm.is_finite() && (20.0..=999.0).contains(&project.bpm));
                    assert!(project
                        .tracks
                        .iter()
                        .all(|t| t.gain.is_finite() && t.pan.is_finite()));
                    assert!(project
                        .arrange
                        .note_clips
                        .iter()
                        .flat_map(|c| &c.notes)
                        .all(|n| n.start_beat.is_finite()
                            && n.duration_beats.is_finite()
                            && n.pitch < 128));
                }
            })
            .err()
        })
        .collect();
    report(failures, seeds);
}

const TRANSPORT_CORPUS: &[&str] = &[
    r#"{"command":"play"}"#,
    r#"{"command":"stop"}"#,
    r#"{"command":"seek","beats":12.5}"#,
    r#"{"command":"set_loop","start":0,"end":4}"#,
    r#"{"command":"clear_loop"}"#,
    r#"{"command":"metronome","on":true}"#,
];

#[test]
fn damaged_transport_commands_are_errors_or_sound_state() {
    let seeds = seed_count();
    let failures: Vec<_> = seed_range(seeds)
        .filter_map(|seed| {
            let mut rng = rng_for(seed);
            guard(seed, "transport", || {
                let mut transport =
                    foniq_session::Transport::new(&foniq_project::Project::default(), None, 48_000)
                        .unwrap();
                for step in 0..16usize {
                    let base =
                        TRANSPORT_CORPUS[(seed as usize + step * 5) % TRANSPORT_CORPUS.len()];
                    let text = String::from_utf8_lossy(&damage_bytes(base.as_bytes(), &mut rng))
                        .into_owned();
                    let _ = transport.apply_json(&text);
                    let audio = transport.pump(512).unwrap();
                    assert!(audio.iter().all(|s| s.is_finite()));
                    let state = transport.state();
                    assert!(state.position_beats.is_finite() && state.position_beats >= 0.0);
                }
            })
            .err()
        })
        .collect();
    report(failures, seeds);
}

#[test]
fn damaged_edits_while_playing_never_stop_the_engine() {
    let seeds = seed_count();
    let failures: Vec<_> = seed_range(seeds)
        .filter_map(|seed| {
            let mut rng = rng_for(seed);
            guard(seed, "live", || {
                let mut live = foniq_session::LiveSession::default();
                live.start_transport(48_000).unwrap();
                live.apply_json(r#"{"command":"play"}"#).unwrap();
                for step in 0..12usize {
                    let pool = if step % 2 == 0 {
                        CORPUS
                    } else {
                        TRANSPORT_CORPUS
                    };
                    let base = pool[(seed as usize + step * 3) % pool.len()];
                    let text = if step % 4 == 0 {
                        base.to_string()
                    } else {
                        String::from_utf8_lossy(&damage_bytes(base.as_bytes(), &mut rng))
                            .into_owned()
                    };
                    let _ = live.apply_json(&text);
                    let audio = live.transport().unwrap().pump(512).unwrap();
                    assert!(audio.iter().all(|s| s.is_finite()));
                }
            })
            .err()
        })
        .collect();
    report(failures, seeds);
}
