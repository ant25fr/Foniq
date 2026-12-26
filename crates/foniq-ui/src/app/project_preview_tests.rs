use super::*;
use foniq_core::effect::PluginDeviceInfo;
use foniq_core::track::{ClipInfo, MediaSourceRef};

async fn demo(file: &str) -> (Project, std::path::PathBuf) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets")
        .join(file);
    let (project, _) = super::super::read_project_async(path.clone(), 48_000)
        .await
        .unwrap();
    (project, path)
}

#[tokio::test]
async fn a_demo_s_first_seconds_are_heard_and_no_longer() {
    let (project, path) = demo("demo-meridian.foniq").await;
    let preview = render_preview(&project, Some(&path)).unwrap();
    let rate = f64::from(preview.audio.sample_rate);
    let frames = preview.audio.channels[0].len() as f64;
    assert!(frames <= PREVIEW_SECONDS * rate + 1.0, "{frames}");
    assert!(frames >= 10.0 * rate, "{frames}");
    assert!(preview
        .audio
        .channels
        .iter()
        .flatten()
        .all(|sample| sample.is_finite()));
}

#[tokio::test]
async fn a_scale_following_the_key_takes_it_in_the_preview() {
    let (mut project, _) = demo("demo-meridian.foniq").await;
    let key = foniq_core::scale::Scale {
        root: 9,
        kind: Default::default(),
    };
    project.key = Some(key);
    project.tracks[0].midi_effects.follow_key = true;
    let request = preview_request(
        &project,
        HashMap::new(),
        Default::default(),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(request.tracks[0].midi_effects.scale, Some(key));
}

#[tokio::test]
async fn plugins_are_left_out_and_named() {
    let (mut project, _) = demo("demo-meridian.foniq").await;
    let plugin = PluginDeviceInfo {
        format: "clap".into(),
        uid: "some.synth".into(),
        path: "Some Synth.clap".into(),
        name: "Some Synth".into(),
        state_b64: None,
    };
    project.tracks[0].plugin_instrument = Some(plugin);
    let mut left_out = Vec::new();
    let request =
        preview_request(&project, HashMap::new(), Default::default(), &mut left_out).unwrap();
    assert!(request.tracks[0].plugin_instrument.is_none());
    assert_eq!(
        left_out.first().map(String::as_str),
        Some("1 plugin silent")
    );
}

#[test]
fn an_empty_arrange_has_nothing_to_play() {
    let project = crate::domains::welcome::ProjectTemplate::LiveSet.project(48_000);
    let mut left_out = Vec::new();
    if project.arrange.clips.is_empty() && project.arrange.note_clips.is_empty() {
        assert!(
            preview_request(&project, HashMap::new(), Default::default(), &mut left_out).is_none()
        );
        assert_eq!(
            render_preview(&project, None).unwrap_err(),
            "Nothing in Arrange to play"
        );
    }
}

fn clip(transpose: i8) -> ClipInfo {
    ClipInfo {
        gain_envelope: Default::default(),
        muted: false,
        stretch: Default::default(),
        take_lane: None,
        color_index: None,
        id: ClipId::new(),
        track_id: foniq_core::id::TrackId::new(),
        name: "Tone".into(),
        position: 0,
        source_offset: 0,
        start_marker: Some(0),
        duration: 4_800,
        file_path: None,
        source: None,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 4_800,
        gain_db: Default::default(),
        fades: Default::default(),
        playback_direction: Default::default(),
        transient_markers: Default::default(),
        warp_markers: Default::default(),
        transpose: foniq_core::track::ClipTranspose::new(transpose),
        original_bpm: None,
        warped: false,
        warped_to_bpm: None,
    }
}

fn tone() -> Arc<DecodedAudio> {
    let samples: Vec<f32> = (0..4_800)
        .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5)
        .collect();
    Arc::new(DecodedAudio {
        channels: vec![samples.clone(), samples],
        sample_rate: 48_000,
    })
}

#[test]
fn a_transposed_clip_is_heard_transposed_not_silent() {
    let raw = tone();
    let plain = as_loaded(&clip(0), &raw);
    assert!(
        Arc::ptr_eq(&plain, &raw),
        "a plain clip plays its media as read"
    );
    let up = as_loaded(&clip(12), &raw);
    assert!(!Arc::ptr_eq(&up, &raw));
    assert!(up.channels[0].iter().any(|sample| sample.abs() > 0.05));
    assert!(up
        .channels
        .iter()
        .flatten()
        .all(|sample| sample.is_finite()));
}

#[test]
fn a_dawproject_s_audio_is_read_from_inside_its_archive() {
    use std::io::Write;
    let folder = tempfile::tempdir().unwrap();
    let wav = folder.path().join("tone.wav");
    foniq_audio_io::file_io::write_wav_file(&wav, &tone()).unwrap();
    let archive = folder.path().join("song.dawproject");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
    zip.start_file("audio/tone.wav", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(&std::fs::read(&wav).unwrap()).unwrap();
    zip.finish().unwrap();
    let source = MediaSourceRef::LocalFile {
        path: "audio/tone.wav".into(),
    };
    let audio = read_media(&source, Some(&archive)).expect("read from the archive");
    assert_eq!(audio.channels[0].len(), 4_800);
    assert!(read_media(&source, None).is_none());
}

#[tokio::test]
async fn a_midi_file_and_a_live_set_open_as_new_unsaved_projects() {
    use foniq_core::midi::MidiNote;
    use foniq_core::midi_file::{write, MidiExportTrack};
    let folder = tempfile::tempdir().unwrap();

    let notes = (0..4)
        .map(|i| MidiNote {
            pitch: 48 + i,
            velocity: 100,
            start_beat: f64::from(i),
            duration_beats: 0.5,
            play: Default::default(),
        })
        .collect();
    let track = MidiExportTrack {
        name: "Bass".into(),
        notes,
        controllers: Vec::new(),
        drums: false,
    };
    let mid = folder.path().join("line.mid");
    std::fs::write(&mid, write(&[track], 100.0).unwrap()).unwrap();
    let loaded = super::super::load_project_async(mid, 48_000).await.unwrap();
    assert_eq!(loaded.project.tracks.len(), 1);
    assert_eq!(loaded.project.arrange.note_clips[0].notes.len(), 4);
    assert!((loaded.project.bpm - 100.0).abs() < 0.01);

    let als = folder.path().join("set.als");
    std::fs::write(
        &als,
        r#"<Ableton><LiveSet><Tracks>
<MidiTrack><Name><UserName Value="Keys"/></Name><DeviceChain><MainSequencer><S><ArrangerAutomation><Events>
<MidiClip><CurrentStart Value="0"/><CurrentEnd Value="4"/></MidiClip>
</Events></ArrangerAutomation></S></MainSequencer></DeviceChain></MidiTrack>
<AudioTrack><Name><UserName Value="Loop"/></Name><DeviceChain><MainSequencer><S><ArrangerAutomation><Events>
<AudioClip/></Events></ArrangerAutomation></S></MainSequencer></DeviceChain></AudioTrack>
</Tracks></LiveSet></Ableton>"#,
    )
    .unwrap();
    let loaded = super::super::load_project_async(als, 48_000).await.unwrap();
    assert_eq!(loaded.project.tracks.len(), 2);
    assert!(
        loaded.warnings.iter().any(|w| w.contains("1 audio clips")),
        "{:?}",
        loaded.warnings
    );

    let broken = folder.path().join("broken.als");
    std::fs::write(&broken, b"not a live set").unwrap();
    assert!(super::super::load_project_async(broken, 48_000)
        .await
        .is_err());
}
