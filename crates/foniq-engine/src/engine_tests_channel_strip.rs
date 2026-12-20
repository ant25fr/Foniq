//! Mute, solo, gain, pan, summing, clip moves and loops.

use super::*;

#[test]
fn mute_silences_track() {
    let tid = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) =
        graph_engine(&[routing_channel(tid), routing_channel(TrackId::MASTER)]);
    let cid = ClipId::new();
    let audio = make_constant_audio(100, 0.8);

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
    cmd_tx.push(EngineCommand::SetTrackMute(tid, true)).unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut buf = vec![0.0f32; 16];
    engine.process(&mut buf, 2);

    assert!(buf.iter().all(|&s| s == 0.0));
}

#[test]
fn solo_isolates_track() {
    let tid1 = TrackId::new();
    let tid2 = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[
        routing_channel(tid1),
        routing_channel(tid2),
        routing_channel(TrackId::MASTER),
    ]);
    let cid1 = ClipId::new();
    let cid2 = ClipId::new();

    let audio1 = make_constant_audio(100, 0.5);
    let audio2 = make_constant_audio(100, 0.3);

    cmd_tx.push(EngineCommand::add_track(tid1)).unwrap();
    cmd_tx.push(EngineCommand::add_track(tid2)).unwrap();
    cmd_tx
        .push(EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: crate::clip_insertion::PreparedClipInsertion::new(),
            track_id: tid1,
            clip_id: cid1,
            audio: audio1,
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
    cmd_tx
        .push(EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: crate::clip_insertion::PreparedClipInsertion::new(),
            track_id: tid2,
            clip_id: cid2,
            audio: audio2,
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
    // Solo track 1 only
    cmd_tx
        .push(EngineCommand::SetTrackSolo(tid1, true))
        .unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut buf = vec![0.0f32; 16]; // 8 frames
    engine.process(&mut buf, 2);

    // Only track 1 should be audible (0.5 * pan_gain)
    let expected = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    for frame in 0..8 {
        assert!(
            (buf[frame * 2] - expected).abs() < 1e-4,
            "frame {} L: expected {} got {}",
            frame,
            expected,
            buf[frame * 2]
        );
    }
}

#[test]
fn gain_scaling() {
    let tid = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) =
        graph_engine(&[routing_channel(tid), routing_channel(TrackId::MASTER)]);
    let cid = ClipId::new();
    let audio = make_constant_audio(100, 1.0);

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
    cmd_tx.push(EngineCommand::SetTrackGain(tid, 0.5)).unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut buf = vec![0.0f32; 16];
    engine.process(&mut buf, 2);

    let expected = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    assert!((buf[0] - expected).abs() < 1e-4);
}

#[test]
fn pan_hard_left() {
    let tid = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) =
        graph_engine(&[routing_channel(tid), routing_channel(TrackId::MASTER)]);
    let cid = ClipId::new();
    let audio = make_constant_audio(100, 1.0);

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
    cmd_tx.push(EngineCommand::SetTrackPan(tid, 0.0)).unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut buf = vec![0.0f32; 16];
    engine.process(&mut buf, 2);

    // Left channel should be full (1.0 * 1.0), right should be ~0
    assert!((buf[0] - 1.0).abs() < 1e-4, "left should be ~1.0");
    assert!(buf[1].abs() < 1e-4, "right should be ~0.0");
}

#[test]
fn multi_track_summing() {
    let tid1 = TrackId::new();
    let tid2 = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[
        routing_channel(tid1),
        routing_channel(tid2),
        routing_channel(TrackId::MASTER),
    ]);
    let cid1 = ClipId::new();
    let cid2 = ClipId::new();

    let audio1 = make_constant_audio(100, 0.3);
    let audio2 = make_constant_audio(100, 0.4);

    cmd_tx.push(EngineCommand::add_track(tid1)).unwrap();
    cmd_tx.push(EngineCommand::add_track(tid2)).unwrap();
    cmd_tx
        .push(EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: crate::clip_insertion::PreparedClipInsertion::new(),
            track_id: tid1,
            clip_id: cid1,
            audio: audio1,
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
    cmd_tx
        .push(EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: crate::clip_insertion::PreparedClipInsertion::new(),
            track_id: tid2,
            clip_id: cid2,
            audio: audio2,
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

    let mut buf = vec![0.0f32; 16];
    engine.process(&mut buf, 2);

    // Both at center pan: each channel = (0.3 + 0.4) * FRAC_1_SQRT_2
    let expected = (0.3 + 0.4) * std::f32::consts::FRAC_1_SQRT_2;
    assert!(
        (buf[0] - expected).abs() < 1e-3,
        "expected {} got {}",
        expected,
        buf[0]
    );
}

#[test]
fn empty_routed_track_is_silent_during_playback() {
    let tid = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) =
        graph_engine(&[routing_channel(tid), routing_channel(TrackId::MASTER)]);
    cmd_tx.push(EngineCommand::add_track(tid)).unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();
    let mut buf = [1.0; 16];
    engine.process(&mut buf, 2);
    assert_eq!(buf, [0.0; 16]);
}

#[test]
fn per_track_metering_events() {
    let tid = TrackId::new();
    let (mut engine, mut cmd_tx, mut event_rx) =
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

    let mut buf = vec![0.0f32; 16];
    engine.process(&mut buf, 2);

    let mut found_track_meter = false;
    while let Ok(event) = event_rx.pop() {
        if let EngineEvent::TrackMeter(TrackMeterEvent {
            track_id,
            peak_l,
            peak_r,
        }) = event
        {
            if track_id == tid {
                found_track_meter = true;
                assert!(peak_l > 0.0);
                assert!(peak_r > 0.0);
            }
        }
    }
    assert!(found_track_meter);
}

#[test]
fn transport_auto_stop_multitrack() {
    let tid = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) =
        graph_engine(&[routing_channel(tid), routing_channel(TrackId::MASTER)]);
    let cid = ClipId::new();
    let audio = make_constant_audio(16, 0.5);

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
            duration: 16,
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

    // Request 32 frames, but only 16 frames of audio exist
    let mut buf = vec![0.0f32; 64];
    engine.process(&mut buf, 2);

    assert!(!engine.transport().is_playing());
    assert_eq!(engine.transport().position(), 16);
}

#[test]
fn move_clip_changes_position() {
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
    cmd_tx
        .push(EngineCommand::MoveClip {
            track_id: tid,
            clip_id: cid,
            new_position: 50,
        })
        .unwrap();

    let mut buf = vec![0.0f32; 8];
    engine.process(&mut buf, 2);

    // Clip is now at position 50, engine should recognize this
    assert_eq!(engine.tracks()[0].playback_source.clips[0].position, 50);
}

#[test]
fn add_clip_with_loop_plays_looped_audio() {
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
            duration: 200,
            loop_enabled: true,
            loop_start: 0,
            loop_end: 100,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        })
        .unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    // Process 200 frames (source is only 100 frames, but loop should fill)
    let mut buf = vec![0.0f32; 400]; // 200 frames stereo
    engine.process(&mut buf, 2);

    // Frame 150 should have non-zero audio (looped region)
    let pan_gain = std::f32::consts::FRAC_1_SQRT_2;
    let expected = 0.5 * pan_gain;
    assert!(
        (buf[150 * 2] - expected).abs() < 1e-4,
        "frame 150 L: expected ~{expected}, got {}",
        buf[150 * 2]
    );
}

#[test]
fn resize_clip_preserves_loop_state() {
    let tid = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) =
        graph_engine(&[routing_channel(tid), routing_channel(TrackId::MASTER)]);
    let cid = ClipId::new();
    let audio = make_constant_audio(100, 0.5);

    cmd_tx.push(EngineCommand::add_track(tid)).unwrap();
    // Add clip without loop
    cmd_tx
        .push(EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: crate::clip_insertion::PreparedClipInsertion::new(),
            track_id: tid,
            clip_id: cid,
            audio: audio.clone(),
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
    // Enable loop via SetClipLoop
    cmd_tx
        .push(EngineCommand::SetClipLoop {
            track_id: tid,
            clip_id: cid,
            enabled: true,
            loop_start: 0,
            loop_end: 100,
        })
        .unwrap();
    // Process to apply commands
    let mut buf = vec![0.0f32; 8];
    engine.process(&mut buf, 2);

    // Simulate resize: Remove + Add with loop fields
    cmd_tx.push(EngineCommand::RemoveClip(tid, cid)).unwrap();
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
            duration: 200,
            loop_enabled: true,
            loop_start: 0,
            loop_end: 100,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        })
        .unwrap();
    cmd_tx.push(EngineCommand::Seek(0)).unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut buf = vec![0.0f32; 400]; // 200 frames
    engine.process(&mut buf, 2);

    // Frame 150 (in looped region) should have audio
    let pan_gain = std::f32::consts::FRAC_1_SQRT_2;
    let expected = 0.5 * pan_gain;
    assert!(
        (buf[150 * 2] - expected).abs() < 1e-4,
        "frame 150 L after resize: expected ~{expected}, got {}",
        buf[150 * 2]
    );
}
