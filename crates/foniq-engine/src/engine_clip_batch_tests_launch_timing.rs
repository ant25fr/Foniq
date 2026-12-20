//! Clip packet tests: launch timing.

use super::*;

#[test]
fn a_launch_asked_for_one_position_takes_over_there() {
    let (mut engine, mut commands, mut events, [first, _]) = two_playing_tracks();
    // Off every beat of 100 samples.
    commands
        .push(EngineCommand::QueueClipsAt {
            clips: vec![clip(first, 3)],
            at: 253,
            otherwise: MusicalBoundary::OneBar,
        })
        .unwrap();
    assert_eq!(transitions(&mut engine, &mut events, 1), [(first, 253)]);
}

#[test]
fn a_launch_arriving_after_its_position_keeps_to_the_grid() {
    let (mut engine, mut commands, mut events, [first, _]) = two_playing_tracks();
    commands
        .push(EngineCommand::QueueClipsAt {
            clips: vec![clip(first, 3)],
            at: 0,
            otherwise: MusicalBoundary::OneBeat,
        })
        .unwrap();
    let taken = transitions(&mut engine, &mut events, 1);
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0].1 % 100, 0, "{taken:?}");
}

#[test]
fn two_launches_queued_together_for_different_positions_both_happen() {
    let (mut engine, mut commands, mut events, [first, second]) = two_playing_tracks();
    for (track, request, at) in [(first, 3, 257), (second, 4, 341)] {
        commands
            .push(EngineCommand::QueueClipsAt {
                clips: vec![clip(track, request)],
                at,
                otherwise: MusicalBoundary::OneBar,
            })
            .unwrap();
    }
    assert_eq!(
        transitions(&mut engine, &mut events, 2),
        [(first, 257), (second, 341)]
    );
}

#[test]
fn oversized_missing_target_packet_never_grows_retirement_storage_in_the_callback() {
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    let target = TrackId::new();
    let clips = (0..2400)
        .map(|request| PreparedClipPlayback::stop(target, request))
        .collect();
    queue(
        &mut engine,
        &mut commands,
        clips,
        MusicalBoundary::Immediate,
    );
    let capacity = engine.pending_retirements.capacity();
    let mut retired = 0;
    let mut packets = 0;
    for _ in 0..12 {
        assert_eq!(
            crate::retirement::tests::allocations(|| engine.drain_commands()),
            (0, 0)
        );
        assert_eq!(engine.pending_retirements.capacity(), capacity);
        while let Ok(event) = events.pop() {
            match event {
                EngineEvent::ClipRequestRetired(owner) => {
                    retired += 1;
                    drop(owner);
                }
                EngineEvent::ClipBatchRetired(packet) => {
                    assert!(packet.is_empty());
                    packets += 1;
                }
                _ => {}
            }
        }
    }
    assert_eq!((retired, packets), (2400, 1));
    assert!(engine.pending_clip_batch.is_none());
    assert!(!engine.presentation_state.is_faulted());
}

#[test]
fn repeated_target_packet_keeps_reverse_pop_order_and_retires_all_displaced_sources() {
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    let target = TrackId::new();
    engine.tracks.push(Box::new(EngineTrack::new(target)));
    let clips = (0..2400).map(|request| clip(target, request)).collect();
    queue(
        &mut engine,
        &mut commands,
        clips,
        MusicalBoundary::Immediate,
    );
    let mut queued = vec![];
    let mut owners = 0;
    for _ in 0..20 {
        assert_eq!(
            crate::retirement::tests::allocations(|| engine.drain_commands()),
            (0, 0)
        );
        while let Ok(event) = events.pop() {
            match event {
                EngineEvent::ClipQueued { request_id, .. } => queued.push(request_id),
                EngineEvent::ClipRequestRetired(owner)
                | EngineEvent::ClipTransitioned {
                    retired: Some(owner),
                    ..
                } => {
                    owners += 1;
                    drop(owner);
                }
                EngineEvent::ClipBatchRetired(packet) => assert!(packet.is_empty()),
                _ => {}
            }
        }
    }
    assert_eq!(queued, (0..2400).rev().collect::<Vec<_>>());
    assert_eq!(owners, 2400);
    assert_eq!(engine.tracks[0].active_clip.unwrap().request_id, 0);
    assert!(engine.pending_clip_batch.is_none());
    assert!(!engine.presentation_state.is_faulted());
}

#[test]
fn partial_packet_releases_tracks_atomically_at_one_source_timestamp_and_keeps_other_clips_running()
{
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    let ids = [TrackId::new(), TrackId::new(), TrackId::new()];
    engine.sample_rate = 8;
    for id in ids {
        engine.tracks.push(Box::new(EngineTrack::new(id)));
    }
    let channels: Vec<_> = ids
        .into_iter()
        .chain([TrackId::MASTER])
        .map(|id| foniq_core::routing::RoutingChannel {
            id,
            is_bus: id.is_master(),
            sends: vec![],
            effects: vec![],
            output: None,
            midi_from: None,
        })
        .collect();
    engine.routing = crate::routing::PreparedRouting::prepare(&channels, 8).unwrap();
    engine.project_routing_published = true;
    {
        let mut retirement_allowance = engine
            .pending_retirements
            .reserve(2)
            .expect("fixture admits its original owner-return budget");
        engine.queue_clips(
            vec![clip(ids[2], 7)],
            MusicalBoundary::Immediate,
            None,
            &mut retirement_allowance,
        )
    };
    while events.pop().is_ok() {}
    for _ in 0..presentation_queue::PRESENTATION_EVENT_CAPACITY - 2 {
        {
            let mut retirement_allowance = engine
                .pending_retirements
                .reserve(1)
                .expect("fixture admits its original owner-return budget");
            engine.present_event_at(
                EngineEvent::PlaybackStarted,
                engine.output_position.saturating_add(5000_u64),
                &mut retirement_allowance,
            )
        };
    }
    queue(
        &mut engine,
        &mut commands,
        vec![clip(ids[0], 1), clip(ids[1], 2)],
        MusicalBoundary::Immediate,
    );
    // Direct delivery exercises packet progress without the command guard's reserve.
    let EngineCommand::QueueClips {
        clips,
        quantization,
    } = engine.cmd_rx.pop().unwrap()
    else {
        panic!("packet");
    };
    {
        let mut retirement_allowance = engine
            .pending_retirements
            .reserve(2)
            .expect("fixture admits its original owner-return budget");
        engine.queue_clips(clips, quantization, None, &mut retirement_allowance)
    };
    assert!(engine.tracks[..2]
        .iter()
        .all(|track| track.active_clip.is_none()));
    assert_eq!(engine.tracks[2].active_clip.unwrap().request_id, 7);
    let mut output = [0.0; 8];
    assert_eq!(
        crate::retirement::tests::allocations(|| engine.process(&mut output, 1)),
        (0, 0)
    );
    assert!(output.iter().all(|sample| (*sample - 0.1).abs() < 1e-6));
    engine.performance_position = 17;
    engine.output_position = 6000;
    while events.pop().is_ok() {}
    engine.flush_presentation();
    while events.pop().is_ok() {}
    assert_eq!(
        crate::retirement::tests::allocations(|| engine.continue_clip_batch(17)),
        (0, 0)
    );
    assert!(engine.tracks[..2]
        .iter()
        .all(|track| track.active_clip.is_some()));
    let mut transitions = Vec::new();
    for _ in 0..4 {
        while let Ok(event) = events.pop() {
            if let EngineEvent::ClipTransitioned {
                track_id,
                effective_at_samples,
                ..
            } = event
            {
                transitions.push((track_id, effective_at_samples));
            }
        }
        assert_eq!(
            crate::retirement::tests::allocations(|| engine.flush_presentation()),
            (0, 0)
        );
    }
    assert_eq!(transitions, vec![(ids[0], 17), (ids[1], 17)]);
    assert_eq!(engine.tracks[2].active_clip.unwrap().request_id, 7);
    assert!(!engine.presentation_state.is_faulted());
}

#[test]
fn larger_than_event_capacity_row_swaps_all_sources_before_resumable_publication() {
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    let count = presentation_queue::PRESENTATION_EVENT_CAPACITY + 10;
    let ids: Vec<_> = (0..count).map(|_| TrackId::new()).collect();
    engine
        .tracks
        .extend(ids.iter().map(|&id| Box::new(EngineTrack::new(id))));
    let clips = ids
        .iter()
        .enumerate()
        .map(|(i, &id)| clip(id, i as u64))
        .collect();
    queue(
        &mut engine,
        &mut commands,
        clips,
        MusicalBoundary::Immediate,
    );
    let mut retired = 0;
    let mut swapped = false;
    let mut timestamps = vec![];
    for step in 0..24 {
        engine.performance_position = step;
        engine.output_position = step;
        assert_eq!(
            crate::retirement::tests::allocations(|| engine.drain_commands()),
            (0, 0)
        );
        let active = engine
            .tracks
            .iter()
            .filter(|track| track.active_clip.is_some())
            .count();
        assert!(
            active == 0 || active == count,
            "row partially swapped {active}/{count}"
        );
        swapped |= active == count;
        while let Ok(event) = events.pop() {
            if let EngineEvent::ClipTransitioned {
                effective_at_samples,
                retired: Some(owner),
                ..
            } = event
            {
                retired += 1;
                timestamps.push(effective_at_samples);
                drop(owner);
            }
        }
    }
    assert!(swapped);
    assert_eq!(retired, count);
    assert!(timestamps.iter().all(|at| *at == timestamps[0]));
    assert!(engine.pending_clip_batch.is_none());
    assert!(!engine.presentation_state.is_faulted());
}

#[test]
fn newer_quantized_packet_supersedes_only_its_targets_and_keeps_unrelated_deadline() {
    let (mut engine, _, mut events) = AudioEngine::new();
    let ids = [TrackId::new(), TrackId::new()];
    engine.sample_rate = 8;
    engine
        .tracks
        .extend(ids.map(|id| Box::new(EngineTrack::new(id))));
    {
        let mut retirement_allowance = engine
            .pending_retirements
            .reserve(2)
            .expect("fixture admits its original owner-return budget");
        engine.begin_clip_performance(&mut retirement_allowance)
    };
    engine.performance_position = 1;
    {
        let mut retirement_allowance = engine
            .pending_retirements
            .reserve(2)
            .expect("fixture admits its original owner-return budget");
        engine.queue_clips(
            vec![clip(ids[0], 1), clip(ids[1], 2)],
            MusicalBoundary::OneBar,
            None,
            &mut retirement_allowance,
        )
    };
    assert_eq!(
        engine.tracks[0].queued_clip.as_ref().unwrap().effective_at,
        16
    );
    engine.performance_position = 2;
    {
        let mut retirement_allowance = engine
            .pending_retirements
            .reserve(2)
            .expect("fixture admits its original owner-return budget");
        engine.queue_clips(
            vec![clip(ids[1], 3)],
            MusicalBoundary::OneBeat,
            None,
            &mut retirement_allowance,
        )
    };
    assert_eq!(
        engine.tracks[0].queued_clip.as_ref().unwrap().effective_at,
        16
    );
    assert_eq!(
        engine.tracks[1].queued_clip.as_ref().unwrap().effective_at,
        4
    );
    engine.performance_position = 4;
    engine.apply_clip_boundaries(4);
    assert!(engine.tracks[0].active_clip.is_none());
    assert_eq!(engine.tracks[1].active_clip.unwrap().request_id, 3);
    engine.performance_position = 16;
    engine.apply_clip_boundaries(16);
    assert_eq!(engine.tracks[0].active_clip.unwrap().request_id, 1);
    while events.pop().is_ok() {}
    assert!(engine.pending_clip_batch.is_none());
}

#[test]
fn stalled_quantized_packet_moves_only_the_missed_boundary_to_the_next_achievable_grid() {
    let (mut engine, _, mut events) = AudioEngine::new();
    let id = TrackId::new();
    engine.sample_rate = 8;
    engine.tracks.push(Box::new(EngineTrack::new(id)));
    {
        let mut retirement_allowance = engine
            .pending_retirements
            .reserve(2)
            .expect("fixture admits its original owner-return budget");
        engine.begin_clip_performance(&mut retirement_allowance)
    };
    engine.performance_position = 1;
    while engine.event_tx.push(EngineEvent::PlaybackStarted).is_ok() {}
    for _ in 0..presentation_queue::PRESENTATION_EVENT_CAPACITY - 1 {
        {
            let mut retirement_allowance = engine
                .pending_retirements
                .reserve(1)
                .expect("fixture admits its original owner-return budget");
            engine.present_event_at(
                EngineEvent::PlaybackStarted,
                engine.output_position.saturating_add(1000_u64),
                &mut retirement_allowance,
            )
        };
    }
    {
        let mut retirement_allowance = engine
            .pending_retirements
            .reserve(2)
            .expect("fixture admits its original owner-return budget");
        engine.queue_clips(
            vec![clip(id, 8)],
            MusicalBoundary::OneBar,
            None,
            &mut retirement_allowance,
        )
    };
    assert!(engine.tracks[0].queued_clip.is_none());
    while events.pop().is_ok() {}
    engine.performance_position = 17;
    engine.continue_clip_batch(17);
    assert_eq!(
        engine.tracks[0].queued_clip.as_ref().unwrap().effective_at,
        32
    );
    engine.performance_position = 32;
    engine.apply_clip_boundaries(32);
    assert_eq!(engine.tracks[0].active_clip.unwrap().request_id, 8);
}

#[test]
fn late_publication_keeps_the_original_source_timestamp_and_physical_release() {
    let (mut engine, _, mut events) = AudioEngine::new();
    let id = TrackId::new();
    engine.tracks.push(Box::new(EngineTrack::new(id)));
    engine.sample_rate = 8;
    {
        let mut retirement_allowance = engine
            .pending_retirements
            .reserve(2)
            .expect("fixture admits its original owner-return budget");
        engine.begin_clip_performance(&mut retirement_allowance)
    };
    engine.performance_position = 1;
    {
        let mut retirement_allowance = engine
            .pending_retirements
            .reserve(2)
            .expect("fixture admits its original owner-return budget");
        engine.queue_clips(
            vec![clip(id, 1)],
            MusicalBoundary::OneBar,
            None,
            &mut retirement_allowance,
        )
    };
    while events.pop().is_ok() {}
    while engine.event_tx.push(EngineEvent::PlaybackStarted).is_ok() {}
    for _ in 0..presentation_queue::PRESENTATION_EVENT_CAPACITY - 3 {
        {
            let mut retirement_allowance = engine
                .pending_retirements
                .reserve(1)
                .expect("fixture admits its original owner-return budget");
            engine.present_event_at(
                EngineEvent::PlaybackStarted,
                engine.output_position.saturating_add(5000_u64),
                &mut retirement_allowance,
            )
        };
    }
    {
        let mut retirement_allowance = engine
            .pending_retirements
            .reserve(2)
            .expect("fixture admits its original owner-return budget");
        engine.queue_clips(
            vec![clip(id, 2)],
            MusicalBoundary::Immediate,
            None,
            &mut retirement_allowance,
        )
    };
    assert_eq!(engine.tracks[0].active_clip.unwrap().request_id, 2);
    assert!(
        engine.clip_batch_blocks_commands(),
        "publication must retain the source owner"
    );
    while events.pop().is_ok() {}
    engine.output_position = 1000;
    engine.flush_presentation();
    while events.pop().is_ok() {}
    assert_eq!(
        crate::retirement::tests::allocations(|| engine.continue_clip_batch(1000)),
        (0, 0)
    );
    assert!(!engine
        .scheduled_presentation
        .iter()
        .any(|pending| matches!(pending.event, EngineEvent::ClipTransitioned { .. })));
    let event = events.pop().unwrap();
    assert!(matches!(
        event,
        EngineEvent::ClipTransitioned {
            request_id: 2,
            effective_at_samples: 1,
            retired: Some(_),
            ..
        }
    ));
    assert!(engine.pending_clip_batch.is_none());
}
