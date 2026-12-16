//! Engine command allocation tests: missing track and contracts.

use super::*;

#[test]
fn every_table_command_drains_without_allocating_unless_named_as_card_04_work() {
    let mut mismatches = Vec::new();
    for case in cases() {
        let (mut engine, mut commands, _events, fixture) = playing(case.setup);
        let command = (case.command)(&fixture);
        if let Coverage::Elsewhere(test) = coverage(&command) {
            panic!("{} is measured by {test}", case.name);
        }
        let added_note = match &command {
            EngineCommand::AddNote {
                track_id, clip_id, ..
            } => Some((*track_id, *clip_id, note())),
            _ => None,
        };
        assert!(commands.push(command).is_ok());
        let mut output = [0.0_f32; 512];
        let measured = crate::retirement::tests::allocations(|| engine.process(&mut output, 2));
        if let Some((track_id, clip_id, note)) = added_note {
            let track = engine
                .tracks()
                .iter()
                .find(|track| track.id == track_id)
                .unwrap();
            let clip = track
                .playback_source
                .note_clips
                .iter()
                .find(|clip| clip.id == clip_id)
                .unwrap();
            assert_eq!(clip.notes, [note]);
        }
        if (measured != (0, 0)) != case.allocates {
            mismatches.push(format!(
                "{}: measured {measured:?}, declared allocates={}",
                case.name, case.allocates
            ));
        }
    }
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "the UI keeps device chains within DEVICE_CHAIN_CAPACITY")]
fn a_device_past_the_reserved_chain_is_a_ui_contract_violation() {
    let (mut engine, mut commands, _events) = AudioEngine::new();
    let track_id = TrackId::new();
    assert!(commands.push(EngineCommand::add_track(track_id)).is_ok());
    engine.process(&mut [0.0; 2], 2);
    for _ in 0..=crate::mixer::DEVICE_CHAIN_CAPACITY {
        assert!(commands
            .push(EngineCommand::insert_built_in_effect(
                track_id,
                EffectId::new(),
                foniq_core::effect::EffectType::Gain,
                crate::engine::DEFAULT_SAMPLE_RATE,
            ))
            .is_ok());
        engine.process(&mut [0.0; 2], 2);
    }
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "the UI keeps channels within CHANNEL_CAPACITY")]
fn a_channel_past_the_reserved_list_is_a_ui_contract_violation() {
    let (mut engine, mut commands, _events) = AudioEngine::new();
    for _ in 0..=crate::mixer::CHANNEL_CAPACITY {
        assert!(commands
            .push(EngineCommand::add_track(TrackId::new()))
            .is_ok());
        engine.process(&mut [0.0; 2], 2);
    }
}
