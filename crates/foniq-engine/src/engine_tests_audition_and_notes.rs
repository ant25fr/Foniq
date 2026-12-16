//! Auditions and note clips.

use super::*;

#[test]
fn audition_plays_even_when_transport_stopped() {
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    let audio = make_constant_audio(4_096, 0.4);

    cmd_tx.push(start_audition(audio)).unwrap();

    let mut buf = vec![0.0f32; 1_024];
    engine.process(&mut buf, 2);

    let peak = buf.iter().map(|s| s.abs()).fold(0.0_f32, f32::max);
    assert!(peak > 0.3, "audition should be audible: peak {peak}");
    assert!(!engine.transport().is_playing());
}

#[test]
fn audition_stop_uses_a_short_fade_without_stopping_transport() {
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    let audio = make_constant_audio(4_096, 0.5);

    cmd_tx.push(EngineCommand::Play).unwrap();
    cmd_tx.push(start_audition(audio)).unwrap();
    let mut started = vec![0.0f32; 1_024];
    engine.process(&mut started, 2);
    assert!(engine.transport().is_playing());

    cmd_tx.push(EngineCommand::StopAudition).unwrap();
    let mut buf = vec![0.0f32; 1_024];
    engine.process(&mut buf, 2);
    assert!(buf[0].abs() > 0.1, "stop must begin with a fade, not a cut");
    assert!(buf[500..].iter().all(|s| s.abs() < 1e-6));
    assert!(engine.transport().is_playing());
}

#[test]
fn audition_auto_completes_at_end_of_audio() {
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    let audio = make_constant_audio(512, 0.6);

    cmd_tx.push(start_audition(audio)).unwrap();

    let mut buf = vec![0.0f32; 2_048];
    engine.process(&mut buf, 2);
    assert!(buf.iter().any(|s| s.abs() > 0.5));
    let tail = &buf[1_024..];
    assert!(tail.iter().all(|s| s.abs() < 1e-6));
}

#[test]
fn newer_audition_crossfades_over_the_previous_source() {
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    let a = make_constant_audio(4_096, 0.8);
    let b = make_constant_audio(4_096, 0.2);

    cmd_tx.push(start_audition(a)).unwrap();
    let mut buf = vec![0.0f32; 1_024];
    engine.process(&mut buf, 2);
    let before = buf[1_000];
    assert!(before > 0.7);

    cmd_tx.push(start_audition(b)).unwrap();
    let mut buf = vec![0.0f32; 1_024];
    engine.process(&mut buf, 2);
    assert!((buf[0] - before).abs() < 0.02, "replacement must not click");
    assert!((buf[600] - 0.2).abs() < 0.01, "new source must take over");
}

#[test]
fn rapid_retriggers_with_tiny_buffers_keep_fading_voices_without_clicking() {
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);

    // 64-frame blocks are far shorter than the ~220-frame fade, so
    // every retrigger overlaps the previous voice's fade-out.
    let mut previous_tail = 0.0f32;
    for retrigger in 0..4 {
        cmd_tx
            .push(start_audition(make_constant_audio(4_096, 0.5)))
            .unwrap();
        let mut buf = vec![0.0f32; 64 * 2];
        engine.process(&mut buf, 2);
        if retrigger > 0 {
            assert!(
                (buf[0] - previous_tail).abs() < 0.05,
                "retrigger {retrigger} must not click: jumped from {previous_tail} to {}",
                buf[0]
            );
        }
        previous_tail = buf[64 * 2 - 2];
    }

    // Once retriggering stops, all fades resolve to the lone voice.
    let mut buf = vec![0.0f32; 4_096];
    engine.process(&mut buf, 2);
    assert!((buf[2_000] - 0.5).abs() < 0.01);
}

#[test]
fn audition_gain_is_independent_and_bypasses_project_master_gain() {
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    let audio = make_constant_audio(4_096, 0.8);
    cmd_tx
        .push(EngineCommand::SetTrackGain(TrackId::MASTER, 0.0))
        .unwrap();
    cmd_tx.push(EngineCommand::SetAuditionGain(0.25)).unwrap();
    cmd_tx.push(start_audition(audio)).unwrap();

    let mut buf = vec![0.0f32; 1_024];
    engine.process(&mut buf, 2);
    let peak = buf.iter().copied().fold(0.0_f32, f32::max);
    assert!((peak - 0.2).abs() < 0.01);
}

#[test]
fn synced_audition_starts_immediately_when_transport_is_stopped() {
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    cmd_tx
        .push(EngineCommand::StartAudition {
            audio: make_constant_audio(4_096, 0.4),
            start: AuditionStart::NextBar,
            looped: false,
        })
        .unwrap();

    let mut buf = vec![0.0f32; 1_024];
    engine.process(&mut buf, 2);

    assert!(buf.iter().any(|sample| sample.abs() > 0.3));
    assert!(!engine.transport().is_playing());
}

#[test]
fn next_bar_audition_queues_to_the_next_running_transport_boundary() {
    let (mut engine, mut cmd_tx, mut event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    cmd_tx.push(EngineCommand::SetBpm(120.0)).unwrap();
    cmd_tx.push(EngineCommand::Seek(10_000)).unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();
    cmd_tx
        .push(EngineCommand::StartAudition {
            audio: make_constant_audio(4_096, 0.4),
            start: AuditionStart::NextBar,
            looped: false,
        })
        .unwrap();

    let boundary_offset = 88_200 - 10_000;
    let mut buf = vec![0.0f32; (boundary_offset + 4_096) * 2];
    engine.process(&mut buf, 2);

    assert!(buf[..boundary_offset * 2]
        .iter()
        .all(|sample| sample.abs() < f32::EPSILON));
    assert!(buf[(boundary_offset + 100) * 2..]
        .iter()
        .any(|sample| sample.abs() > 0.1));
    let mut queued = false;
    let mut started = false;
    while let Ok(event) = event_rx.pop() {
        queued |= matches!(event, EngineEvent::AuditionQueued);
        started |= matches!(event, EngineEvent::AuditionStarted);
    }
    assert!(queued && started);
}

#[test]
fn synced_audition_loop_keeps_every_wrap_on_the_transport_grid() {
    const BAR_FRAMES: usize = 88_200;
    const MARKER_FRAME: usize = 1_000;

    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    let mut marker = vec![0.0; BAR_FRAMES];
    marker[MARKER_FRAME] = 1.0;
    let audio = Arc::new(DecodedAudio {
        channels: vec![marker.clone(), marker],
        sample_rate: 44_100,
    });

    cmd_tx.push(EngineCommand::SetBpm(120.0)).unwrap();
    cmd_tx.push(EngineCommand::Seek(10_000)).unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();
    cmd_tx
        .push(EngineCommand::StartAudition {
            audio,
            start: AuditionStart::NextBar,
            looped: true,
        })
        .unwrap();

    let launch_offset = BAR_FRAMES - 10_000;
    let output_frames = launch_offset + BAR_FRAMES * 2 + MARKER_FRAME + 1;
    let mut output = vec![0.0; output_frames * 2];
    engine.process(&mut output, 2);

    for loop_index in 0..=2 {
        let expected = launch_offset + loop_index * BAR_FRAMES + MARKER_FRAME;
        assert!(
            output[expected * 2] > 0.9,
            "loop {loop_index} marker must remain at transport frame {expected}"
        );
    }
}

#[test]
fn starting_transport_rephases_an_already_playing_synced_audition() {
    const BAR_FRAMES: usize = 88_200;
    const MARKER_FRAME: usize = 1_000;

    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    let mut marker = vec![0.0; BAR_FRAMES];
    marker[MARKER_FRAME] = 1.0;
    let audio = Arc::new(DecodedAudio {
        channels: vec![marker.clone(), marker],
        sample_rate: 44_100,
    });

    cmd_tx.push(EngineCommand::SetBpm(120.0)).unwrap();
    cmd_tx
        .push(EngineCommand::StartAudition {
            audio,
            start: AuditionStart::NextBar,
            looped: true,
        })
        .unwrap();
    let mut free_running = vec![0.0; 10_000 * 2];
    engine.process(&mut free_running, 2);

    cmd_tx.push(EngineCommand::Play).unwrap();
    let mut synchronized = vec![0.0; 2_000 * 2];
    engine.process(&mut synchronized, 2);

    assert!(
        synchronized[MARKER_FRAME * 2] > 0.9,
        "a WARP preview started while stopped must rejoin transport bar one"
    );
}

#[test]
fn next_bar_audition_survives_arrangement_loop_wraps() {
    let (mut engine, mut cmd_tx, mut event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    cmd_tx.push(EngineCommand::SetBpm(120.0)).unwrap();
    cmd_tx
        .push(EngineCommand::SetArrangementLoopRegion {
            start: 0,
            end: 44_100,
        })
        .unwrap();
    cmd_tx
        .push(EngineCommand::SetArrangementLoop(true))
        .unwrap();
    cmd_tx.push(EngineCommand::Seek(10_000)).unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();
    cmd_tx
        .push(EngineCommand::StartAudition {
            audio: make_constant_audio(88_200, 0.4),
            start: AuditionStart::NextBar,
            looped: true,
        })
        .unwrap();

    let mut became_audible = false;
    for _ in 0..200 {
        let mut block = vec![0.0; 512 * 2];
        engine.process(&mut block, 2);
        became_audible |= block.iter().any(|sample| sample.abs() > 0.1);
    }

    assert!(
        became_audible,
        "transport wrapping must not strand a synchronized Browser audition"
    );
    assert!(std::iter::from_fn(|| event_rx.pop().ok())
        .any(|event| matches!(event, EngineEvent::AuditionStarted)));
}

#[test]
fn queued_audition_starts_immediately_if_transport_stops_before_boundary() {
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    cmd_tx.push(EngineCommand::SetBpm(120.0)).unwrap();
    cmd_tx.push(EngineCommand::Seek(10_000)).unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();
    cmd_tx
        .push(EngineCommand::StartAudition {
            audio: make_constant_audio(4_096, 0.4),
            start: AuditionStart::NextBar,
            looped: false,
        })
        .unwrap();

    let mut queued = vec![0.0f32; 256];
    engine.process(&mut queued, 2);
    assert!(queued.iter().all(|sample| sample.abs() < f32::EPSILON));

    cmd_tx.push(EngineCommand::Stop).unwrap();
    let mut started = vec![0.0f32; 1_024];
    engine.process(&mut started, 2);

    assert!(started.iter().any(|sample| sample.abs() > 0.3));
    assert!(!engine.transport().is_playing());
}

#[test]
fn stopping_a_queued_only_audition_emits_a_terminal_event() {
    let (mut engine, mut cmd_tx, mut event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    cmd_tx.push(EngineCommand::SetBpm(120.0)).unwrap();
    cmd_tx.push(EngineCommand::Seek(10_000)).unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();
    cmd_tx
        .push(EngineCommand::StartAudition {
            audio: make_constant_audio(4_096, 0.4),
            start: AuditionStart::NextBar,
            looped: false,
        })
        .unwrap();

    let mut queued = vec![0.0f32; 256];
    engine.process(&mut queued, 2);
    assert!(queued.iter().all(|sample| sample.abs() < f32::EPSILON));

    // Stopping while the audition is queued (no voice fading) must
    // still emit AuditionStopped, otherwise a buffered AuditionQueued
    // polled after the stop leaves the UI stuck showing QUEUED.
    cmd_tx.push(EngineCommand::StopAudition).unwrap();
    let mut buf = vec![0.0f32; 90_000];
    engine.process(&mut buf, 2);
    assert!(buf.iter().all(|sample| sample.abs() < f32::EPSILON));

    let mut events = Vec::new();
    while let Ok(event) = event_rx.pop() {
        events.push(event);
    }
    let queued_at = events
        .iter()
        .position(|event| matches!(event, EngineEvent::AuditionQueued))
        .expect("audition must report queued");
    let stopped_at = events
        .iter()
        .position(|event| matches!(event, EngineEvent::AuditionStopped))
        .expect("stopping a queued audition must emit a terminal event");
    assert!(stopped_at > queued_at);
    assert!(!events
        .iter()
        .any(|event| matches!(event, EngineEvent::AuditionStarted)));
}

#[test]
fn beat_and_bar_boundaries_are_deterministic() {
    assert_eq!(next_audition_boundary(10_000, 120.0, 44_100, 1), 22_050);
    assert_eq!(next_audition_boundary(10_000, 120.0, 44_100, 4), 88_200);
    assert_eq!(next_audition_boundary(88_200, 120.0, 44_100, 4), 176_400);
}

#[test]
fn audition_loop_fades_the_source_boundary_without_silence_or_a_click() {
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    let samples: Vec<f32> = (0..4_096)
        .map(|frame| -0.5 + frame as f32 / 4_095.0)
        .collect();
    let audio = Arc::new(DecodedAudio {
        channels: vec![samples.clone(), samples],
        sample_rate: 44_100,
    });
    cmd_tx
        .push(EngineCommand::StartAudition {
            audio,
            start: AuditionStart::Immediate,
            looped: true,
        })
        .unwrap();

    let mut buf = vec![0.0f32; 20_000];
    engine.process(&mut buf, 2);

    let left: Vec<f32> = buf
        .as_chunks::<2>()
        .0
        .iter()
        .map(|frame| frame[0])
        .collect();
    assert!(left[4_500..].iter().any(|sample| sample.abs() > 0.3));
    let largest_step = left[300..]
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0f32, f32::max);
    assert!(largest_step < 0.02, "loop boundary step was {largest_step}");
}

#[test]
fn audition_reports_the_active_source_position_after_rendering() {
    let (mut engine, mut cmd_tx, mut event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    cmd_tx
        .push(EngineCommand::StartAudition {
            audio: make_constant_audio(4_096, 0.4),
            start: AuditionStart::Immediate,
            looped: true,
        })
        .unwrap();

    let mut output = vec![0.0; 1_024 * 2];
    engine.process(&mut output, 2);

    assert!(std::iter::from_fn(|| event_rx.pop().ok())
        .any(|event| event == EngineEvent::AuditionPosition(1_024)));
}

#[test]
fn note_clip_loop_renders() {
    use foniq_core::midi::{InstrumentKind, MidiNote};

    let tid = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) =
        graph_engine(&[routing_channel(tid), routing_channel(TrackId::MASTER)]);
    let cid = ClipId::new();

    // Set sample rate first so synth is initialized properly
    cmd_tx.push(EngineCommand::SetSampleRate(44_100)).unwrap();
    cmd_tx.push(EngineCommand::add_track(tid)).unwrap();
    cmd_tx
        .push(EngineCommand::set_built_in_instrument(
            tid,
            InstrumentKind::SubtractiveSynth,
            44_100,
        ))
        .unwrap();
    // Add note clip: 2 beats, looped over [0, 2) with total duration 4 beats
    cmd_tx
        .push(EngineCommand::AddNoteClip {
            track_id: tid,
            insertion: crate::clip_insertion::PreparedNoteClipInsertion::new(
                cid,
                0.0,
                4.0,
                0.0,
                true,
                0.0,
                2.0,
                foniq_core::perform::GrooveGrid::Off,
            ),
        })
        .unwrap();
    // Add a note at beat 0, 1 beat long
    cmd_tx
        .push(EngineCommand::AddNote {
            track_id: tid,
            clip_id: cid,
            insertion: crate::clip_insertion::PreparedNoteInsertion::new(MidiNote {
                pitch: 60,
                velocity: 100,
                start_beat: 0.0,
                duration_beats: 1.0,
                play: Default::default(),
            }),
        })
        .unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    // At 120 BPM, 1 beat = 22050 samples (44100 / 2)
    // Process enough frames to reach beat 3 (in the looped region)
    // 3 beats = 66150 samples
    let frames = 66_150;
    let mut buf = vec![0.0f32; frames * 2];
    engine.process(&mut buf, 2);

    // Check that there's audio in the looped region (around beat 2-3)
    // At beat 2.5 = sample 55125, the looped note should trigger again
    let looped_region_start = 44_100; // beat 2.0
    let looped_region_end = 66_150; // beat 3.0
    let has_audio_in_loop = buf[looped_region_start * 2..looped_region_end * 2]
        .iter()
        .any(|&s| s.abs() > 1e-6);
    assert!(
        has_audio_in_loop,
        "Expected synth audio in looped region (beat 2-3)"
    );
}

#[test]
fn note_clip_reports_triggered_pitches_for_device_feedback() {
    use foniq_core::midi::{InstrumentKind, MidiNote};

    let track_id = TrackId::new();
    let (mut engine, mut cmd_tx, mut event_rx) =
        graph_engine(&[routing_channel(track_id), routing_channel(TrackId::MASTER)]);
    let clip_id = ClipId::new();

    cmd_tx.push(EngineCommand::add_track(track_id)).unwrap();
    cmd_tx
        .push(EngineCommand::set_built_in_instrument(
            track_id,
            InstrumentKind::DrumRack,
            crate::engine::DEFAULT_SAMPLE_RATE,
        ))
        .unwrap();
    cmd_tx
        .push(EngineCommand::AddNoteClip {
            track_id,
            insertion: crate::clip_insertion::PreparedNoteClipInsertion::new(
                clip_id,
                0.0,
                1.0,
                0.0,
                false,
                0.0,
                0.0,
                foniq_core::perform::GrooveGrid::Off,
            ),
        })
        .unwrap();
    cmd_tx
        .push(EngineCommand::AddNote {
            track_id,
            clip_id,
            insertion: crate::clip_insertion::PreparedNoteInsertion::new(MidiNote {
                pitch: 36,
                velocity: 100,
                start_beat: 0.0,
                duration_beats: 0.25,
                play: Default::default(),
            }),
        })
        .unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut output = vec![0.0; 512 * 2];
    engine.process(&mut output, 2);

    assert!(std::iter::from_fn(|| event_rx.pop().ok()).any(|event| {
        matches!(
            event,
            EngineEvent::TrackNoteActivity(TrackNoteActivityEvent {
                track_id: event_track_id,
                triggered_notes,
            }) if event_track_id == track_id && triggered_notes == 1u128 << 36
        )
    }));
}

#[test]
fn synth_note_clip_does_not_report_drum_pad_activity() {
    use foniq_core::midi::{InstrumentKind, MidiNote};

    let track_id = TrackId::new();
    let (mut engine, mut cmd_tx, mut event_rx) =
        graph_engine(&[routing_channel(track_id), routing_channel(TrackId::MASTER)]);
    let clip_id = ClipId::new();

    cmd_tx.push(EngineCommand::add_track(track_id)).unwrap();
    cmd_tx
        .push(EngineCommand::set_built_in_instrument(
            track_id,
            InstrumentKind::SubtractiveSynth,
            crate::engine::DEFAULT_SAMPLE_RATE,
        ))
        .unwrap();
    cmd_tx
        .push(EngineCommand::AddNoteClip {
            track_id,
            insertion: crate::clip_insertion::PreparedNoteClipInsertion::new(
                clip_id,
                0.0,
                1.0,
                0.0,
                false,
                0.0,
                0.0,
                foniq_core::perform::GrooveGrid::Off,
            ),
        })
        .unwrap();
    cmd_tx
        .push(EngineCommand::AddNote {
            track_id,
            clip_id,
            insertion: crate::clip_insertion::PreparedNoteInsertion::new(MidiNote {
                pitch: 60,
                velocity: 100,
                start_beat: 0.0,
                duration_beats: 0.25,
                play: Default::default(),
            }),
        })
        .unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut output = vec![0.0; 512 * 2];
    engine.process(&mut output, 2);

    assert!(!std::iter::from_fn(|| event_rx.pop().ok()).any(|event| {
        matches!(
            event,
            EngineEvent::TrackNoteActivity(TrackNoteActivityEvent {
                track_id: event_track_id,
                ..
            }) if event_track_id == track_id
        )
    }));
}

#[test]
fn drum_pad_activity_dropped_by_a_full_event_ring_is_not_replayed_late() {
    use foniq_core::midi::{InstrumentKind, MidiNote};

    let track_id = TrackId::new();
    let (mut engine, mut cmd_tx, mut event_rx) =
        graph_engine(&[routing_channel(track_id), routing_channel(TrackId::MASTER)]);
    let clip_id = ClipId::new();
    cmd_tx.push(EngineCommand::add_track(track_id)).unwrap();
    cmd_tx
        .push(EngineCommand::set_built_in_instrument(
            track_id,
            InstrumentKind::DrumRack,
            crate::engine::DEFAULT_SAMPLE_RATE,
        ))
        .unwrap();
    cmd_tx
        .push(EngineCommand::AddNoteClip {
            track_id,
            insertion: crate::clip_insertion::PreparedNoteClipInsertion::new(
                clip_id,
                0.0,
                1.0,
                0.0,
                false,
                0.0,
                0.0,
                foniq_core::perform::GrooveGrid::Off,
            ),
        })
        .unwrap();
    cmd_tx
        .push(EngineCommand::AddNote {
            track_id,
            clip_id,
            insertion: crate::clip_insertion::PreparedNoteInsertion::new(MidiNote {
                pitch: 36,
                velocity: 100,
                start_beat: 0.0,
                duration_beats: 0.25,
                play: Default::default(),
            }),
        })
        .unwrap();

    let mut output = vec![0.0; 64 * 2];
    for _ in 0..600 {
        engine.process(&mut output, 2);
    }
    cmd_tx.push(EngineCommand::Play).unwrap();
    engine.process(&mut output, 2);

    let queued_events = std::iter::from_fn(|| event_rx.pop().ok()).count();
    assert_eq!(queued_events, foniq_core::constants::RING_BUFFER_CAPACITY);

    engine.process(&mut output, 2);
    assert!(!std::iter::from_fn(|| event_rx.pop().ok()).any(|event| {
        matches!(
            event,
            EngineEvent::TrackNoteActivity(TrackNoteActivityEvent {
                track_id: event_track_id,
                ..
            }) if event_track_id == track_id
        )
    }));
}

// ---- Automation ----
