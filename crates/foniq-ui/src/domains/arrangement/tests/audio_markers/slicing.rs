//! Audio marker and slicing tests: slicing.

use super::*;

#[test]
fn slicing_at_transients_creates_selected_shared_media_clips_with_exact_playback() {
    let mut arrangement = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut arrangement, 0, 100, 1_000);
    let (_, unrelated_clip_id) = add_audio_clip(&mut arrangement, 0, 2_000, 100);
    let visible_note_clip = (TrackId::new(), ClipId::new());
    arrangement
        .selected_clips
        .insert(ArrangementSelection::AudioClip {
            track_id,
            clip_id: unrelated_clip_id,
        });
    arrangement.selected_note_clip = Some(visible_note_clip);
    let original = &mut arrangement.tracks[0].clips[0];
    original
        .transient_markers
        .replace_suggestions([0, 250, 600, 1_000]);
    original.fades = foniq_core::track::ClipFades::new(100, 200, original.duration);
    let shared_audio = Arc::clone(&original.audio);
    let shared_source = original.source.clone();
    let expected: Vec<_> = (0..original.duration)
        .map(|frame| original.source_frame_at(frame))
        .collect();
    let mut engine = RecordingEngine::default();

    let action = arrangement.update(
        ArrangementMsg::SliceAudioClipAtMarkers {
            track_id,
            clip_id,
            markers: AudioSliceMarkers::Transients,
        },
        &mut engine,
        ArrangementCtx::default(),
    );

    let mut slices: Vec<_> = arrangement.tracks[0]
        .clips
        .iter()
        .filter(|clip| clip.id != unrelated_clip_id)
        .collect();
    slices.sort_by_key(|clip| clip.position);
    assert!(action.mark_dirty);
    assert_eq!(slices.len(), 3);
    assert_eq!(
        slices
            .iter()
            .map(|clip| (clip.position, clip.duration))
            .collect::<Vec<_>>(),
        vec![(100, 250), (350, 350), (700, 400)]
    );
    assert!(slices
        .iter()
        .all(|clip| Arc::ptr_eq(&clip.audio, &shared_audio) && clip.source == shared_source));
    assert_eq!(arrangement.arrangement.selected_clips.len(), 4);
    assert!(arrangement
        .arrangement
        .selected_clips
        .contains(&ArrangementSelection::AudioClip {
            track_id,
            clip_id: unrelated_clip_id,
        }));
    assert_eq!(arrangement.selected_note_clip, Some(visible_note_clip));
    assert_eq!(slices[0].fades.fade_in_frames(), 100);
    assert_eq!(slices[0].fades.fade_out_frames(), 0);
    assert_eq!(slices[1].fades, Default::default());
    assert_eq!(slices[2].fades.fade_in_frames(), 0);
    assert_eq!(slices[2].fades.fade_out_frames(), 200);
    let actual: Vec<_> = slices
        .iter()
        .flat_map(|clip| (0..clip.duration).map(|frame| clip.source_frame_at(frame)))
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn reversed_marker_starts_the_second_slice_at_the_marker_source_frame() {
    let mut arrangement = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut arrangement, 0, 0, 1_000);
    let original = &mut arrangement.tracks[0].clips[0];
    original.playback_direction = ClipPlaybackDirection::Reverse;
    original.transient_markers.replace_suggestions([300]);
    let mut engine = RecordingEngine::default();

    arrangement.update(
        ArrangementMsg::SliceAudioClipAtMarkers {
            track_id,
            clip_id,
            markers: AudioSliceMarkers::Transients,
        },
        &mut engine,
        ArrangementCtx::default(),
    );

    let mut slices: Vec<_> = arrangement.tracks[0].clips.iter().collect();
    slices.sort_by_key(|clip| clip.position);
    assert_eq!(slices[0].duration, 699);
    assert_eq!(slices[1].duration, 301);
    assert_eq!(slices[1].source_frame_at(0), 300);
}

#[test]
fn slicing_a_reversed_piecewise_warp_uses_audible_marker_positions() {
    let mut arrangement = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut arrangement, 0, 0, 1_000);
    let original = &mut arrangement.tracks[0].clips[0];
    original.playback_direction = ClipPlaybackDirection::Reverse;
    assert!(original.warp_markers.add(250, 400, 0, 1_000, 1_000));
    assert!(original.warp_markers.add(700, 800, 0, 1_000, 1_000));
    let expected: Vec<_> = (0..original.duration)
        .map(|frame| original.source_frame_at(frame))
        .collect();
    let mut engine = RecordingEngine::default();

    arrangement.update(
        ArrangementMsg::SliceAudioClipAtMarkers {
            track_id,
            clip_id,
            markers: AudioSliceMarkers::Warp,
        },
        &mut engine,
        ArrangementCtx::default(),
    );

    let mut slices: Vec<_> = arrangement.tracks[0].clips.iter().collect();
    slices.sort_by_key(|clip| clip.position);
    assert_eq!(
        slices.iter().map(|clip| clip.duration).collect::<Vec<_>>(),
        vec![199, 400, 401]
    );
    assert_eq!(slices[1].source_frame_at(0), 700);
    let actual: Vec<_> = slices
        .iter()
        .flat_map(|clip| (0..clip.duration).map(|frame| clip.source_frame_at(frame)))
        .collect();
    let maximum_source_frame_error = actual
        .iter()
        .zip(&expected)
        .map(|(actual, expected)| actual.abs_diff(*expected))
        .max()
        .unwrap_or(0);
    assert!(
        maximum_source_frame_error <= 1,
        "fragment Warp interpolation moved by {maximum_source_frame_error} source frames"
    );
}

#[test]
fn slicing_at_a_repeated_loop_marker_cuts_every_audible_occurrence() {
    let mut arrangement = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut arrangement, 0, 0, 300);
    let original = &mut arrangement.tracks[0].clips[0];
    original.loop_enabled = true;
    original.loop_start = 0;
    original.loop_end = 100;
    original.transient_markers.replace_suggestions([25]);
    let expected: Vec<_> = (0..original.duration)
        .map(|frame| original.source_frame_at(frame))
        .collect();
    let mut engine = RecordingEngine::default();

    arrangement.update(
        ArrangementMsg::SliceAudioClipAtMarkers {
            track_id,
            clip_id,
            markers: AudioSliceMarkers::Transients,
        },
        &mut engine,
        ArrangementCtx::default(),
    );

    let mut slices: Vec<_> = arrangement.tracks[0].clips.iter().collect();
    slices.sort_by_key(|clip| clip.position);
    assert_eq!(
        slices.iter().map(|clip| clip.duration).collect::<Vec<_>>(),
        vec![25, 75, 25, 75, 25, 75]
    );
    assert!(slices.iter().all(|clip| !clip.loop_enabled));
    let actual: Vec<_> = slices
        .iter()
        .flat_map(|clip| (0..clip.duration).map(|frame| clip.source_frame_at(frame)))
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn slicing_a_reversed_loop_creates_one_shots_without_changing_playback() {
    let mut arrangement = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut arrangement, 0, 0, 300);
    let original = &mut arrangement.tracks[0].clips[0];
    original.playback_direction = ClipPlaybackDirection::Reverse;
    original.loop_enabled = true;
    original.loop_start = 0;
    original.loop_end = 100;
    original.transient_markers.replace_suggestions([25]);
    let expected: Vec<_> = (0..original.duration)
        .map(|frame| original.source_frame_at(frame))
        .collect();
    let mut engine = RecordingEngine::default();

    arrangement.update(
        ArrangementMsg::SliceAudioClipAtMarkers {
            track_id,
            clip_id,
            markers: AudioSliceMarkers::Transients,
        },
        &mut engine,
        ArrangementCtx::default(),
    );

    let mut slices: Vec<_> = arrangement.tracks[0].clips.iter().collect();
    slices.sort_by_key(|clip| clip.position);
    assert_eq!(
        slices.iter().map(|clip| clip.duration).collect::<Vec<_>>(),
        vec![74, 26, 74, 26, 74, 26]
    );
    assert!(slices.iter().all(|clip| !clip.loop_enabled));
    let actual: Vec<_> = slices
        .iter()
        .flat_map(|clip| (0..clip.duration).map(|frame| clip.source_frame_at(frame)))
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn slicing_a_reversed_loop_ignores_markers_landing_on_wraps() {
    let mut arrangement = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut arrangement, 0, 0, 300);
    let original = &mut arrangement.tracks[0].clips[0];
    original.playback_direction = ClipPlaybackDirection::Reverse;
    original.loop_enabled = true;
    original.loop_start = 25;
    original.loop_end = 125;
    // The loop's start source occurs at the wrap positions too.
    original.transient_markers.replace_suggestions([25]);
    let expected: Vec<_> = (0..original.duration)
        .map(|frame| original.source_frame_at(frame))
        .collect();
    let mut engine = RecordingEngine::default();

    arrangement.update(
        ArrangementMsg::SliceAudioClipAtMarkers {
            track_id,
            clip_id,
            markers: AudioSliceMarkers::Transients,
        },
        &mut engine,
        ArrangementCtx::default(),
    );

    let mut slices: Vec<_> = arrangement.tracks[0].clips.iter().collect();
    slices.sort_by_key(|clip| clip.position);
    assert!(
        slices.iter().all(|slice| slice.duration > 1),
        "a marker landing on a loop wrap must not leave a one-frame slice, got {:?}",
        slices
            .iter()
            .map(|slice| slice.duration)
            .collect::<Vec<_>>()
    );
    let actual: Vec<_> = slices
        .iter()
        .flat_map(|slice| (0..slice.duration).map(|frame| slice.source_frame_at(frame)))
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn slicing_rejects_more_regions_than_the_timeline_limit() {
    let mut arrangement = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut arrangement, 0, 0, 1_000);
    arrangement.tracks[0].clips[0]
        .transient_markers
        .replace_suggestions(1..=MAX_TIMELINE_SLICES as u64);
    let mut engine = RecordingEngine::default();

    let action = arrangement.update(
        ArrangementMsg::SliceAudioClipAtMarkers {
            track_id,
            clip_id,
            markers: AudioSliceMarkers::Transients,
        },
        &mut engine,
        ArrangementCtx::default(),
    );

    assert!(!action.mark_dirty);
    assert_eq!(arrangement.tracks[0].clips.len(), 1);
    assert!(engine.0.is_empty());
    assert_eq!(
        action.status.as_deref(),
        Some("257 slice regions exceed the maximum of 256")
    );
}

#[test]
fn slicing_without_an_interior_marker_is_a_clean_noop() {
    let mut arrangement = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut arrangement, 0, 0, 1_000);
    arrangement.tracks[0].clips[0]
        .transient_markers
        .replace_suggestions([0, 1_000]);
    let mut engine = RecordingEngine::default();

    let action = arrangement.update(
        ArrangementMsg::SliceAudioClipAtMarkers {
            track_id,
            clip_id,
            markers: AudioSliceMarkers::Transients,
        },
        &mut engine,
        ArrangementCtx::default(),
    );

    assert!(!action.mark_dirty);
    assert_eq!(arrangement.tracks[0].clips.len(), 1);
    assert!(engine.0.is_empty());
    assert!(ArrangementMsg::SliceAudioClipAtMarkers {
        track_id,
        clip_id,
        markers: AudioSliceMarkers::Transients,
    }
    .defers_project_edit());
}

#[test]
fn split_outside_clip_bounds_is_a_noop() {
    let mut a = arrangement_with_tracks(1);
    let (tid, cid) = add_audio_clip(&mut a, 0, 100, 500);
    let mut engine = RecordingEngine::default();
    a.run(|state, _, _| {
        state
            .editor
            .op_split_audio_clip(&mut engine, ArrangementCtx::default(), tid, cid, 50)
    });
    assert_eq!(a.tracks[0].clips.len(), 1);
    assert!(engine.0.is_empty());
}

#[test]
fn slicing_a_clip_switched_off_leaves_the_notes_switched_off() {
    let mut arrangement = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut arrangement, 0, 0, 1_000);
    let original = &mut arrangement.tracks[0].clips[0];
    original.muted = true;
    original.transient_markers.replace_suggestions([500]);
    let audio = Arc::clone(&original.audio);
    let source = original.source.clone();

    let action = arrangement.update(
        ArrangementMsg::SliceAudioClipToDrumRack {
            track_id,
            clip_id,
            markers: AudioSliceMarkers::Transients,
            source,
            audio,
        },
        &mut RecordingEngine::default(),
        ArrangementCtx {
            samples_per_beat: 100.0,
            ..ArrangementCtx::default()
        },
    );

    let drum_track = action.replay_project_track.expect("new Project Track");
    assert!(arrangement.find_track(drum_track).unwrap().note_clips[0].muted);
}
