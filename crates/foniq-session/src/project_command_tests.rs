use crate::{CommandError, ProjectCommand, ProjectSession};
use foniq_project::Project;

fn session() -> ProjectSession {
    ProjectSession::new(Project::default())
}

#[test]
fn commands_edit_the_project_and_undo_takes_each_back() {
    let mut s = session();
    s.apply_json(r#"{"command":"set_bpm","bpm":128}"#).unwrap();
    s.apply_json(r#"{"command":"add_track","name":"Bass"}"#)
        .unwrap();
    s.apply_json(r#"{"command":"set_track_mute","index":0,"mute":true}"#)
        .unwrap();
    assert_eq!(s.project.bpm, 128.0);
    assert!(s.project.tracks[0].mute);
    assert!(s.is_dirty());
    s.apply(ProjectCommand::Undo).unwrap();
    assert!(!s.project.tracks[0].mute);
    s.apply(ProjectCommand::Undo).unwrap();
    assert!(s.project.tracks.is_empty());
    let reply = s.apply(ProjectCommand::Redo).unwrap();
    assert_eq!(reply.tracks, 1);
    assert!(reply.can_redo);
}

#[test]
fn a_refused_command_leaves_the_project_and_the_history_alone() {
    let mut s = session();
    let before = s.project.bpm;
    for json in [
        r#"{"command":"set_bpm","bpm":1e300}"#,
        r#"{"command":"set_bpm","bpm":5}"#,
        r#"{"command":"remove_track","index":3}"#,
        r#"{"command":"set_track_gain","index":0,"gain":1}"#,
    ] {
        assert!(s.apply_json(json).is_err(), "{json}");
    }
    s.apply_json(r#"{"command":"add_track","name":"A"}"#)
        .unwrap();
    for json in [
        r#"{"command":"set_track_gain","index":0,"gain":9}"#,
        r#"{"command":"set_track_pan","index":0,"pan":-1}"#,
        r#"{"command":"set_track_pan","index":0,"pan":1e40}"#,
    ] {
        assert!(
            matches!(s.apply_json(json), Err(CommandError::OutOfRange(_))),
            "{json}"
        );
    }
    assert_eq!(s.project.bpm, before);
    assert_eq!(s.project.tracks[0].pan, 0.5);
    assert_eq!(s.apply(ProjectCommand::Undo).unwrap().tracks, 0);
    assert_eq!(
        s.apply(ProjectCommand::Undo),
        Err(CommandError::NothingToDo)
    );
}

#[test]
fn text_that_is_not_a_command_is_an_error_never_a_panic() {
    let mut s = session();
    for text in [
        "",
        "{",
        "[]",
        r#"{"command":"explode"}"#,
        r#"{"command":"set_bpm"}"#,
        r#"{"command":"remove_track","index":-1}"#,
        "\u{0}",
    ] {
        assert!(
            matches!(s.apply_json(text), Err(CommandError::NotACommand(_))),
            "{text}"
        );
    }
}

#[test]
fn the_number_of_tracks_is_bounded() {
    let mut s = session();
    for _ in 0..crate::project_command::MAX_TRACKS {
        s.apply(ProjectCommand::AddTrack { name: "t".into() })
            .unwrap();
    }
    assert_eq!(
        s.apply(ProjectCommand::AddTrack { name: "t".into() }),
        Err(CommandError::TooMany("tracks"))
    );
}

fn run(s: &mut ProjectSession, json: &str) -> crate::Reply {
    s.apply_json(json)
        .unwrap_or_else(|error| panic!("{json}: {error}"))
}

#[test]
fn tracks_effects_and_notes_are_edited_by_command_and_undone_one_step_each() {
    let mut s = session();
    run(&mut s, r#"{"command":"add_midi_track","name":"Lead"}"#);
    run(&mut s, r#"{"command":"add_midi_track","name":"Bass"}"#);
    run(&mut s, r#"{"command":"move_track","from":1,"to":0}"#);
    assert_eq!(s.project.tracks[0].name, "Bass");
    run(
        &mut s,
        r#"{"command":"set_track_instrument","index":0,"instrument":"FmSynth"}"#,
    );
    assert_eq!(
        s.project.tracks[0].instrument,
        Some(foniq_core::midi::InstrumentKind::FmSynth)
    );
    run(
        &mut s,
        r#"{"command":"add_effect","index":1,"effect":"Reverb"}"#,
    );
    assert_eq!(s.project.tracks[1].effects.len(), 1);
    assert!(!s.project.tracks[1].effects[0].params.is_empty());
    run(
        &mut s,
        r#"{"command":"set_effect_bypass","index":1,"effect_index":0,"bypass":true}"#,
    );
    assert!(s.project.tracks[1].effects[0].bypass);
    run(
        &mut s,
        r#"{"command":"add_note_clip","index":1,"name":"A","position_beats":0,"duration_beats":4}"#,
    );
    run(
        &mut s,
        r#"{"command":"add_note","clip":0,"pitch":64,"velocity":100,"start_beat":2,"duration_beats":1}"#,
    );
    run(
        &mut s,
        r#"{"command":"add_note","clip":0,"pitch":60,"velocity":100,"start_beat":0,"duration_beats":1}"#,
    );
    let notes = &s.project.arrange.note_clips[0].notes;
    assert_eq!(
        (notes[0].pitch, notes[1].pitch),
        (60, 64),
        "notes stay in time order"
    );
    run(&mut s, r#"{"command":"remove_note","clip":0,"note":0}"#);
    assert_eq!(s.project.arrange.note_clips[0].notes.len(), 1);
    run(
        &mut s,
        r#"{"command":"generate_notes","clip":0,"kind":"melody","seed":7}"#,
    );
    let generated = s.project.arrange.note_clips[0].notes.clone();
    assert!(generated.len() > 1);
    run(
        &mut s,
        r#"{"command":"generate_notes","clip":0,"kind":"melody","seed":7}"#,
    );
    assert_eq!(
        s.project.arrange.note_clips[0].notes, generated,
        "the same seed, the same notes"
    );
    run(&mut s, r#"{"command":"remove_track","index":1}"#);
    assert!(
        s.project.arrange.note_clips.is_empty(),
        "a removed track takes its clips"
    );
    // One undo each: back to the clip, then the notes before generation.
    s.apply(ProjectCommand::Undo).unwrap();
    assert_eq!(s.project.arrange.note_clips.len(), 1);
}

#[test]
fn every_index_and_number_is_checked() {
    let mut s = session();
    run(&mut s, r#"{"command":"add_midi_track","name":"A"}"#);
    run(
        &mut s,
        r#"{"command":"add_note_clip","index":0,"name":"A","position_beats":0,"duration_beats":4}"#,
    );
    for json in [
        r#"{"command":"move_track","from":0,"to":5}"#,
        r#"{"command":"remove_effect","index":0,"effect_index":0}"#,
        r#"{"command":"set_effect_param","index":0,"effect_index":0,"param":0,"value":1}"#,
        r#"{"command":"add_note_clip","index":9,"name":"x","position_beats":0,"duration_beats":4}"#,
        r#"{"command":"add_note_clip","index":0,"name":"x","position_beats":-1,"duration_beats":4}"#,
        r#"{"command":"add_note_clip","index":0,"name":"x","position_beats":0,"duration_beats":0}"#,
        r#"{"command":"add_note","clip":0,"pitch":128,"velocity":100,"start_beat":0,"duration_beats":1}"#,
        r#"{"command":"add_note","clip":0,"pitch":60,"velocity":0,"start_beat":0,"duration_beats":1}"#,
        r#"{"command":"add_note","clip":0,"pitch":60,"velocity":90,"start_beat":1e999,"duration_beats":1}"#,
        r#"{"command":"add_note","clip":3,"pitch":60,"velocity":90,"start_beat":0,"duration_beats":1}"#,
        r#"{"command":"remove_note","clip":0,"note":0}"#,
        r#"{"command":"generate_notes","clip":4,"kind":"bass","seed":1}"#,
        r#"{"command":"render","path":"x.txt"}"#,
        r#"{"command":"render","path":"x.wav","seconds":0}"#,
        r#"{"command":"render","path":"x.wav","seconds":1e9}"#,
        r#"{"command":"save"}"#,
    ] {
        assert!(s.apply_json(json).is_err(), "{json}");
    }
    run(
        &mut s,
        r#"{"command":"add_effect","index":0,"effect":"Gain"}"#,
    );
    let max = foniq_dsp::factory::param_descriptors(foniq_core::effect::EffectType::Gain)[0].max;
    let over = format!(
        r#"{{"command":"set_effect_param","index":0,"effect_index":0,"param":0,"value":{}}}"#,
        max * 10.0 + 10.0
    );
    assert!(matches!(
        s.apply_json(&over),
        Err(CommandError::OutOfRange(_))
    ));
    assert!(s
        .apply_json(
            r#"{"command":"set_effect_param","index":0,"effect_index":0,"param":99,"value":0}"#
        )
        .is_err());
}

#[test]
fn save_save_as_and_reopen_keep_the_edits_and_the_dirty_mark() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.foniq");
    let mut s = session();
    run(&mut s, r#"{"command":"set_name","name":"Saved"}"#);
    assert!(s.is_dirty());
    assert_eq!(s.apply(ProjectCommand::Save), Err(CommandError::NoFile));
    let reply = s
        .apply(ProjectCommand::SaveAs { path: file.clone() })
        .unwrap();
    assert!(!reply.dirty);
    assert_eq!(s.path(), Some(file.as_path()));
    run(&mut s, r#"{"command":"add_track","name":"T"}"#);
    s.apply(ProjectCommand::Save).unwrap();
    let reopened = ProjectSession::open(&file, 48_000).unwrap();
    assert_eq!(reopened.project.name, "Saved");
    assert_eq!(reopened.project.tracks.len(), 1);
    assert!(!reopened.is_dirty());
    assert!(!reopened.can_undo(), "the history starts with the file");
}

#[test]
fn a_project_from_another_program_is_new_and_unsaved() {
    let dir = tempfile::tempdir().unwrap();
    let midi = dir.path().join("a.mid");
    let mut bytes = b"MThd".to_vec();
    bytes.extend([0, 0, 0, 6, 0, 0, 0, 1, 1, 0xe0]);
    let track = [0, 0x90, 60, 100, 0x83, 0x60, 0x80, 60, 0, 0, 0xff, 0x2f, 0];
    bytes.extend(b"MTrk");
    bytes.extend((track.len() as u32).to_be_bytes());
    bytes.extend(track);
    std::fs::write(&midi, bytes).unwrap();
    let s = ProjectSession::open(&midi, 48_000).unwrap();
    assert!(s.is_dirty());
    assert!(s.path().is_none());
}

#[test]
fn the_player_renders_a_generated_melody_to_a_sound_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session();
    run(&mut s, r#"{"command":"add_midi_track","name":"Lead"}"#);
    run(
        &mut s,
        r#"{"command":"add_note_clip","index":0,"name":"A","position_beats":0,"duration_beats":8}"#,
    );
    run(
        &mut s,
        r#"{"command":"generate_notes","clip":0,"kind":"melody","seed":3}"#,
    );
    let wav = dir.path().join("out.wav");
    let reply = run(
        &mut s,
        &format!(
            r#"{{"command":"render","path":{}}}"#,
            serde_json::to_string(&wav).unwrap()
        ),
    );
    assert!(reply.detail.unwrap().starts_with("rendered"));
    let audio = foniq_audio_io::file_io::decode_audio_file(&wav).unwrap();
    assert!(audio.num_frames() > 48_000, "{}", audio.num_frames());
    assert!(
        audio
            .channels
            .iter()
            .flatten()
            .any(|sample| sample.abs() > 0.001),
        "silent"
    );
    assert!(s.is_dirty(), "a render leaves the dirty mark as it was");
    // A shorter render is shorter.
    let short = dir.path().join("short.wav");
    run(
        &mut s,
        &format!(
            r#"{{"command":"render","path":{},"seconds":1}}"#,
            serde_json::to_string(&short).unwrap()
        ),
    );
    let short = foniq_audio_io::file_io::decode_audio_file(&short).unwrap();
    assert!(
        short.num_frames() <= 48_000 + 1024,
        "{}",
        short.num_frames()
    );
}

#[test]
fn an_empty_project_has_nothing_to_render() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session();
    let out = dir.path().join("none.wav");
    assert!(matches!(
        s.apply(ProjectCommand::Render {
            path: out.clone(),
            seconds: None
        }),
        Err(CommandError::Render(_))
    ));
    assert!(!out.exists());
}

#[test]
fn an_instrument_control_is_set_from_the_defaults_and_undone() {
    use foniq_core::track::InstrumentStateInfo;
    let mut s = session();
    run(&mut s, r#"{"command":"add_midi_track","name":"Bass"}"#);
    assert!(s.project.tracks[0].native_instrument.is_none());
    // Wavetable Synth: Cutoff is control 15, Unison 4.
    run(
        &mut s,
        r#"{"command":"set_track_instrument","index":0,"instrument":"WavetableSynth"}"#,
    );
    run(
        &mut s,
        r#"{"command":"set_instrument_param","index":0,"param":15,"value":900}"#,
    );
    run(
        &mut s,
        r#"{"command":"set_instrument_param","index":0,"param":4,"value":5}"#,
    );
    let Some(InstrumentStateInfo::WavetableSynth { params }) =
        &s.project.tracks[0].native_instrument
    else {
        panic!("the instrument keeps its state");
    };
    let descriptors =
        foniq_instruments::descriptors_for(foniq_core::midi::InstrumentKind::WavetableSynth);
    assert_eq!(params.len(), descriptors.len(), "every control has a value");
    assert_eq!((params[15], params[4]), (900.0, 5.0));
    assert_eq!(
        params[0], descriptors[0].default,
        "the others start from their defaults"
    );
    s.apply(ProjectCommand::Undo).unwrap();
    let Some(InstrumentStateInfo::WavetableSynth { params }) =
        &s.project.tracks[0].native_instrument
    else {
        panic!("one undo leaves the first change");
    };
    assert_eq!((params[15], params[4]), (900.0, descriptors[4].default));
    // A new instrument starts from its own defaults again.
    run(
        &mut s,
        r#"{"command":"set_track_instrument","index":0,"instrument":"AnalogDrums"}"#,
    );
    assert!(s.project.tracks[0].native_instrument.is_none());
}

#[test]
fn an_instrument_control_that_makes_no_sense_is_refused() {
    let mut s = session();
    run(&mut s, r#"{"command":"add_track","name":"Audio"}"#);
    run(&mut s, r#"{"command":"add_midi_track","name":"Synth"}"#);
    run(&mut s, r#"{"command":"add_midi_track","name":"Rack"}"#);
    run(
        &mut s,
        r#"{"command":"set_track_instrument","index":2,"instrument":"DrumRack"}"#,
    );
    let before = s.project.clone();
    for json in [
        // No instrument on the track, a missing track.
        r#"{"command":"set_instrument_param","index":0,"param":0,"value":1}"#,
        r#"{"command":"set_instrument_param","index":9,"param":0,"value":1}"#,
        // A control that is not there, and values outside its range.
        r#"{"command":"set_instrument_param","index":1,"param":999,"value":1}"#,
        r#"{"command":"set_instrument_param","index":1,"param":5,"value":1e9}"#,
        r#"{"command":"set_instrument_param","index":1,"param":5,"value":-1}"#,
        // An instrument whose state is not a list of controls.
        r#"{"command":"set_instrument_param","index":2,"param":0,"value":1}"#,
    ] {
        assert!(s.apply_json(json).is_err(), "{json} should be refused");
    }
    s.apply_json(r#"{"command":"set_instrument_param","index":1,"param":5,"value":"x"}"#)
        .expect_err("a value that is not a number");
    assert_eq!(s.project.tracks.len(), before.tracks.len());
    assert!(s
        .project
        .tracks
        .iter()
        .all(|track| track.native_instrument.is_none()));
    assert!(!s.can_redo());
}

#[test]
fn master_effects_are_added_set_and_undone() {
    use foniq_core::id::TrackId;
    let mut s = session();
    assert!(s.project.master.is_none());
    run(&mut s, r#"{"command":"add_master_effect","effect":"Eq"}"#);
    run(
        &mut s,
        r#"{"command":"add_master_effect","effect":"Limiter"}"#,
    );
    let master = s.project.master.as_ref().expect("the master exists");
    assert_eq!(
        master.id,
        TrackId::MASTER,
        "the engine finds the master by this id"
    );
    assert_eq!(master.effects.len(), 2);
    run(
        &mut s,
        r#"{"command":"set_master_effect_param","effect_index":1,"param":1,"value":-3}"#,
    );
    assert_eq!(
        s.project.master.as_ref().unwrap().effects[1].params[1],
        -3.0
    );
    assert!(
        s.project.tracks.is_empty(),
        "the master is not a track of the list"
    );
    s.apply(ProjectCommand::Undo).unwrap();
    assert_eq!(
        s.project.master.as_ref().unwrap().effects[1].params[1],
        -1.0
    );
    s.apply(ProjectCommand::Undo).unwrap();
    s.apply(ProjectCommand::Undo).unwrap();
    assert!(s
        .project
        .master
        .as_ref()
        .is_none_or(|master| master.effects.is_empty()));
}

#[test]
fn a_master_effect_that_makes_no_sense_is_refused() {
    let mut s = session();
    // No master chain yet.
    let json = r#"{"command":"set_master_effect_param","effect_index":0,"param":0,"value":0}"#;
    assert!(s.apply_json(json).is_err(), "{json} should be refused");
    run(
        &mut s,
        r#"{"command":"add_master_effect","effect":"Limiter"}"#,
    );
    for json in [
        r#"{"command":"set_master_effect_param","effect_index":5,"param":0,"value":0}"#,
        r#"{"command":"set_master_effect_param","effect_index":0,"param":99,"value":0}"#,
        r#"{"command":"set_master_effect_param","effect_index":0,"param":1,"value":50}"#,
    ] {
        assert!(s.apply_json(json).is_err(), "{json} should be refused");
    }
    for _ in 0..foniq_session_effect_limit() {
        let _ = s.apply_json(r#"{"command":"add_master_effect","effect":"Gain"}"#);
    }
    assert_eq!(
        s.project.master.as_ref().unwrap().effects.len(),
        crate::project_command::MAX_EFFECTS_PER_TRACK,
        "a script in a loop cannot fill the memory"
    );
    assert!(matches!(
        s.apply_json(r#"{"command":"add_master_effect","effect":"Gain"}"#),
        Err(CommandError::TooMany(_))
    ));
}

fn foniq_session_effect_limit() -> usize {
    crate::project_command::MAX_EFFECTS_PER_TRACK + 3
}

#[test]
fn the_master_chain_is_heard_in_a_render_and_kept_in_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session();
    run(&mut s, r#"{"command":"add_midi_track","name":"Lead"}"#);
    run(
        &mut s,
        r#"{"command":"add_note_clip","index":0,"name":"A","position_beats":0,"duration_beats":8}"#,
    );
    run(
        &mut s,
        r#"{"command":"generate_notes","clip":0,"kind":"melody","seed":3}"#,
    );
    let peak = |s: &mut ProjectSession, name: &str| {
        let wav = dir.path().join(name);
        run(
            s,
            &format!(
                r#"{{"command":"render","path":{}}}"#,
                serde_json::to_string(&wav).unwrap()
            ),
        );
        let audio = foniq_audio_io::file_io::decode_audio_file(&wav).unwrap();
        audio
            .channels
            .iter()
            .flatten()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()))
    };
    let open = peak(&mut s, "open.wav");
    assert!(open > 0.01, "the melody is heard");
    // A master Gain at a tenth: the whole mix is a tenth as loud.
    run(&mut s, r#"{"command":"add_master_effect","effect":"Gain"}"#);
    run(
        &mut s,
        r#"{"command":"set_master_effect_param","effect_index":0,"param":0,"value":0.1}"#,
    );
    let quiet = peak(&mut s, "quiet.wav");
    assert!(
        quiet < open * 0.3,
        "the master chain was ignored: {quiet} against {open}"
    );
    // The chain survives a save and a reopening.
    let file = dir.path().join("song.foniq");
    run(
        &mut s,
        &format!(
            r#"{{"command":"save_as","path":{}}}"#,
            serde_json::to_string(&file).unwrap()
        ),
    );
    let mut reopened = ProjectSession::open(&file, 48_000).unwrap();
    let again = peak(&mut reopened, "again.wav");
    assert!(
        (again - quiet).abs() < quiet * 0.1 + 1e-4,
        "{again} against {quiet}"
    );
}

/// A short 16-bit mono wave file of a 440 Hz tone, for the sample commands.
fn tone_file(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let rate = 44_100u32;
    let samples: Vec<i16> = (0..rate / 4)
        .map(|n| ((n as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 12_000.0) as i16)
        .collect();
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + samples.len() as u32 * 2).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend([1, 0, 1, 0]);
    bytes.extend(rate.to_le_bytes());
    bytes.extend((rate * 2).to_le_bytes());
    bytes.extend([2, 0, 16, 0]);
    bytes.extend(b"data");
    bytes.extend((samples.len() as u32 * 2).to_le_bytes());
    for sample in samples {
        bytes.extend(sample.to_le_bytes());
    }
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn json_path(path: &std::path::Path) -> String {
    serde_json::to_string(path).unwrap()
}

#[test]
fn a_sampler_is_given_a_sample_and_its_controls_are_set() {
    use foniq_core::track::{InstrumentStateInfo, MediaSourceRef};
    let dir = tempfile::tempdir().unwrap();
    let tone = tone_file(dir.path(), "tone.wav");
    let mut s = session();
    run(&mut s, r#"{"command":"add_midi_track","name":"Bass"}"#);
    run(
        &mut s,
        &format!(
            r#"{{"command":"set_sampler_source","index":0,"path":{},"root_note":29}}"#,
            json_path(&tone)
        ),
    );
    assert_eq!(
        s.project.tracks[0].instrument,
        Some(foniq_core::midi::InstrumentKind::Sampler)
    );
    let Some(InstrumentStateInfo::Sampler {
        params,
        source,
        zones,
        ..
    }) = &s.project.tracks[0].native_instrument
    else {
        panic!("the track holds a Sampler");
    };
    assert_eq!(
        params[foniq_instruments::sampler_params::param::ROOT_NOTE],
        29.0
    );
    assert_eq!(
        source,
        &Some(MediaSourceRef::LocalFile { path: tone.clone() })
    );
    assert!(zones.is_empty());
    // The Sampler's own controls are set like any instrument's.
    run(
        &mut s,
        r#"{"command":"set_instrument_param","index":0,"param":4,"value":0.5}"#,
    );
    let Some(InstrumentStateInfo::Sampler { params, source, .. }) =
        &s.project.tracks[0].native_instrument
    else {
        panic!("still a Sampler");
    };
    assert_eq!(params[4], 0.5);
    assert!(source.is_some(), "setting a control keeps the sample");
    s.apply(ProjectCommand::Undo).unwrap();
    s.apply(ProjectCommand::Undo).unwrap();
    assert!(s.project.tracks[0].native_instrument.is_none());
}

#[test]
fn drum_pads_are_filled_with_samples() {
    use foniq_core::track::{InstrumentStateInfo, MediaSourceRef, DRUM_RACK_PAD_COUNT};
    let dir = tempfile::tempdir().unwrap();
    let tone = tone_file(dir.path(), "kick.wav");
    let mut s = session();
    run(&mut s, r#"{"command":"add_midi_track","name":"Drums"}"#);
    run(
        &mut s,
        &format!(
            r#"{{"command":"set_drum_pad","index":0,"pad":2,"path":{},"gain":0.5}}"#,
            json_path(&tone)
        ),
    );
    run(
        &mut s,
        &format!(
            r#"{{"command":"set_drum_pad","index":0,"pad":6,"path":{},"gain":1.5}}"#,
            json_path(&tone)
        ),
    );
    assert_eq!(
        s.project.tracks[0].instrument,
        Some(foniq_core::midi::InstrumentKind::DrumRack)
    );
    let Some(InstrumentStateInfo::DrumRack { pads }) = &s.project.tracks[0].native_instrument
    else {
        panic!("the track holds a Drum Rack");
    };
    assert_eq!(pads.len(), DRUM_RACK_PAD_COUNT);
    assert_eq!(
        pads[2].source,
        Some(MediaSourceRef::LocalFile { path: tone.clone() })
    );
    assert_eq!((pads[2].gain, pads[6].gain), (0.5, 1.5));
    assert!(
        pads[0].source.is_none() && pads[3].source.is_none(),
        "the other pads stay empty"
    );
    s.apply(ProjectCommand::Undo).unwrap();
    let Some(InstrumentStateInfo::DrumRack { pads }) = &s.project.tracks[0].native_instrument
    else {
        panic!("one undo leaves the first pad");
    };
    assert!(pads[6].source.is_none() && pads[2].source.is_some());
}

#[test]
fn a_sample_command_that_makes_no_sense_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let tone = tone_file(dir.path(), "tone.wav");
    let missing = dir.path().join("absent.wav");
    let mut s = session();
    run(&mut s, r#"{"command":"add_midi_track","name":"T"}"#);
    let before = s.project.clone();
    for json in [
        format!(
            r#"{{"command":"set_sampler_source","index":0,"path":{},"root_note":60}}"#,
            json_path(&missing)
        ),
        format!(
            r#"{{"command":"set_sampler_source","index":0,"path":{},"root_note":200}}"#,
            json_path(&tone)
        ),
        format!(
            r#"{{"command":"set_sampler_source","index":4,"path":{},"root_note":60}}"#,
            json_path(&tone)
        ),
        format!(
            r#"{{"command":"set_drum_pad","index":0,"pad":0,"path":{},"gain":1}}"#,
            json_path(&missing)
        ),
        format!(
            r#"{{"command":"set_drum_pad","index":0,"pad":64,"path":{},"gain":1}}"#,
            json_path(&tone)
        ),
        format!(
            r#"{{"command":"set_drum_pad","index":0,"pad":0,"path":{},"gain":9}}"#,
            json_path(&tone)
        ),
        format!(
            r#"{{"command":"set_drum_pad","index":0,"pad":0,"path":{},"gain":-1}}"#,
            json_path(dir.path())
        ),
    ] {
        assert!(s.apply_json(&json).is_err(), "{json} should be refused");
    }
    assert!(s.project.tracks[0].native_instrument.is_none());
    assert_eq!(s.project.tracks[0].instrument, before.tracks[0].instrument);
}

#[test]
fn a_sample_is_heard_in_a_render_from_the_sampler_and_from_a_pad() {
    let dir = tempfile::tempdir().unwrap();
    let tone = tone_file(dir.path(), "tone.wav");
    let peak = |s: &mut ProjectSession, name: &str| {
        let wav = dir.path().join(name);
        run(
            s,
            &format!(r#"{{"command":"render","path":{}}}"#, json_path(&wav)),
        );
        let audio = foniq_audio_io::file_io::decode_audio_file(&wav).unwrap();
        audio
            .channels
            .iter()
            .flatten()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()))
    };
    // A Sampler plays its sample on a note.
    let mut s = session();
    run(&mut s, r#"{"command":"add_midi_track","name":"Sampler"}"#);
    run(
        &mut s,
        &format!(
            r#"{{"command":"set_sampler_source","index":0,"path":{},"root_note":69}}"#,
            json_path(&tone)
        ),
    );
    run(
        &mut s,
        r#"{"command":"add_note_clip","index":0,"name":"A","position_beats":0,"duration_beats":4}"#,
    );
    run(
        &mut s,
        r#"{"command":"add_note","clip":0,"pitch":69,"velocity":110,"start_beat":0,"duration_beats":1}"#,
    );
    assert!(peak(&mut s, "sampler.wav") > 0.05, "the Sampler is silent");
    // A Drum Rack pad plays on note 36 + the pad.
    let mut d = session();
    run(&mut d, r#"{"command":"add_midi_track","name":"Drums"}"#);
    run(
        &mut d,
        &format!(
            r#"{{"command":"set_drum_pad","index":0,"pad":3,"path":{},"gain":1}}"#,
            json_path(&tone)
        ),
    );
    run(
        &mut d,
        r#"{"command":"add_note_clip","index":0,"name":"A","position_beats":0,"duration_beats":4}"#,
    );
    run(
        &mut d,
        r#"{"command":"add_note","clip":0,"pitch":39,"velocity":110,"start_beat":0,"duration_beats":1}"#,
    );
    assert!(peak(&mut d, "pad.wav") > 0.05, "the pad is silent");
    // A note on an empty pad is silent.
    run(&mut d, r#"{"command":"clear_notes","clip":0}"#);
    run(
        &mut d,
        r#"{"command":"add_note","clip":0,"pitch":40,"velocity":110,"start_beat":0,"duration_beats":1}"#,
    );
    let silent = dir.path().join("empty-pad.wav");
    assert!(
        matches!(
            d.apply(ProjectCommand::Render {
                path: silent.clone(),
                seconds: None
            }),
            Err(CommandError::Render(_))
        ),
        "a pad with no sample makes no sound, and the render says so"
    );
    assert!(!silent.exists());
}

#[test]
fn a_removed_track_leaves_nothing_behind() {
    let mut s = session();
    s.apply_json(r#"{"command":"add_midi_track","name":"Keys"}"#)
        .unwrap();
    let id = s.project.tracks[0].id;
    s.project.track_heights.push((id, Default::default()));
    s.project.removed_channel_eqs.push(id);
    s.apply_json(r#"{"command":"remove_track","index":0}"#)
        .unwrap();
    assert!(s.project.track_heights.is_empty());
    assert!(s.project.removed_channel_eqs.is_empty());
}

#[test]
fn a_render_of_an_arrange_longer_than_an_hour_is_refused() {
    let mut s = session();
    s.apply_json(r#"{"command":"add_midi_track","name":"Keys"}"#)
        .unwrap();
    s.apply_json(r#"{"command":"set_bpm","bpm":20}"#).unwrap();
    s.apply_json(r#"{"command":"add_note_clip","index":0,"name":"far","position_beats":16000,"duration_beats":4}"#)
        .unwrap();
    let path = std::env::temp_dir().join("foniq-too-long.wav");
    assert!(matches!(
        s.apply(ProjectCommand::Render {
            path,
            seconds: None
        }),
        Err(CommandError::OutOfRange(_))
    ));
}

#[test]
fn the_tempo_is_held_by_a_frozen_track_and_by_a_tempo_lane() {
    use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};
    let set = r#"{"command":"set_bpm","bpm":90}"#;

    let mut s = session();
    s.apply_json(r#"{"command":"add_track","name":"A"}"#)
        .unwrap();
    s.project.tracks[0].frozen_clip = Some(foniq_core::id::ClipId::new());
    assert!(matches!(
        s.apply_json(set),
        Err(CommandError::TempoLocked(_))
    ));

    let mut s = session();
    let mut lane = AutomationLane::new(AutomationTarget::Tempo);
    lane.insert_point(AutomationPoint {
        beat: 0.0,
        value: 0.5,
        curve: 0.0,
    });
    s.project
        .arrange
        .automation
        .push(foniq_project::TimelineAutomationInfo {
            track_id: foniq_core::id::TrackId::MASTER,
            lanes: vec![lane],
        });
    assert!(matches!(
        s.apply_json(set),
        Err(CommandError::TempoLocked(_))
    ));
    assert!(!s.is_dirty());
}

#[test]
fn a_save_over_a_project_keeps_the_version_before() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("song.foniq");
    let mut s = session();
    s.apply(ProjectCommand::SaveAs { path: path.clone() })
        .unwrap();
    s.apply_json(r#"{"command":"add_track","name":"A"}"#)
        .unwrap();
    s.apply(ProjectCommand::Save).unwrap();
    let kept = std::fs::read_dir(directory.path().join("Backup"))
        .unwrap()
        .count();
    assert_eq!(kept, 1);
}

#[test]
fn a_render_hears_the_automation_of_the_arrange() {
    use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};
    let mut s = session();
    s.apply_json(r#"{"command":"add_midi_track","name":"A"}"#)
        .unwrap();
    s.apply_json(
        r#"{"command":"add_note_clip","index":0,"name":"n","position_beats":0,"duration_beats":1}"#,
    )
    .unwrap();
    let mut lane = AutomationLane::new(AutomationTarget::TrackGain);
    lane.insert_point(AutomationPoint {
        beat: 0.0,
        value: 0.0,
        curve: 0.0,
    });
    let track_id = s.project.tracks[0].id;
    s.project
        .arrange
        .automation
        .push(foniq_project::TimelineAutomationInfo {
            track_id,
            lanes: vec![lane.clone()],
        });
    let (request, _) = crate::player::prepare_request(&s.project, None, None).unwrap();
    assert_eq!(request.tracks[0].automation, vec![lane]);
}

#[test]
fn a_tempo_change_keeps_a_warped_clip_on_its_beats() {
    use foniq_core::id::{ClipId, TrackId};
    use foniq_core::track::ClipInfo;
    let mut s = session();
    s.project.bpm = 120.0;
    let clip: ClipInfo = serde_json::from_value(serde_json::json!({
        "id": ClipId::new(),
        "track_id": TrackId::new(),
        "name": "loop",
        "position": 96_000,
        "duration": 48_000,
        "source_offset": 1_000,
        "warped": true,
        "original_bpm": 100.0,
        "warped_to_bpm": 120.0,
    }))
    .unwrap();
    s.project.arrange.clips.push(clip);
    s.apply_json(r#"{"command":"set_bpm","bpm":60}"#).unwrap();
    let clip = &s.project.arrange.clips[0];
    assert_eq!(
        (clip.position, clip.duration, clip.source_offset),
        (192_000, 96_000, 2_000)
    );
    assert_eq!(clip.warped_to_bpm, Some(60.0));
    s.apply(ProjectCommand::Undo).unwrap();
    assert_eq!(s.project.arrange.clips[0].position, 96_000);
}

#[test]
fn an_audio_track_takes_neither_an_instrument_nor_notes() {
    let mut s = session();
    run(&mut s, r#"{"command":"add_track","name":"Audio"}"#);
    for json in [
        r#"{"command":"set_track_instrument","index":0,"instrument":"FmSynth"}"#,
        r#"{"command":"add_note_clip","index":0,"name":"c","position_beats":0,"duration_beats":4}"#,
    ] {
        assert_eq!(
            s.apply_json(json),
            Err(CommandError::NotAMidiTrack(0)),
            "{json}"
        );
    }
    assert_eq!(s.project.tracks[0].instrument, None);
    assert!(s.project.arrange.note_clips.is_empty());
}

#[test]
fn setting_one_control_of_a_short_effect_leaves_the_others_at_their_defaults() {
    let mut s = session();
    run(&mut s, r#"{"command":"add_track","name":"Audio"}"#);
    run(
        &mut s,
        r#"{"command":"add_effect","index":0,"effect":"Delay"}"#,
    );
    run(
        &mut s,
        r#"{"command":"add_master_effect","effect":"Delay"}"#,
    );
    // As an older project saved it, before the later controls existed.
    s.project.tracks[0].effects[0].params.truncate(1);
    s.project.master.as_mut().unwrap().effects[0].params.clear();
    let descriptors = foniq_dsp::factory::param_descriptors(foniq_core::effect::EffectType::Delay);
    let last = descriptors.len() - 1;
    let value = descriptors[last].max;
    run(
        &mut s,
        &format!(
            r#"{{"command":"set_effect_param","index":0,"effect_index":0,"param":{last},"value":{value}}}"#
        ),
    );
    run(
        &mut s,
        &format!(
            r#"{{"command":"set_master_effect_param","effect_index":0,"param":{last},"value":{value}}}"#
        ),
    );
    let mut expected: Vec<f32> = descriptors.iter().map(|d| d.default).collect();
    expected[last] = value;
    assert_eq!(s.project.tracks[0].effects[0].params, expected);
    assert_eq!(s.project.master.unwrap().effects[0].params, expected);
}

#[test]
fn saving_does_not_write_over_a_file_of_another_program() {
    let dir = tempfile::tempdir().unwrap();
    let theirs = dir.path().join("song.als");
    std::fs::write(&theirs, b"a Live set").unwrap();
    let mut s = session();
    s.apply(ProjectCommand::SaveAs {
        path: theirs.clone(),
    })
    .unwrap();
    assert_eq!(std::fs::read(&theirs).unwrap(), b"a Live set");
    assert_eq!(s.path(), Some(dir.path().join("song.als.foniq").as_path()));
}
