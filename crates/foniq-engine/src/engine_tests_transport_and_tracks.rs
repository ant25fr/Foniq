//! Transport, tracks, clips and metering.

use super::*;

#[test]
fn new_returns_ring_buffer_endpoints() {
    let (engine, _cmd_tx, _event_rx) = AudioEngine::new();
    assert!(!engine.transport().is_playing());
    assert!(engine.tracks().is_empty());
}

#[test]
fn process_outputs_silence_when_stopped() {
    let (mut engine, _cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    let mut buf = vec![999.0f32; 512];
    engine.process(&mut buf, 2);

    assert!(buf.iter().all(|&s| s == 0.0));
}

#[test]
fn live_input_uses_the_target_track_while_transport_is_stopped() {
    let target = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) =
        graph_engine(&[routing_channel(target), routing_channel(TrackId::MASTER)]);
    cmd_tx.push(EngineCommand::add_track(target)).unwrap();
    let input = [0.5f32, -0.25, 0.25, -0.5];
    let mut output = [0.0; 4];

    engine.process_block(
        AudioProcessBlock::new(&mut output, 2).with_live_input(target.raw(), &input),
    );

    let centre = std::f32::consts::FRAC_1_SQRT_2;
    assert!((output[0] - 0.5 * centre).abs() < 1e-6);
    assert!((output[1] - -0.25 * centre).abs() < 1e-6);
    assert!((output[2] - 0.25 * centre).abs() < 1e-6);
    assert!((output[3] - -0.5 * centre).abs() < 1e-6);
}

#[test]
fn live_input_is_silent_when_its_target_does_not_exist() {
    let (mut engine, _cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    let mut output = [1.0; 4];
    engine.process_block(
        AudioProcessBlock::new(&mut output, 2).with_live_input(TrackId::new().raw(), &[0.5; 4]),
    );
    assert_eq!(output, [0.0; 4]);
}

#[test]
fn midi_clip_commands_keep_project_length_in_sync() {
    let track_id = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) =
        graph_engine(&[routing_channel(track_id), routing_channel(TrackId::MASTER)]);
    let clip_id = ClipId::new();
    cmd_tx.push(EngineCommand::add_track(track_id)).unwrap();
    cmd_tx
        .push(EngineCommand::AddNoteClip {
            track_id,
            insertion: crate::clip_insertion::PreparedNoteClipInsertion::new(
                clip_id,
                2.0,
                4.0,
                0.0,
                false,
                0.0,
                0.0,
                foniq_core::perform::GrooveGrid::Off,
            ),
        })
        .unwrap();
    let mut output = [0.0; 2];
    engine.process(&mut output, 2);
    assert_eq!(engine.transport().audio_length(), Some(132_300));

    cmd_tx.push(EngineCommand::SetBpm(60.0)).unwrap();
    cmd_tx
        .push(EngineCommand::MoveNoteClip {
            track_id,
            clip_id,
            new_position_beats: 4.0,
        })
        .unwrap();
    engine.process(&mut output, 2);
    assert_eq!(engine.transport().audio_length(), Some(352_800));

    cmd_tx
        .push(EngineCommand::RemoveNoteClip(track_id, clip_id))
        .unwrap();
    engine.process(&mut output, 2);
    assert_eq!(engine.transport().audio_length(), None);
}

#[test]
fn play_command_starts_transport() {
    let (mut engine, mut cmd_tx, mut event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);

    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut buf = vec![0.0f32; 8];
    engine.process(&mut buf, 2);

    assert!(engine.transport().is_playing());

    // Should have received PlaybackStarted event.
    let mut found_started = false;
    while let Ok(event) = event_rx.pop() {
        if event == EngineEvent::PlaybackStarted {
            found_started = true;
        }
    }
    assert!(found_started);
}

#[test]
fn stop_command_stops_transport() {
    let (mut engine, mut cmd_tx, mut event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);

    cmd_tx.push(EngineCommand::Play).unwrap();
    cmd_tx.push(EngineCommand::Stop).unwrap();

    let mut buf = vec![0.0f32; 8];
    engine.process(&mut buf, 2);

    assert!(!engine.transport().is_playing());

    let mut found_stopped = false;
    while let Ok(event) = event_rx.pop() {
        if event == EngineEvent::PlaybackStopped {
            found_stopped = true;
        }
    }
    assert!(found_stopped);
}

#[test]
fn clip_audio_and_play() {
    let tid = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) =
        graph_engine(&[routing_channel(tid), routing_channel(TrackId::MASTER)]);
    let audio = make_test_audio(1024);

    add_unity_clip(&mut cmd_tx, tid, Arc::clone(&audio));
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut buf = vec![0.0f32; 16]; // 8 frames stereo
    engine.process(&mut buf, 2);

    // The output should contain the first 8 frames of the test audio.
    for frame in 0..8 {
        let expected_l = audio.sample(0, frame);
        let expected_r = audio.sample(1, frame);
        let actual_l = buf[frame * 2];
        let actual_r = buf[frame * 2 + 1];
        assert!(
            (actual_l - expected_l).abs() < 1e-6,
            "frame {frame} L: expected {expected_l} got {actual_l}"
        );
        assert!(
            (actual_r - expected_r).abs() < 1e-6,
            "frame {frame} R: expected {expected_r} got {actual_r}"
        );
    }

    // Transport should have advanced by 8 frames.
    assert_eq!(engine.transport().position(), 8);
}

#[test]
fn seek_then_play() {
    let tid = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) =
        graph_engine(&[routing_channel(tid), routing_channel(TrackId::MASTER)]);
    let audio = make_test_audio(1024);

    add_unity_clip(&mut cmd_tx, tid, Arc::clone(&audio));
    cmd_tx.push(EngineCommand::Seek(100)).unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut buf = vec![0.0f32; 8]; // 4 frames stereo
    engine.process(&mut buf, 2);

    // Should be playing from position 100.
    let expected_l = audio.sample(0, 100);
    assert!((buf[0] - expected_l).abs() < 1e-6);
    assert_eq!(engine.transport().position(), 104);
}

#[test]
fn unload_audio_stops_and_clears_playback_lifecycle() {
    let tid = TrackId::new();
    let (mut engine, mut cmd_tx, mut event_rx) =
        graph_engine(&[routing_channel(tid), routing_channel(TrackId::MASTER)]);
    let audio = make_test_audio(1024);

    add_unity_clip(&mut cmd_tx, tid, audio);
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut buf = vec![0.0f32; 16];
    engine.process(&mut buf, 2);
    assert_eq!(engine.transport.audio_length(), Some(1024));

    cmd_tx.push(EngineCommand::UnloadAudio).unwrap();

    let mut buf = vec![0.0f32; 16];
    engine.process(&mut buf, 2);

    assert_eq!(engine.transport.audio_length(), None);
    assert!(buf.iter().all(|sample| *sample == 0.0));
    assert!(!engine.transport().is_playing());

    // Drain events and check for PlaybackStopped.
    let mut found_stopped = false;
    while let Ok(event) = event_rx.pop() {
        if event == EngineEvent::PlaybackStopped {
            found_stopped = true;
        }
    }
    assert!(found_stopped);
}

#[test]
fn set_bpm_command() {
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    cmd_tx.push(EngineCommand::SetBpm(140.0)).unwrap();

    let mut buf = vec![0.0f32; 8];
    engine.process(&mut buf, 2);

    assert!((engine.transport().bpm() - 140.0).abs() < f64::EPSILON);
}

#[test]
fn metering_events_are_sent() {
    let tid = TrackId::new();
    let (mut engine, mut cmd_tx, mut event_rx) =
        graph_engine(&[routing_channel(tid), routing_channel(TrackId::MASTER)]);
    let audio = make_test_audio(1024);

    add_unity_clip(&mut cmd_tx, tid, audio);
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut buf = vec![0.0f32; 512];
    engine.process(&mut buf, 2);

    let mut found_metering = false;
    while let Ok(event) = event_rx.pop() {
        if let EngineEvent::Metering(_) = event {
            found_metering = true;
        }
    }
    assert!(found_metering);
}

#[test]
fn position_events_are_sent() {
    let (mut engine, _cmd_tx, mut event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);

    let mut buf = vec![0.0f32; 64];
    engine.process(&mut buf, 2);

    let mut found_position = false;
    while let Ok(event) = event_rx.pop() {
        if let EngineEvent::PlaybackPosition(pos) = event {
            found_position = true;
            assert_eq!(pos, 0); // transport is stopped, position stays 0
        }
    }
    assert!(found_position);
}

#[test]
fn auto_stop_at_end_of_audio() {
    let tid = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) =
        graph_engine(&[routing_channel(tid), routing_channel(TrackId::MASTER)]);
    let audio = make_test_audio(16); // only 16 frames

    add_unity_clip(&mut cmd_tx, tid, audio);
    cmd_tx.push(EngineCommand::Play).unwrap();

    // Request 32 frames (more than the 16 available).
    let mut buf = vec![0.0f32; 64]; // 32 frames stereo
    engine.process(&mut buf, 2);

    // Transport should have auto-stopped at frame 16.
    assert!(!engine.transport().is_playing());
    assert_eq!(engine.transport().position(), 16);

    // Samples beyond the audio length should be 0 (DecodedAudio::sample
    // returns 0 for out-of-bounds).
    // Frames 16..31 should be silence.
    for frame in 16..32 {
        assert_eq!(buf[frame * 2], 0.0, "frame {frame} L should be 0");
        assert_eq!(buf[frame * 2 + 1], 0.0, "frame {frame} R should be 0");
    }
}

#[test]
fn stopping_on_its_own_at_the_song_end_reports_playback_stopped() {
    let tid = TrackId::new();
    let (mut engine, mut cmd_tx, mut event_rx) =
        graph_engine(&[routing_channel(tid), routing_channel(TrackId::MASTER)]);
    add_unity_clip(&mut cmd_tx, tid, make_test_audio(16));
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut stopped = false;
    for _ in 0..4 {
        engine.process(&mut [0.0f32; 64], 2);
        while let Ok(event) = event_rx.pop() {
            stopped |= event == EngineEvent::PlaybackStopped;
        }
    }

    assert!(!engine.transport().is_playing());
    assert!(stopped, "the UI would keep showing playing");
}

#[test]
fn arrangement_recording_advances_past_the_existing_content_end() {
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    let (tid, _) = constant_clip_track(&mut cmd_tx, 16);
    cmd_tx.push(EngineCommand::Seek(16)).unwrap();
    cmd_tx
        .push(EngineCommand::SetArrangementRecording(true))
        .unwrap();
    cmd_tx
        .push(EngineCommand::SetRouting(routing_plan(&[
            routing_channel(tid),
            routing_channel(TrackId::MASTER),
        ])))
        .unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    engine.process(&mut [0.0; 32], 2);

    assert_eq!(engine.transport().position(), 32);
    assert!(engine.transport().is_playing());

    cmd_tx.push(EngineCommand::Stop).unwrap();
    engine.process(&mut [0.0; 2], 2);
    assert_eq!(engine.transport().audio_length(), Some(16));
}

#[test]
fn multiple_process_calls_advance_position() {
    let tid = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) =
        graph_engine(&[routing_channel(tid), routing_channel(TrackId::MASTER)]);
    let audio = make_test_audio(1024);

    add_unity_clip(&mut cmd_tx, tid, audio);
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut buf = vec![0.0f32; 128]; // 64 frames
    engine.process(&mut buf, 2);
    assert_eq!(engine.transport().position(), 64);

    engine.process(&mut buf, 2);
    assert_eq!(engine.transport().position(), 128);

    engine.process(&mut buf, 2);
    assert_eq!(engine.transport().position(), 192);
}

#[test]
fn mono_audio_to_stereo_output() {
    let mono_audio = Arc::new(DecodedAudio {
        channels: vec![vec![0.5; 64]],
        sample_rate: 44_100,
    });

    let tid = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) =
        graph_engine(&[routing_channel(tid), routing_channel(TrackId::MASTER)]);
    add_unity_clip(&mut cmd_tx, tid, mono_audio);
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut buf = vec![0.0f32; 16]; // 8 frames stereo
    engine.process(&mut buf, 2);

    // Both channels should get the mono signal.
    for frame in 0..8 {
        assert!((buf[frame * 2] - 0.5).abs() < 1e-6);
        assert!((buf[frame * 2 + 1] - 0.5).abs() < 1e-6);
    }
}

#[test]
fn process_with_zero_length_buffer() {
    let (mut engine, _cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    let mut buf: Vec<f32> = vec![];
    // Should not panic.
    engine.process(&mut buf, 2);
}

// -- Multi-track tests --

#[test]
fn add_and_remove_tracks() {
    let tid1 = TrackId::new();
    let tid2 = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[
        routing_channel(tid1),
        routing_channel(tid2),
        routing_channel(TrackId::MASTER),
    ]);

    cmd_tx.push(EngineCommand::add_track(tid1)).unwrap();
    cmd_tx.push(EngineCommand::add_track(tid2)).unwrap();

    let mut buf = vec![0.0f32; 8];
    engine.process(&mut buf, 2);
    assert_eq!(engine.tracks().len(), 2);

    cmd_tx.push(EngineCommand::RemoveTrack(tid1)).unwrap();
    engine.process(&mut buf, 2);
    assert_eq!(engine.tracks().len(), 1);
    assert_eq!(engine.tracks()[0].id, tid2);
}

#[test]
fn reorder_tracks() {
    let tid1 = TrackId::new();
    let tid2 = TrackId::new();
    let tid3 = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[
        routing_channel(tid1),
        routing_channel(tid2),
        routing_channel(tid3),
        routing_channel(TrackId::MASTER),
    ]);

    cmd_tx.push(EngineCommand::add_track(tid1)).unwrap();
    cmd_tx.push(EngineCommand::add_track(tid2)).unwrap();
    cmd_tx.push(EngineCommand::add_track(tid3)).unwrap();

    let mut buf = vec![0.0f32; 8];
    engine.process(&mut buf, 2);
    assert_eq!(engine.tracks().len(), 3);
    assert_eq!(engine.tracks()[0].id, tid1);
    assert_eq!(engine.tracks()[1].id, tid2);
    assert_eq!(engine.tracks()[2].id, tid3);

    // Reverse the order
    cmd_tx
        .push(EngineCommand::ReorderTracks(vec![tid3, tid2, tid1]))
        .unwrap();
    engine.process(&mut buf, 2);
    assert_eq!(engine.tracks()[0].id, tid3);
    assert_eq!(engine.tracks()[1].id, tid2);
    assert_eq!(engine.tracks()[2].id, tid1);
}

#[test]
fn add_clip_and_play() {
    let tid = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) =
        graph_engine(&[routing_channel(tid), routing_channel(TrackId::MASTER)]);
    let cid = ClipId::new();
    let audio = make_constant_audio(100, 0.5);

    cmd_tx.push(EngineCommand::add_track(tid)).unwrap();
    cmd_tx
        .push(EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: crate::clip_insertion::PreparedClipInsertion::new(),
            track_id: tid,
            clip_id: cid,
            audio,
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration: 100,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        })
        .unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut buf = vec![0.0f32; 16]; // 8 frames
    engine.process(&mut buf, 2);

    // With center pan (0.5), equal power gives ~0.707 on each channel
    let expected = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    for frame in 0..8 {
        assert!(
            (buf[frame * 2] - expected).abs() < 1e-4,
            "frame {} L: expected {} got {}",
            frame,
            expected,
            buf[frame * 2]
        );
        assert!(
            (buf[frame * 2 + 1] - expected).abs() < 1e-4,
            "frame {} R: expected {} got {}",
            frame,
            expected,
            buf[frame * 2 + 1]
        );
    }
}

#[test]
fn clip_gain_is_applied_before_the_track_channel_strip() {
    let track_id = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) =
        graph_engine(&[routing_channel(track_id), routing_channel(TrackId::MASTER)]);
    let clip_id = ClipId::new();
    cmd_tx.push(EngineCommand::add_track(track_id)).unwrap();
    cmd_tx
        .push(EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: crate::clip_insertion::PreparedClipInsertion::new(),
            track_id,
            clip_id,
            audio: make_constant_audio(32, 1.0),
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration: 32,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        })
        .unwrap();
    cmd_tx
        .push(EngineCommand::SetClipGain {
            track_id,
            clip_id,
            linear_gain: 0.5,
        })
        .unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut output = vec![0.0; 8];
    engine.process(&mut output, 2);
    let expected = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    assert!(output
        .iter()
        .all(|sample| (*sample - expected).abs() < 1e-4));
}
