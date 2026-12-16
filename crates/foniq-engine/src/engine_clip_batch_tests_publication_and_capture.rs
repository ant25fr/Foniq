//! Clip packet tests: publication and capture.

use super::*;

#[test]
fn public_packet_preserves_last_credit_for_all_retained_terminals_and_returns_each_owner_once() {
    use crate::engine::compensation_state_test_support::{Fixture, StartingCondition};
    use std::sync::atomic::Ordering;

    let mut fixture = Fixture::new(StartingCondition::InvalidPlan);
    fixture.reported.store(0, Ordering::Release);
    fixture.drain_command(EngineCommand::SetRouting(fixture.plan(0)));
    fixture.drain_events();
    fixture.engine.process(&mut [], 2);
    fixture.drain_events();
    let capture_stop = fixture.engine.compensation_callback_heard_start;
    while fixture
        .engine
        .event_tx
        .push(EngineEvent::PlaybackPosition(0))
        .is_ok()
    {}
    for _ in 0..fixture.engine.scheduled_presentation.capacity() {
        {
            let mut retirement_allowance = fixture
                .engine
                .pending_retirements
                .reserve(1)
                .expect("fixture admits its original owner-return budget");
            fixture.engine.present_event_at(
                EngineEvent::PlaybackStarted,
                fixture.engine.output_position + 521,
                &mut retirement_allowance,
            )
        };
    }
    let offsets: Arc<[(TrackId, u32)]> = vec![(fixture.tracks[0], 17)].into();
    {
        let mut retirement_allowance = fixture
            .engine
            .pending_retirements
            .reserve(1)
            .expect("fixture admits its original owner-return budget");
        fixture.engine.present_event_at(
            EngineEvent::PerformanceCaptureStarted(crate::events::PerformanceCaptureStartedEvent {
                effective_at_samples: 123,
                offsets: Arc::clone(&offsets),
            }),
            fixture.engine.output_position + 521,
            &mut retirement_allowance,
        )
    };
    assert!(fixture.engine.presentation_state.is_faulted());
    fixture.drain_command(EngineCommand::Play);
    fixture.drain_command(EngineCommand::QueueClips {
        clips: vec![],
        quantization: MusicalBoundary::Immediate,
    });
    let mut output = [0.0; 64];
    assert_eq!(
        crate::retirement::tests::allocations(|| fixture.engine.process(&mut output, 2)),
        (0, 0)
    );
    let expected_timestamp = fixture.engine.performance_position;
    assert_eq!(expected_timestamp, 32);
    assert!(output.iter().all(|sample| sample.is_finite()));
    let target = clip(fixture.tracks[0], 6000);
    let target_clip = target.clip_id;
    let identity = &*target as *const _;
    let missing = TrackId::new();
    let mut packet = Vec::with_capacity(2101);
    packet.push(target);
    let mut missing_owners = Vec::with_capacity(2100);
    for request in 0..2100 {
        let prepared = PreparedClipPlayback::stop(missing, request);
        missing_owners.push((&*prepared as *const _, request));
        packet.push(prepared);
    }
    fixture.drain_command(EngineCommand::QueueClips {
        clips: packet,
        quantization: MusicalBoundary::Immediate,
    });
    fixture.reported.store(1, Ordering::Release);
    assert_eq!(
        crate::retirement::tests::allocations(|| fixture.engine.validate_compensation()),
        (0, 0)
    );
    assert!(!fixture.engine.presentation_state.is_faulted());
    assert_eq!(
        fixture.engine.presentation_state.terminals.occupied_slots(),
        4
    );
    assert_eq!(
        fixture.engine.presentation_state.terminals.capture_stop(),
        Some(capture_stop)
    );
    assert!(matches!(
        fixture.engine.presentation_state.terminals.overflow_owner(),
        Some(EngineEvent::CaptureTimingRetired(owner)) if Arc::ptr_eq(owner, &offsets)
    ));
    let room = fixture.engine.scheduled_presentation.capacity()
        - fixture.engine.scheduled_presentation.len();
    for _ in 0..room {
        {
            let mut retirement_allowance = fixture
                .engine
                .pending_retirements
                .reserve(1)
                .expect("fixture admits its original owner-return budget");
            fixture.engine.present_event(
                EngineEvent::ClipRequestRetired(PreparedClipPlayback::stop(missing, 9000)),
                &mut retirement_allowance,
            )
        };
    }
    assert_eq!(fixture.engine.event_tx.slots(), 0);
    assert_eq!(
        fixture.engine.scheduled_presentation.len(),
        fixture.engine.scheduled_presentation.capacity()
    );
    let retained = fixture
        .engine
        .pending_clip_batch
        .as_ref()
        .unwrap()
        .clips
        .len();
    assert!(fixture
        .engine
        .pending_clip_batch
        .as_ref()
        .unwrap()
        .clips
        .iter()
        .any(|owner| std::ptr::eq(&**owner, identity)));
    for credits in 0..=5 {
        if credits != 0 {
            assert!(matches!(
                fixture.events.pop().unwrap(),
                EngineEvent::PlaybackPosition(0)
            ));
        }
        assert_eq!(fixture.engine.event_tx.slots(), credits);
        assert_eq!(
            crate::retirement::tests::allocations(|| fixture
                .engine
                .continue_clip_batch(expected_timestamp)),
            (0, 0)
        );
        assert_eq!(
            fixture
                .engine
                .pending_clip_batch
                .as_ref()
                .unwrap()
                .clips
                .len(),
            retained
        );
        assert_eq!(
            fixture.engine.presentation_state.terminals.occupied_slots(),
            4
        );
        assert!(!fixture.engine.presentation_state.is_faulted());
    }
    assert!(matches!(
        fixture.events.pop().unwrap(),
        EngineEvent::PlaybackPosition(0)
    ));
    assert_eq!(fixture.engine.event_tx.slots(), 6);
    assert_eq!(
        crate::retirement::tests::allocations(|| fixture
            .engine
            .continue_clip_batch(expected_timestamp)),
        (0, 0)
    );
    assert_eq!(
        fixture
            .engine
            .pending_clip_batch
            .as_ref()
            .unwrap()
            .clips
            .len(),
        retained - 1
    );
    assert_eq!(
        fixture.engine.presentation_state.terminals.occupied_slots(),
        0
    );
    assert!(!fixture.engine.presentation_state.is_faulted());
    let mut owners = Vec::new();
    let mut transitions = 0;
    let mut overflow_returns = 0;
    let mut stops = Vec::new();
    let mut causes = 0;
    let mut playback_stops = 0;
    let mut batches = 0;
    for _ in 0..8 {
        while let Ok(event) = fixture.events.pop() {
            match event {
                EngineEvent::ClipRequestRetired(owner) => {
                    owners.push((&*owner as *const _, owner.request_id))
                }
                EngineEvent::ClipTransitioned {
                    track_id,
                    clip_id,
                    request_id,
                    effective_at_samples,
                    start_position: 0,
                    retired: Some(owner),
                } => {
                    assert_eq!(track_id, fixture.tracks[0]);
                    assert_eq!(clip_id, target_clip);
                    assert_eq!(request_id, 6000);
                    assert_eq!(effective_at_samples, expected_timestamp);
                    assert!(std::ptr::eq(&*owner, identity));
                    transitions += 1;
                }
                EngineEvent::CaptureTimingRetired(owner) => {
                    assert!(Arc::ptr_eq(&owner, &offsets));
                    overflow_returns += 1;
                }
                EngineEvent::PerformanceCaptureStopped {
                    effective_at_samples,
                } => stops.push(effective_at_samples),
                EngineEvent::CompensationInvalid {
                    track_id,
                    effect_id,
                    reason,
                } => {
                    assert_eq!(
                        (track_id, effect_id, reason),
                        (
                            TrackId::MASTER,
                            None,
                            "Audio presentation event history is full"
                        )
                    );
                    causes += 1;
                }
                EngineEvent::PlaybackStopped => playback_stops += 1,
                EngineEvent::ClipBatchRetired(packet) => {
                    assert!(packet.is_empty());
                    batches += 1;
                }
                EngineEvent::PlaybackPosition(0)
                | EngineEvent::ClipQueued { .. }
                | EngineEvent::PlaybackStarted
                | EngineEvent::PerformancePosition(0)
                | EngineEvent::PresentationCancelled => {}
                event => panic!("unexpected packet event: {event:?}"),
            }
        }
        assert_eq!(
            crate::retirement::tests::allocations(|| {
                fixture.engine.flush_presentation();
                fixture.engine.continue_clip_batch(expected_timestamp);
            }),
            (0, 0)
        );
    }
    for expected in missing_owners {
        assert_eq!(owners.iter().filter(|owner| **owner == expected).count(), 1);
    }
    assert_eq!(
        owners.iter().filter(|(_, request)| *request < 2100).count(),
        2100
    );
    assert_eq!(transitions, 1);
    assert_eq!(overflow_returns, 1);
    assert_eq!(Arc::strong_count(&offsets), 1);
    assert_eq!(stops.first(), Some(&capture_stop));
    assert_eq!(causes, 1);
    assert_eq!(playback_stops, 1);
    assert_eq!(batches, 2);
    assert!(fixture.engine.pending_clip_batch.is_none());
    assert!(fixture.engine.scheduled_presentation.is_empty());
    assert!(!fixture.engine.presentation_state.is_faulted());
    assert!(fixture.drain_events().is_empty());
}

#[test]
fn staging_at_a_real_render_offset_cannot_spend_recovered_ring_slots() {
    use super::super::graph_test_support::{graph_engine, routing_channel};
    let mut outcomes = Vec::new();
    for receiver_first in [false, true] {
        let track = TrackId::new();
        let missing = TrackId::new();
        let removed_id = ClipId::new();
        let removed: Vec<_> = (0..32)
            .map(|request| {
                let prepared = *clip(track, request);
                let mut source = *prepared.source;
                let mut owner = source.clips.pop().unwrap();
                owner.id = removed_id;
                owner
            })
            .collect();
        let removed_audio: Vec<_> = removed
            .iter()
            .map(|owner| Arc::downgrade(&owner.audio))
            .collect();
        let launched = clip(track, 100);
        let launched_audio = Arc::downgrade(&launched.source.clips[0].audio);
        let (mut engine, mut commands, mut events) =
            graph_engine(&[routing_channel(track), routing_channel(TrackId::MASTER)]);
        commands.push(EngineCommand::SetSampleRate(8)).unwrap();
        commands
            .push(EngineCommand::AddTrack(Box::new(
                EngineTrack::with_playback_source(
                    track,
                    PreparedPlaybackSource::new(removed, vec![], vec![]),
                ),
            )))
            .unwrap();
        commands
            .push(EngineCommand::QueueClips {
                clips: vec![launched],
                quantization: MusicalBoundary::Immediate,
            })
            .unwrap();
        let mut first = [0.0];
        engine.process_block(AudioProcessBlock::new(&mut first, 1));
        assert_eq!(first, [0.1]);
        while events.pop().is_ok() {}
        assert_eq!(
            (
                engine.output_position,
                engine.performance_position,
                engine.rendered_callback_frames
            ),
            (1, 1, 0)
        );
        assert!(engine.transport().is_playing());
        assert!(!engine.presentation_state.is_faulted());
        assert!(engine.pending_clip_batch.is_none());
        engine.tracks_mut_for_retirement()[0]
            .playback_source
            .remove_audio_clips(removed_id);
        for position in 0..1024 {
            engine
                .event_tx
                .push(EngineEvent::PlaybackPosition(position))
                .unwrap();
        }
        let mut source_owners = Vec::new();
        let mut source_audio = Vec::new();
        for request in 0..2048 {
            let prepared = *clip(missing, request);
            source_audio.push(Arc::downgrade(&prepared.source.clips[0].audio));
            let owner = Box::new(prepared);
            source_owners.push(std::ptr::from_ref(owner.as_ref()) as usize);
            {
                let mut retirement_allowance = engine
                    .pending_retirements
                    .reserve(1)
                    .expect("fixture admits its original owner-return budget");
                engine.present_event_after(
                    EngineEvent::ClipTransitioned {
                        track_id: missing,
                        clip_id: None,
                        request_id: owner.request_id,
                        effective_at_samples: 1,
                        start_position: 0,
                        retired: Some(owner),
                    },
                    5000,
                    &mut retirement_allowance,
                )
            };
        }
        assert_eq!(engine.scheduled_presentation.len(), 2048);
        assert!(engine
            .scheduled_presentation
            .iter()
            .all(|pending| pending.due == 5001));
        assert_eq!(
            crate::retirement::tests::allocations(|| engine.drain_commands()),
            (0, 0)
        );
        assert_eq!(
            (
                engine.pending_retirements.len(),
                engine.pending_retirements.capacity()
            ),
            (32, 32)
        );
        assert!(engine.cmd_rx.peek().is_err());
        let packet: Vec<_> = (200..203).map(|request| clip(missing, request)).collect();
        let mut packet_owners: Vec<_> = packet
            .iter()
            .map(|owner| {
                (
                    owner.request_id,
                    std::ptr::from_ref(owner.as_ref()) as usize,
                )
            })
            .collect();
        let packet_audio: Vec<_> = packet
            .iter()
            .map(|owner| Arc::downgrade(&owner.source.clips[0].audio))
            .collect();
        let packet_storage = (packet.as_ptr() as usize, packet.capacity());
        assert!(engine.clip_performance);
        assert!(engine.transport().is_playing());
        assert!(engine.pending_clip_batch.is_none());
        // This lower-layer render witness starts with an already owned packet.
        // Public command admission cannot enter with all ordinary credits used.
        engine.pending_clip_batch = Some(PendingClipBatch {
            at: None,
            clips: packet,
            quantization: MusicalBoundary::Immediate,
            boundary: engine.performance_position,
            starting: false,
            swap_lead: 0,
            phase: BatchPhase::Staging,
        });
        assert_eq!(engine.pending_clip_batch.as_ref().unwrap().clips.len(), 3);
        assert!(!engine.presentation_state.is_faulted());
        assert_eq!(engine.presentation_state.terminals.occupied_slots(), 0);
        let mut segment = [0.0];
        assert_eq!(
            crate::retirement::tests::allocations(|| {
                engine.process_clip_multitrack(&mut segment, 1, 1, None, None);
            }),
            (0, 0)
        );
        assert_eq!(segment, [0.1]);
        assert_eq!(
            (
                engine.output_position,
                engine.performance_position,
                engine.rendered_callback_frames
            ),
            (1, 1, 1)
        );
        assert_eq!(engine.tracks()[0].active_clip.unwrap().position, 2);
        for expected in 0..2 {
            assert!(
                matches!(events.pop(), Ok(EngineEvent::PlaybackPosition(actual)) if actual == expected)
            );
        }
        assert_eq!(engine.event_tx.slots(), 2);
        assert_eq!(engine.scheduled_presentation.len(), 2048);
        assert!(!engine.presentation_state.is_faulted());
        let failure_boundary = engine.compensation_callback_heard_start;
        assert_eq!(failure_boundary, 0);
        let heap = crate::retirement::tests::allocations(|| engine.continue_clip_batch(2));
        let faulted = engine.presentation_state.is_faulted();
        let batch = engine.pending_clip_batch.as_ref().unwrap();
        let retained = batch.clips.len();
        let ring_slots = engine.event_tx.slots();
        let terminal_slots = engine.presentation_state.terminals.occupied_slots();
        let playing = engine.transport().is_playing();
        assert_eq!(
            (batch.clips.as_ptr() as usize, batch.clips.capacity()),
            packet_storage
        );
        assert!(matches!(batch.phase, BatchPhase::Staging));
        assert_eq!(
            (
                engine.pending_retirements.len(),
                engine.pending_retirements.capacity()
            ),
            (32, 32)
        );
        assert_eq!(engine.scheduled_presentation.len(), 2048);
        assert_eq!(
            (
                engine.output_position,
                engine.performance_position,
                engine.rendered_callback_frames
            ),
            (1, 1, 1)
        );
        let mut actual_sources = Vec::new();
        for pending in &engine.scheduled_presentation {
            let pointer = match &pending.event {
                EngineEvent::ClipTransitioned {
                    retired: Some(retired),
                    ..
                }
                | EngineEvent::ClipRequestRetired(retired) => {
                    std::ptr::from_ref(retired.as_ref()) as usize
                }
                other => panic!("unexpected retained source {other:?}"),
            };
            assert_eq!(pending.due, if faulted { 1 } else { 5001 });
            actual_sources.push(pointer);
        }
        source_owners.sort_unstable();
        actual_sources.sort_unstable();
        assert_eq!(actual_sources, source_owners);
        for owner in &removed_audio {
            assert_eq!(engine.pending_retirements.as_slice().iter().filter(|event| matches!(event,
                EngineEvent::RetiredAudioClip(clip) if Arc::as_ptr(&clip.audio) == owner.as_ptr()
            )).count(), 1);
        }
        let mut actual_packet: Vec<_> = batch
            .clips
            .iter()
            .map(|owner| {
                (
                    owner.request_id,
                    std::ptr::from_ref(owner.as_ref()) as usize,
                )
            })
            .collect();
        if let Some(EngineEvent::ClipRequestRetired(owner)) =
            engine.presentation_state.terminals.overflow_owner()
        {
            actual_packet.push((
                owner.request_id,
                std::ptr::from_ref(owner.as_ref()) as usize,
            ));
        }
        packet_owners.sort_unstable();
        actual_packet.sort_unstable();
        assert_eq!(actual_packet, packet_owners);
        assert!(removed_audio
            .iter()
            .chain(&source_audio)
            .chain(&packet_audio)
            .all(|owner| owner.strong_count() == 1));
        assert_eq!(launched_audio.strong_count(), 1);
        let delivered: Vec<_> = std::iter::from_fn(|| events.pop().ok()).collect();
        for (index, event) in delivered.iter().take(1022).enumerate() {
            assert!(
                matches!(event, EngineEvent::PlaybackPosition(actual) if *actual == index as u64 + 2)
            );
        }
        if faulted {
            assert_eq!(delivered.len(), 1024);
            assert!(
                matches!(delivered[1022], EngineEvent::PerformanceCaptureStopped { effective_at_samples } if effective_at_samples == failure_boundary)
            );
            assert!(matches!(
                delivered[1023],
                EngineEvent::CompensationInvalid { .. }
            ));
        } else {
            assert_eq!(delivered.len(), 1022);
        }
        assert_eq!(heap, (0, 0));
        outcomes.push((faulted, retained, ring_slots, terminal_slots, playing));
        if receiver_first {
            drop(events);
            drop(commands);
            drop(engine);
        } else {
            drop(engine);
            drop(events);
            drop(commands);
        }
        drop(delivered);
        assert!(removed_audio
            .iter()
            .chain(&source_audio)
            .chain(&packet_audio)
            .all(|owner| owner.strong_count() == 0));
        assert_eq!(launched_audio.strong_count(), 0);
    }
    assert_eq!(outcomes, vec![(false, 3, 2, 0, true); 2]);
}
