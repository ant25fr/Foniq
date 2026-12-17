//! Instrument media retirement tests: rejection and survival.

use super::*;

#[test]
fn a_replaced_pad_sample_survives_hits_chokes_and_reset_without_callback_destruction() {
    for boundary in ["hits", "choke", "reset"] {
        let track = TrackId::new();
        let (mut engine, mut commands, mut events) =
            graph_engine(&[routing_channel(track), routing_channel(TrackId::MASTER)]);
        let old = audio(0.1);
        let weak = Arc::downgrade(&old);
        commands.push(EngineCommand::SetSampleRate(1000)).unwrap();
        commands.push(EngineCommand::add_track(track)).unwrap();
        commands
            .push(EngineCommand::set_built_in_instrument(
                track,
                InstrumentKind::DrumRack,
                1000,
            ))
            .unwrap();
        for pad in [0, 3] {
            commands
                .push(EngineCommand::set_drum_rack_pad_state(
                    track,
                    pad,
                    foniq_core::track::DrumPadState {
                        fade_in_ms: 0.0,
                        fade_out_ms: 3.0,
                        choke_group: (boundary == "choke").then_some(7),
                        ..Default::default()
                    },
                ))
                .unwrap();
        }
        for (pad_index, sample) in [(0, old), (3, audio(0.2))] {
            commands
                .push(EngineCommand::LoadDrumRackPadSample {
                    track_id: track,
                    pad_index,
                    sample,
                    sample_name: format!("pad-{pad_index}.wav"),
                })
                .unwrap();
        }
        for pitch in [36, 39] {
            commands
                .push(EngineCommand::ExternalNoteOn {
                    track_id: track,
                    pitch,
                    velocity: 127,
                })
                .unwrap();
        }
        engine.process(&mut [0.0; 16], 1);
        while events.pop().is_ok() {}
        commands
            .push(EngineCommand::LoadDrumRackPadSample {
                track_id: track,
                pad_index: 0,
                sample: audio(0.05),
                sample_name: "next-generation.wav".into(),
            })
            .unwrap();
        assert_eq!(
            crate::retirement::tests::allocations(|| engine.process(&mut [], 1)),
            (0, 0)
        );
        let guard = std::iter::from_fn(|| events.pop().ok())
            .find_map(|event| match event {
                EngineEvent::RetiredInstrumentMedia(owners) => owners.sample,
                _ => None,
            })
            .expect("ordinary UI receipt retains the returned old sample");
        assert_eq!(Arc::as_ptr(&guard), weak.as_ptr());
        assert_eq!(weak.strong_count(), 1, "{boundary}");
        match boundary {
            "hits" => {
                for _ in 0..65 {
                    commands
                        .push(EngineCommand::ExternalNoteOn {
                            track_id: track,
                            pitch: 36,
                            velocity: 127,
                        })
                        .unwrap();
                }
            }
            "choke" => {
                commands
                    .push(EngineCommand::ExternalNoteOn {
                        track_id: track,
                        pitch: 39,
                        velocity: 127,
                    })
                    .unwrap();
            }
            _ => {}
        }
        let mut output = [0.0; 64];
        assert_eq!(
            crate::retirement::tests::allocations(|| {
                if boundary == "reset" {
                    engine.tracks[0].instrument.as_mut().unwrap().reset();
                }
                engine.process(&mut output, 1);
            }),
            (0, 0),
            "{boundary}"
        );
        if boundary == "reset" {
            assert_eq!(output, [0.0; 64]);
        } else {
            assert!(output.iter().any(|sample| *sample != 0.0), "{boundary}");
        }
        assert_eq!(
            weak.strong_count(),
            1,
            "only returned UI guard remains, {boundary}"
        );
        drop(guard);
        assert_eq!(weak.strong_count(), 0);
    }
}
