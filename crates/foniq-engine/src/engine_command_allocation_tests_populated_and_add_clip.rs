#![allow(clippy::unreachable)]
//! Engine command allocation tests: populated and add clip.

use super::*;

#[test]
fn populated_sampler_ratchet_fixture_proves_reset_owner_return_and_allocation_free_drain() {
    let (mut engine, mut commands, mut events, fixture) = playing(no_setup);
    let owner = prepare_populated_sampler_replacement(&mut commands, &fixture);
    for track in [fixture.synth, fixture.audio] {
        commands
            .push(EngineCommand::SetTrackMute(track, true))
            .unwrap();
    }
    // The existing mute ramp lasts 64 frames and sampler attack lasts 48 frames at 48kHz.
    engine.process(&mut [0.0; 128], 2);
    let mut output = [0.0; 32];
    engine.process(&mut output, 2);
    let expected = 0.125 * std::f32::consts::FRAC_1_SQRT_2;
    assert!(
        output
            .iter()
            .all(|sample| (*sample - expected).abs() < 1e-6),
        "settled original sampler expected={expected}, actual={output:?}"
    );
    while events.pop().is_ok() {}
    let instrument = engine
        .tracks()
        .iter()
        .find(|track| track.id == fixture.empty)
        .unwrap()
        .instrument
        .as_ref()
        .unwrap();
    assert_eq!(instrument.instrument_kind(), InstrumentKind::Sampler);
    assert_eq!(instrument.sample_name(), Some("Populated original sample"));
    assert_eq!(instrument.get_param(9), 0.5);
    let old_name_pointer = instrument.sample_name().unwrap().as_ptr();
    assert_eq!(
        owner.strong_count(),
        1,
        "installed sample is uniquely owned"
    );
    let case = cases()
        .into_iter()
        .find(|case| case.name == "LoadSamplerSample")
        .unwrap();
    let command = (case.command)(&fixture);
    assert!(
        matches!(command, EngineCommand::LoadSamplerSample { track_id, .. } if track_id == fixture.empty)
    );
    commands.push(command).unwrap();
    assert_eq!(
        crate::retirement::tests::allocations(|| engine.process(&mut output, 2)),
        (0, 0)
    );
    assert_eq!(
        output, [0.0; 32],
        "replacement resets sounding sampler voices"
    );
    let instrument = engine
        .tracks()
        .iter()
        .find(|track| track.id == fixture.empty)
        .unwrap()
        .instrument
        .as_ref()
        .unwrap();
    assert_eq!(instrument.sample_name(), Some("Hit"));
    assert_eq!(instrument.get_param(9), 0.5);
    let mut retired = None;
    while let Ok(event) = events.pop() {
        if let EngineEvent::RetiredInstrumentMedia(owners) = event {
            assert!(retired.is_none());
            retired = Some(owners);
        }
    }
    let retired = retired.expect("exact complete displaced owners return from the table command");
    assert_eq!(
        retired.sample.as_ref().map(Arc::as_ptr),
        Some(owner.as_ptr())
    );
    assert_eq!(retired.name.as_ref().unwrap().as_ptr(), old_name_pointer);
    assert_eq!(owner.strong_count(), 1);
    drop(retired);
    assert_eq!(owner.strong_count(), 0);
    commands
        .push(EngineCommand::ExternalNoteOn {
            track_id: fixture.empty,
            pitch: 60,
            velocity: 127,
        })
        .unwrap();
    assert_eq!(
        crate::retirement::tests::allocations(|| engine.process(&mut output, 2)),
        (0, 0)
    );
    for (frame, channels) in output.as_chunks::<2>().0.iter().enumerate() {
        let attack_level = expected * (frame + 1) as f32 / 48.0;
        assert!(
            channels
                .iter()
                .all(|sample| (*sample - attack_level).abs() < 1e-6),
            "new sampler attack frame={frame}, expected={attack_level}, actual={channels:?}"
        );
    }
    let mut attack_tail = [0.0; 128];
    assert_eq!(
        crate::retirement::tests::allocations(|| engine.process(&mut attack_tail, 2)),
        (0, 0)
    );
    assert!(
        attack_tail[96..]
            .iter()
            .all(|sample| (*sample - expected).abs() < 1e-6),
        "settled replacement sampler expected={expected}, actual={attack_tail:?}"
    );
}

#[test]
fn public_add_clip_at_exhausted_capacity_preserves_content_without_callback_heap_work() {
    use foniq_core::routing::RoutingChannel;
    use foniq_core::track::{ClipFades, ClipPlaybackDirection};
    use foniq_core::warp_marker::WarpMarkers;

    let (mut engine, mut commands, mut events) = AudioEngine::new();
    let track_id = TrackId::new();
    let resident_id = ClipId::new();
    let mut resident = add_clip(track_id, resident_id);
    let EngineCommand::AddClip {
        audio: resident_audio,
        duration,
        linear_gain,
        ..
    } = &mut resident
    else {
        unreachable!();
    };
    let resident_owner = Arc::downgrade(resident_audio);
    assert_eq!(resident_owner.strong_count(), 1);
    *duration = 512;
    *linear_gain = 0.5;
    commands.push(EngineCommand::add_track(track_id)).unwrap();
    commands.push(resident).unwrap();
    commands
        .push(EngineCommand::SetTrackPan(track_id, 0.0))
        .unwrap();
    let channels: Vec<_> = [track_id, TrackId::MASTER]
        .into_iter()
        .map(|id| RoutingChannel {
            id,
            is_bus: id.is_master(),
            sends: Vec::new(),
            effects: Vec::new(),
            output: None,
            midi_from: None,
        })
        .collect();
    commands
        .push(EngineCommand::SetRouting(
            crate::routing::PreparedRouting::prepare(&channels, 8).unwrap(),
        ))
        .unwrap();
    engine.process_block(AudioProcessBlock::new(&mut [], 2));
    while events.pop().is_ok() {}

    let capacity = engine.tracks()[0].playback_source.clips.capacity();
    assert!(capacity > 0);
    // Vec growth is not part of the contract. Fill the actual allocation so
    // the measured insertion must cross its boundary on every allocator.
    while engine.tracks()[0].playback_source.clips.len() < capacity {
        let index = engine.tracks()[0].playback_source.clips.len();
        let mut filler = add_clip(track_id, ClipId::new());
        let EngineCommand::AddClip {
            position, duration, ..
        } = &mut filler
        else {
            unreachable!();
        };
        *position = 1024 + index as u64 * 64;
        *duration = 32;
        commands.push(filler).unwrap();
        engine.process_block(AudioProcessBlock::new(&mut [], 2));
        while events.pop().is_ok() {}
        assert_eq!(
            engine.tracks()[0].playback_source.clips.capacity(),
            capacity
        );
    }
    assert_eq!(engine.tracks()[0].playback_source.clips.len(), capacity);
    let snapshot = |clip: &crate::playback_source::EngineClip| {
        (
            clip.id,
            Arc::as_ptr(&clip.audio),
            [
                clip.position,
                clip.source_offset,
                clip.start_marker,
                clip.duration,
                clip.loop_start,
                clip.loop_end,
            ],
            clip.loop_enabled,
            clip.linear_gain,
            clip.fades,
            clip.playback_direction,
            clip.warp_markers.as_slice().as_ptr(),
            clip.warp_markers.clone(),
        )
    };
    let survivors: Vec<_> = engine.tracks()[0]
        .playback_source
        .clips
        .iter()
        .map(snapshot)
        .collect();
    let old_length = survivors
        .iter()
        .map(|clip| clip.2[0] + clip.2[3])
        .max()
        .unwrap();
    assert_eq!(engine.transport().audio_length(), Some(old_length));
    commands.push(EngineCommand::Play).unwrap();
    let mut output = [0.0; 16];
    engine.process_block(AudioProcessBlock::new(&mut output, 2));
    for &[left, right] in output.as_chunks::<2>().0 {
        assert!((left - 0.125).abs() < 1e-7, "pre-insertion left: {left}");
        assert_eq!(right, 0.0);
    }
    assert_eq!(engine.transport().position(), 8);
    assert_eq!(engine.transport().audio_length(), Some(old_length));
    while events.pop().is_ok() {}

    let incoming_id = ClipId::new();
    let incoming_audio = Arc::new(DecodedAudio {
        channels: vec![(0..256).map(|frame| frame as f32 / 256.0).collect()],
        sample_rate: DEFAULT_SAMPLE_RATE,
    });
    let incoming_owner = Arc::downgrade(&incoming_audio);
    assert_eq!(incoming_owner.strong_count(), 1);
    let mut markers = WarpMarkers::default();
    assert!(markers.add(39, 64, 7, 135, 128));
    let marker_allocation = markers.as_slice().as_ptr();
    let expected_markers = markers.clone();
    let duration = old_length + 128;
    let fades = ClipFades::new(2, 3, duration);
    commands
        .push(EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: crate::clip_insertion::PreparedClipInsertion::new(),
            track_id,
            clip_id: incoming_id,
            audio: incoming_audio,
            position: 4,
            source_offset: 7,
            start_marker: 15,
            duration,
            loop_enabled: true,
            loop_start: 11,
            loop_end: 43,
            linear_gain: 0.5,
            fades,
            playback_direction: ClipPlaybackDirection::Forward,
            warp_markers: markers,
        })
        .unwrap();

    let exchange = fulfill_clip_insertions(&mut engine, &mut events);
    let render = crate::retirement::tests::allocations(|| {
        engine.process_block(AudioProcessBlock::new(&mut output, 2));
    });
    let measured = (exchange.0 + render.0, exchange.1 + render.1);

    let clips = &engine.tracks()[0].playback_source.clips;
    assert_eq!(clips.len(), capacity + 1);
    assert_eq!(
        clips[..capacity].iter().map(snapshot).collect::<Vec<_>>(),
        survivors
    );
    assert_eq!(resident_owner.strong_count(), 1);
    assert_eq!(Arc::as_ptr(&clips[0].audio), resident_owner.as_ptr());
    let incoming = &clips[capacity];
    assert_eq!(incoming.id, incoming_id);
    assert_eq!(Arc::as_ptr(&incoming.audio), incoming_owner.as_ptr());
    assert_eq!(incoming_owner.strong_count(), 1);
    assert_eq!(incoming.position, 4);
    assert_eq!(incoming.source_offset, 7);
    assert_eq!(incoming.start_marker, 15);
    assert_eq!(incoming.duration, duration);
    assert!(incoming.loop_enabled);
    assert_eq!((incoming.loop_start, incoming.loop_end), (11, 43));
    assert_eq!(incoming.linear_gain, 0.5);
    assert_eq!(incoming.fades, fades);
    assert_eq!(incoming.playback_direction, ClipPlaybackDirection::Forward);
    assert_eq!(incoming.warp_markers.as_slice().as_ptr(), marker_allocation);
    assert_eq!(incoming.warp_markers, expected_markers);
    for (frame, &[left, right]) in output.as_chunks::<2>().0.iter().enumerate() {
        // At cursor 8 the Clip-local frame is 4. The first Warp segment maps
        // source 7 + (start 15 + local 4 - offset 7) / 2 to source 13.
        let expected = 0.125 + (13.0 + frame as f32 * 0.5) / 256.0 * 0.5;
        assert!(
            (left - expected).abs() < 1e-7,
            "post-insertion frame {frame}: expected {expected}, actual {left}"
        );
        assert_eq!(right, 0.0);
    }
    assert_eq!(engine.transport().position(), 16);
    assert!(engine.transport().is_playing());
    assert_eq!(engine.transport().audio_length(), Some(4 + duration));
    assert_eq!(measured, (0, 0), "exhausted-capacity AddClip: {measured:?}");
}

#[test]
fn public_add_clip_to_missing_track_returns_unique_payload_without_callback_heap_work() {
    use foniq_core::routing::RoutingChannel;
    use foniq_core::track::{ClipFades, ClipPlaybackDirection};
    use foniq_core::warp_marker::WarpMarkers;

    let (mut engine, mut commands, mut events) = AudioEngine::new();
    let track_id = TrackId::new();
    let resident_id = ClipId::new();
    let resident = add_clip(track_id, resident_id);
    let EngineCommand::AddClip {
        audio: resident_audio,
        ..
    } = &resident
    else {
        unreachable!();
    };
    let resident_owner = Arc::downgrade(resident_audio);
    commands.push(EngineCommand::add_track(track_id)).unwrap();
    commands.push(resident).unwrap();
    commands
        .push(EngineCommand::SetTrackPan(track_id, 0.0))
        .unwrap();
    let channels: Vec<_> = [track_id, TrackId::MASTER]
        .into_iter()
        .map(|id| RoutingChannel {
            id,
            is_bus: id.is_master(),
            sends: Vec::new(),
            effects: Vec::new(),
            output: None,
            midi_from: None,
        })
        .collect();
    commands
        .push(EngineCommand::SetRouting(
            crate::routing::PreparedRouting::prepare(&channels, 8).unwrap(),
        ))
        .unwrap();
    commands.push(EngineCommand::Play).unwrap();
    let mut output = [0.0; 16];
    engine.process_block(AudioProcessBlock::new(&mut output, 2));
    for &[left, right] in output.as_chunks::<2>().0 {
        assert!((left - 0.25).abs() < 1e-7);
        assert_eq!(right, 0.0);
    }
    assert_eq!(engine.transport().position(), 8);
    assert_eq!(engine.transport().audio_length(), Some(4096));
    while events.pop().is_ok() {}

    let missing_track = TrackId::new();
    assert!(engine
        .tracks()
        .iter()
        .all(|track| track.id != missing_track));
    let incoming_audio = audio(256);
    let incoming_owner = Arc::downgrade(&incoming_audio);
    assert_eq!(incoming_owner.strong_count(), 1);
    let mut markers = WarpMarkers::default();
    assert!(markers.add(39, 64, 7, 135, 128));
    assert_eq!(markers.as_slice().len(), 3);
    commands
        .push(EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: crate::clip_insertion::PreparedClipInsertion::new(),
            track_id: missing_track,
            clip_id: ClipId::new(),
            audio: incoming_audio,
            position: 8192,
            source_offset: 7,
            start_marker: 15,
            duration: 128,
            loop_enabled: true,
            loop_start: 11,
            loop_end: 43,
            linear_gain: 0.5,
            fades: ClipFades::new(2, 3, 128),
            playback_direction: ClipPlaybackDirection::Reverse,
            warp_markers: markers,
        })
        .unwrap();

    let measured = crate::retirement::tests::allocations(|| {
        engine.process_block(AudioProcessBlock::new(&mut output, 2));
    });
    let retained_after_callback = incoming_owner.strong_count();
    let mut returned_events = Vec::new();
    while let Ok(event) = events.pop() {
        returned_events.push(event);
    }
    assert_eq!(engine.tracks().len(), 1);
    let clips = &engine.tracks()[0].playback_source.clips;
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].id, resident_id);
    assert_eq!(Arc::as_ptr(&clips[0].audio), resident_owner.as_ptr());
    assert_eq!(resident_owner.strong_count(), 1);
    assert_eq!(engine.transport().audio_length(), Some(4096));
    assert_eq!(engine.transport().position(), 16);
    assert!(engine.transport().is_playing());
    for &[left, right] in output.as_chunks::<2>().0 {
        assert!((left - 0.25).abs() < 1e-7);
        assert_eq!(right, 0.0);
    }
    drop(returned_events);
    assert_eq!(incoming_owner.strong_count(), 0);
    assert_eq!(
        (measured, retained_after_callback),
        ((0, 0), 1),
        "missing-track AddClip must retain the complete payload for UI destruction"
    );
}
