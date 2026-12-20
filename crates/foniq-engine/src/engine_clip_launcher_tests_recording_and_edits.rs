//! Clip launcher engine tests: recording and edits.

use super::*;

#[test]
fn clip_segments_keep_live_input_and_resample_capture_aligned_across_wraps() {
    let (mut engine, mut commands, _, a, b) = setup();
    launch(
        &mut commands,
        vec![clip(a, 1, &[0.1, 0.2, 0.3], true)],
        MusicalBoundary::Immediate,
    );
    let input = [0.01, 0.02, 0.03, 0.04, 0.05, 0.06, 0.07];
    let mut output = [0.0; 7];
    let mut capture = [0.0; 7];
    engine.process_block(
        AudioProcessBlock::new(&mut output, 1)
            .with_live_input(b.raw(), &input)
            .with_track_output_capture(a.raw(), &mut capture),
    );
    assert_eq!(capture, [0.1, 0.2, 0.3, 0.1, 0.2, 0.3, 0.1]);
    for ((out, source), live) in output.iter().zip(capture).zip(input) {
        assert!((out - source - live).abs() < 1e-6);
    }
}

#[test]
fn live_edit_updates_active_and_queued_sources_without_moving_their_clocks() {
    let (mut engine, mut commands, mut events, a, b) = setup();
    let original = clip(a, 1, &[0.1; 32], true);
    let id = original.clip_id;
    launch(
        &mut commands,
        vec![original, clip(b, 2, &[0.01, 0.02, 0.03, 0.04], true)],
        MusicalBoundary::Immediate,
    );
    engine.process(&mut [0.0; 3], 1);
    let mut relaunch = clip(a, 3, &[0.1; 32], true);
    relaunch.clip_id = id;
    launch(&mut commands, vec![relaunch], MusicalBoundary::OneBar);
    let mut active = clip(a, 4, &[0.2; 32], true);
    active.clip_id = id;
    let mut queued = clip(a, 5, &[0.2; 32], true);
    queued.clip_id = id;
    commands
        .push(EngineCommand::EditClip { active, queued })
        .unwrap();
    let mut output = [0.0; 14];
    engine.process(&mut output, 1);
    for (index, sample) in output.iter().enumerate() {
        let expected = 0.2 + [0.01, 0.02, 0.03, 0.04][(index + 3) % 4];
        assert!((sample - expected).abs() < 1e-6, "frame {index}: {sample}");
    }
    assert_eq!(engine.tracks[0].active_clip.unwrap().position, 1);
    let events: Vec<_> = std::iter::from_fn(|| events.pop().ok()).collect();
    assert!(events.iter().any(|event| matches!(
        event,
        EngineEvent::ClipSourceRefreshed {
            request_id: 4,
            position: 3,
            effective_at_samples: 3,
            ..
        }
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        EngineEvent::ClipTransitioned {
            request_id: 5,
            effective_at_samples: 16,
            ..
        }
    )));
}

#[test]
fn shortening_a_playing_one_shot_past_its_position_finishes_it() {
    let (mut engine, mut commands, _events, a, _) = setup();
    let original = clip(a, 1, &[0.1; 16], false);
    let id = original.clip_id;
    launch(&mut commands, vec![original], MusicalBoundary::Immediate);
    engine.process(&mut [0.0; 6], 1);
    let mut active = clip(a, 2, &[0.2; 4], false);
    active.clip_id = id;
    let mut queued = clip(a, 3, &[0.2; 4], false);
    queued.clip_id = id;
    commands
        .push(EngineCommand::EditClip { active, queued })
        .unwrap();
    let mut output = [0.0; 4];
    engine.process(&mut output, 1);
    assert_eq!(output, [0.0; 4]);
    assert!(engine.tracks[0].active_clip.is_none());
}

#[test]
fn arrange_play_restores_end_of_content_after_clip_performance() {
    let (mut engine, mut commands, _events, a, _) = setup();
    engine.arrangement_audio_length = Some(8);
    launch(
        &mut commands,
        vec![clip(a, 1, &[0.1; 16], true)],
        MusicalBoundary::OneBar,
    );
    engine.process(&mut [0.0; 4], 1);
    assert_eq!(engine.transport.audio_length(), None);
    commands.push(EngineCommand::Play).unwrap();
    engine.process(&mut [0.0; 10], 1);
    assert_eq!(engine.transport.audio_length(), Some(8));
    assert!(!engine.transport.is_playing());
}

#[test]
fn finishing_a_free_take_does_not_resize_a_replacement_clip() {
    let (mut engine, mut commands, _events, track, _) = setup();
    commands
        .push(EngineCommand::ArmClipRecord {
            free_length: true,
            prepared: clip(track, 1, &[0.1; 16], false),
            count_in_bars: 0,
        })
        .unwrap();
    engine.process(&mut [0.0; 4], 1);
    let replacement = clip(track, 2, &[0.2; 32], false);
    let id = replacement.clip_id.unwrap();
    launch(&mut commands, vec![replacement], MusicalBoundary::Immediate);
    engine.process(&mut [0.0; 1], 1);
    commands
        .push(EngineCommand::StopClipRecord { immediate: true })
        .unwrap();
    engine.process(&mut [], 1);
    let active = engine.tracks[0].active_clip.unwrap();
    assert_eq!(active.clip_id, id);
    assert_eq!(active.length, 32);
    assert_eq!(active.position, 1);
    assert!(!active.looping);
}

#[test]
fn blocked_clip_transition_retains_owner_and_engine_truth_is_retried_on_a_tiny_queue() {
    let (mut engine, mut commands, _, a, b) = setup();
    let (events_tx, mut events) = rtrb::RingBuffer::new(1);
    engine.event_tx = events_tx;
    let prepared = clip(a, 1, &[0.1; 32], true);
    let clip_id = prepared.clip_id.unwrap();
    launch(&mut commands, vec![prepared], MusicalBoundary::Immediate);
    engine.process(&mut [0.0; 1], 1);
    assert_eq!(engine.tracks[0].active_clip.unwrap().clip_id, clip_id);
    let mut drops = None;
    let mut recovered = None;
    let mut idle = None;
    let mut transitioned = false;
    for _ in 0..8 {
        while let Ok(event) = events.pop() {
            match event {
                EngineEvent::ClipEventsDropped { total } => drops = Some(total),
                EngineEvent::ClipStateResynced(state) if state.track_id == a => {
                    recovered = Some(state)
                }
                EngineEvent::ClipStateResynced(state) if state.track_id == b => idle = Some(state),
                EngineEvent::ClipTransitioned { .. } => transitioned = true,
                _ => {}
            }
        }
        engine.process(&mut [0.0; 1], 1);
    }
    assert!(
        drops.is_some_and(|total| total > 0),
        "overflow must be observable"
    );
    assert!(
        transitioned,
        "the source owner must reach the UI after backpressure"
    );
    let recovered = recovered.expect("playing state must eventually escape the full queue");
    assert_eq!(recovered.playing.unwrap().clip_id, clip_id);
    assert_eq!(recovered.playing.unwrap().request_id, 1);
    assert!(recovered.queued.is_none());
    assert!(recovered.running);
    assert_eq!(recovered.through_request, 1);
    assert!(idle.unwrap().playing.is_none());
}

#[test]
fn overflow_snapshots_include_edited_queued_requests_and_stop_state() {
    let (mut engine, mut commands, mut events, a, _) = setup();
    let playing = clip(a, 1, &[0.1; 32], true);
    let playing_id = playing.clip_id.unwrap();
    launch(&mut commands, vec![playing], MusicalBoundary::Immediate);
    engine.process(&mut [0.0; 1], 1);
    while events.pop().is_ok() {}
    let (events_tx, mut events) = rtrb::RingBuffer::new(1);
    engine.event_tx = events_tx;
    let queued = clip(a, 2, &[0.2; 32], true);
    let queued_id = queued.clip_id.unwrap();
    launch(&mut commands, vec![queued], MusicalBoundary::OneBar);
    engine.process(&mut [0.0; 1], 1);
    let mut active_edit = clip(a, 3, &[0.3; 32], true);
    active_edit.clip_id = Some(queued_id);
    let mut queued_edit = clip(a, 4, &[0.3; 32], true);
    queued_edit.clip_id = Some(queued_id);
    commands
        .push(EngineCommand::EditClip {
            active: active_edit,
            queued: queued_edit,
        })
        .unwrap();
    engine.process(&mut [0.0; 1], 1);
    let mut recovered = None;
    for _ in 0..6 {
        while let Ok(event) = events.pop() {
            if let EngineEvent::ClipStateResynced(state) = event {
                if state.track_id == a {
                    recovered = Some(state);
                }
            }
        }
        engine.process(&mut [0.0; 1], 1);
    }
    let recovered = recovered.unwrap();
    assert_eq!(recovered.playing.unwrap().clip_id, playing_id);
    assert_eq!(recovered.queued.unwrap().clip_id, Some(queued_id));
    assert_eq!(recovered.queued.unwrap().request_id, 4);
    assert_eq!(recovered.through_request, 4);
    commands.push(EngineCommand::Stop).unwrap();
    engine.process(&mut [0.0; 1], 1);
    let mut stopped = None;
    for _ in 0..16 {
        while let Ok(event) = events.pop() {
            if let EngineEvent::ClipStateResynced(state) = event {
                if state.track_id == a {
                    stopped = Some(state);
                }
            }
        }
        engine.process(&mut [0.0; 1], 1);
    }
    let stopped = stopped.unwrap();
    assert!(!stopped.running);
    assert!(stopped.playing.is_none());
    assert!(stopped.queued.is_none());
}

#[test]
fn full_clip_event_queue_never_reclaims_a_retired_source_in_the_callback() {
    let (mut engine, mut commands, mut events, a, _) = setup();
    let playing = clip(a, 1, &[0.1; 32], true);
    let audio = Arc::clone(&playing.source.clips[0].audio);
    launch(&mut commands, vec![playing], MusicalBoundary::Immediate);
    engine.process(&mut [0.0; 1], 1);
    while events.pop().is_ok() {}
    assert_eq!(Arc::strong_count(&audio), 2);
    let (events_tx, _events) = rtrb::RingBuffer::new(1);
    engine.event_tx = events_tx;
    launch(
        &mut commands,
        vec![clip(a, 2, &[0.2; 32], true)],
        MusicalBoundary::Immediate,
    );
    engine.process(&mut [0.0; 1], 1);
    assert_eq!(
        Arc::strong_count(&audio),
        2,
        "a full ring must forget the source owner"
    );
}

#[test]
fn transport_acknowledgements_displaced_by_the_final_clip_snapshot_restart_recovery() {
    for (command, transport_playing) in [
        (EngineCommand::Stop, false),
        (EngineCommand::UnloadAudio, false),
        (EngineCommand::Play, true),
    ] {
        let (mut engine, mut commands, _, a, b) = setup();
        let (events_tx, mut events) = rtrb::RingBuffer::new(1);
        engine.event_tx = events_tx;
        launch(
            &mut commands,
            vec![clip(b, 1, &[0.1; 32], true)],
            MusicalBoundary::Immediate,
        );
        engine.process(&mut [0.0; 1], 1);
        let mut first_track_recovered = false;
        for _ in 0..8 {
            while let Ok(event) = events.pop() {
                if let EngineEvent::ClipStateResynced(state) = event {
                    first_track_recovered |= state.track_id == a;
                }
            }
            if first_track_recovered {
                break;
            }
            engine.process(&mut [0.0; 1], 1);
        }
        assert!(first_track_recovered);
        assert!(engine
            .tracks
            .iter()
            .all(|track| track.queued_clip.is_none()));
        assert!(engine.clip_record.is_none());
        commands.push(command).unwrap();
        engine.process(&mut [0.0; 1], 1);
        let EngineEvent::ClipStateResynced(stale) = events.pop().unwrap() else {
            panic!("the final playing snapshot must occupy the one-slot queue");
        };
        assert_eq!(stale.track_id, b);
        assert!(stale.playing.is_some());
        assert!(stale.running);
        assert!(!engine.clip_performance);
        assert_eq!(engine.transport.is_playing(), transport_playing);
        let mut recovered = None;
        for _ in 0..8 {
            engine.process(&mut [0.0; 1], 1);
            while let Ok(event) = events.pop() {
                if let EngineEvent::ClipStateResynced(state) = event {
                    if state.track_id == b {
                        recovered = Some(state);
                    }
                }
            }
        }
        let recovered =
            recovered.expect("lost transport acknowledgement must retry launcher recovery");
        assert!(recovered.playing.is_none());
        assert!(recovered.queued.is_none());
        assert!(!recovered.running);
        assert_eq!(recovered.transport_playing, transport_playing);
    }
}

#[test]
fn dropped_clip_performance_start_is_recoverable_without_a_launch_request() {
    let (mut engine, mut commands, _, a, _) = setup();
    let (mut events_tx, mut events) = rtrb::RingBuffer::new(1);
    events_tx.push(EngineEvent::PlaybackPosition(0)).unwrap();
    engine.event_tx = events_tx;
    commands.push(EngineCommand::BeginClipPerformance).unwrap();
    engine.process(&mut [0.0; 1], 1);
    assert!(engine.transport.is_playing());
    assert!(engine
        .tracks
        .iter()
        .all(|track| track.active_clip.is_none() && track.queued_clip.is_none()));
    let mut recovered = None;
    for _ in 0..8 {
        while let Ok(event) = events.pop() {
            if let EngineEvent::ClipStateResynced(state) = event {
                if state.track_id == a {
                    recovered = Some(state);
                }
            }
        }
        engine.process(&mut [0.0; 1], 1);
    }
    let recovered = recovered.expect("lost Clip transport start must schedule recovery");
    assert!(recovered.running);
    assert!(recovered.transport_playing);
}

#[test]
fn clip_mute_point_uses_its_local_position_after_the_first_callback() {
    use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};
    let (mut engine, mut commands, _events, track, _other) = setup();
    let mut prepared = clip(track, 1, &[1.0; 256], false);
    let mut lane = AutomationLane::new(AutomationTarget::TrackMute);
    lane.points.push(AutomationPoint {
        beat: 15.0 / 4.0,
        value: 1.0,
        curve: 0.0,
    });
    prepared.source.automation.push(lane);
    launch(&mut commands, vec![prepared], MusicalBoundary::Immediate);
    let mut first = [0.0; 10];
    engine.process(&mut first, 1);
    assert!(first.iter().all(|sample| *sample == 1.0));
    let mut output = [0.0; 20];
    engine.process(&mut output, 1);
    assert_eq!(output[4], 1.0);
    assert_eq!(output[5], 63.0 / 64.0);
    assert_eq!(output[15], 53.0 / 64.0);
}

#[test]
fn record_source_start_precedes_its_same_boundary_transition_and_keeps_real_audio() {
    let (mut engine, mut commands, mut events, record_track, other_track) = setup();
    launch(
        &mut commands,
        vec![clip(other_track, 10, &[0.25; 64], true)],
        MusicalBoundary::Immediate,
    );
    let mut first = [0.0];
    engine.process(&mut first, 1);
    assert_eq!(first, [0.25]);
    assert_eq!(engine.performance_position, 1);
    while events.pop().is_ok() {}

    let prepared = clip(record_track, 11, &[0.5; 32], true);
    let id = prepared.clip_id.unwrap();
    let original = std::ptr::from_ref(prepared.as_ref()) as usize;
    let audio = Arc::downgrade(&prepared.source.clips[0].audio);
    commands
        .push(EngineCommand::ArmClipRecord {
            free_length: false,
            prepared,
            count_in_bars: 0,
        })
        .unwrap();
    let mut output = [0.0; 17];
    assert_eq!(
        crate::retirement::tests::allocations(|| engine.process(&mut output, 1)),
        (0, 0)
    );
    for (index, actual) in output.iter().enumerate() {
        let expected = if index >= 15 {
            0.75
        } else {
            0.25 + if index == 0 {
                0.32
            } else if index.is_multiple_of(4) {
                0.22
            } else {
                0.0
            }
        };
        assert_eq!(*actual, expected, "frame {index}");
    }
    assert_eq!(engine.performance_position, 18);
    let active = engine.tracks[0].active_clip.unwrap();
    assert_eq!((active.clip_id, active.position), (id, 2));
    assert_eq!(audio.strong_count(), 1);
    let delivered: Vec<_> = std::iter::from_fn(|| events.pop().ok()).collect();
    let mut facts = Vec::new();
    for event in &delivered {
        match event {
            EngineEvent::ClipRecordArmed {
                clip_id,
                start: 16,
                output_start: 16,
                ..
            } if *clip_id == id => facts.push("armed"),
            EngineEvent::ClipRecordStarted { clip_id, at: 16 } if *clip_id == id => {
                assert_eq!(event.time_domain(), crate::events::TimeDomain::Source);
                facts.push("started");
            }
            EngineEvent::ClipTransitioned {
                track_id,
                clip_id: Some(clip_id),
                request_id: 11,
                effective_at_samples: 16,
                start_position: 0,
                retired: Some(retired),
            } if *track_id == record_track && *clip_id == id => {
                assert_eq!(std::ptr::from_ref(retired.as_ref()) as usize, original);
                facts.push("transitioned");
            }
            _ => {}
        }
    }
    assert_eq!(facts, ["armed", "started", "transitioned"]);
    drop(delivered);

    commands
        .push(EngineCommand::StopClipRecord { immediate: true })
        .unwrap();
    let mut after_record_stop = [0.0];
    assert_eq!(
        crate::retirement::tests::allocations(|| engine.process(&mut after_record_stop, 1)),
        (0, 0)
    );
    assert_eq!(after_record_stop, [0.75]);
    assert!(engine.clip_record.is_none());
    assert!(engine.transport().is_playing());
    assert!(
        std::iter::from_fn(|| events.pop().ok()).any(|event| matches!(event,
            EngineEvent::ClipRecordStopped { clip_id, at: 18, started: true } if clip_id == id
        ))
    );
    while events.pop().is_ok() {}
    assert_eq!(audio.strong_count(), 1);

    launch(
        &mut commands,
        vec![stop(record_track)],
        MusicalBoundary::Immediate,
    );
    let mut after_clip_stop = [0.0];
    assert_eq!(
        crate::retirement::tests::allocations(|| engine.process(&mut after_clip_stop, 1)),
        (0, 0)
    );
    assert_eq!(after_clip_stop, [0.25]);
    assert!(engine.tracks[0].active_clip.is_none());
    let returned: Vec<_> = std::iter::from_fn(|| events.pop().ok()).collect();
    assert_eq!(returned.iter().filter(|event| matches!(event,
        EngineEvent::ClipTransitioned { track_id, clip_id: None, retired: Some(retired), .. }
            if *track_id == record_track && retired.source.clips.iter().any(|clip| Arc::as_ptr(&clip.audio) == audio.as_ptr())
    )).count(), 1);
    assert_eq!(audio.strong_count(), 1);
    drop(returned);
    assert_eq!(audio.strong_count(), 0);
}
