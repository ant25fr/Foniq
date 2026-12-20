//! Audio marker and slicing tests: slice to drum rack.

use super::*;

#[test]
fn slice_to_drum_rack_builds_one_native_track_and_reconstruction_clip() {
    let mut arrangement = arrangement_with_tracks(1);
    let (source_track_id, source_clip_id) = add_audio_clip(&mut arrangement, 0, 100, 1_000);
    let original = &mut arrangement.tracks[0].clips[0];
    original.source = MediaSourceRef::LocalFile {
        path: "shared-loop.wav".into(),
    };
    original.gain_db = foniq_core::track::ClipGainDb::new(12.0).unwrap();
    original.transient_markers.replace_suggestions([250, 600]);
    let shared_audio = Arc::new(foniq_core::audio_buffer::DecodedAudio {
        channels: vec![vec![0.0; original.duration as usize]],
        sample_rate: original.audio.sample_rate,
    });
    let shared_source = original.source.clone();
    let mut engine = RecordingEngine::default();

    let action = arrangement.update(
        ArrangementMsg::SliceAudioClipToDrumRack {
            track_id: source_track_id,
            clip_id: source_clip_id,
            markers: AudioSliceMarkers::Transients,
            source: shared_source.clone(),
            audio: Arc::clone(&shared_audio),
        },
        &mut engine,
        ArrangementCtx {
            samples_per_beat: 100.0,
            ..ArrangementCtx::default()
        },
    );

    assert!(action.mark_dirty);
    let drum_track_id = action.replay_project_track.expect("new Project Track");
    assert_eq!(arrangement.tracks.len(), 2);
    let drum_track = arrangement.find_track(drum_track_id).unwrap();
    assert_eq!(drum_track.instrument_kind, Some(InstrumentKind::DrumRack));
    assert!(drum_track.kind.is_midi());
    let loaded_pads: Vec<_> = drum_track
        .drum_rack_pads
        .iter()
        .filter(|pad| pad.source.is_some())
        .collect();
    assert_eq!(loaded_pads.len(), 3);
    assert!(loaded_pads.iter().all(|pad| {
        pad.audio
            .as_ref()
            .is_some_and(|audio| Arc::ptr_eq(audio, &shared_audio))
            && pad.source.as_ref() == Some(&shared_source)
    }));
    use foniq_instruments::sampler::param;
    // The clip's boost is more than a Sampler's 0 dB top.
    assert!(loaded_pads
        .iter()
        .all(|pad| pad.param(param::VOLUME) == 1.0));
    assert!(loaded_pads.iter().all(|pad| {
        pad.param(param::ATTACK) == foniq_core::track::DRUM_PAD_DEFAULT_FADE_MS / 1000.0
            && pad.param(param::RELEASE) == foniq_core::track::DRUM_PAD_DEFAULT_FADE_MS / 1000.0
    }));
    let source_frames = shared_audio.num_frames() as f32;
    let region = |pad: &crate::state::UiDrumPad| (pad.param(param::START), pad.param(param::END));
    assert_eq!(region(loaded_pads[0]).0, 0.0);
    assert!((region(loaded_pads[0]).1 - 250.0 / source_frames).abs() < f32::EPSILON);
    assert!((region(loaded_pads[1]).0 - 250.0 / source_frames).abs() < f32::EPSILON);
    assert!((region(loaded_pads[1]).1 - 600.0 / source_frames).abs() < f32::EPSILON);
    assert!((region(loaded_pads[2]).0 - 600.0 / source_frames).abs() < f32::EPSILON);
    assert!((region(loaded_pads[2]).1 - 1_000.0 / source_frames).abs() < f32::EPSILON);
    assert_eq!(drum_track.note_clips.len(), 1);
    let note_clip = &drum_track.note_clips[0];
    assert_eq!(note_clip.position_beats, 1.0);
    assert_eq!(note_clip.duration_beats, 10.0);
    assert_eq!(
        note_clip
            .notes
            .iter()
            .map(|note| (note.pitch, note.velocity, note.start_beat))
            .collect::<Vec<_>>(),
        vec![(36, 127, 0.0), (37, 127, 2.5), (38, 127, 6.0)]
    );
    assert!(
        engine.0.is_empty(),
        "the app replays the complete new Track"
    );
}

#[test]
fn slice_to_drum_rack_turns_loop_wraps_into_distinct_flattened_pad_ranges() {
    let mut arrangement = arrangement_with_tracks(1);
    let (source_track_id, source_clip_id) = add_audio_clip(&mut arrangement, 0, 0, 300);
    let original = &mut arrangement.tracks[0].clips[0];
    original.loop_enabled = true;
    original.loop_start = 0;
    original.loop_end = 100;
    original.transient_markers.replace_suggestions([25]);
    let audio = Arc::clone(&original.audio);
    let mut engine = RecordingEngine::default();

    let action = arrangement.update(
        ArrangementMsg::SliceAudioClipToDrumRack {
            track_id: source_track_id,
            clip_id: source_clip_id,
            markers: AudioSliceMarkers::Transients,
            source: MediaSourceRef::LocalFile {
                path: "loop-slices.wav".into(),
            },
            audio,
        },
        &mut engine,
        ArrangementCtx {
            samples_per_beat: 100.0,
            ..ArrangementCtx::default()
        },
    );

    let drum_track = arrangement
        .find_track(action.replay_project_track.unwrap())
        .unwrap();
    let pads: Vec<_> = drum_track
        .drum_rack_pads
        .iter()
        .filter(|pad| pad.source.is_some())
        .map(|pad| {
            use foniq_instruments::sampler::param;
            (pad.param(param::START), pad.param(param::END))
        })
        .collect();
    assert_eq!(pads.len(), 6);
    let expected_frames = [
        (0, 25),
        (25, 100),
        (100, 125),
        (125, 200),
        (200, 225),
        (225, 300),
    ];
    for ((start, end), (expected_start, expected_end)) in pads.into_iter().zip(expected_frames) {
        assert!((start - expected_start as f32 / 300.0).abs() < f32::EPSILON);
        assert!((end - expected_end as f32 / 300.0).abs() < f32::EPSILON);
    }
    assert_eq!(
        drum_track.note_clips[0]
            .notes
            .iter()
            .map(|note| note.start_beat)
            .collect::<Vec<_>>(),
        vec![0.0, 0.25, 1.0, 1.25, 2.0, 2.25]
    );
}

#[test]
fn slice_to_drum_rack_spans_beyond_the_first_visible_pad_bank() {
    let mut arrangement = arrangement_with_tracks(1);
    let (source_track_id, source_clip_id) = add_audio_clip(&mut arrangement, 0, 0, 1_000);
    let original = &mut arrangement.tracks[0].clips[0];
    original.source = MediaSourceRef::LocalFile {
        path: "shared-loop.wav".into(),
    };
    for frame in (50..1_000).step_by(50) {
        assert!(original.warp_markers.add(frame, frame, 0, 1_000, 1_000));
    }
    let source = original.source.clone();
    let audio = Arc::clone(&original.audio);
    let mut engine = RecordingEngine::default();

    let action = arrangement.update(
        ArrangementMsg::SliceAudioClipToDrumRack {
            track_id: source_track_id,
            clip_id: source_clip_id,
            markers: AudioSliceMarkers::Warp,
            source,
            audio,
        },
        &mut engine,
        ArrangementCtx {
            samples_per_beat: 100.0,
            ..ArrangementCtx::default()
        },
    );

    assert!(action.mark_dirty);
    let drum_track = arrangement
        .find_track(action.replay_project_track.unwrap())
        .unwrap();
    assert_eq!(
        drum_track
            .drum_rack_pads
            .iter()
            .filter(|pad| pad.source.is_some())
            .count(),
        20
    );
    assert_eq!(drum_track.note_clips[0].notes.len(), 20);
    assert_eq!(drum_track.note_clips[0].notes[0].pitch, 36);
    assert_eq!(drum_track.note_clips[0].notes[19].pitch, 55);
}

#[test]
fn slice_to_drum_rack_rejects_more_than_four_pad_banks() {
    let mut arrangement = arrangement_with_tracks(1);
    let (source_track_id, source_clip_id) = add_audio_clip(&mut arrangement, 0, 0, 6_500);
    let original = &mut arrangement.tracks[0].clips[0];
    original.source = MediaSourceRef::LocalFile {
        path: "overfull-loop.wav".into(),
    };
    original
        .transient_markers
        .replace_suggestions((100..6_500).step_by(100));
    let source = original.source.clone();
    let audio = Arc::clone(&original.audio);
    let mut engine = RecordingEngine::default();

    let action = arrangement.update(
        ArrangementMsg::SliceAudioClipToDrumRack {
            track_id: source_track_id,
            clip_id: source_clip_id,
            markers: AudioSliceMarkers::Transients,
            source,
            audio,
        },
        &mut engine,
        ArrangementCtx {
            samples_per_beat: 100.0,
            ..ArrangementCtx::default()
        },
    );

    assert!(!action.mark_dirty);
    assert!(action.replay_project_track.is_none());
    assert!(action
        .status
        .unwrap()
        .contains("65 slices exceed the 64-pad"));
}

#[test]
fn slice_to_drum_rack_without_markers_leaves_no_partial_track() {
    let mut arrangement = arrangement_with_tracks(1);
    let (source_track_id, source_clip_id) = add_audio_clip(&mut arrangement, 0, 0, 1_000);
    let source = MediaSourceRef::LocalFile {
        path: "shared-loop.wav".into(),
    };
    let audio = Arc::clone(&arrangement.tracks[0].clips[0].audio);
    let mut engine = RecordingEngine::default();

    let missing_markers = arrangement.update(
        ArrangementMsg::SliceAudioClipToDrumRack {
            track_id: source_track_id,
            clip_id: source_clip_id,
            markers: AudioSliceMarkers::Transients,
            source,
            audio,
        },
        &mut engine,
        ArrangementCtx {
            samples_per_beat: 100.0,
            ..ArrangementCtx::default()
        },
    );
    assert!(!missing_markers.mark_dirty);
    assert_eq!(arrangement.tracks.len(), 1);
    assert!(engine.0.is_empty());
}

#[test]
fn audio_loop_region_must_be_ordered_and_inside_the_source_not_the_clip() {
    let mut arrangement = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut arrangement, 0, 0, 1_000);
    arrangement.tracks[0].clips[0].duration = 400;
    let mut engine = RecordingEngine::default();

    arrangement.update(
        ArrangementMsg::SetClipLoopRegion {
            track_id,
            clip_id,
            loop_start: 200,
            loop_end: 1_200,
        },
        &mut engine,
        ArrangementCtx::default(),
    );
    assert_eq!(
        (
            arrangement.tracks[0].clips[0].loop_start,
            arrangement.tracks[0].clips[0].loop_end
        ),
        (0, 0)
    );
    assert!(engine.0.is_empty());

    arrangement.update(
        ArrangementMsg::SetClipLoopRegion {
            track_id,
            clip_id,
            loop_start: 200,
            loop_end: 800,
        },
        &mut engine,
        ArrangementCtx::default(),
    );
    assert_eq!(
        (
            arrangement.tracks[0].clips[0].loop_start,
            arrangement.tracks[0].clips[0].loop_end
        ),
        (200, 800)
    );
    assert!(matches!(
        engine.0.as_slice(),
        [EngineCommand::SetClipLoop { .. }]
    ));

    engine.0.clear();
    arrangement.update(
        ArrangementMsg::SetClipLoopRegion {
            track_id,
            clip_id,
            loop_start: 200,
            loop_end: 800,
        },
        &mut engine,
        ArrangementCtx::default(),
    );
    assert!(engine.0.is_empty());
}
