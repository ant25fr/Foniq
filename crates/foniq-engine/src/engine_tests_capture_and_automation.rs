//! Track output capture and automation lanes.

use super::*;

#[test]
fn track_output_capture_is_post_fader_and_excludes_other_tracks() {
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    let (source, _) = constant_clip_track(&mut cmd_tx, 4096);
    let (other, _) = constant_clip_track(&mut cmd_tx, 4096);
    cmd_tx
        .push(EngineCommand::SetTrackGain(source, 0.5))
        .unwrap();
    cmd_tx
        .push(EngineCommand::SetTrackPan(source, 0.0))
        .unwrap();
    cmd_tx
        .push(EngineCommand::SetRouting(routing_plan(&[
            routing_channel(source),
            routing_channel(other),
            routing_channel(TrackId::MASTER),
        ])))
        .unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut output = vec![0.0; 256];
    let mut capture = vec![0.0; output.len()];
    engine.process_block(
        AudioProcessBlock::new(&mut output, 2)
            .with_track_output_capture(source.raw(), &mut capture),
    );

    assert!(capture
        .iter()
        .step_by(2)
        .all(|sample| (*sample - 0.25).abs() < 1e-6));
    assert!(capture
        .iter()
        .skip(1)
        .step_by(2)
        .all(|sample| sample.abs() < 1e-6));
    assert!(output.iter().skip(1).step_by(2).any(|sample| *sample > 0.3));
}

#[test]
fn track_output_capture_stays_aligned_across_arrangement_loop_wrap() {
    let source = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) =
        graph_engine(&[routing_channel(source), routing_channel(TrackId::MASTER)]);
    cmd_tx.push(EngineCommand::add_track(source)).unwrap();
    cmd_tx
        .push(EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: crate::clip_insertion::PreparedClipInsertion::new(),
            track_id: source,
            clip_id: ClipId::new(),
            audio: make_test_audio(32),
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
        .push(EngineCommand::SetArrangementLoopRegion { start: 4, end: 16 })
        .unwrap();
    cmd_tx
        .push(EngineCommand::SetArrangementLoop(true))
        .unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut output = vec![0.0; 24 * 2];
    let mut capture = vec![0.0; output.len()];
    engine.process_block(
        AudioProcessBlock::new(&mut output, 2)
            .with_track_output_capture(source.raw(), &mut capture),
    );

    assert_eq!(capture, output);
    assert_eq!(&capture[16 * 2..24 * 2], &capture[4 * 2..12 * 2]);
}

#[test]
fn track_output_capture_excludes_sends_returns_master_and_inaudible_sources() {
    let (mut engine, mut cmd_tx, source, bus) = engine_with_send(1.0);
    cmd_tx
        .push(EngineCommand::SetTrackGain(TrackId::MASTER, 0.25))
        .unwrap();
    // Past the master fader's glide.
    engine.process(&mut vec![0.0; 512], 2);
    let mut output = vec![0.0; 256];
    let mut capture = vec![0.0; output.len()];
    engine.process_block(
        AudioProcessBlock::new(&mut output, 2)
            .with_track_output_capture(source.raw(), &mut capture),
    );
    let direct = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    assert!((capture[0] - direct).abs() < 1e-6);
    assert!((output[0] - direct * 0.5).abs() < 1e-3);

    cmd_tx
        .push(start_audition(make_constant_audio(4096, 0.8)))
        .unwrap();
    engine.process_block(
        AudioProcessBlock::new(&mut output, 2)
            .with_track_output_capture(source.raw(), &mut capture),
    );
    assert!((capture[0] - direct).abs() < 1e-6);
    let output_peak = output.iter().copied().fold(0.0_f32, f32::max);
    let capture_peak = capture.iter().copied().fold(0.0_f32, f32::max);
    assert!(
        output_peak > capture_peak,
        "Browser Audition must stay outside the Track tap"
    );

    let solo = TrackId::new();
    cmd_tx.push(EngineCommand::add_track(solo)).unwrap();
    cmd_tx
        .push(EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: crate::clip_insertion::PreparedClipInsertion::new(),
            track_id: solo,
            clip_id: ClipId::new(),
            audio: make_constant_audio(4096, 0.5),
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration: 4096,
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
        .push(EngineCommand::SetTrackSolo(solo, true))
        .unwrap();
    cmd_tx
        .push(EngineCommand::SetRouting(routing_plan(&[
            RoutingChannel {
                sends: vec![bus],
                ..routing_channel(source)
            },
            routing_channel(solo),
            RoutingChannel {
                is_bus: true,
                ..routing_channel(bus)
            },
            routing_channel(TrackId::MASTER),
        ])))
        .unwrap();
    capture.fill(1.0);
    engine.process_block(
        AudioProcessBlock::new(&mut output, 2)
            .with_track_output_capture(source.raw(), &mut capture),
    );
    assert!(capture.iter().all(|sample| *sample == 0.0));
}

#[test]
fn track_output_capture_follows_active_gain_and_pan_automation() {
    use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};

    let (mut engine, mut cmd_tx, mut event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    let (source, _) = constant_clip_track(&mut cmd_tx, 4096);
    let mut gain = AutomationLane::new(AutomationTarget::TrackGain);
    gain.insert_point(AutomationPoint {
        beat: 0.0,
        value: 0.25,
        curve: 0.0,
    });
    let mut pan = AutomationLane::new(AutomationTarget::TrackPan);
    pan.insert_point(AutomationPoint {
        beat: 0.0,
        value: 1.0,
        curve: 0.0,
    });
    for lane in [gain, pan] {
        cmd_tx
            .push(EngineCommand::SetAutomationLane {
                track_id: source,
                insertion: crate::clip_insertion::PreparedAutomationLaneInsertion::new(lane),
            })
            .unwrap();
    }
    cmd_tx
        .push(EngineCommand::SetRouting(routing_plan(&[
            routing_channel(source),
            routing_channel(TrackId::MASTER),
        ])))
        .unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    crate::test_support::fulfill_insertion_setup(&mut engine, &mut event_rx);
    let mut output = vec![0.0; 256];
    let mut capture = vec![0.0; output.len()];
    engine.process_block(
        AudioProcessBlock::new(&mut output, 2)
            .with_track_output_capture(source.raw(), &mut capture),
    );

    assert!(capture.iter().step_by(2).all(|sample| sample.abs() < 1e-6));
    assert!(capture
        .iter()
        .skip(1)
        .step_by(2)
        .all(|sample| (*sample - 0.25).abs() < 1e-6));
}

#[test]
fn gain_lane_ramps_track_volume_down() {
    use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};

    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    let sr = engine.sample_rate();
    let frames_total = sr as usize; // one second of audio
    let (tid, _cid) = constant_clip_track(&mut cmd_tx, frames_total);

    // 120 BPM: one second = 2 beats. Ramp 1.0 -> 0.0 across it.
    let mut lane = AutomationLane::new(AutomationTarget::TrackGain);
    lane.insert_point(AutomationPoint {
        beat: 0.0,
        value: 1.0,
        curve: 0.0,
    });
    lane.insert_point(AutomationPoint {
        beat: 2.0,
        value: 0.0,
        curve: 0.0,
    });
    cmd_tx
        .push(EngineCommand::SetAutomationLane {
            track_id: tid,
            insertion: crate::clip_insertion::PreparedAutomationLaneInsertion::new(lane),
        })
        .unwrap();
    cmd_tx
        .push(EngineCommand::SetRouting(routing_plan(&[
            routing_channel(tid),
            routing_channel(TrackId::MASTER),
        ])))
        .unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    let block = 512usize;
    let mut buf = vec![0.0f32; block * 2];
    let mut first_rms = None;
    let mut mid_rms = None;
    let blocks = frames_total / block;
    for i in 0..blocks {
        buf.fill(0.0);
        engine.process(&mut buf, 2);
        if i == 0 {
            first_rms = Some(rms(&buf));
        }
        if i == blocks / 2 {
            mid_rms = Some(rms(&buf));
        }
    }
    let last_rms = rms(&buf);
    let (first, mid) = (first_rms.unwrap(), mid_rms.unwrap());

    // 0.5 amplitude through center equal-power pan = ~0.354 RMS.
    assert!(first > 0.3, "start should be near full volume: {first}");
    assert!(
        mid < first * 0.7 && mid > first * 0.3,
        "midpoint should be roughly half: first {first}, mid {mid}"
    );
    assert!(
        last_rms < first * 0.1,
        "end should be near silent: first {first}, last {last_rms}"
    );
}

#[test]
fn pan_lane_moves_signal_between_channels() {
    use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};

    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    let sr = engine.sample_rate();
    let frames_total = sr as usize;
    let (tid, _cid) = constant_clip_track(&mut cmd_tx, frames_total);

    // Hard left for the first beat, hard right after.
    let mut lane = AutomationLane::new(AutomationTarget::TrackPan);
    lane.insert_point(AutomationPoint {
        beat: 0.0,
        value: 0.0,
        curve: 0.0,
    });
    lane.insert_point(AutomationPoint {
        beat: 1.0,
        value: 0.0,
        curve: 0.0,
    });
    lane.insert_point(AutomationPoint {
        beat: 1.01,
        value: 1.0,
        curve: 0.0,
    });
    cmd_tx
        .push(EngineCommand::SetAutomationLane {
            track_id: tid,
            insertion: crate::clip_insertion::PreparedAutomationLaneInsertion::new(lane),
        })
        .unwrap();
    cmd_tx
        .push(EngineCommand::SetRouting(routing_plan(&[
            routing_channel(tid),
            routing_channel(TrackId::MASTER),
        ])))
        .unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    let block = 512usize;
    let mut buf = vec![0.0f32; block * 2];
    engine.process(&mut buf, 2); // first block: hard left
    let l: f32 = buf.iter().step_by(2).map(|s| s.abs()).sum();
    let r: f32 = buf.iter().skip(1).step_by(2).map(|s| s.abs()).sum();
    assert!(l > 1.0 && r < 0.01, "expected hard left: l {l}, r {r}");

    // Jump past beat 1 and render again.
    let one_beat_samples = (sr as f64 * 60.0 / 120.0) as u64;
    cmd_tx
        .push(EngineCommand::Seek(one_beat_samples + 4096))
        .unwrap();
    buf.fill(0.0);
    engine.process(&mut buf, 2);
    let l: f32 = buf.iter().step_by(2).map(|s| s.abs()).sum();
    let r: f32 = buf.iter().skip(1).step_by(2).map(|s| s.abs()).sum();
    assert!(r > 1.0 && l < 0.01, "expected hard right: l {l}, r {r}");
}

#[test]
fn removing_a_lane_restores_the_knob_value() {
    use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};

    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    let sr = engine.sample_rate();
    let (tid, _cid) = constant_clip_track(&mut cmd_tx, sr as usize);

    let mut lane = AutomationLane::new(AutomationTarget::TrackGain);
    lane.insert_point(AutomationPoint {
        beat: 0.0,
        value: 0.0,
        curve: 0.0,
    });
    let lane_id = lane.id;
    cmd_tx
        .push(EngineCommand::SetAutomationLane {
            track_id: tid,
            insertion: crate::clip_insertion::PreparedAutomationLaneInsertion::new(lane),
        })
        .unwrap();
    cmd_tx
        .push(EngineCommand::SetRouting(routing_plan(&[
            routing_channel(tid),
            routing_channel(TrackId::MASTER),
        ])))
        .unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut buf = vec![0.0f32; 1024];
    engine.process(&mut buf, 2);
    assert!(rms(&buf) < 1e-6, "lane at zero should silence the track");

    cmd_tx
        .push(EngineCommand::RemoveAutomationLane {
            track_id: tid,
            lane_id,
        })
        .unwrap();
    buf.fill(0.0);
    engine.process(&mut buf, 2);
    assert!(
        rms(&buf) > 0.2,
        "removing the lane should restore the track gain"
    );
}
