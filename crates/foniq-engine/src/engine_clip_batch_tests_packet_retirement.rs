#![allow(clippy::unreachable)]
//! Clip packet tests: packet retirement.

use super::*;

#[test]
fn in_segment_release_retains_the_actual_output_clock_prefix() {
    let (mut engine, _, mut events) = AudioEngine::new();
    let id = TrackId::new();
    engine.sample_rate = 8;
    engine.tracks.push(Box::new(EngineTrack::new(id)));
    let channels = [
        foniq_core::routing::RoutingChannel {
            id,
            is_bus: false,
            sends: vec![],
            effects: vec![],
            output: None,
            midi_from: None,
        },
        foniq_core::routing::RoutingChannel {
            id: TrackId::MASTER,
            is_bus: true,
            sends: vec![],
            effects: vec![],
            output: None,
            midi_from: None,
        },
    ];
    engine.routing = crate::routing::PreparedRouting::prepare(&channels, 8).unwrap();
    engine.project_routing_published = true;
    {
        let mut retirement_allowance = engine
            .pending_retirements
            .reserve(2)
            .expect("fixture admits its original owner-return budget");
        engine.queue_clips(
            vec![clip(id, 1)],
            MusicalBoundary::Immediate,
            None,
            &mut retirement_allowance,
        )
    };
    while events.pop().is_ok() {}
    engine.performance_position = 1;
    engine.output_position = 100;
    let mut next = clip(id, 2);
    next.source.clips[0].linear_gain = 2.0;
    {
        let mut retirement_allowance = engine
            .pending_retirements
            .reserve(2)
            .expect("fixture admits its original owner-return budget");
        engine.queue_clips(
            vec![next],
            MusicalBoundary::OneBeat,
            None,
            &mut retirement_allowance,
        )
    };
    while events.pop().is_ok() {}
    while engine.event_tx.push(EngineEvent::PlaybackStarted).is_ok() {}
    for _ in 0..presentation_queue::PRESENTATION_EVENT_CAPACITY {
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
    let mut output = [0.0; 8];
    assert_eq!(
        crate::retirement::tests::allocations(|| engine.process(&mut output, 1)),
        (0, 0)
    );
    assert!(output[..3]
        .iter()
        .all(|sample| (*sample - 0.1).abs() < 1e-6));
    assert!(output[3..]
        .iter()
        .all(|sample| (*sample - 0.2).abs() < 1e-6));
    assert!(matches!(
        engine.pending_clip_batch.as_ref().unwrap().phase,
        BatchPhase::Publishing {
            source: 4,
            physical: 103
        }
    ));
    assert_eq!(engine.output_position, 108);
}

#[test]
fn publication_after_the_original_audible_due_time_does_not_add_device_latency_again() {
    let (mut engine, mut events, id) = delayed_engine();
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
            engine.present_event_after(
                EngineEvent::PlaybackStarted,
                5000,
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

#[test]
fn publishing_does_not_count_ui_slots_before_a_real_heard_deadline() {
    let (mut engine, mut events, id) = delayed_engine();
    while engine
        .event_tx
        .push(EngineEvent::PlaybackPosition(0))
        .is_ok()
    {}
    for _ in 0..presentation_queue::PRESENTATION_EVENT_CAPACITY {
        {
            let mut retirement_allowance = engine
                .pending_retirements
                .reserve(1)
                .expect("fixture admits its original owner-return budget");
            engine.present_event_after(EngineEvent::PlaybackStarted, 137, &mut retirement_allowance)
        };
    }
    events.pop().unwrap();
    let prepared = clip(id, 1);
    let original = &*prepared as *const PreparedClipPlayback;
    engine.pending_clip_batch = Some(PendingClipBatch {
        at: None,
        clips: vec![prepared],
        quantization: MusicalBoundary::Immediate,
        boundary: 1,
        starting: false,
        swap_lead: 0,
        phase: BatchPhase::Publishing {
            source: 1,
            physical: 20,
        },
    });
    engine.rendered_callback_frames = 200;
    assert_eq!(
        crate::retirement::tests::allocations(|| engine.continue_clip_batch(200)),
        (0, 0)
    );
    assert!(!engine.presentation_state.is_faulted());
    assert_eq!(engine.pending_clip_batch.as_ref().unwrap().clips.len(), 1);
    engine.rendered_callback_frames = 0;
    engine.output_position = 157;
    let mut retired = None;
    for _ in 0..4 {
        while let Ok(event) = events.pop() {
            if let EngineEvent::ClipTransitioned { retired: owner, .. } = event {
                retired = owner;
            }
        }
        engine.flush_presentation();
        assert_eq!(
            crate::retirement::tests::allocations(|| engine.continue_clip_batch(200)),
            (0, 0)
        );
    }
    assert_eq!(&*retired.unwrap() as *const PreparedClipPlayback, original);
    assert!(!engine.presentation_state.is_faulted());
}

#[test]
fn resync_does_not_announce_a_clip_before_its_reported_delay_is_heard() {
    let (mut engine, mut events, id) = delayed_engine();
    engine.sample_rate = 8;
    {
        let mut retirement_allowance = engine
            .pending_retirements
            .reserve(2)
            .expect("fixture admits its original owner-return budget");
        engine.queue_clips(
            vec![clip(id, 1)],
            MusicalBoundary::Immediate,
            None,
            &mut retirement_allowance,
        )
    };
    let mut output = [0.0; 16];
    engine.process(&mut output, 2);
    assert!(output.iter().all(|sample| *sample == 0.0));
    while events.pop().is_ok() {}
    let index = engine
        .scheduled_presentation
        .iter()
        .position(|pending| matches!(pending.event, EngineEvent::ClipTransitioned { .. }))
        .unwrap();
    let owner = match engine.scheduled_presentation.remove(index).event {
        EngineEvent::ClipTransitioned {
            retired: Some(owner),
            ..
        } => owner,
        _ => unreachable!(),
    };
    engine.pending_clip_batch = Some(PendingClipBatch {
        at: None,
        clips: vec![owner],
        quantization: MusicalBoundary::Immediate,
        boundary: 0,
        starting: true,
        swap_lead: 0,
        phase: BatchPhase::Publishing {
            source: 0,
            physical: 0,
        },
    });
    engine.clip_resync_track = Some(0);
    assert_eq!(
        crate::retirement::tests::allocations(|| engine.resync_clip_events()),
        (0, 0)
    );
    assert!(!std::iter::from_fn(|| events.pop().ok()).any(
        |event| matches!(event, EngineEvent::ClipStateResynced(state) if state.playing.is_some())
    ));
    engine.continue_clip_batch(8);
    engine.resync_clip_events();
    assert!(!std::iter::from_fn(|| events.pop().ok()).any(
        |event| matches!(event, EngineEvent::ClipStateResynced(state) if state.playing.is_some())
    ));
    engine.output_position = 137;
    engine.flush_presentation();
    engine.resync_clip_events();
    let received: Vec<_> = std::iter::from_fn(|| events.pop().ok()).collect();
    let transition = received
        .iter()
        .position(|event| matches!(event, EngineEvent::ClipTransitioned { .. }));
    let snapshot = received.iter().position(
        |event| matches!(event, EngineEvent::ClipStateResynced(state) if state.playing.is_some()),
    );
    assert!(transition.is_some() && snapshot.is_some() && transition < snapshot);
    let state = match &received[snapshot.unwrap()] {
        EngineEvent::ClipStateResynced(state) => state,
        _ => unreachable!(),
    };
    assert_eq!(state.playing.unwrap().position, 0);
    assert_eq!(state.effective_at_samples, 0);
}


#[test]
fn inline_capture_stop_does_not_consume_packet_owner_admission_capacity() {
    let (mut engine, _, mut events) = AudioEngine::new();
    let id = TrackId::new();
    engine.tracks.push(Box::new(EngineTrack::new(id)));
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
            vec![clip(id, 92)],
            MusicalBoundary::OneBar,
            None,
            &mut retirement_allowance,
        )
    };
    let boundary = engine.pending_clip_batch.as_ref().unwrap().boundary;
    let identity = &*engine.tracks[0].queued_clip.as_ref().unwrap().prepared as *const _;
    while events.pop().is_ok() {}
    engine.performance_position = boundary;
    engine.output_position = boundary;
    while engine
        .event_tx
        .push(EngineEvent::PlaybackPosition(0))
        .is_ok()
    {}
    for request in 0..presentation_queue::PRESENTATION_EVENT_CAPACITY {
        let owner = PreparedClipPlayback::stop(TrackId::new(), request as u64);
        {
            let mut retirement_allowance = engine
                .pending_retirements
                .reserve(1)
                .expect("fixture admits its original owner-return budget");
            engine.present_event(
                EngineEvent::ClipRequestRetired(owner),
                &mut retirement_allowance,
            )
        };
    }
    assert_eq!(
        crate::retirement::tests::allocations(|| engine.continue_clip_batch(boundary)),
        (0, 0)
    );
    assert!(matches!(
        engine.pending_clip_batch.as_ref().unwrap().phase,
        BatchPhase::Publishing { .. }
    ));
    engine.compensation_callback_heard_start = boundary;
    engine.close_capture_for_device_failure();
    events.pop().unwrap();
    assert_eq!(
        crate::retirement::tests::allocations(|| engine.continue_clip_batch(boundary)),
        (0, 0)
    );
    assert!(!engine.presentation_state.is_faulted());
    assert_eq!(engine.pending_clip_batch.as_ref().unwrap().clips.len(), 1);
    let mut returned = false;
    for _ in 0..8 {
        while let Ok(event) = events.pop() {
            if let EngineEvent::ClipTransitioned {
                retired: Some(owner),
                ..
            } = event
            {
                assert_eq!(&*owner as *const _, identity);
                returned = true;
            }
        }
        assert_eq!(
            crate::retirement::tests::allocations(|| {
                engine.flush_presentation();
                engine.continue_clip_batch(boundary);
            }),
            (0, 0)
        );
    }
    assert!(returned);
    assert!(engine.pending_clip_batch.is_none());
    assert!(!engine.presentation_state.is_faulted());
}
