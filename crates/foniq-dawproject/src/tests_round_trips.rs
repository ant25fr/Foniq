//! DAWproject tests: round trips.

use super::*;

#[test]
fn values_that_are_no_numbers_are_not_imported() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("bad.dawproject");
    let xml = r#"<Project><Structure><Track id="t" name="T" contentType="notes">
        <Channel><Volume value="NaN"/><Pan value="inf"/></Channel></Track></Structure>
        <Arrangement><Lanes><Lanes track="t"><Clips>
        <Clip time="0" duration="NaN"/>
        <Clip time="1e300" duration="4"><Notes>
        <Note time="-1" duration="1" key="60"/><Note time="1" duration="0" key="62"/>
        </Notes></Clip></Clips></Lanes></Lanes></Arrangement></Project>"#;
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    zip.start_file("project.xml", zip::write::SimpleFileOptions::default())
        .unwrap();
    std::io::Write::write_all(&mut zip, xml.as_bytes()).unwrap();
    zip.finish().unwrap();

    let project = super::preview(&path, 48_000).unwrap().project;

    assert_eq!((project.tracks[0].gain, project.tracks[0].pan), (1.0, 0.5));
    let [clip] = &project.arrange.note_clips[..] else {
        panic!("the Clip with no length is left out");
    };
    assert_eq!(
        clip.position_beats,
        foniq_core::midi::NOTE_CONTENT_END_BEATS
    );
    let [note] = &clip.notes[..] else {
        panic!("the note with no length is left out");
    };
    assert_eq!((note.start_beat, note.duration_beats), (0.0, 1.0));
}

#[test]
fn groups_that_play_into_each_other_are_found_before_they_close_a_circle() {
    let mut first = TrackInfo::new("A");
    let second = TrackInfo::new("B");
    let third = TrackInfo::new("C");
    first.output = Some(second.id);
    let (a, b, c) = (first.id, second.id, third.id);
    let buses = [first, second, third];
    // B into A would close A -> B -> A.
    assert!(super::leads_back(&buses, a, b));
    // C into A is a plain chain.
    assert!(!super::leads_back(&buses, a, c));
}

#[test]
fn a_note_loop_with_no_length_is_no_loop() {
    let dir = tempfile::tempdir().unwrap();
    let track = TrackInfo::new("Keys");
    let mut project = Project::default();
    project.arrange.note_clips.push(NoteClipInfo {
        controllers: Default::default(),
        muted: false,
        id: ClipId::new(),
        track_id: track.id,
        name: "Empty loop".into(),
        position_beats: 0.0,
        duration_beats: 4.0,
        notes: Vec::new(),
        start_marker_beats: None,
        loop_enabled: true,
        loop_start_beats: 2.0,
        loop_end_beats: 2.0,
        groove_grid: Default::default(),
        scale: None,
        color_index: None,
    });
    project.tracks = vec![track];
    let out = dir.path().join("loop.dawproject");
    export(&project, None, &out).unwrap();
    let back = import(&out, 48_000, |_, _| None).unwrap().project;
    assert!(!back.arrange.note_clips[0].loop_enabled);
}

#[test]
fn a_muted_master_is_still_muted_after_the_trip() {
    let dir = tempfile::tempdir().unwrap();
    let mut master = TrackInfo::new("Master");
    master.mute = true;
    let project = Project {
        tracks: vec![TrackInfo::new("Audio")],
        master: Some(master),
        ..Project::default()
    };
    let out = dir.path().join("master.dawproject");
    export(&project, None, &out).unwrap();
    let back = import(&out, 48_000, |_, _| None).unwrap().project;
    assert!(back.master.is_some_and(|master| master.mute));
}

#[test]
fn a_name_with_a_line_break_or_a_tab_comes_back_as_written() {
    let name = "Lead\nTake\t2 & <more>";
    let xml = format!("<Project name=\"{}\"/>", super::escape(name));
    let node = super::parse_xml(&xml).unwrap();
    assert_eq!(node.attr("name"), Some(name));
}

#[test]
fn wav_header_is_read() {
    assert_eq!(wav_format(&wav(480)), Some((48_000, 2, 480)));
    assert_eq!(wav_format(b"nope"), None);
}

#[test]
fn the_project_key_comes_back_from_dawproject() {
    let dir = tempfile::tempdir().unwrap();
    let key = foniq_core::scale::Scale {
        root: 9,
        kind: Default::default(),
    };
    let project = Project {
        bpm: 120.0,
        sample_rate: 48_000,
        key: Some(key),
        tracks: vec![TrackInfo::new("Keys")],
        ..Project::default()
    };
    let out = dir.path().join("key.dawproject");
    export(&project, None, &out).unwrap();
    let back = import(&out, 48_000, |_, _| None).unwrap().project;
    assert_eq!(back.key, Some(key));
}

#[test]
fn clips_switched_off_stay_off_through_dawproject() {
    let dir = tempfile::tempdir().unwrap();
    let sample = dir.path().join("kick.wav");
    std::fs::write(&sample, wav(48_000)).unwrap();
    let mut midi = TrackInfo::new("Lead");
    midi.kind = TrackKind::Midi;
    let audio = TrackInfo::new("Drums");
    let mut project = Project {
        bpm: 120.0,
        sample_rate: 48_000,
        ..Project::default()
    };
    for muted in [true, false] {
        let name = if muted { "off" } else { "on" };
        let position = if muted { 0.0 } else { 8.0 };
        project.arrange.note_clips.push(
            serde_json::from_value(serde_json::json!({
                "id": ClipId::new(),
                "track_id": midi.id,
                "name": name,
                "position_beats": position,
                "duration_beats": 4.0,
                "notes": [],
                "muted": muted,
            }))
            .unwrap(),
        );
        project.arrange.clips.push(
            serde_json::from_value(serde_json::json!({
                "id": ClipId::new(),
                "track_id": audio.id,
                "name": name,
                "position": if muted { 0 } else { 96_000 },
                "source_offset": 0,
                "duration": 48_000,
                "source": MediaSourceRef::LocalFile { path: sample.clone() },
                "muted": muted,
            }))
            .unwrap(),
        );
    }
    project.tracks = vec![midi, audio];
    let out = dir.path().join("muted.dawproject");
    export(&project, None, &out).unwrap();
    let back = import(&out, 48_000, |_, bytes| {
        let path = dir.path().join("staged.wav");
        std::fs::write(&path, bytes).ok()?;
        Some(MediaSourceRef::LocalFile { path })
    })
    .unwrap()
    .project;
    for clip in &back.arrange.note_clips {
        assert_eq!(clip.muted, clip.name == "off", "notes {}", clip.name);
    }
    for clip in &back.arrange.clips {
        assert_eq!(clip.muted, clip.name == "off", "audio {}", clip.name);
    }
    assert_eq!(back.arrange.note_clips.len(), 2);
    assert_eq!(back.arrange.clips.len(), 2);
}

#[test]
fn project_round_trips_through_dawproject() {
    let dir = tempfile::tempdir().unwrap();
    let sample = dir.path().join("kick.wav");
    std::fs::write(&sample, wav(48_000)).unwrap();

    let mut project = Project {
        bpm: 100.0,
        sample_rate: 48_000,
        ..Project::default()
    };
    let mut midi = TrackInfo::new("Lead & <Bass>");
    midi.kind = TrackKind::Midi;
    midi.gain = 0.5;
    midi.pan = 0.25;
    midi.mute = true;
    let audio = TrackInfo::new("Drums");
    project.arrange.note_clips.push(NoteClipInfo {
        controllers: Default::default(),
        muted: false,
        id: ClipId::new(),
        track_id: midi.id,
        name: "Riff".into(),
        position_beats: 4.0,
        duration_beats: 8.0,
        notes: vec![MidiNote {
            pitch: 60,
            velocity: 100,
            start_beat: 0.5,
            duration_beats: 1.0,
            play: Default::default(),
        }],
        start_marker_beats: None,
        loop_enabled: false,
        loop_start_beats: 0.0,
        loop_end_beats: 0.0,
        groove_grid: Default::default(),
        scale: None,
        color_index: None,
    });
    let clip = serde_json::from_value::<ClipInfo>(serde_json::json!({
        "id": ClipId::new(),
        "track_id": audio.id,
        "name": "Kick",
        "position": 96_000,
        "source_offset": 0,
        "duration": 48_000,
        "source": MediaSourceRef::LocalFile { path: sample.clone() },
    }))
    .unwrap();
    project.arrange.clips.push(clip);
    project.tracks = vec![midi, audio];

    let out = dir.path().join("song.dawproject");
    let skipped = export(&project, None, &out).unwrap();
    assert!(skipped.is_empty());

    let imported = import(&out, 48_000, |name, bytes| {
        assert!(name.starts_with("audio/"));
        assert_eq!(wav_format(bytes), Some((48_000, 2, 48_000)));
        Some(MediaSourceRef::LocalFile {
            path: sample.clone(),
        })
    })
    .unwrap();
    let back = imported.project;
    assert!((back.bpm - 100.0).abs() < 1e-9);
    assert_eq!(back.tracks.len(), 2);
    assert_eq!(back.tracks[0].name, "Lead & <Bass>");
    assert!(back.tracks[0].mute);
    assert!((back.tracks[0].gain - 0.5).abs() < 1e-6);
    assert!((back.tracks[0].pan - 0.25).abs() < 1e-6);
    assert_eq!(back.tracks[0].kind, TrackKind::Midi);
    assert_eq!(back.arrange.note_clips.len(), 1);
    let note = back.arrange.note_clips[0].notes[0];
    assert_eq!((note.pitch, note.velocity), (60, 100));
    assert_eq!(back.arrange.note_clips[0].position_beats, 4.0);
    assert_eq!(back.arrange.clips.len(), 1);
    // The position and length survive the trip through beats.
    assert_eq!(back.arrange.clips[0].position, 96_000);
    assert_eq!(back.arrange.clips[0].duration, 48_000);
}

#[test]
fn a_preview_reads_the_structure_and_writes_no_audio() {
    let dir = tempfile::tempdir().unwrap();
    let sample = dir.path().join("kick.wav");
    std::fs::write(&sample, wav(48_000)).unwrap();
    let mut project = Project {
        bpm: 100.0,
        sample_rate: 48_000,
        ..Project::default()
    };
    let audio = TrackInfo::new("Drums");
    let clip = serde_json::from_value::<ClipInfo>(serde_json::json!({
        "id": ClipId::new(),
        "track_id": audio.id,
        "name": "Kick",
        "position": 96_000,
        "source_offset": 0,
        "duration": 48_000,
        "source": MediaSourceRef::LocalFile { path: sample.clone() },
    }))
    .unwrap();
    project.arrange.clips.push(clip);
    project.tracks = vec![audio];
    let out = dir.path().join("song.dawproject");
    export(&project, None, &out).unwrap();
    let before: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();

    let back = preview(&out, 48_000).unwrap().project;
    assert_eq!(back.tracks.len(), 1);
    assert_eq!(back.arrange.clips.len(), 1);
    assert_eq!(back.arrange.clips[0].position, 96_000);
    // The clip points into the archive; nothing was written beside it.
    assert!(matches!(
        &back.arrange.clips[0].source,
        Some(MediaSourceRef::LocalFile { path }) if path.starts_with("audio")
    ));
    let after: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    assert_eq!(before, after);
}

#[test]
fn a_trimmed_audio_clip_keeps_its_source_offset() {
    let dir = tempfile::tempdir().unwrap();
    let sample = dir.path().join("loop.wav");
    std::fs::write(&sample, wav(48_000)).unwrap();
    let track = TrackInfo::new("Loop");
    let mut project = Project {
        bpm: 100.0,
        sample_rate: 48_000,
        ..Project::default()
    };
    let clip = serde_json::from_value::<ClipInfo>(serde_json::json!({
        "id": ClipId::new(),
        "track_id": track.id,
        "name": "Tail",
        "position": 0,
        "source_offset": 12_000,
        "duration": 24_000,
        "source": MediaSourceRef::LocalFile { path: sample.clone() },
    }))
    .unwrap();
    project.arrange.clips.push(clip);
    project.tracks = vec![track];
    let out = dir.path().join("trim.dawproject");
    export(&project, None, &out).unwrap();

    let mut xml = String::new();
    zip::ZipArchive::new(std::fs::File::open(&out).unwrap())
        .unwrap()
        .by_name("project.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    // The offset, 0.25 s, sits on the clip whose content is in seconds.
    assert!(
        xml.contains("contentTimeUnit=\"seconds\" playStart=\"0.25\""),
        "{xml}"
    );

    let back = import(&out, 48_000, |_, _| {
        Some(MediaSourceRef::LocalFile {
            path: sample.clone(),
        })
    })
    .unwrap()
    .project;
    assert_eq!(back.arrange.clips[0].source_offset, 12_000);
    assert_eq!(back.arrange.clips[0].duration, 24_000);
}
