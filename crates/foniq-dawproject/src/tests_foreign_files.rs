//! DAWproject tests: foreign files.

use super::*;

#[test]
fn a_note_clip_keeps_its_colour_groove_and_start() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("notes.dawproject");
    let mut project = Project::default();
    let mut track = TrackInfo::new("Keys");
    track.kind = TrackKind::Midi;
    let mut clip = launcher_note_clip(track.id, "Riff");
    project.tracks.push(track);
    clip.color_index = Some(3);
    clip.groove_grid = foniq_core::perform::GrooveGrid::Sixteenth;
    // Starting before the loop, at the very start of the content.
    clip.loop_enabled = true;
    clip.loop_start_beats = 1.0;
    clip.loop_end_beats = 3.0;
    clip.start_marker_beats = Some(0.0);
    project.arrange.note_clips.push(clip.clone());
    export(&project, None, &path).unwrap();

    let read = import(&path, 48_000, |_, _| None).unwrap().project;
    let read = &read.arrange.note_clips[0];
    assert_eq!(read.color_index, Some(3));
    assert_eq!(read.groove_grid, clip.groove_grid);
    assert_eq!(read.resolved_start_marker_beats(), 0.0);
}

#[test]
fn a_project_of_returns_alone_comes_back() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("returns.dawproject");
    let mut project = Project::default();
    project.buses.push(TrackInfo::new("A Return"));
    export(&project, None, &path).unwrap();

    let read = import(&path, 48_000, |_, _| None).unwrap().project;
    assert_eq!(read.buses.len(), 1);
}

#[test]
fn a_track_keeps_its_launch_options() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("launch.dawproject");
    let mut project = Project::default();
    let track = TrackInfo::new("Keys");
    let options = LauncherTrackInfo {
        track_id: track.id,
        launch_quantization: Default::default(),
        launch_mode: foniq_core::perform::ClipLaunchMode::Legato,
    };
    project.tracks.push(track);
    project.launcher_tracks.push(options.clone());
    export(&project, None, &path).unwrap();

    let read = import(&path, 48_000, |_, _| None).unwrap().project;
    assert_eq!(read.launcher_tracks[0].launch_mode, options.launch_mode);
    assert_eq!(read.launcher_tracks[0].track_id, read.tracks[0].id);
}

#[test]
fn chances_controllers_and_a_folded_group_come_back() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("chance.dawproject");
    let mut project = Project::default();
    let mut track = TrackInfo::new("Keys");
    track.kind = TrackKind::Midi;
    let mut group = TrackInfo::new("Group");
    group.is_group = true;
    group.folded = true;
    let mut clip = launcher_note_clip(track.id, "Riff");
    clip.loop_enabled = true;
    clip.loop_end_beats = 2.0;
    clip.notes = serde_json::from_value(serde_json::json!([
        {"pitch": 61, "velocity": 90, "start_beat": 0.5, "duration_beats": 0.25,
         "play": {"chance": 50, "repeats": 3}}
    ]))
    .unwrap();
    clip.controllers = serde_json::from_value(serde_json::json!([
        {"beat": 0.5, "expression": {"PitchBend": 100}}
    ]))
    .unwrap();
    project.tracks.push(track);
    project.buses.push(group);
    project.arrange.note_clips.push(clip.clone());
    export(&project, None, &path).unwrap();

    let back = import(&path, 48_000, |_, _| None).unwrap().project;
    let read = &back.arrange.note_clips[0];
    assert_eq!(read.notes, clip.notes);
    assert_eq!(read.controllers, clip.controllers);
    assert!(read.loop_enabled);
    assert_eq!(read.loop_end_beats, 2.0);
    assert!(back.buses[0].folded);
}

#[test]
fn the_project_swing_comes_back() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("swing.dawproject");
    let mut project = Project {
        swing: serde_json::from_value(serde_json::json!(0.66)).unwrap(),
        ..Project::default()
    };
    project.tracks.push(TrackInfo::new("Keys"));
    export(&project, None, &path).unwrap();

    let read = import(&path, 48_000, |_, _| None).unwrap().project;
    assert_eq!(read.swing, project.swing);
    assert_ne!(read.swing, Project::default().swing);
}

#[test]
fn the_tempo_and_signature_changes_come_back() {
    use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};
    use foniq_core::meter::TimeSignature;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("tempo.dawproject");
    let mut project = Project::default();
    project.tracks.push(TrackInfo::new("Keys"));
    let seven = TimeSignature::new(7, 8).unwrap();
    let five = TimeSignature::new(5, 4).unwrap();
    project.time_signatures.set_change(0, seven);
    project.time_signatures.set_change(3, five);
    let mut lane = AutomationLane::new(AutomationTarget::Tempo);
    lane.points = [(0.0, 100.0), (8.0, 140.0)]
        .map(|(beat, bpm)| AutomationPoint {
            beat,
            value: foniq_core::tempo::normalized_from_bpm(bpm),
            curve: 0.0,
        })
        .to_vec();
    project
        .arrange
        .automation
        .push(foniq_project::TimelineAutomationInfo {
            track_id: TrackId::MASTER,
            lanes: vec![lane.clone()],
        });
    export(&project, None, &path).unwrap();

    let read = import(&path, 48_000, |_, _| None).unwrap().project;
    assert_eq!(read.time_signatures, project.time_signatures);
    assert_eq!(read.arrange.automation[0].lanes[0].points, lane.points);
}

#[test]
fn a_level_in_decibels_is_read_as_one() {
    let project = read_foreign(r#"<Volume unit="decibel" value="-6.0206"/>"#, "");
    assert!((project.tracks[0].gain - 0.5).abs() < 1e-4);
}

#[test]
fn a_level_at_minus_infinity_decibels_is_silence_not_unity() {
    let project = read_foreign(r#"<Volume unit="decibel" value="-inf"/>"#, "");
    assert_eq!(project.tracks[0].gain, 0.0);
}

#[test]
fn a_pan_counted_from_minus_one_keeps_its_place() {
    let project = read_foreign(r#"<Pan unit="linear" min="-1" max="1" value="0"/>"#, "");
    assert_eq!(project.tracks[0].pan, 0.5);
}

#[test]
fn the_fades_of_an_audio_clip_are_read() {
    let project = read_foreign(
        "",
        r#"<Clip time="0" duration="4" fadeTimeUnit="seconds" fadeInTime="0.5" fadeOutTime="0.25">
           <Audio><File path="a.wav"/></Audio></Clip>"#,
    );
    let fades = project.arrange.clips[0].fades;
    assert_eq!(
        fades,
        foniq_core::track::ClipFades::new(24_000, 12_000, 96_000)
    );
}

#[test]
fn notes_counted_in_seconds_keep_their_beats() {
    // At 120 BPM, one second is two beats.
    let project = read_foreign(
        "",
        r#"<Clip time="0" duration="8" contentTimeUnit="seconds"><Notes>
           <Note time="1" duration="0.5" key="60"/></Notes></Clip>"#,
    );
    let note = project.arrange.note_clips[0].notes[0];
    assert_eq!((note.start_beat, note.duration_beats), (2.0, 1.0));
}

#[test]
fn notes_in_a_nested_clip_are_read() {
    let project = read_foreign(
        "",
        r#"<Clip time="0" duration="8"><Clips><Clip time="0" duration="8"><Notes>
           <Note time="1" duration="1" key="60"/></Notes></Clip></Clips></Clip>"#,
    );
    assert_eq!(project.arrange.note_clips[0].notes.len(), 1);
}

#[test]
fn every_audio_clip_nested_in_a_clip_is_read_where_it_sits() {
    let audio =
        r#"<Audio channels="2" duration="1" sampleRate="48000"><File path="a.wav"/></Audio>"#;
    let project = read_foreign(
        "",
        &format!(
            r#"<Clip time="4" duration="6" playStart="1"><Clips>
               <Clip time="0" duration="2">{audio}</Clip>
               <Clip time="4" duration="8">{audio}</Clip></Clips></Clip>"#
        ),
    );
    let clips = &project.arrange.clips;
    // At 120 beats a minute a beat is half a second of samples.
    let beat = 24_000;
    let shape: Vec<_> = clips
        .iter()
        .map(|clip| (clip.position, clip.duration, clip.source_offset))
        .collect();
    assert_eq!(shape, vec![(4 * beat, beat, beat), (7 * beat, 3 * beat, 0)]);
}
