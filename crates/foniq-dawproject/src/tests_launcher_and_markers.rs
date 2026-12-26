//! DAWproject tests: launcher and markers.

use super::*;

#[test]
fn a_gain_envelope_round_trips_in_the_clip_that_holds_the_file() {
    use foniq_core::track::{EnvelopePoint, GainEnvelope};
    let dir = tempfile::tempdir().unwrap();
    let sample = dir.path().join("loop.wav");
    std::fs::write(&sample, wav(48_000)).unwrap();
    let track = TrackInfo::new("Loop");
    let mut project = Project {
        sample_rate: 48_000,
        ..Project::default()
    };
    let envelope = GainEnvelope::new(vec![
        EnvelopePoint::new(0.0, -12.0, 0),
        EnvelopePoint::new(0.5, 0.0, 40),
        EnvelopePoint::new(1.0, -6.0, -30),
    ]);
    let mut clip = serde_json::from_value::<ClipInfo>(serde_json::json!({
        "id": ClipId::new(),
        "track_id": track.id,
        "name": "Swell",
        "source_offset": 0,
        "position": 0,
        "duration": 24_000,
        "source": MediaSourceRef::LocalFile { path: sample.clone() },
    }))
    .unwrap();
    clip.gain_envelope = envelope.clone();
    project.arrange.clips.push(clip);
    project.arrange.clips.push(
        serde_json::from_value::<ClipInfo>(serde_json::json!({
            "id": ClipId::new(),
            "track_id": track.id,
            "name": "Plain",
            "source_offset": 0,
            "position": 24_000,
            "duration": 24_000,
            "source": MediaSourceRef::LocalFile { path: sample.clone() },
        }))
        .unwrap(),
    );
    project.tracks = vec![track];
    let out = dir.path().join("envelope.dawproject");
    export(&project, None, &out).unwrap();
    let back = import(&out, 48_000, |_, _| {
        Some(MediaSourceRef::LocalFile {
            path: sample.clone(),
        })
    })
    .unwrap()
    .project;
    let find = |name: &str| back.arrange.clips.iter().find(|c| c.name == name).unwrap();
    assert_eq!(find("Swell").gain_envelope, envelope);
    assert!(find("Plain").gain_envelope.points().is_empty());
}

#[test]
fn returns_sends_master_pan_and_audio_loops_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let sample = dir.path().join("loop.wav");
    std::fs::write(&sample, wav(48_000)).unwrap();
    let first = TrackInfo::new("A Return");
    let mut second = TrackInfo::new("B Return");
    second.gain = 0.5;
    let mut track = TrackInfo::new("Loop");
    track.sends = vec![(first.id, 0.25)];
    track.pre_fader_sends = vec![first.id];
    let mut first = first;
    first.sends = vec![(second.id, 0.75)];
    let mut master = TrackInfo::new("Master");
    master.pan = 0.25;
    let mut project = Project {
        bpm: 120.0,
        sample_rate: 48_000,
        ..Project::default()
    };
    let clip = serde_json::from_value::<ClipInfo>(serde_json::json!({
        "id": ClipId::new(),
        "track_id": track.id,
        "name": "Beat",
        "position": 0,
        "source_offset": 0,
        "start_marker": 12_000,
        "duration": 96_000,
        "loop_enabled": true,
        "loop_start": 6_000,
        "loop_end": 36_000,
        "source": MediaSourceRef::LocalFile { path: sample.clone() },
    }))
    .unwrap();
    project.arrange.clips.push(clip);
    project.tracks = vec![track];
    project.buses = vec![first, second];
    project.master = Some(master);
    let out = dir.path().join("mix.dawproject");
    export(&project, None, &out).unwrap();
    let back = import(&out, 48_000, |_, _| {
        Some(MediaSourceRef::LocalFile {
            path: sample.clone(),
        })
    })
    .unwrap()
    .project;

    assert_eq!(back.tracks.len(), 1);
    assert_eq!(back.buses.len(), 2);
    let (first, second) = (&back.buses[0], &back.buses[1]);
    assert_eq!(first.name, "A Return");
    assert!((second.gain - 0.5).abs() < 1e-6);
    assert_eq!(back.tracks[0].sends, [(first.id, 0.25)]);
    assert_eq!(back.tracks[0].pre_fader_sends, [first.id]);
    assert_eq!(first.sends, [(second.id, 0.75)]);
    assert!(first.pre_fader_sends.is_empty());
    assert!((back.master.as_ref().unwrap().pan - 0.25).abs() < 1e-6);
    let clip = &back.arrange.clips[0];
    assert!(clip.loop_enabled);
    assert_eq!((clip.loop_start, clip.loop_end), (6_000, 36_000));
    assert_eq!(clip.source_offset, 6_000);
    assert_eq!(clip.start_marker, Some(12_000));
}

#[test]
fn groups_keep_their_members() {
    let dir = tempfile::tempdir().unwrap();
    let mut group = TrackInfo::new("Drums");
    group.is_group = true;
    let mut inner = TrackInfo::new("Kit");
    inner.is_group = true;
    inner.output = Some(group.id);
    let ret = TrackInfo::new("A Return");
    let mut member = TrackInfo::new("Kick");
    member.output = Some(group.id);
    let outside = TrackInfo::new("Bass");
    let project = Project {
        tracks: vec![member, outside],
        buses: vec![group, ret, inner],
        ..Project::default()
    };
    let out = dir.path().join("groups.dawproject");
    export(&project, None, &out).unwrap();
    let back = import(&out, 48_000, |_, _| None).unwrap().project;
    let groups: Vec<_> = back.buses.iter().map(|bus| bus.is_group).collect();
    assert_eq!(groups, [true, false, true]);
    assert_eq!(back.buses[2].output, Some(back.buses[0].id));
    assert_eq!(back.tracks[0].output, Some(back.buses[0].id));
    assert_eq!(back.tracks[1].output, None);
}

#[test]
fn markers_tempo_signatures_and_chance_notes_are_written() {
    let mut project = Project {
        bpm: 120.0,
        ..Project::default()
    };
    let mut track = TrackInfo::new("Dice");
    track.kind = TrackKind::Midi;
    let id = track.id;
    project.tracks.push(track);
    let note = MidiNote {
        pitch: 60,
        velocity: 100,
        start_beat: 0.0,
        duration_beats: 1.0,
        play: foniq_core::note_play::NotePlay::new(50, 1),
    };
    let clip = NoteClipInfo {
        controllers: Default::default(),
        muted: false,
        id: ClipId::new(),
        track_id: id,
        name: "Dice".into(),
        position_beats: 4.0,
        duration_beats: 32.0,
        notes: vec![note],
        start_marker_beats: None,
        loop_enabled: true,
        loop_start_beats: 0.0,
        loop_end_beats: 1.0,
        groove_grid: Default::default(),
        scale: None,
        color_index: None,
    };
    let sounding = foniq_core::midi_file::timeline_notes(&clip).len();
    project.arrange.note_clips.push(clip);
    project.cue_markers.add(8.0).unwrap();
    project
        .time_signatures
        .set_change(2, foniq_core::meter::TimeSignature::new(7, 8).unwrap());
    let mut lane = AutomationLane::new(foniq_core::automation::AutomationTarget::Tempo);
    for (beat, value) in [(0.0, 0.25), (16.0, 0.75)] {
        lane.insert_point(foniq_core::automation::AutomationPoint {
            beat,
            value,
            curve: 0.0,
        });
    }
    project
        .arrange
        .automation
        .push(foniq_project::TimelineAutomationInfo {
            track_id: TrackId::MASTER,
            lanes: vec![lane],
        });

    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("song.dawproject");
    export(&project, None, &out).unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&out).unwrap()).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("project.xml").unwrap(), &mut xml).unwrap();
    assert!(xml.contains("<Marker time=\"8\" name=\"1\"/>"), "{xml}");
    assert!(xml.contains("<RealPoint time=\"0\" value=\"90\""), "{xml}");
    assert!(xml.contains("<RealPoint time=\"16\" value=\"190\""));
    assert!(xml.contains("<TimeSignaturePoint time=\"8\" numerator=\"7\" denominator=\"8\"/>"));
    // The chance clip is written pass by pass, without a loop.
    assert_eq!(xml.matches("<Note ").count(), sounding);
    assert!(sounding > 4 && sounding < 28);
    assert!(!xml.contains("loopStart"));
    // The file still reads back.
    assert!(import(&out, 48_000, |_, _| None).is_ok());
}

#[test]
fn rejects_archives_without_a_project() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("bad.dawproject");
    std::fs::write(&out, b"not a zip").unwrap();
    assert!(import(&out, 48_000, |_, _| None).is_err());
}

#[test]
fn a_rendered_clip_is_written_from_its_own_file_start_to_end() {
    let dir = tempfile::tempdir().unwrap();
    let track = TrackInfo::new("Stretched");
    let mut project = Project {
        bpm: 120.0,
        sample_rate: 48_000,
        ..Project::default()
    };
    let clip_id = ClipId::new();
    let clip = serde_json::from_value::<ClipInfo>(serde_json::json!({
        "id": clip_id,
        "track_id": track.id,
        "name": "Long",
        "position": 0,
        "source_offset": 12_000,
        "duration": 24_000,
        "loop_enabled": true,
        "loop_start": 12_000,
        "loop_end": 24_000,
        "source": MediaSourceRef::LocalFile { path: dir.path().join("gone.wav") },
    }))
    .unwrap();
    project.arrange.clips.push(clip);
    project.tracks = vec![track];
    let mut media = ExportMedia::default();
    media.rendered.insert(clip_id, wav(24_000));
    let out = dir.path().join("rendered.dawproject");

    let skipped = export_with(&project, None, &out, &media).unwrap();

    assert!(skipped.is_empty(), "the source file is not needed");
    let xml = project_xml(&out);
    assert!(
        xml.contains("contentTimeUnit=\"seconds\" playStart=\"0\">"),
        "{xml}"
    );
    assert!(!xml.contains("loopStart"), "{xml}");
    assert!(
        xml.contains("duration=\"0.5\" sampleRate=\"48000\""),
        "{xml}"
    );
}

#[test]
fn a_note_clip_s_start_marker_survives_the_trip() {
    let dir = tempfile::tempdir().unwrap();
    let track = TrackInfo::new("Keys");
    let mut project = Project::default();
    project.arrange.note_clips.push(NoteClipInfo {
        controllers: Default::default(),
        muted: false,
        id: ClipId::new(),
        track_id: track.id,
        name: "Late".into(),
        position_beats: 0.0,
        duration_beats: 4.0,
        notes: Vec::new(),
        start_marker_beats: Some(1.5),
        loop_enabled: false,
        loop_start_beats: 0.0,
        loop_end_beats: 0.0,
        groove_grid: Default::default(),
        scale: None,
        color_index: None,
    });
    project.tracks = vec![track];
    let out = dir.path().join("notes.dawproject");

    export(&project, None, &out).unwrap();

    let back = import(&out, 48_000, |_, _| None).unwrap().project;
    assert_eq!(back.arrange.note_clips[0].start_marker_beats, Some(1.5));
}

#[test]
fn the_launcher_scenes_and_slots_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project {
        sample_rate: 48_000,
        ..Project::default()
    };
    let mut lead = TrackInfo::new("Lead");
    lead.kind = TrackKind::Midi;
    let mut bass = TrackInfo::new("Bass");
    bass.kind = TrackKind::Midi;
    for (track, row, name) in [
        (lead.id, 0, "Verse"),
        (bass.id, 0, "Verse bass"),
        (lead.id, 2, "Drop"),
    ] {
        let timeline = foniq_project::TimelineInfo {
            note_clips: vec![launcher_note_clip(track, name)],
            ..Default::default()
        };
        project.launcher_clips.push(LauncherClipInfo {
            id: ClipId::new(),
            track_id: track,
            row,
            timeline,
            launch: Default::default(),
        });
    }
    project.launcher_clips[2].launch = ClipLaunchOverrides {
        quantization: Some(foniq_core::perform::MusicalBoundary::OneBar),
        mode: Some(foniq_core::perform::ClipLaunchMode::Legato),
        follow: Some(foniq_core::follow_action::FollowAction {
            a: foniq_core::follow_action::FollowKind::Next,
            ..Default::default()
        }),
    };
    project.launcher_scenes = vec![
        LauncherSceneInfo {
            row: 0,
            name: "Intro & <go>".into(),
            color_index: Some(3),
            tempo: Some(140.0),
            signature: foniq_core::meter::TimeSignature::new(7, 8),
        },
        LauncherSceneInfo {
            row: 2,
            name: String::new(),
            color_index: None,
            tempo: None,
            signature: None,
        },
    ];
    project.tracks = vec![lead.clone(), bass.clone()];

    let out = dir.path().join("live.dawproject");
    export(&project, None, &out).unwrap();
    let back = import(&out, 48_000, |_, _| None).unwrap().project;

    // Row 1 holds nothing: it is written as an empty scene, so the rows
    // of the others stay where they were.
    let mut rows: Vec<_> = back
        .launcher_clips
        .iter()
        .map(|c| (c.row, c.timeline.note_clips[0].name.clone()))
        .collect();
    rows.sort();
    assert_eq!(
        rows,
        [
            (0, "Verse".to_string()),
            (0, "Verse bass".to_string()),
            (2, "Drop".to_string())
        ]
    );
    let tracks: Vec<_> = back
        .launcher_clips
        .iter()
        .filter(|c| c.row == 0)
        .map(|c| c.track_id)
        .collect();
    assert!(tracks.contains(&back.tracks[0].id) && tracks.contains(&back.tracks[1].id));
    assert_eq!(back.launcher_scenes.len(), 1);
    let scene = &back.launcher_scenes[0];
    assert_eq!(scene.name, "Intro & <go>");
    assert_eq!(scene.tempo, Some(140.0));
    assert_eq!(scene.signature, foniq_core::meter::TimeSignature::new(7, 8));
    assert!(scene.color_index.is_some());
    let clip = &back.launcher_clips[0].timeline.note_clips[0];
    assert_eq!((clip.notes[0].pitch, clip.notes[0].start_beat), (64, 1.0));
    assert!(clip.loop_enabled);
    let options = back
        .launcher_clips
        .iter()
        .find(|c| c.row == 2)
        .unwrap()
        .launch;
    assert_eq!(
        options.quantization,
        Some(foniq_core::perform::MusicalBoundary::OneBar)
    );
    assert_eq!(
        options.mode,
        Some(foniq_core::perform::ClipLaunchMode::Legato)
    );
    assert!(options
        .follow
        .is_some_and(|f| f.a == foniq_core::follow_action::FollowKind::Next));
    let plain = back.launcher_clips.iter().find(|c| c.row == 0).unwrap();
    assert_eq!(plain.launch, ClipLaunchOverrides::default());
    // The arrangement stays empty.
    assert!(back.arrange.note_clips.is_empty());
}

#[test]
fn a_project_without_a_launcher_writes_no_scenes() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("plain.dawproject");
    export(&Project::default(), None, &out).unwrap();
    assert!(!project_xml(&out).contains("<Scenes>"));
}

#[test]
fn markers_delay_swing_and_midi_effects_come_back() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("extras.dawproject");
    let mut project = Project::default();
    let mut track = TrackInfo::new("Keys");
    track.track_delay_ms = 37.5;
    track.swing_offset = Some(foniq_core::perform::SwingOffset::new(-0.04));
    track.midi_effects.velocity.low = 4;
    let effects = track.midi_effects;
    project.tracks.push(track);
    let id = project.cue_markers.add(9.0).unwrap();
    project.cue_markers.rename(id, "Verse & <1>");
    export(&project, None, &path).unwrap();

    let read = import(&path, 48_000, |_, _| None).unwrap().project;
    assert_eq!(read.cue_markers, project.cue_markers);
    assert_eq!(read.tracks[0].track_delay_ms, 37.5);
    assert_eq!(read.tracks[0].swing_offset, project.tracks[0].swing_offset);
    assert_eq!(read.tracks[0].midi_effects, effects);
}
