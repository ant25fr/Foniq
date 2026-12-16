//! Audio marker and slicing tests: markers and splits.

use super::*;

#[test]
fn split_audio_clip_replaces_clip_with_two_halves() {
    let mut a = arrangement_with_tracks(1);
    let (tid, cid) = add_audio_clip(&mut a, 0, 0, 1000);
    let mut engine = RecordingEngine::default();
    a.tracks[0].clips[0].fades =
        foniq_core::track::ClipFades::new(100, 200, 1000).linked_fade_out(200, ClipId::new(), 1000);
    a.run(|state, _, _| {
        state
            .editor
            .op_split_audio_clip(&mut engine, ArrangementCtx::default(), tid, cid, 400)
    });
    assert_eq!(a.tracks[0].clips.len(), 2);
    assert_eq!(a.tracks[0].clips[0].duration, 400);
    assert_eq!(a.tracks[0].clips[1].duration, 600);
    assert_eq!(a.tracks[0].clips[1].position, 400);
    assert_eq!(a.tracks[0].clips[1].source_offset, 400);
    assert_eq!(a.tracks[0].clips[0].fades.fade_in_frames(), 100);
    assert_eq!(a.tracks[0].clips[0].fades.fade_out_frames(), 0);
    assert_eq!(a.tracks[0].clips[1].fades.fade_in_frames(), 0);
    assert_eq!(a.tracks[0].clips[1].fades.fade_out_frames(), 200);
    assert!(a.tracks[0].clips[0].fades.crossfade_out_to().is_none());
    assert!(a.tracks[0].clips[1].fades.crossfade_out_to().is_none());
    assert!(engine
        .0
        .iter()
        .any(|command| matches!(command, EngineCommand::RemoveClip(..))));
}

#[test]
fn reverse_toggle_updates_the_clip_and_engine_without_touching_its_audio() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut a, 0, 0, 1000);
    let original_audio = Arc::clone(&a.tracks[0].clips[0].audio);
    let mut engine = RecordingEngine::default();

    a.update(
        ArrangementMsg::ToggleClipReverse(track_id, clip_id),
        &mut engine,
        ArrangementCtx::default(),
    );

    assert_eq!(
        a.tracks[0].clips[0].playback_direction,
        ClipPlaybackDirection::Reverse
    );
    assert!(Arc::ptr_eq(&original_audio, &a.tracks[0].clips[0].audio));
    assert!(matches!(
        engine.0.last(),
        Some(EngineCommand::SetClipPlaybackDirection {
            track_id: command_track,
            clip_id: command_clip,
            direction: ClipPlaybackDirection::Reverse,
        }) if *command_track == track_id && *command_clip == clip_id
    ));

    a.update(
        ArrangementMsg::ToggleClipReverse(track_id, clip_id),
        &mut engine,
        ArrangementCtx::default(),
    );
    assert_eq!(
        a.tracks[0].clips[0].playback_direction,
        ClipPlaybackDirection::Forward
    );
}

#[test]
fn transient_marker_edits_are_explicit_clamped_and_do_not_touch_audio() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut a, 0, 0, 1000);
    a.tracks[0].clips[0].source_offset = 100;
    let original_audio = Arc::clone(&a.tracks[0].clips[0].audio);
    let mut engine = RecordingEngine::default();

    let added = a.update(
        ArrangementMsg::AddTransientMarker {
            track_id,
            clip_id,
            source_frame: 10,
        },
        &mut engine,
        ArrangementCtx::default(),
    );
    assert!(added.mark_dirty);
    assert_eq!(
        a.tracks[0].clips[0].transient_markers.as_slice(),
        &[TransientMarker::new(100, TransientMarkerKind::Authored)]
    );
    assert_eq!(a.selected_transient_marker, Some((track_id, clip_id, 100)));
    assert!(Arc::ptr_eq(&original_audio, &a.tracks[0].clips[0].audio));
    assert!(engine.0.is_empty());

    let moved = a.update(
        ArrangementMsg::MoveTransientMarker {
            track_id,
            clip_id,
            from: 100,
            to: 240,
        },
        &mut engine,
        ArrangementCtx::default(),
    );
    assert!(moved.mark_dirty);
    assert_eq!(
        a.tracks[0].clips[0].transient_markers.as_slice(),
        &[TransientMarker::new(240, TransientMarkerKind::Authored)]
    );

    let removed = a.update(
        ArrangementMsg::RemoveTransientMarker {
            track_id,
            clip_id,
            source_frame: 240,
        },
        &mut engine,
        ArrangementCtx::default(),
    );
    assert!(removed.mark_dirty);
    assert!(a.tracks[0].clips[0].transient_markers.is_empty());
    assert_eq!(a.selected_transient_marker, None);
}

#[test]
fn detection_replaces_suggestions_but_preserves_authored_transient_markers() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut a, 0, 0, 1000);
    let markers = &mut a.tracks[0].clips[0].transient_markers;
    markers.add_authored(250);
    markers.replace_suggestions([100, 400]);
    let mut engine = RecordingEngine::default();

    let action = a.update(
        ArrangementMsg::ReplaceDetectedTransientMarkers {
            track_id,
            clip_id,
            source_frames: vec![700, 250, 300, 300],
        },
        &mut engine,
        ArrangementCtx::default(),
    );

    assert!(action.mark_dirty);
    assert_eq!(
        a.tracks[0].clips[0].transient_markers.as_slice(),
        &[
            TransientMarker::new(250, TransientMarkerKind::Authored),
            TransientMarker::new(300, TransientMarkerKind::Suggested),
            TransientMarker::new(700, TransientMarkerKind::Suggested),
        ]
    );
    assert!(engine.0.is_empty());
}

#[test]
fn repeated_detection_reports_completion_without_dirtying_the_project() {
    let mut arrangement = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut arrangement, 0, 0, 1_000);
    arrangement.tracks[0].clips[0]
        .transient_markers
        .replace_suggestions([300, 700]);
    let mut engine = RecordingEngine::default();

    let action = arrangement.update(
        ArrangementMsg::ReplaceDetectedTransientMarkers {
            track_id,
            clip_id,
            source_frames: vec![300, 700],
        },
        &mut engine,
        ArrangementCtx::default(),
    );

    assert!(!action.mark_dirty);
    assert_eq!(
        action.status.as_deref(),
        Some("Detected 2 Transient Markers (no change)")
    );
    assert!(engine.0.is_empty());
}

#[test]
fn warp_marker_edits_keep_fixed_boundaries_and_sync_the_engine() {
    let mut arrangement = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut arrangement, 0, 0, 1_000);
    let mut engine = RecordingEngine::default();

    let added = arrangement.update(
        ArrangementMsg::AddWarpMarker {
            track_id,
            clip_id,
            source_frame: 250,
            timeline_frame: 250,
        },
        &mut engine,
        ArrangementCtx::default(),
    );
    assert!(added.mark_dirty);
    assert_eq!(
        arrangement.tracks[0].clips[0].warp_markers.as_slice(),
        &[
            WarpMarker::new(0, 0),
            WarpMarker::new(250, 250),
            WarpMarker::new(1_000, 1_000),
        ]
    );

    arrangement.update(
        ArrangementMsg::AddWarpMarker {
            track_id,
            clip_id,
            source_frame: 750,
            timeline_frame: 750,
        },
        &mut engine,
        ArrangementCtx::default(),
    );
    let moved = arrangement.update(
        ArrangementMsg::MoveWarpMarker {
            track_id,
            clip_id,
            source_frame: 250,
            timeline_frame: 900,
        },
        &mut engine,
        ArrangementCtx::default(),
    );
    assert!(moved.mark_dirty);
    assert_eq!(
        arrangement.tracks[0].clips[0].warp_markers.as_slice()[1],
        WarpMarker::new(250, 749)
    );
    assert!(matches!(
        engine.0.last(),
        Some(EngineCommand::SetClipWarpMarkers { track_id: tid, clip_id: cid, .. })
            if *tid == track_id && *cid == clip_id
    ));

    let removed = arrangement.update(
        ArrangementMsg::RemoveWarpMarker {
            track_id,
            clip_id,
            source_frame: 250,
        },
        &mut engine,
        ArrangementCtx::default(),
    );
    assert!(removed.mark_dirty);
    assert_eq!(
        arrangement.tracks[0].clips[0].warp_markers.interior(),
        &[WarpMarker::new(750, 750)]
    );
}

#[test]
fn adding_the_first_warp_marker_pulls_the_loop_back_into_the_clip_window() {
    let mut arrangement = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut arrangement, 0, 0, 4_000);
    let original = &mut arrangement.tracks[0].clips[0];
    original.source_offset = 1_000;
    original.duration = 1_000;
    original.start_marker = 1_000;
    original.loop_enabled = true;
    // Without Warp Markers the loop may begin before the clip's window;
    // the first marker anchors it to the window.
    original.loop_start = 500;
    original.loop_end = 1_500;
    let mut engine = RecordingEngine::default();

    let added = arrangement.update(
        ArrangementMsg::AddWarpMarker {
            track_id,
            clip_id,
            source_frame: 1_500,
            timeline_frame: 500,
        },
        &mut engine,
        ArrangementCtx::default(),
    );

    assert!(added.mark_dirty);
    let clip = &arrangement.tracks[0].clips[0];
    assert_eq!(
        (clip.loop_start, clip.loop_end),
        (1_000, 1_500),
        "the loop must start at the clip's window, as a resize would clamp it"
    );
    assert_eq!(clip.loop_content_start(), 1_000);
}

#[test]
fn adding_the_first_warp_marker_resets_a_loop_left_wholly_before_the_window() {
    let mut arrangement = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut arrangement, 0, 0, 4_000);
    let original = &mut arrangement.tracks[0].clips[0];
    original.source_offset = 1_000;
    original.duration = 1_000;
    original.start_marker = 1_000;
    original.loop_enabled = true;
    original.loop_start = 500;
    original.loop_end = 900;
    let mut engine = RecordingEngine::default();

    arrangement.update(
        ArrangementMsg::AddWarpMarker {
            track_id,
            clip_id,
            source_frame: 1_500,
            timeline_frame: 500,
        },
        &mut engine,
        ArrangementCtx::default(),
    );

    let clip = &arrangement.tracks[0].clips[0];
    assert_eq!(
        (clip.loop_start, clip.loop_end),
        (1_000, 2_000),
        "a loop that no longer fits becomes the clip's window"
    );
}

#[test]
fn adding_a_warp_marker_where_one_sits_reports_it_instead_of_staying_silent() {
    let mut arrangement = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut arrangement, 0, 0, 1_000);
    let mut engine = RecordingEngine::default();
    arrangement.update(
        ArrangementMsg::AddWarpMarker {
            track_id,
            clip_id,
            source_frame: 250,
            timeline_frame: 250,
        },
        &mut engine,
        ArrangementCtx::default(),
    );
    engine.0.clear();

    let refused = arrangement.update(
        ArrangementMsg::AddWarpMarker {
            track_id,
            clip_id,
            source_frame: 250,
            timeline_frame: 250,
        },
        &mut engine,
        ArrangementCtx::default(),
    );

    assert!(!refused.mark_dirty);
    assert_eq!(
        refused.status.as_deref(),
        Some("This Transient already carries a Warp Marker")
    );
    assert!(engine.0.is_empty());
}

#[test]
fn reverse_changes_marker_display_order_without_changing_source_positions() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut a, 0, 0, 1000);
    a.tracks[0].clips[0]
        .transient_markers
        .replace_suggestions([100, 900]);
    let before = a.tracks[0].clips[0].transient_markers.clone();
    let mut engine = RecordingEngine::default();

    a.update(
        ArrangementMsg::ToggleClipReverse(track_id, clip_id),
        &mut engine,
        ArrangementCtx::default(),
    );

    assert_eq!(a.tracks[0].clips[0].transient_markers, before);
}

#[test]
fn splitting_a_reversed_clip_preserves_both_audible_fragments() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut a, 0, 0, 1000);
    let original = &mut a.tracks[0].clips[0];
    original.playback_direction = ClipPlaybackDirection::Reverse;
    original
        .transient_markers
        .replace_suggestions([100, 650, 900]);
    let expected: Vec<_> = (0..original.duration)
        .map(|frame| original.source_frame_at(frame))
        .collect();
    let mut engine = RecordingEngine::default();

    a.run(|state, _, _| {
        state.editor.op_split_audio_clip(
            &mut engine,
            ArrangementCtx::default(),
            track_id,
            clip_id,
            400,
        )
    });

    let mut halves: Vec<_> = a.tracks[0].clips.iter().collect();
    halves.sort_by_key(|clip| clip.position);
    let actual: Vec<_> = halves
        .iter()
        .flat_map(|clip| (0..clip.duration).map(|frame| clip.source_frame_at(frame)))
        .collect();
    assert_eq!(actual, expected);
    assert_eq!(halves[0].source_offset, 600);
    assert_eq!(halves[1].source_offset, 0);
    assert_eq!(
        halves[0]
            .transient_markers
            .as_slice()
            .iter()
            .map(|marker| marker.source_frame())
            .collect::<Vec<_>>(),
        vec![650, 900]
    );
    assert_eq!(
        halves[1]
            .transient_markers
            .as_slice()
            .iter()
            .map(|marker| marker.source_frame())
            .collect::<Vec<_>>(),
        vec![100]
    );
}

#[test]
fn splitting_a_piecewise_warped_clip_preserves_the_complete_audible_map() {
    let mut arrangement = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut arrangement, 0, 0, 1_000);
    assert!(arrangement.tracks[0].clips[0]
        .warp_markers
        .add(250, 500, 0, 1_000, 1_000));
    let expected: Vec<_> = (0..1_000)
        .map(|frame| arrangement.tracks[0].clips[0].source_frame_at(frame))
        .collect();
    let mut engine = RecordingEngine::default();

    arrangement.run(|state, _, _| {
        state.editor.op_split_audio_clip(
            &mut engine,
            ArrangementCtx::default(),
            track_id,
            clip_id,
            400,
        )
    });

    let mut fragments: Vec<_> = arrangement.tracks[0].clips.iter().collect();
    fragments.sort_by_key(|clip| clip.position);
    let actual: Vec<_> = fragments
        .iter()
        .flat_map(|clip| (0..clip.duration).map(|frame| clip.source_frame_at(frame)))
        .collect();
    assert_eq!(actual, expected);
    assert_eq!(fragments[0].source_offset, 0);
    assert_eq!(fragments[0].source_end(), 200);
    assert_eq!(fragments[1].source_offset, 200);
    assert_eq!(fragments[1].source_end(), 1_000);
}

#[test]
fn splitting_a_looped_piecewise_warp_preserves_repetitions_and_phase() {
    let mut arrangement = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut arrangement, 0, 0, 2_000);
    let original = &mut arrangement.tracks[0].clips[0];
    original.loop_enabled = true;
    original.loop_start = 0;
    original.loop_end = 1_000;
    assert!(original.warp_markers.add(250, 500, 0, 1_000, 1_000));
    let expected: Vec<_> = (0..original.duration)
        .map(|frame| original.source_frame_at(frame))
        .collect();
    let mut engine = RecordingEngine::default();

    arrangement.run(|state, _, _| {
        state.editor.op_split_audio_clip(
            &mut engine,
            ArrangementCtx::default(),
            track_id,
            clip_id,
            750,
        )
    });

    let mut fragments: Vec<_> = arrangement.tracks[0].clips.iter().collect();
    fragments.sort_by_key(|clip| clip.position);
    let actual: Vec<_> = fragments
        .iter()
        .flat_map(|clip| (0..clip.duration).map(|frame| clip.source_frame_at(frame)))
        .collect();
    assert_eq!(actual, expected);
    assert_eq!(fragments[1].source_offset, 0);
    assert_eq!(fragments[1].start_marker, 750);
    assert_eq!(fragments[1].warp_markers, fragments[0].warp_markers);
}
