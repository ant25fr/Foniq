//! Instrument media retirement tests: pad state and media guard.

use super::*;

#[test]
fn pad_state_name_and_source_preparation_preserves_audio_and_canonical_metadata() {
    use foniq_core::track::{DrumPadState, MediaSourceRef};
    for full_ring in [false, true] {
        let track = TrackId::new();
        let (mut engine, mut commands, mut events) =
            graph_engine(&[routing_channel(track), routing_channel(TrackId::MASTER)]);
        let old_name = String::from("old-owned-display-name.wav");
        let old_name_pointer = old_name.as_ptr();
        commands.push(EngineCommand::SetSampleRate(1000)).unwrap();
        commands.push(EngineCommand::add_track(track)).unwrap();
        commands
            .push(EngineCommand::set_built_in_instrument(
                track,
                InstrumentKind::DrumRack,
                1000,
            ))
            .unwrap();
        commands
            .push(EngineCommand::set_drum_rack_pad_state(
                track,
                0,
                DrumPadState {
                    fade_in_ms: 0.0,
                    fade_out_ms: 0.0,
                    ..Default::default()
                },
            ))
            .unwrap();
        commands
            .push(EngineCommand::LoadDrumRackPadSample {
                track_id: track,
                pad_index: 0,
                sample: audio(0.5),
                sample_name: old_name,
            })
            .unwrap();
        commands
            .push(EngineCommand::ExternalNoteOn {
                track_id: track,
                pitch: 36,
                velocity: 127,
            })
            .unwrap();
        let mut output = [0.0; 16];
        engine.process(&mut output, 1);
        assert_eq!(output, [0.5 * PAD; 16]);
        while events.pop().is_ok() {}
        let canonical = DrumPadState {
            source: Some(MediaSourceRef::LocalFile {
                path: "/sample-library/from-source.wav".into(),
            }),
            name: None,
            gain: 0.25,
            pan: -0.5,
            start: 0.25,
            end: 0.75,
            fade_in_ms: 0.0,
            fade_out_ms: 0.0,
            coarse_tune: 12,
            fine_tune: 25.0,
            one_shot: false,
            choke_group: None,
            params: Vec::new(),
        };
        let unchanged = canonical.clone();
        commands
            .push(EngineCommand::set_drum_rack_pad_state(
                track,
                0,
                canonical.clone(),
            ))
            .unwrap();
        if full_ring {
            while engine.event_tx.push(EngineEvent::PlaybackStarted).is_ok() {}
        }
        let measured = crate::retirement::tests::allocations(|| engine.process(&mut output, 1));
        assert_eq!(canonical, unchanged);
        assert_eq!(measured, (0, 0), "full_ring={full_ring}");
        let mut returned = None;
        for _ in 0..2 {
            while let Ok(event) = events.pop() {
                if let EngineEvent::RetiredInstrumentMedia(owners) = event {
                    assert!(returned.is_none());
                    assert!(owners.sample.is_none());
                    assert_eq!(
                        owners.name.as_ref().map(|name| name.as_ptr()),
                        Some(old_name_pointer)
                    );
                    returned = Some(owners);
                }
            }
            engine.process(&mut [], 1);
        }
        drop(returned.expect("displaced pad name returned"));
        commands
            .push(EngineCommand::ExternalNoteOn {
                track_id: track,
                pitch: 36,
                velocity: 127,
            })
            .unwrap();
        assert_eq!(
            crate::retirement::tests::allocations(|| engine.process(&mut output, 1)),
            (0, 0)
        );
        assert!(
            output.iter().all(|sample| *sample > 0.0),
            "a new hit sounds with the prepared settings"
        );
        commands
            .push(EngineCommand::set_drum_rack_pad_state(
                track,
                0,
                DrumPadState::default(),
            ))
            .unwrap();
        assert_eq!(
            crate::retirement::tests::allocations(|| engine.process(&mut [], 1)),
            (0, 0)
        );
        let names: Vec<_> = std::iter::from_fn(|| events.pop().ok())
            .filter_map(|event| match event {
                EngineEvent::RetiredInstrumentMedia(owners) => owners.name,
                _ => None,
            })
            .collect();
        assert_eq!(names, ["from-source.wav"]);
    }
}

#[test]
fn a_replaced_pad_leaves_the_returned_ui_guard_as_the_old_sample_s_only_owner() {
    let track = TrackId::new();
    let (mut engine, mut commands, mut events) =
        graph_engine(&[routing_channel(track), routing_channel(TrackId::MASTER)]);
    let original = audio(0.5);
    let weak = Arc::downgrade(&original);
    commands.push(EngineCommand::SetSampleRate(1000)).unwrap();
    commands.push(EngineCommand::add_track(track)).unwrap();
    commands
        .push(EngineCommand::set_built_in_instrument(
            track,
            InstrumentKind::DrumRack,
            1000,
        ))
        .unwrap();
    commands
        .push(EngineCommand::set_drum_rack_pad_state(
            track,
            0,
            foniq_core::track::DrumPadState {
                fade_in_ms: 0.0,
                fade_out_ms: 0.0,
                one_shot: false,
                ..Default::default()
            },
        ))
        .unwrap();
    commands
        .push(EngineCommand::LoadDrumRackPadSample {
            track_id: track,
            pad_index: 0,
            sample: original,
            sample_name: "old-playing-voice.wav".into(),
        })
        .unwrap();
    commands
        .push(EngineCommand::ExternalNoteOn {
            track_id: track,
            pitch: 36,
            velocity: 127,
        })
        .unwrap();
    engine.process(&mut [0.0; 16], 1);
    while events.pop().is_ok() {}
    commands
        .push(EngineCommand::LoadDrumRackPadSample {
            track_id: track,
            pad_index: 0,
            sample: audio(0.25),
            sample_name: "next-generation.wav".into(),
        })
        .unwrap();
    assert_eq!(
        crate::retirement::tests::allocations(|| engine.process(&mut [0.0; 16], 1)),
        (0, 0)
    );
    let guard = std::iter::from_fn(|| events.pop().ok())
        .find_map(|event| match event {
            EngineEvent::RetiredInstrumentMedia(owners) => owners.sample,
            _ => None,
        })
        .expect("the UI receives the replaced sample");
    assert_eq!(Arc::as_ptr(&guard), weak.as_ptr());
    // A pad's new sample stops that pad's voices, so nothing on the audio
    // thread still reads the old one.
    assert_eq!(weak.strong_count(), 1);
    let mut output = [0.0; 4096];
    assert_eq!(
        crate::retirement::tests::allocations(|| engine.process(&mut output, 1)),
        (0, 0)
    );
    assert_eq!(output, [0.0; 4096]);
    drop(guard);
    assert_eq!(weak.strong_count(), 0);
    commands
        .push(EngineCommand::ExternalNoteOn {
            track_id: track,
            pitch: 36,
            velocity: 127,
        })
        .unwrap();
    let mut next = [0.0; 16];
    assert_eq!(
        crate::retirement::tests::allocations(|| engine.process(&mut next, 1)),
        (0, 0)
    );
    assert_eq!(next, [0.25 * PAD; 16]);
}

#[test]
fn full_event_ring_retains_thirty_two_media_owners_and_resumes_later_commands_in_fifo_order() {
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    let sampler = TrackId::new();
    let drums = TrackId::new();
    let mut expected = Vec::new();
    let mut audio_owners = Vec::new();
    let mut record = |sample: Option<Arc<DecodedAudio>>, name: String| {
        if let Some(sample) = &sample {
            audio_owners.push(Arc::downgrade(sample));
        }
        expected.push((
            name.clone(),
            name.as_ptr(),
            sample.as_ref().map(Arc::as_ptr),
        ));
        (sample, name)
    };
    commands.push(EngineCommand::add_track(sampler)).unwrap();
    commands.push(EngineCommand::add_track(drums)).unwrap();
    for (track, kind) in [
        (sampler, InstrumentKind::Sampler),
        (drums, InstrumentKind::DrumRack),
    ] {
        commands
            .push(EngineCommand::set_built_in_instrument(track, kind, 1000))
            .unwrap();
    }
    let (sample, name) = record(Some(audio(0.25)), "sampler-0".into());
    commands
        .push(EngineCommand::LoadSamplerSample {
            track_id: sampler,
            sample: sample.unwrap(),
            sample_name: name,
        })
        .unwrap();
    let (sample, name) = record(Some(audio(0.5)), "drum-original".into());
    commands
        .push(EngineCommand::LoadDrumRackPadSample {
            track_id: drums,
            pad_index: 0,
            sample: sample.unwrap(),
            sample_name: name,
        })
        .unwrap();
    engine.process(&mut [], 1);
    while events.pop().is_ok() {}
    while engine.event_tx.push(EngineEvent::PlaybackStarted).is_ok() {}

    for generation in 1..=30 {
        let sample = audio(0.25);
        let name = format!("sampler-{generation}");
        let (sample, name) = if generation < 30 {
            record(Some(sample), name)
        } else {
            (Some(sample), name)
        };
        commands
            .push(EngineCommand::LoadSamplerSample {
                track_id: sampler,
                sample: sample.unwrap(),
                sample_name: name,
            })
            .unwrap();
    }
    let (sample, clear_name) = record(Some(audio(0.75)), "state-after-32".into());
    let (_, name) = record(None, "drum-new".into());
    commands
        .push(EngineCommand::LoadDrumRackPadSample {
            track_id: drums,
            pad_index: 0,
            sample: sample.unwrap(),
            sample_name: name,
        })
        .unwrap();
    commands
        .push(EngineCommand::set_drum_rack_pad_state(
            drums,
            0,
            foniq_core::track::DrumPadState {
                name: Some(clear_name),
                ..Default::default()
            },
        ))
        .unwrap();
    commands
        .push(EngineCommand::ClearDrumRackPad {
            track_id: drums,
            pad_index: 0,
        })
        .unwrap();
    let (sample, name) = record(Some(audio(1.0)), "rejected-after-clear".into());
    commands
        .push(EngineCommand::LoadDrumRackPadSample {
            track_id: drums,
            pad_index: usize::MAX,
            sample: sample.unwrap(),
            sample_name: name,
        })
        .unwrap();
    commands.push(EngineCommand::SetBpm(137.0)).unwrap();

    assert_eq!(
        crate::retirement::tests::allocations(|| engine.process(&mut [], 1)),
        (0, 0)
    );
    assert_eq!(engine.pending_retirements.len(), 32);
    assert!(matches!(
        engine.cmd_rx.peek(),
        Ok(EngineCommand::ClearDrumRackPad { .. })
    ));
    assert_ne!(engine.transport().bpm(), 137.0);
    assert!(audio_owners.iter().all(|owner| owner.strong_count() == 1));
    // A second blocked callback cannot partially execute the queued clear.
    assert_eq!(
        crate::retirement::tests::allocations(|| engine.process(&mut [], 1)),
        (0, 0)
    );
    assert_eq!(engine.pending_retirements.len(), 32);
    assert!(matches!(
        engine.cmd_rx.peek(),
        Ok(EngineCommand::ClearDrumRackPad { .. })
    ));
    while let Ok(event) = events.pop() {
        assert!(!matches!(event, EngineEvent::RetiredInstrumentMedia(_)));
    }

    assert_eq!(
        crate::retirement::tests::allocations(|| engine.process(&mut [], 1)),
        (0, 0)
    );
    assert!(engine.cmd_rx.peek().is_err());
    assert!(engine.pending_retirements.is_empty());
    assert_eq!(engine.transport().bpm(), 137.0);
    assert_eq!(
        engine
            .tracks()
            .iter()
            .find(|track| track.id == sampler)
            .unwrap()
            .instrument
            .as_ref()
            .unwrap()
            .sample_name(),
        Some("sampler-30")
    );
    let mut returned = Vec::new();
    while let Ok(event) = events.pop() {
        if let EngineEvent::RetiredInstrumentMedia(owners) = event {
            returned.push(owners);
        }
    }
    assert_eq!(returned.len(), 34);
    for (name, name_pointer, sample_pointer) in expected {
        let matching: Vec<_> = returned
            .iter()
            .filter(|owners| owners.name.as_deref() == Some(name.as_str()))
            .collect();
        assert_eq!(matching.len(), 1, "owner {name} returns exactly once");
        assert_eq!(matching[0].name.as_ref().unwrap().as_ptr(), name_pointer);
        assert_eq!(matching[0].sample.as_ref().map(Arc::as_ptr), sample_pointer);
    }
    assert!(audio_owners.iter().all(|owner| owner.strong_count() == 1));
    drop(returned);
    assert!(audio_owners.iter().all(|owner| owner.strong_count() == 0));
}

#[test]
fn drum_media_commands_return_rejected_owners_without_touching_sounding_audio() {
    #[derive(Clone, Copy, Debug)]
    enum RejectedTarget {
        MissingTrack,
        MissingInstrument,
        Synth,
        Sampler,
        FirstInvalidPad,
        MaximumIndex,
    }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum MediaEdit {
        LoadSample,
        ApplyState,
        Clear,
    }
    for target_case in [
        RejectedTarget::MissingTrack,
        RejectedTarget::MissingInstrument,
        RejectedTarget::Synth,
        RejectedTarget::Sampler,
        RejectedTarget::FirstInvalidPad,
        RejectedTarget::MaximumIndex,
    ] {
        for command_case in [
            MediaEdit::LoadSample,
            MediaEdit::ApplyState,
            MediaEdit::Clear,
        ] {
            for full_ring in [false, true] {
                let sounding = TrackId::new();
                let other = TrackId::new();
                let (mut engine, mut commands, mut events) =
                    graph_engine(&[routing_channel(sounding), routing_channel(TrackId::MASTER)]);
                commands.push(EngineCommand::SetSampleRate(1000)).unwrap();
                commands.push(EngineCommand::add_track(sounding)).unwrap();
                commands
                    .push(EngineCommand::set_built_in_instrument(
                        sounding,
                        InstrumentKind::DrumRack,
                        1000,
                    ))
                    .unwrap();
                commands
                    .push(EngineCommand::set_drum_rack_pad_state(
                        sounding,
                        0,
                        foniq_core::track::DrumPadState {
                            fade_in_ms: 0.0,
                            fade_out_ms: 0.0,
                            ..Default::default()
                        },
                    ))
                    .unwrap();
                commands
                    .push(EngineCommand::LoadDrumRackPadSample {
                        track_id: sounding,
                        pad_index: 0,
                        sample: Arc::new(DecodedAudio {
                            channels: vec![(0..4096)
                                .map(|frame| 0.1 + frame as f32 * 0.00001)
                                .collect()],
                            sample_rate: 1000,
                        }),
                        sample_name: "unrelated-playing-ramp.wav".into(),
                    })
                    .unwrap();
                commands
                    .push(EngineCommand::ExternalNoteOn {
                        track_id: sounding,
                        pitch: 36,
                        velocity: 127,
                    })
                    .unwrap();
                let (create_track, wrong_kind, track_id, pad_index) = match target_case {
                    RejectedTarget::MissingTrack => (false, None, other, 0),
                    RejectedTarget::MissingInstrument => (true, None, other, 0),
                    RejectedTarget::Synth => {
                        (true, Some(InstrumentKind::SubtractiveSynth), other, 0)
                    }
                    RejectedTarget::Sampler => (true, Some(InstrumentKind::Sampler), other, 0),
                    RejectedTarget::FirstInvalidPad => (
                        false,
                        None,
                        sounding,
                        foniq_core::track::DRUM_RACK_PAD_COUNT,
                    ),
                    RejectedTarget::MaximumIndex => (false, None, sounding, usize::MAX),
                };
                if create_track {
                    commands.push(EngineCommand::add_track(other)).unwrap();
                }
                if let Some(kind) = wrong_kind {
                    commands
                        .push(EngineCommand::set_built_in_instrument(other, kind, 1000))
                        .unwrap();
                }
                let mut output = [0.0; 16];
                engine.process(&mut output, 1);
                for (frame, actual) in output.iter().enumerate() {
                    assert!((*actual - (0.1 + frame as f32 * 0.00001) * PAD).abs() < 1e-6);
                }
                while events.pop().is_ok() {}
                if full_ring {
                    while engine.event_tx.push(EngineEvent::PlaybackStarted).is_ok() {}
                }
                let name = String::from("rejected-complete-owned-name.wav");
                let name_pointer = name.as_ptr();
                let mut sample_owner = None;
                let command = match command_case {
                    MediaEdit::LoadSample => {
                        let sample = audio(0.75);
                        sample_owner = Some(Arc::downgrade(&sample));
                        EngineCommand::LoadDrumRackPadSample {
                            track_id,
                            pad_index,
                            sample,
                            sample_name: name,
                        }
                    }
                    MediaEdit::ApplyState => EngineCommand::set_drum_rack_pad_state(
                        track_id,
                        pad_index,
                        foniq_core::track::DrumPadState {
                            name: Some(name),
                            gain: 0.25,
                            ..Default::default()
                        },
                    ),
                    MediaEdit::Clear => EngineCommand::ClearDrumRackPad {
                        track_id,
                        pad_index,
                    },
                };
                commands.push(command).unwrap();
                assert_eq!(
                    crate::retirement::tests::allocations(|| engine.process(&mut output, 1)),
                    (0, 0),
                    "target={target_case:?}, command={command_case:?}, full={full_ring}"
                );
                for (frame, actual) in output.iter().enumerate() {
                    assert!((*actual - (0.1 + (frame + 16) as f32 * 0.00001) * PAD).abs() < 1e-6);
                }
                let mut returned = None;
                for _ in 0..2 {
                    while let Ok(event) = events.pop() {
                        if let EngineEvent::RetiredInstrumentMedia(owners) = event {
                            assert!(returned.is_none());
                            returned = Some(owners);
                        }
                    }
                    assert_eq!(
                        crate::retirement::tests::allocations(|| engine.process(&mut [], 1)),
                        (0, 0)
                    );
                }
                if command_case == MediaEdit::Clear {
                    assert!(returned.is_none(), "a rejected clear has no owned input");
                } else {
                    let returned = returned.expect("rejected owned arguments return intact");
                    assert_eq!(returned.name.as_ref().unwrap().as_ptr(), name_pointer);
                    assert_eq!(
                        returned.sample.as_ref().map(Arc::as_ptr),
                        sample_owner.as_ref().map(|owner| owner.as_ptr())
                    );
                    drop(returned);
                }
                if let Some(owner) = sample_owner {
                    assert_eq!(owner.strong_count(), 0);
                }
            }
        }
    }
}
