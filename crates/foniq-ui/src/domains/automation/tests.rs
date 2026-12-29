use super::super::test_support::RecordingEngine;
use super::*;
use foniq_core::id::EffectId;

fn track() -> (ProjectTracksState, TimelineEditorState, TrackId) {
    let track = ProjectTrack::new(TrackId::new(), "T1".to_string(), 0);
    let track_id = track.id;
    let mut project_tracks = ProjectTracksState::default();
    project_tracks.tracks.push(track);
    let mut timeline = TimelineEditorState::default();
    timeline.ensure(track_id);
    (project_tracks, timeline, track_id)
}

#[test]
fn add_lane_syncs_and_expands() {
    let mut a = AutomationState::default();
    let mut engine = RecordingEngine::default();
    let (mut tracks, mut timeline, tid) = track();
    a.update(
        AutomationMsg::AddLane {
            track_id: tid,
            target: AutomationTarget::TrackGain,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    assert_eq!(timeline.get(tid).unwrap().automation.len(), 1);
    assert!(a.expanded.contains(&tid));
    assert!(matches!(
        engine.0[0],
        EngineCommand::SetAutomationLane { .. }
    ));

    // Duplicate target refused.
    let action = a.update(
        AutomationMsg::AddLane {
            track_id: tid,
            target: AutomationTarget::TrackGain,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    assert_eq!(timeline.get(tid).unwrap().automation.len(), 1);
    assert!(action.status.unwrap().contains("already"));
}

#[test]
fn removing_an_earlier_point_keeps_the_selected_one() {
    let mut a = AutomationState::default();
    let mut engine = RecordingEngine::default();
    let (mut tracks, mut timeline, tid) = track();
    a.update(
        AutomationMsg::AddLane {
            track_id: tid,
            target: AutomationTarget::TrackGain,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    let lane_id = timeline.get(tid).unwrap().automation[0].id;
    for beat in [1.0, 2.0, 3.0] {
        a.update(
            AutomationMsg::AddPoint {
                track_id: tid,
                lane_id,
                beat,
                value: 0.5,
            },
            &mut engine,
            &mut tracks,
            &mut timeline,
        );
    }
    a.update(
        AutomationMsg::SelectPoint {
            track_id: tid,
            lane_id,
            index: Some(2),
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );

    a.update(
        AutomationMsg::RemovePoint {
            track_id: tid,
            lane_id,
            index: 1,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    a.update(
        AutomationMsg::DeleteSelectedPoint,
        &mut engine,
        &mut tracks,
        &mut timeline,
    );

    let beats: Vec<f64> = timeline.get(tid).unwrap().automation[0]
        .points
        .iter()
        .map(|point| point.beat)
        .collect();
    assert_eq!(beats, [0.0, 3.0]);
}

#[test]
fn point_lifecycle_add_move_delete() {
    let mut a = AutomationState::default();
    let mut engine = RecordingEngine::default();
    let (mut tracks, mut timeline, tid) = track();
    a.update(
        AutomationMsg::AddLane {
            track_id: tid,
            target: AutomationTarget::TrackGain,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    let lane_id = timeline.get(tid).unwrap().automation[0].id;

    a.update(
        AutomationMsg::AddPoint {
            track_id: tid,
            lane_id,
            beat: 8.0,
            value: 0.25,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    a.update(
        AutomationMsg::AddPoint {
            track_id: tid,
            lane_id,
            beat: 0.0,
            value: 1.0,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    let beats: Vec<f64> = timeline.get(tid).unwrap().automation[0]
        .points
        .iter()
        .map(|p| p.beat)
        .collect();
    assert_eq!(beats, vec![0.0, 8.0]);
    assert_eq!(a.selected, Some((tid, lane_id, 0)));

    // Drag point 0 past point 1: selection follows to the end.
    a.update(
        AutomationMsg::MovePoint {
            track_id: tid,
            lane_id,
            index: 0,
            beat: 16.0,
            value: 0.5,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    let beats: Vec<f64> = timeline.get(tid).unwrap().automation[0]
        .points
        .iter()
        .map(|p| p.beat)
        .collect();
    assert_eq!(beats, vec![8.0, 16.0]);
    assert_eq!(a.selected, Some((tid, lane_id, 1)));

    // Delete key removes the selected point.
    a.update(
        AutomationMsg::DeleteSelectedPoint,
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    assert_eq!(timeline.get(tid).unwrap().automation[0].points.len(), 1);
    assert_eq!(a.selected, None);
}

#[test]
fn track_mute_points_are_binary_and_curve_edits_are_ignored() {
    let mut automation = AutomationState::default();
    let mut engine = RecordingEngine::default();
    let (mut tracks, mut timeline, track_id) = track();
    automation.update(
        AutomationMsg::AddLane {
            track_id,
            target: AutomationTarget::TrackMute,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    let lane_id = timeline.get(track_id).unwrap().automation[0].id;
    automation.update(
        AutomationMsg::AddPoint {
            track_id,
            lane_id,
            beat: 4.0,
            value: 0.7,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    automation.update(
        AutomationMsg::SetCurve {
            track_id,
            lane_id,
            index: 0,
            curve: 1.0,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );

    let lane = &timeline.get(track_id).unwrap().automation[0];
    assert_eq!(lane.value_at(4.0), Some(1.0));
    assert!(lane.points.iter().all(|point| point.curve == 0.0));
}

#[test]
fn reenable_clears_visible_override_and_notifies_the_engine() {
    let mut automation = AutomationState::default();
    let mut engine = RecordingEngine::default();
    let (mut tracks, mut timeline, track_id) = track();
    automation.set_override(track_id, AutomationTarget::TrackMute, true);
    assert!(automation.is_overridden(track_id, AutomationTarget::TrackMute));

    automation.update(
        AutomationMsg::ReenableAutomation {
            track_id,
            target: AutomationTarget::TrackMute,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );

    assert!(!automation.is_overridden(track_id, AutomationTarget::TrackMute));
    assert!(matches!(
        engine.0.last(),
        Some(EngineCommand::SetAutomationOverride {
            track_id: event_track,
            target: AutomationTarget::TrackMute,
            overridden: false,
        }) if *event_track == track_id
    ));
}

#[test]
fn remove_lane_clears_engine_and_selection() {
    let mut a = AutomationState::default();
    let mut engine = RecordingEngine::default();
    let (mut tracks, mut timeline, tid) = track();
    a.update(
        AutomationMsg::AddLane {
            track_id: tid,
            target: AutomationTarget::TrackPan,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    let lane_id = timeline.get(tid).unwrap().automation[0].id;
    a.selected = Some((tid, lane_id, 0));
    a.update(
        AutomationMsg::RemoveLane {
            track_id: tid,
            lane_id,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    assert!(timeline.get(tid).unwrap().automation.is_empty());
    assert_eq!(a.selected, None);
    assert!(matches!(
        engine.0.last(),
        Some(EngineCommand::RemoveAutomationLane { .. })
    ));
}

#[test]
fn values_clamp_to_unit_range() {
    let mut a = AutomationState::default();
    let mut engine = RecordingEngine::default();
    let (mut tracks, mut timeline, tid) = track();
    a.update(
        AutomationMsg::AddLane {
            track_id: tid,
            target: AutomationTarget::TrackGain,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    let lane_id = timeline.get(tid).unwrap().automation[0].id;
    a.update(
        AutomationMsg::AddPoint {
            track_id: tid,
            lane_id,
            beat: -3.0,
            value: 7.0,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    let p = timeline.get(tid).unwrap().automation[0].points[0];
    assert_eq!(p.beat, 0.0);
    assert_eq!(p.value, 1.0);
}

#[test]
fn a_repeated_clip_follows_edits_of_its_first_pass() {
    let mut a = AutomationState::default();
    let mut engine = RecordingEngine::default();
    let (mut tracks, mut timeline, tid) = track();
    let mut send = |msg, engine: &mut RecordingEngine, timeline: &mut _| {
        a.update(msg, engine, &mut tracks, timeline)
    };
    let add = AutomationMsg::AddLane {
        track_id: tid,
        target: AutomationTarget::TrackGain,
    };
    send(add, &mut engine, &mut timeline);
    let lane_id = timeline.get(tid).unwrap().automation[0].id;
    let clip = |edit| AutomationMsg::Clip {
        track_id: tid,
        lane_id,
        edit,
    };
    let make = clip(ClipEdit::Make {
        start_beat: 0.0,
        end_beat: 2.0,
    });
    send(make, &mut engine, &mut timeline);
    let longer = clip(ClipEdit::Resize {
        index: 0,
        length_beats: 6.0,
    });
    send(longer, &mut engine, &mut timeline);
    engine.0.clear();

    let point = AutomationMsg::AddPoint {
        track_id: tid,
        lane_id,
        beat: 1.0,
        value: 0.25,
    };
    send(point, &mut engine, &mut timeline);

    let lane = &timeline.get(tid).unwrap().automation[0];
    for beat in [1.0, 3.0, 5.0] {
        assert!((lane.value_at(beat).unwrap() - 0.25).abs() < 1e-3, "{beat}");
    }
    assert_eq!(engine.0.len(), 1, "one edit is one engine sync");
    assert!(clip(ClipEdit::Delete { index: 0 }).marks_dirty());
}

/// A lane of `target` on `tid` holding a ramp, made a Clip of 0..4.
fn lane_with_a_clip(
    a: &mut AutomationState,
    engine: &mut RecordingEngine,
    tracks: &mut ProjectTracksState,
    timeline: &mut TimelineEditorState,
    tid: TrackId,
    target: AutomationTarget,
) -> LaneId {
    let mut send = |msg| a.update(msg, engine, tracks, timeline);
    send(AutomationMsg::AddLane {
        track_id: tid,
        target,
    });
    let lane_id = timeline.get(tid).unwrap().automation[0].id;
    for (beat, value) in [(0.0, 0.0), (4.0, 1.0)] {
        a.update(
            AutomationMsg::AddPoint {
                track_id: tid,
                lane_id,
                beat,
                value,
            },
            engine,
            tracks,
            timeline,
        );
    }
    a.update(
        AutomationMsg::Clip {
            track_id: tid,
            lane_id,
            edit: ClipEdit::Make {
                start_beat: 0.0,
                end_beat: 4.0,
            },
        },
        engine,
        tracks,
        timeline,
    );
    lane_id
}

#[test]
fn the_clip_last_pressed_is_the_one_command_d_duplicates() {
    let mut a = AutomationState::default();
    let mut engine = RecordingEngine::default();
    let (mut tracks, mut timeline, tid) = track();
    let lane_id = lane_with_a_clip(
        &mut a,
        &mut engine,
        &mut tracks,
        &mut timeline,
        tid,
        AutomationTarget::TrackGain,
    );
    // Nothing pressed, nothing duplicated.
    a.update(
        AutomationMsg::DuplicatePickedClip,
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    assert_eq!(timeline.get(tid).unwrap().automation[0].clips.len(), 1);

    let pick = AutomationMsg::PickClip {
        track_id: tid,
        lane_id,
        index: 0,
    };
    assert!(!pick.marks_dirty());
    a.update(pick, &mut engine, &mut tracks, &mut timeline);
    a.update(
        AutomationMsg::DuplicatePickedClip,
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    let lane = &timeline.get(tid).unwrap().automation[0];
    assert_eq!(lane.clips.len(), 2);
    assert_eq!(lane.clips[1].start_beat, 4.0);
    // A stale index is not kept after the Clips changed.
    assert_eq!(a.picked_clip, None);
}

#[test]
fn the_clip_last_pressed_is_the_one_delete_removes() {
    let mut a = AutomationState::default();
    let mut engine = RecordingEngine::default();
    let (mut tracks, mut timeline, tid) = track();
    let lane_id = lane_with_a_clip(
        &mut a,
        &mut engine,
        &mut tracks,
        &mut timeline,
        tid,
        AutomationTarget::TrackGain,
    );
    let pick = AutomationMsg::PickClip {
        track_id: tid,
        lane_id,
        index: 0,
    };
    a.update(pick, &mut engine, &mut tracks, &mut timeline);
    // Both edit the project, so both are saved and undone.
    assert!(AutomationMsg::DeletePickedClip.marks_dirty());
    assert!(AutomationMsg::DuplicatePickedClip.marks_dirty());
    a.update(
        AutomationMsg::DeletePickedClip,
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    assert!(timeline.get(tid).unwrap().automation[0].clips.is_empty());
    assert_eq!(a.picked_clip, None);
}

#[test]
fn a_copied_send_clip_gives_the_other_track_its_send() {
    let mut a = AutomationState::default();
    let mut engine = RecordingEngine::default();
    let (mut tracks, mut timeline, tid) = track();
    let other = ProjectTrack::new(TrackId::new(), "T2".to_string(), 1);
    let other_id = other.id;
    tracks.tracks.push(other);
    let bus_id = TrackId::new();
    let lane_id = lane_with_a_clip(
        &mut a,
        &mut engine,
        &mut tracks,
        &mut timeline,
        tid,
        AutomationTarget::Send { bus_id },
    );
    engine.0.clear();

    a.update(
        AutomationMsg::CopyClipToTrack {
            track_id: tid,
            lane_id,
            index: 0,
            to_track: other_id,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );

    assert!(matches!(
        engine.0.first(),
        Some(EngineCommand::SetSend { track_id, .. }) if *track_id == other_id
    ));
}

#[test]
fn a_clip_copies_to_the_same_lane_of_another_track_and_not_to_a_device() {
    let mut a = AutomationState::default();
    let mut engine = RecordingEngine::default();
    let (mut tracks, mut timeline, tid) = track();
    let other = ProjectTrack::new(TrackId::new(), "T2".to_string(), 1);
    let other_id = other.id;
    tracks.tracks.push(other);
    timeline.ensure(other_id);
    let lane_id = lane_with_a_clip(
        &mut a,
        &mut engine,
        &mut tracks,
        &mut timeline,
        tid,
        AutomationTarget::TrackPan,
    );
    engine.0.clear();
    let copy = |to_track| AutomationMsg::CopyClipToTrack {
        track_id: tid,
        lane_id,
        index: 0,
        to_track,
    };
    assert!(copy(other_id).marks_dirty());
    a.update(copy(other_id), &mut engine, &mut tracks, &mut timeline);

    let made = &timeline.get(other_id).unwrap().automation;
    assert_eq!(made.len(), 1, "the lane the target lacked was made");
    assert_eq!(made[0].target, AutomationTarget::TrackPan);
    assert_eq!(made[0].clips.len(), 1);
    assert!((made[0].value_at(2.0).unwrap() - 0.5).abs() < 1e-3);
    assert_eq!(engine.0.len(), 1, "one copy is one engine sync");
    // The source is as it was, and the same track or a stranger is refused.
    assert_eq!(timeline.get(tid).unwrap().automation[0].clips.len(), 1);
    engine.0.clear();
    a.update(copy(tid), &mut engine, &mut tracks, &mut timeline);
    a.update(
        copy(TrackId::new()),
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    assert!(engine.0.is_empty());

    // A parameter of a device means nothing on another track.
    let device = EffectId::new();
    let target = AutomationTarget::EffectParam {
        effect_id: device,
        param_index: 0,
    };
    assert!(!copies_between_tracks(target));
    // It does copy to a track with the same instrument.
    let synth = |name: &str| {
        let mut track = ProjectTrack::new(TrackId::new(), name.to_string(), 0);
        track.instrument_kind = Some(foniq_core::midi::InstrumentKind::Sampler);
        track
    };
    let bare = ProjectTrack::new(TrackId::new(), "bare".to_string(), 0);
    let parameter = AutomationTarget::InstrumentParam { param_index: 1 };
    assert_eq!(
        target_on_track(parameter, &synth("a"), &synth("b")),
        Some(parameter)
    );
    assert_eq!(target_on_track(parameter, &synth("a"), &bare), None);
    assert!(copies_between_tracks(AutomationTarget::TrackGain));
    assert!(copies_between_tracks(AutomationTarget::Send {
        bus_id: TrackId::new()
    }));
}

#[test]
fn pencil_draw_inserts_a_whole_stroke_in_beat_order_with_one_sync() {
    let mut a = AutomationState::default();
    let mut engine = RecordingEngine::default();
    let (mut tracks, mut timeline, tid) = track();
    a.update(
        AutomationMsg::AddLane {
            track_id: tid,
            target: AutomationTarget::TrackGain,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    let lane_id = timeline.get(tid).unwrap().automation[0].id;
    engine.0.clear();

    // A freehand stroke, out of order and with a revisited beat.
    let action = a.update(
        AutomationMsg::PencilDraw {
            track_id: tid,
            lane_id,
            points: vec![(8.0, 0.2), (2.0, 0.8), (4.0, 0.5), (2.0, 0.9)],
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    let lane = &timeline.get(tid).unwrap().automation[0];
    let beats: Vec<(f64, f32)> = lane.points.iter().map(|p| (p.beat, p.value)).collect();
    // The seed point at beat 0 stays first; the revisited beat keeps the
    // last value drawn.
    assert_eq!(beats, vec![(0.0, 0.5), (2.0, 0.9), (4.0, 0.5), (8.0, 0.2)]);
    assert_eq!(
        engine
            .0
            .iter()
            .filter(|c| matches!(c, EngineCommand::SetAutomationLane { .. }))
            .count(),
        1,
        "one stroke is one engine sync"
    );
    assert_eq!(a.selected, Some((tid, lane_id, 3)));
    // The stroke drew three beats (the revisited one counts once), on a
    // lane that already held its seed point.
    assert_eq!(action.status.as_deref(), Some("Drew 3 points"));
    assert!(AutomationMsg::PencilDraw {
        track_id: tid,
        lane_id,
        points: vec![]
    }
    .marks_dirty());
}

#[test]
fn a_drawn_shape_takes_the_place_of_the_points_it_covers() {
    let mut a = AutomationState::default();
    let mut engine = RecordingEngine::default();
    let (mut tracks, mut timeline, tid) = track();
    a.update(
        AutomationMsg::AddLane {
            track_id: tid,
            target: AutomationTarget::TrackGain,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    let lane_id = timeline.get(tid).unwrap().automation[0].id;
    for message in [
        AutomationMsg::PencilDraw {
            track_id: tid,
            lane_id,
            points: vec![(2.0, 0.9), (3.0, 0.1), (9.0, 0.4)],
        },
        AutomationMsg::ShapeDraw {
            track_id: tid,
            lane_id,
            points: vec![(1.0, 0.2), (4.0, 0.8)],
        },
    ] {
        assert!(message.marks_dirty());
        a.update(message, &mut engine, &mut tracks, &mut timeline);
    }

    let beats: Vec<f64> = timeline.get(tid).unwrap().automation[0]
        .points
        .iter()
        .map(|point| point.beat)
        .collect();
    // A point on each side of the shape keeps the curve around it.
    assert_eq!(beats, vec![0.0, 0.999, 1.0, 4.0, 4.001, 9.0]);
}

#[test]
fn pencil_draw_clamps_stepped_lanes_to_zero_and_one() {
    let mut a = AutomationState::default();
    let mut engine = RecordingEngine::default();
    let (mut tracks, mut timeline, tid) = track();
    a.update(
        AutomationMsg::AddLane {
            track_id: tid,
            target: AutomationTarget::TrackMute,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    let lane_id = timeline.get(tid).unwrap().automation[0].id;
    a.update(
        AutomationMsg::PencilDraw {
            track_id: tid,
            lane_id,
            points: vec![(1.0, 0.7), (2.0, 0.2)],
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    let values: Vec<f32> = timeline.get(tid).unwrap().automation[0]
        .points
        .iter()
        .map(|p| p.value)
        .collect();
    // The unmuted seed point at beat 0, then the stroke's clamped steps.
    assert_eq!(values, vec![0.0, 1.0, 0.0]);
}

#[test]
fn lane_height_drag_previews_then_commits_clamped_and_persisted() {
    let mut a = AutomationState::default();
    let mut engine = RecordingEngine::default();
    let (mut tracks, mut timeline, tid) = track();
    a.update(
        AutomationMsg::AddLane {
            track_id: tid,
            target: AutomationTarget::TrackGain,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    let lane_id = timeline.get(tid).unwrap().automation[0].id;

    assert_eq!(a.lane_height(lane_id), lane_height_default());
    let preview = a.update(
        AutomationMsg::PreviewLaneHeight {
            lane_id,
            height: 500.0,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    assert_eq!(a.lane_height(lane_id), LANE_HEIGHT_MAX);
    assert!(!preview.persist_settings, "a preview is not persisted");
    assert!(!AutomationMsg::PreviewLaneHeight {
        lane_id,
        height: 1.0
    }
    .marks_dirty());

    let commit = a.update(
        AutomationMsg::SetLaneHeight {
            lane_id,
            height: 4.0,
        },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    assert_eq!(a.lane_height(lane_id), LANE_HEIGHT_MIN);
    assert!(commit.persist_settings);
    assert!(!AutomationMsg::SetLaneHeight {
        lane_id,
        height: 1.0
    }
    .marks_dirty());

    // Round-trips through the saved form.
    let saved = a.saved_lane_heights();
    assert_eq!(saved, vec![(lane_id, LANE_HEIGHT_MIN)]);
    let mut b = AutomationState::default();
    b.set_saved_lane_heights(saved);
    assert_eq!(b.lane_height(lane_id), LANE_HEIGHT_MIN);
}

#[test]
fn pencil_mode_toggles_per_lane() {
    let mut a = AutomationState::default();
    let lane = LaneId::new();
    assert!(!a.pencil_active(lane));
    let mut engine = RecordingEngine::default();
    let (mut tracks, mut timeline, _tid) = track();
    a.update(
        AutomationMsg::TogglePencil { lane_id: lane },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    assert!(a.pencil_active(lane));
    a.update(
        AutomationMsg::TogglePencil { lane_id: lane },
        &mut engine,
        &mut tracks,
        &mut timeline,
    );
    assert!(!a.pencil_active(lane));
}

#[test]
fn device_slots_resolve_to_their_automation_target() {
    use crate::domains::device_params::DeviceSlot;
    use crate::state::UiEffect;
    use foniq_core::effect::EffectType;

    let mut track = ProjectTrack::new(TrackId::new(), "T".into(), 0);
    let native_id = EffectId::new();
    track.effects.push(UiEffect {
        grid: None,
        rack: None,
        id: native_id,
        effect_type: EffectType::Gain,
        bypass: false,
        params: vec![],
        descriptors: &[],
        plugin_name: None,
        has_plugin_gui: false,
        plugin_ref: None,
        sidechains: vec![],
        inactive_sidechains: vec![],
        external_inputs: vec![],
        reconfiguration_failed: false,
        latency_samples: None,
    });
    let plugin_id = EffectId::new();
    track.effects.push(UiEffect {
        grid: None,
        rack: None,
        id: plugin_id,
        effect_type: EffectType::Gain,
        bypass: false,
        params: vec![],
        descriptors: &[],
        plugin_name: Some("Some Plug".into()),
        has_plugin_gui: false,
        plugin_ref: None,
        sidechains: vec![],
        inactive_sidechains: vec![],
        external_inputs: vec![],
        reconfiguration_failed: false,
        latency_samples: None,
    });
    track.instrument_kind = Some(foniq_core::midi::InstrumentKind::FmSynth);

    assert_eq!(
        automation_target_for(&DeviceSlot::Effect(native_id), 2, &track),
        Some(AutomationTarget::EffectParam {
            effect_id: native_id,
            param_index: 2,
        })
    );
    assert_eq!(
        automation_target_for(&DeviceSlot::Effect(plugin_id), 3, &track),
        Some(AutomationTarget::PluginParam {
            effect_id: Some(plugin_id),
            param_id: 3,
        })
    );
    assert_eq!(
        automation_target_for(&DeviceSlot::Instrument, 1, &track),
        Some(AutomationTarget::InstrumentParam { param_index: 1 })
    );
    track.plugin_instrument_name = Some("Plug Synth".into());
    assert_eq!(
        automation_target_for(&DeviceSlot::Instrument, 1, &track),
        Some(AutomationTarget::PluginParam {
            effect_id: None,
            param_id: 1,
        })
    );
    assert_eq!(
        automation_target_for(&DeviceSlot::DrumPad(0), 0, &track),
        None
    );
}
