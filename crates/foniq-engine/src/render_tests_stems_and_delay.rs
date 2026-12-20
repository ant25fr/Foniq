//! Offline render tests: stems and delay.

use super::*;

#[test]
fn strict_render_uses_prepared_plugin_instrument_and_reports_progress() {
    let tid = TrackId::new();
    let cid = ClipId::new();
    let mut track = bare_track("Plugin Bass");
    track.id = tid;
    track.kind = TrackKind::Midi;
    track.plugin_instrument = Some(plugin_device("Surge XT"));
    let note_clip = NoteClipInfo {
        controllers: Default::default(),
        muted: false,
        id: cid,
        track_id: tid,
        name: "bass".into(),
        position_beats: 0.0,
        duration_beats: 1.0,
        start_marker_beats: None,
        loop_enabled: false,
        loop_start_beats: 0.0,
        loop_end_beats: 0.0,
        groove_grid: foniq_core::perform::GrooveGrid::Sixteenth,
        scale: None,
        color_index: None,
        notes: vec![MidiNote {
            pitch: 36,
            velocity: 100,
            start_beat: 0.0,
            duration_beats: 1.0,
            play: Default::default(),
        }],
    };
    let req = BounceRequest {
        master: None,
        buses: Vec::new(),
        tracks: vec![track],
        audio_clips: Vec::new(),
        note_clips: vec![note_clip],
        clip_audio: HashMap::new(),
        sampler_audio: HashMap::new(),
        drum_pad_audio: HashMap::new(),
        mode: BounceMode::Master,
        range_samples: (0, 2_048),
        bpm: 120.0,
        sample_rate: 44_100,
        swing: foniq_core::perform::SwingAmount::STRAIGHT,
    };
    let mut plugins = OfflinePlugins::default();
    plugins
        .instruments
        .insert(tid, Box::new(ConstantPluginInstrument { active: false }));
    let mut progress = Vec::new();

    let result =
        render_offline_with_plugins(&req, &mut plugins, |value| progress.push(value)).unwrap();

    assert!(result.audio.channels[0].iter().any(|sample| *sample > 0.1));
    assert!(
        plugins.instruments.contains_key(&tid),
        "renderer must return the plugin for main-thread teardown"
    );
    assert_eq!(progress.first(), Some(&0));
    assert_eq!(progress.last(), Some(&100));
    assert!(progress.windows(2).all(|pair| pair[0] <= pair[1]));
}






#[test]
fn stems_split_the_mix_into_its_channels() {
    let first = TrackId::new();
    let second = TrackId::new();
    let mut request = empty_stem_request();
    for (id, value) in [(first, 0.25), (second, 0.5)] {
        let clip = ClipId::new();
        let mut info = bare_track("Stem");
        info.id = id;
        info.pan = DEFAULT_TRACK_PAN;
        request.tracks.push(info);
        request.audio_clips.push(ClipInfo {
            gain_envelope: Default::default(),
            muted: false,
            stretch: Default::default(),
            take_lane: None,
            color_index: None,
            id: clip,
            track_id: id,
            name: "Tone".into(),
            position: 0,
            source_offset: 0,
            start_marker: None,
            duration: 2_048,
            source: None,
            file_path: None,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            gain_db: Default::default(),
            fades: Default::default(),
            playback_direction: Default::default(),
            transient_markers: Default::default(),
            warp_markers: Default::default(),
            transpose: Default::default(),
            original_bpm: None,
            warped: false,
            warped_to_bpm: None,
        });
        request.clip_audio.insert(
            clip,
            Arc::new(DecodedAudio {
                sample_rate: 48_000,
                channels: vec![vec![value; 2_048]; 2],
            }),
        );
    }
    let mut plugins = OfflinePlugins::default();
    let (stems, warnings) =
        render_stems_with_plugins(&request, &mut plugins, &[first, second], |_| {}).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let mix = render_offline(&request).audio;
    assert_eq!(stems.len(), 2);
    for (_, stem) in &stems {
        assert_eq!(stem.channels[0].len(), 2_048);
    }
    // Centred tracks: the two stems add up to the mix.
    for frame in [0, 1_000, 2_047] {
        let sum = stems[0].1.channels[0][frame] + stems[1].1.channels[0][frame];
        assert!((sum - mix.channels[0][frame]).abs() < 1e-6, "frame {frame}");
        assert!(stems[0].1.channels[0][frame] > 0.1);
    }
}


#[test]
fn the_track_delay_shifts_the_offline_render_like_live_playback() {
    let mut track = bare_track("late");
    // 2 ms at 44.1 kHz is 88 frames.
    track.track_delay_ms = 2.0;
    let tid = track.id;
    let cid = ClipId::new();
    let clip = ClipInfo {
        gain_envelope: Default::default(),
        muted: false,
        stretch: Default::default(),
        take_lane: None,
        color_index: None,
        id: cid,
        track_id: tid,
        name: "c".into(),
        position: 0,
        source_offset: 0,
        start_marker: None,
        duration: 200,
        source: None,
        file_path: None,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 0,
        gain_db: foniq_core::track::ClipGainDb::new(0.0).unwrap(),
        fades: Default::default(),
        playback_direction: Default::default(),
        transient_markers: Default::default(),
        warp_markers: Default::default(),
        transpose: Default::default(),
        original_bpm: None,
        warped: false,
        warped_to_bpm: None,
    };
    let mut clip_audio = HashMap::new();
    clip_audio.insert(cid, audio_of(200, 0.5));
    let req = BounceRequest {
        master: None,
        buses: Vec::new(),
        tracks: vec![track],
        audio_clips: vec![clip],
        note_clips: Vec::new(),
        clip_audio,
        sampler_audio: HashMap::new(),
        drum_pad_audio: HashMap::new(),
        mode: BounceMode::Master,
        range_samples: (0, 400),
        bpm: 120.0,
        sample_rate: 44_100,
        swing: foniq_core::perform::SwingAmount::STRAIGHT,
    };
    let result = render_offline(&req);
    let expected = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    for (frame, heard) in result.audio.channels[0][..400].iter().copied().enumerate() {
        let want = if (88..288).contains(&frame) {
            expected
        } else {
            0.0
        };
        assert!(
            (heard - want).abs() < 1e-4,
            "frame {frame}: {heard} instead of {want}"
        );
    }
}

#[test]
fn a_track_rendered_alone_leaves_its_track_delay_out() {
    let mut track = bare_track("late");
    // 2 ms at 44.1 kHz is 88 frames.
    track.track_delay_ms = 2.0;
    let tid = track.id;
    let cid = ClipId::new();
    let clip = ClipInfo {
        gain_envelope: Default::default(),
        muted: false,
        stretch: Default::default(),
        take_lane: None,
        color_index: None,
        id: cid,
        track_id: tid,
        name: "c".into(),
        position: 0,
        source_offset: 0,
        start_marker: None,
        duration: 200,
        source: None,
        file_path: None,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 0,
        gain_db: foniq_core::track::ClipGainDb::new(0.0).unwrap(),
        fades: Default::default(),
        playback_direction: Default::default(),
        transient_markers: Default::default(),
        warp_markers: Default::default(),
        transpose: Default::default(),
        original_bpm: None,
        warped: false,
        warped_to_bpm: None,
    };
    let mut clip_audio = HashMap::new();
    clip_audio.insert(cid, audio_of(200, 0.5));
    let req = BounceRequest {
        master: None,
        buses: Vec::new(),
        tracks: vec![track],
        audio_clips: vec![clip],
        note_clips: Vec::new(),
        clip_audio,
        sampler_audio: HashMap::new(),
        drum_pad_audio: HashMap::new(),
        mode: BounceMode::Track(tid),
        range_samples: (0, 400),
        bpm: 120.0,
        sample_rate: 44_100,
        swing: foniq_core::perform::SwingAmount::STRAIGHT,
    };
    let result = render_offline(&req);
    let expected = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    for (frame, heard) in result.audio.channels[0][..400].iter().copied().enumerate() {
        let want = if frame < 200 { expected } else { 0.0 };
        assert!(
            (heard - want).abs() < 1e-4,
            "frame {frame}: {heard} instead of {want}"
        );
    }
}
