#![allow(clippy::unwrap_used)] // integration test: a failed unwrap is the test failing
//! The binary, run as a producer's script would run it.

use std::process::Command;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_foniq-cli"))
}

#[test]
fn a_midi_file_edited_and_saved_comes_back_as_a_project() {
    let dir = tempfile::tempdir().unwrap();
    // A format 0 file with one note.
    let midi = dir.path().join("a.mid");
    let mut bytes = b"MThd".to_vec();
    bytes.extend([0, 0, 0, 6, 0, 0, 0, 1, 1, 0xe0]);
    let track = [0, 0x90, 60, 100, 0x83, 0x60, 0x80, 60, 0, 0, 0xff, 0x2f, 0];
    bytes.extend(b"MTrk");
    bytes.extend((track.len() as u32).to_be_bytes());
    bytes.extend(track);
    std::fs::write(&midi, bytes).unwrap();
    let saved = dir.path().join("a.foniq");

    let output = cli()
        .arg(&midi)
        .args(["--command", r#"{"command":"set_bpm","bpm":97}"#])
        .args(["--command", r#"{"command":"add_track","name":"Pad"}"#])
        .args(["--command", r#"{"command":"undo"}"#])
        .args(["--save"])
        .arg(&saved)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let lines: Vec<_> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(lines.len(), 4, "three commands and the save");
    assert!(lines[0].contains(r#""bpm":97.0"#), "{}", lines[0]);

    let info = cli().arg(&saved).arg("--info").output().unwrap();
    let info: serde_json::Value = serde_json::from_slice(&info.stdout).unwrap();
    assert_eq!(info["bpm"], 97.0);
    assert_eq!(info["tracks"].as_array().unwrap().len(), 1);
}

#[test]
fn a_melody_written_by_commands_is_rendered_to_a_wav() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("new.json");
    std::fs::write(
        &project,
        r#"{"name":"x","bpm":120,"sample_rate":48000,"tracks":[],"clips":[]}"#,
    )
    .unwrap();
    let wav = dir.path().join("out.wav");
    let render = serde_json::json!({"command": "render", "path": wav}).to_string();
    let output = cli()
        .arg(&project)
        .args(["-c", r#"{"command":"add_midi_track","name":"Lead"}"#])
        .args(["-c", r#"{"command":"add_note_clip","index":0,"name":"A","position_beats":0,"duration_beats":8}"#])
        .args(["-c", r#"{"command":"generate_notes","clip":0,"kind":"melody","seed":5}"#])
        .args(["-c", &render])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(std::fs::metadata(&wav).unwrap().len() > 100_000);
}

#[test]
fn a_refused_command_exits_1_and_a_bad_line_exits_2() {
    let dir = tempfile::tempdir().unwrap();
    let json = dir.path().join("p.json");
    std::fs::write(
        &json,
        r#"{"name":"x","bpm":120,"sample_rate":48000,"tracks":[],"clips":[]}"#,
    )
    .unwrap();
    let refused = cli()
        .arg(&json)
        .args(["-c", r#"{"command":"remove_track","index":0}"#])
        .output()
        .unwrap();
    assert_eq!(refused.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&refused.stdout).contains("error"));
    assert_eq!(cli().output().unwrap().status.code(), Some(2));
    assert_eq!(
        cli()
            .arg(dir.path().join("none.foniq"))
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        cli()
            .arg(&json)
            .arg("--bogus")
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
}

#[test]
fn a_dry_play_runs_the_transport_and_reports_the_playhead() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("p.json");
    std::fs::write(
        &project,
        r#"{"name":"x","bpm":120,"sample_rate":48000,"tracks":[],"clips":[]}"#,
    )
    .unwrap();
    let output = cli()
        .arg(&project)
        .args(["--play", "2", "--from", "4", "--dry"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let state: serde_json::Value =
        serde_json::from_slice(output.stdout.split(|b| *b == b'\n').next().unwrap()).unwrap();
    assert_eq!(state["playing"], true);
    // From beat 4, two seconds at 120 bpm: beat 8.
    assert!(
        (state["position_beats"].as_f64().unwrap() - 8.0).abs() < 0.2,
        "{state}"
    );
    assert_eq!(
        cli()
            .arg(&project)
            .args(["--play", "x"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        cli()
            .arg(&project)
            .args(["--loop", "1"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
}

#[test]
fn commands_sent_while_playing_are_applied_as_they_come() {
    use std::io::Write;
    use std::process::Stdio;
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("p.json");
    std::fs::write(
        &project,
        r#"{"name":"x","bpm":120,"sample_rate":48000,"tracks":[],"clips":[]}"#,
    )
    .unwrap();
    let mut child = cli()
        .arg(&project)
        .args(["--play", "3", "--dry", "--live"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        for line in [
            r#"{"command":"add_midi_track","name":"Lead"}"#,
            r#"{"command":"set_bpm","bpm":240}"#,
            r#"{"command":"seek","beats":0}"#,
            r#"{"command":"remove_track","index":7}"#,
        ] {
            writeln!(stdin, "{line}").unwrap();
        }
    }
    let output = child.wait_with_output().unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains(r#""tracks":1"#), "{text}");
    assert!(text.contains(r#""bpm":240.0"#), "{text}");
    assert!(text.contains("there is no track 7"), "{text}");
    let last: serde_json::Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
    assert!(last["position_beats"].as_f64().unwrap() > 1.0, "{last}");
    // A command refused while playing is reported but does not end the run.
    assert!(output.status.success() || output.status.code() == Some(1));
}
