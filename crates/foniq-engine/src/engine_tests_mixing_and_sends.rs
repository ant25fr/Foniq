//! Effect tails, master, buses and sends.

use super::*;

#[test]
fn effect_tails_ring_out_after_stop() {
    // A delay tail must keep sounding after the transport stops:
    // effect chains process while stopped. (This is also what
    // delivers queued plugin param changes without pressing play.)
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    let sr = engine.sample_rate() as usize;
    let (tid, _cid) = constant_clip_track(&mut cmd_tx, sr);

    let effect_id = foniq_core::id::EffectId::new();
    cmd_tx
        .push(EngineCommand::insert_built_in_effect(
            tid,
            effect_id,
            foniq_core::effect::EffectType::Delay,
            crate::engine::DEFAULT_SAMPLE_RATE,
        ))
        .unwrap();
    cmd_tx
        .push(EngineCommand::SetRouting(routing_plan(&[
            RoutingChannel {
                effects: vec![routing_effect(effect_id)],
                ..routing_channel(tid)
            },
            routing_channel(TrackId::MASTER),
        ])))
        .unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    // Delay time defaults to 500 ms: play well past it so echoes
    // exist, then listen for them after stop.
    let mut buf = vec![0.0f32; 1024];
    for _ in 0..60 {
        buf.fill(0.0);
        engine.process(&mut buf, 2);
    }
    cmd_tx.push(EngineCommand::Stop).unwrap();
    buf.fill(0.0);
    engine.process(&mut buf, 2); // drains Stop, first stopped block

    let mut tail = 0.0f32;
    for _ in 0..40 {
        buf.fill(0.0);
        engine.process(&mut buf, 2);
        tail += buf.iter().map(|s| s.abs()).sum::<f32>();
    }
    assert!(
        tail > 0.01,
        "delay tail should ring out after stop, got {tail}"
    );
}

#[test]
fn master_gain_scales_the_summed_mix() {
    let tid = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) =
        graph_engine(&[routing_channel(tid), routing_channel(TrackId::MASTER)]);
    let cid = ClipId::new();
    cmd_tx.push(EngineCommand::add_track(tid)).unwrap();
    cmd_tx
        .push(EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: crate::clip_insertion::PreparedClipInsertion::new(),
            track_id: tid,
            clip_id: cid,
            audio: make_constant_audio(100, 0.5),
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
        .push(EngineCommand::SetTrackGain(TrackId::MASTER, 0.5))
        .unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut buf = vec![0.0f32; 16];
    engine.process(&mut buf, 2);

    let expected = 0.5 * std::f32::consts::FRAC_1_SQRT_2 * 0.5;
    assert!(
        (buf[0] - expected).abs() < 1e-4,
        "master gain 0.5 should halve the mix: expected {expected} got {}",
        buf[0]
    );
}

#[test]
fn master_effect_chain_processes_the_summed_mix() {
    use foniq_core::effect::EffectType;
    let tid = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) =
        graph_engine(&[routing_channel(tid), routing_channel(TrackId::MASTER)]);
    let cid = ClipId::new();
    cmd_tx.push(EngineCommand::add_track(tid)).unwrap();
    cmd_tx
        .push(EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: crate::clip_insertion::PreparedClipInsertion::new(),
            track_id: tid,
            clip_id: cid,
            audio: make_constant_audio(4_096, 0.5),
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration: 4_096,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        })
        .unwrap();
    // A master EQ with the LF shelf slammed down should attenuate a
    // constant (DC-heavy) signal relative to the flat default.
    let eq_id = EffectId::new();
    cmd_tx
        .push(EngineCommand::insert_built_in_effect(
            TrackId::MASTER,
            eq_id,
            EffectType::Eq,
            crate::engine::DEFAULT_SAMPLE_RATE,
        ))
        .unwrap();
    cmd_tx
        .push(EngineCommand::SetEffectParam {
            track_id: TrackId::MASTER,
            effect_id: eq_id,
            param_index: 0, // LF gain
            value: -15.0,
        })
        .unwrap();
    cmd_tx
        .push(EngineCommand::SetEffectParam {
            track_id: TrackId::MASTER,
            effect_id: eq_id,
            param_index: 1, // LF freq up to make the cut obvious
            value: 450.0,
        })
        .unwrap();
    cmd_tx
        .push(EngineCommand::SetRouting(routing_plan(&[
            routing_channel(tid),
            RoutingChannel {
                effects: vec![routing_effect(eq_id)],
                ..routing_channel(TrackId::MASTER)
            },
        ])))
        .unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();

    let mut buf = vec![0.0f32; 2_048];
    let mut last_rms = 0.0f32;
    for _ in 0..3 {
        buf.fill(0.0);
        engine.process(&mut buf, 2);
        last_rms = (buf.iter().map(|s| s * s).sum::<f32>() / buf.len() as f32).sqrt();
    }
    let flat = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    assert!(
        last_rms < flat * 0.5,
        "master LF cut should attenuate the constant mix well below {flat}, got {last_rms}"
    );

    // Bypassing the master EQ restores the flat mix, faded over 64 frames
    // so that it does not click.
    let heard = buf[buf.len() - 2];
    cmd_tx
        .push(EngineCommand::SetEffectBypass {
            track_id: TrackId::MASTER,
            effect_id: eq_id,
            bypass: true,
        })
        .unwrap();
    buf.fill(0.0);
    engine.process(&mut buf, 2);
    assert!(
        (buf[0] - heard).abs() < flat / 32.0,
        "the bypass starts from what was heard, {heard}, got {}",
        buf[0]
    );
    assert!(
        (buf[128] - flat).abs() < 1e-3,
        "bypassed master chain should pass the mix through, got {}",
        buf[128]
    );
}

// ── Busses (return channels) ────────────────────────────────────────

#[test]
fn send_routes_post_fader_signal_into_the_bus() {
    // Full send on a flat bus doubles the track's contribution
    // (dry path + bus path), zero send leaves it dry.
    let (mut engine, _cmd, _tid, _bus) = engine_with_send(1.0);
    let mut buf = vec![0.0f32; 512];
    engine.process(&mut buf, 2);
    let dry = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    assert!(
        (buf[0] - dry * 2.0).abs() < 1e-3,
        "dry + unity send should double: expected {} got {}",
        dry * 2.0,
        buf[0]
    );

    let (mut engine, _cmd, _tid, _bus) = engine_with_send(0.0);
    let mut buf = vec![0.0f32; 512];
    engine.process(&mut buf, 2);
    assert!(
        (buf[0] - dry).abs() < 1e-3,
        "zero send stays dry: expected {dry} got {}",
        buf[0]
    );
}

#[test]
fn bus_gain_and_mute_shape_the_return() {
    let (mut engine, mut cmd_tx, _tid, bus) = engine_with_send(1.0);
    cmd_tx.push(EngineCommand::SetTrackGain(bus, 0.5)).unwrap();
    let mut buf = vec![0.0f32; 512];
    // The first block carries the fader's glide to its new place.
    engine.process(&mut buf, 2);
    buf.fill(0.0);
    engine.process(&mut buf, 2);
    let dry = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    assert!(
        (buf[0] - dry * 1.5).abs() < 1e-3,
        "half-gain bus adds half a contribution: expected {} got {}",
        dry * 1.5,
        buf[0]
    );

    cmd_tx.push(EngineCommand::SetTrackMute(bus, true)).unwrap();
    buf.fill(0.0);
    engine.process(&mut buf, 2);
    for (frame, pair) in buf.as_chunks::<2>().0.iter().enumerate() {
        let remaining = 63usize.saturating_sub(frame) as f32 / 64.0;
        let expected = dry + dry * 0.5 * remaining;
        assert!(
            pair.iter().all(|sample| (*sample - expected).abs() < 1e-6),
            "bus mute frame {frame}: expected {expected}, got {pair:?}"
        );
    }
}

#[test]
fn soloed_bus_keeps_its_send_input_and_suppresses_the_dry_path() {
    let (mut engine, mut cmd_tx, _track_id, bus_id) = engine_with_send(1.0);
    cmd_tx
        .push(EngineCommand::SetTrackGain(bus_id, 0.5))
        .unwrap();
    cmd_tx
        .push(EngineCommand::SetTrackSolo(bus_id, true))
        .unwrap();

    let mut buf = vec![0.0f32; 512];
    // The fader and the solo fade take the first block to arrive.
    engine.process(&mut buf, 2);
    buf.fill(0.0);
    engine.process(&mut buf, 2);

    let dry = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    assert!(
        (buf[0] - dry * 0.5).abs() < 1e-3,
        "bus solo should output only the wet return: expected {} got {}",
        dry * 0.5,
        buf[0]
    );
}

#[test]
fn bus_effect_chain_processes_the_send_mix() {
    let (mut engine, mut cmd_tx, tid, bus) = engine_with_send(1.0);
    // Slam the bus EQ's LF shelf: the return should stop doubling
    // the constant (DC-heavy) signal.
    let eq_id = EffectId::new();
    cmd_tx
        .push(EngineCommand::insert_built_in_effect(
            bus,
            eq_id,
            foniq_core::effect::EffectType::Eq,
            crate::engine::DEFAULT_SAMPLE_RATE,
        ))
        .unwrap();
    cmd_tx
        .push(EngineCommand::SetEffectParam {
            track_id: bus,
            effect_id: eq_id,
            param_index: 0,
            value: -15.0,
        })
        .unwrap();
    cmd_tx
        .push(EngineCommand::SetEffectParam {
            track_id: bus,
            effect_id: eq_id,
            param_index: 1,
            value: 450.0,
        })
        .unwrap();

    cmd_tx
        .push(EngineCommand::SetRouting(routing_plan(&[
            RoutingChannel {
                sends: vec![bus],
                ..routing_channel(tid)
            },
            RoutingChannel {
                is_bus: true,
                effects: vec![routing_effect(eq_id)],
                ..routing_channel(bus)
            },
            routing_channel(TrackId::MASTER),
        ])))
        .unwrap();

    let mut buf = vec![0.0f32; 2_048];
    let mut rms = 0.0f32;
    for _ in 0..3 {
        buf.fill(0.0);
        engine.process(&mut buf, 2);
        rms = (buf.iter().map(|s| s * s).sum::<f32>() / buf.len() as f32).sqrt();
    }
    let dry = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    assert!(
        rms > dry * 0.8 && rms < dry * 1.6,
        "cut return should sit near the dry level, got {rms} (dry {dry})"
    );
}

#[test]
fn remove_bus_drops_its_sends() {
    let (mut engine, mut cmd_tx, _tid, bus) = engine_with_send(1.0);
    cmd_tx.push(EngineCommand::RemoveBus(bus)).unwrap();
    let mut buf = vec![0.0f32; 512];
    engine.process(&mut buf, 2);
    let dry = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    assert!(
        (buf[0] - dry).abs() < 1e-3,
        "after RemoveBus only the dry path remains: expected {dry} got {}",
        buf[0]
    );
    assert!(engine.tracks()[0].sends.is_empty(), "sends cleaned up");
}

#[test]
fn remove_bus_drops_its_send_automation() {
    use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};

    let (mut engine, mut cmd_tx, track_id, bus_id) = engine_with_send(0.0);
    let mut lane = AutomationLane::new(AutomationTarget::Send { bus_id });
    lane.insert_point(AutomationPoint {
        beat: 0.0,
        value: 1.0,
        curve: 0.0,
    });
    cmd_tx
        .push(EngineCommand::SetAutomationLane {
            track_id,
            insertion: crate::clip_insertion::PreparedAutomationLaneInsertion::new(lane),
        })
        .unwrap();
    cmd_tx.push(EngineCommand::RemoveBus(bus_id)).unwrap();

    let mut buf = vec![0.0f32; 512];
    engine.process(&mut buf, 2);

    assert!(
        engine.tracks()[0].sends.is_empty(),
        "removed bus automation must not recreate a stale send"
    );
}

#[test]
fn bus_gain_automation_rides_the_return() {
    use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};
    let (mut engine, mut cmd_tx, _tid, bus) = engine_with_send(1.0);
    // Lane pinned at zero: the return contributes nothing even
    // though the bus fader sits at unity.
    let mut lane = AutomationLane::new(AutomationTarget::TrackGain);
    lane.insert_point(AutomationPoint {
        beat: 0.0,
        value: 0.0,
        curve: 0.0,
    });
    cmd_tx
        .push(EngineCommand::SetAutomationLane {
            track_id: bus,
            insertion: crate::clip_insertion::PreparedAutomationLaneInsertion::new(lane),
        })
        .unwrap();
    let mut buf = vec![0.0f32; 512];
    engine.process(&mut buf, 2);
    let dry = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    assert!(
        (buf[0] - dry).abs() < 1e-3,
        "zeroed bus gain lane should leave only the dry path: expected {dry} got {}",
        buf[0]
    );
}

#[test]
fn send_automation_opens_the_send() {
    use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};
    // Send starts closed; a lane at 1.0 opens it.
    let (mut engine, mut cmd_tx, tid, bus) = engine_with_send(0.0);
    let mut lane = AutomationLane::new(AutomationTarget::Send { bus_id: bus });
    lane.insert_point(AutomationPoint {
        beat: 0.0,
        value: 1.0,
        curve: 0.0,
    });
    cmd_tx
        .push(EngineCommand::SetAutomationLane {
            track_id: tid,
            insertion: crate::clip_insertion::PreparedAutomationLaneInsertion::new(lane),
        })
        .unwrap();
    let mut buf = vec![0.0f32; 512];
    engine.process(&mut buf, 2);
    let dry = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    assert!(
        (buf[0] - dry * 2.0).abs() < 1e-3,
        "send lane at 1.0 should double like a unity send: expected {} got {}",
        dry * 2.0,
        buf[0]
    );
}

#[test]
fn master_gain_automation_shapes_the_mix() {
    use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};
    let (mut engine, mut cmd_tx, _tid, _bus) = engine_with_send(0.0);
    let mut lane = AutomationLane::new(AutomationTarget::TrackGain);
    lane.insert_point(AutomationPoint {
        beat: 0.0,
        value: 0.25, // normalized: gain range 0..2 -> 0.5x
        curve: 0.0,
    });
    cmd_tx
        .push(EngineCommand::SetAutomationLane {
            track_id: TrackId::MASTER,
            insertion: crate::clip_insertion::PreparedAutomationLaneInsertion::new(lane),
        })
        .unwrap();
    let mut buf = vec![0.0f32; 512];
    engine.process(&mut buf, 2);
    let dry = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    assert!(
        (buf[0] - dry * 0.5).abs() < 1e-3,
        "master lane at 0.25 (=0.5x) should halve the mix: expected {} got {}",
        dry * 0.5,
        buf[0]
    );
}

#[test]
fn seek_audition_moves_the_playing_voice() {
    let (mut engine, mut cmd_tx, mut event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    cmd_tx
        .push(EngineCommand::StartAudition {
            audio: make_constant_audio(4_096, 0.4),
            start: AuditionStart::Immediate,
            looped: false,
        })
        .unwrap();
    let mut buf = vec![0.0f32; 512];
    engine.process(&mut buf, 2);
    cmd_tx
        .push(EngineCommand::SeekAudition {
            position_frames: 2_048,
        })
        .unwrap();
    engine.process(&mut buf, 2);
    let mut saw_position = None;
    while let Ok(event) = event_rx.pop() {
        if let EngineEvent::AuditionPosition(position) = event {
            saw_position = Some(position);
        }
    }
    let position = saw_position.expect("a position event after the seek");
    assert!(
        (position as i64 - 2_048 - 512).abs() <= 512,
        "position {position} should be just past the seek target"
    );
}

/// The largest step between two neighbouring frames of the left channel.
fn largest_step(buffer: &[f32]) -> f32 {
    buffer
        .as_chunks::<2>()
        .0
        .iter()
        .map(|frame| frame[0])
        .collect::<Vec<_>>()
        .windows(2)
        .fold(0.0, |step, pair| step.max((pair[1] - pair[0]).abs()))
}

#[test]
fn faders_pans_sends_and_solo_move_without_a_step() {
    let dry = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    for case in ["gain", "pan", "send", "solo"] {
        let (mut engine, mut cmd_tx, track, bus) = engine_with_send(1.0);
        let mut buf = vec![0.0f32; 1_024];
        engine.process(&mut buf, 2);
        let before = buf[1_022];
        let command = match case {
            "gain" => EngineCommand::SetTrackGain(track, 0.0),
            "pan" => EngineCommand::SetTrackPan(track, 1.0),
            "send" => EngineCommand::SetSend {
                track_id: track,
                bus_id: bus,
                amount: 0.0,
            },
            _ => EngineCommand::SetTrackSolo(bus, true),
        };
        cmd_tx.push(command).unwrap();
        buf.fill(0.0);
        engine.process(&mut buf, 2);
        let after = buf[1_022];
        assert!(
            (before - after).abs() > dry * 0.5,
            "{case} changes the level"
        );
        // Five milliseconds spread the change: no frame carries much of it.
        assert!(
            (buf[0] - before).abs() < dry * 0.05 && largest_step(&buf) < dry * 0.05,
            "{case}: from {before}, first {}, step {}",
            buf[0],
            largest_step(&buf)
        );
    }
}

/// A ramp that says which frame is heard: frame `n` has the value `n / 20000`.
fn make_ramp_audio(frames: usize) -> Arc<DecodedAudio> {
    let ramp: Vec<f32> = (0..frames).map(|n| n as f32 / 20_000.0).collect();
    Arc::new(DecodedAudio {
        channels: vec![ramp.clone(), ramp],
        sample_rate: 44_100,
    })
}

#[test]
fn an_audition_started_on_the_head_of_a_file_goes_on_into_the_whole_file() {
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    cmd_tx.push(start_audition(make_ramp_audio(1_024))).unwrap();
    let mut block = vec![0.0f32; 1_024];
    // Frames 0 to 511 of the head are heard.
    engine.process(&mut block, 2);

    cmd_tx
        .push(EngineCommand::ReplaceAuditionAudio {
            audio: make_ramp_audio(8_192),
        })
        .unwrap();
    engine.process(&mut block, 2);
    // It goes on from where it was, with no restart.
    assert!((block[0] - 512.0 / 20_000.0).abs() < 1e-4, "{}", block[0]);
    // And past the end the head had.
    engine.process(&mut block, 2);
    assert!((block[0] - 1_024.0 / 20_000.0).abs() < 1e-4, "{}", block[0]);
    engine.process(&mut block, 2);
    assert!((block[0] - 1_536.0 / 20_000.0).abs() < 1e-4, "{}", block[0]);
}

#[test]
fn a_whole_file_that_arrives_after_the_audition_ended_plays_nothing() {
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[routing_channel(TrackId::MASTER)]);
    cmd_tx
        .push(EngineCommand::ReplaceAuditionAudio {
            audio: make_ramp_audio(8_192),
        })
        .unwrap();
    let mut block = vec![0.0f32; 1_024];
    engine.process(&mut block, 2);
    assert!(block.iter().all(|sample| sample.abs() < f32::EPSILON));
}
