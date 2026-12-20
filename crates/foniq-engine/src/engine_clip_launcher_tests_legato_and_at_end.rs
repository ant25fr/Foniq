//! Clip launcher engine tests: legato and at end.

use super::*;

#[test]
fn split_launches_that_start_the_performance_all_begin_together() {
    let (mut engine, mut commands, _events, a, b) = setup();
    launch(
        &mut commands,
        vec![clip(a, 1, &[0.1; 32], true)],
        MusicalBoundary::Eighth,
    );
    launch(
        &mut commands,
        vec![clip(b, 2, &[0.2; 32], true)],
        MusicalBoundary::OneBar,
    );
    let mut output = [0.0; 3];
    engine.process(&mut output, 1);
    for got in output {
        assert!((got - 0.3).abs() < 1e-5, "{output:?}");
    }
}
#[test]
fn a_running_launch_on_an_eighth_lands_before_the_next_bar() {
    let (mut engine, mut commands, _events, a, b) = setup();
    launch(
        &mut commands,
        vec![clip(a, 1, &[0.1; 32], true)],
        MusicalBoundary::OneBar,
    );
    engine.process(&mut [0.0; 5], 1);
    launch(
        &mut commands,
        vec![clip(b, 2, &[0.2; 32], true)],
        MusicalBoundary::Eighth,
    );
    let mut output = [0.0; 3];
    engine.process(&mut output, 1);
    // 4 samples per beat puts eighth-note boundaries every 2 samples.
    assert!((output[0] - 0.1).abs() < 1e-5, "{output:?}");
    assert!((output[1] - 0.3).abs() < 1e-5, "{output:?}");
}
#[test]
fn a_legato_launch_starts_at_the_outgoing_clips_position() {
    let (mut engine, mut commands, mut events, a, _b) = setup();
    launch(
        &mut commands,
        vec![clip(a, 1, &ramp(0.0, 16), true)],
        MusicalBoundary::OneBar,
    );
    engine.process(&mut [0.0; 6], 1);
    launch(
        &mut commands,
        vec![legato(clip(a, 2, &ramp(1.0, 16), true))],
        MusicalBoundary::OneBeat,
    );
    let mut output = [0.0; 4];
    engine.process(&mut output, 1);
    assert_samples(&output, &[0.06, 0.07, 1.08, 1.09]);
    assert!(
        std::iter::from_fn(|| events.pop().ok()).any(|event| matches!(
            event,
            EngineEvent::ClipTransitioned {
                request_id: 2,
                effective_at_samples: 8,
                start_position: 8,
                ..
            }
        ))
    );
}
#[test]
fn a_legato_launch_wraps_the_position_into_a_shorter_clip() {
    let (mut engine, mut commands, _events, a, _b) = setup();
    launch(
        &mut commands,
        vec![clip(a, 1, &ramp(0.0, 16), true)],
        MusicalBoundary::OneBar,
    );
    engine.process(&mut [0.0; 9], 1);
    launch(
        &mut commands,
        vec![legato(clip(a, 2, &ramp(1.0, 8), true))],
        MusicalBoundary::OneBeat,
    );
    let mut output = [0.0; 4];
    engine.process(&mut output, 1);
    assert_samples(&output, &[0.09, 0.10, 0.11, 1.04]);
}
#[test]
fn a_legato_launch_on_a_silent_track_starts_from_the_beginning() {
    let (mut engine, mut commands, _events, a, b) = setup();
    launch(
        &mut commands,
        vec![clip(b, 1, &[0.0; 16], true)],
        MusicalBoundary::OneBar,
    );
    engine.process(&mut [0.0; 6], 1);
    launch(
        &mut commands,
        vec![legato(clip(a, 2, &ramp(1.0, 16), true))],
        MusicalBoundary::OneBeat,
    );
    let mut output = [0.0; 4];
    engine.process(&mut output, 1);
    assert_samples(&output, &[0.0, 0.0, 1.0, 1.01]);
}
#[test]
fn an_immediate_legato_swap_dips_across_small_callbacks() {
    let a = TrackId::new();
    let (mut engine, mut commands, _events) =
        graph_engine(&[routing_channel(a), routing_channel(TrackId::MASTER)]);
    for command in [
        EngineCommand::SetSampleRate(48_000),
        EngineCommand::SetBpm(120.0),
        EngineCommand::add_track(a),
    ] {
        commands.push(command).unwrap();
    }
    engine.process(&mut [], 1);
    launch(
        &mut commands,
        vec![clip(a, 1, &[0.5; 48_000], true)],
        MusicalBoundary::OneBar,
    );
    let mut output = vec![0.0; 1_000];
    engine.process(&mut output, 1);
    launch(
        &mut commands,
        vec![legato(clip(a, 2, &[-0.5; 48_000], true))],
        MusicalBoundary::Immediate,
    );
    for _ in 0..20 {
        let mut block = [0.0; 16];
        engine.process(&mut block, 1);
        output.extend_from_slice(&block);
    }
    assert!(
        (output.last().unwrap() + 0.5).abs() < 1e-5,
        "the new clip plays"
    );
    let step = output
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0, f32::max);
    assert!(step < 0.05, "{step} step at the swap");
}

#[test]
fn a_legato_swap_dips_the_audio_around_the_boundary_instead_of_clicking() {
    let a = TrackId::new();
    let (mut engine, mut commands, _events) =
        graph_engine(&[routing_channel(a), routing_channel(TrackId::MASTER)]);
    for command in [
        EngineCommand::SetSampleRate(48_000),
        EngineCommand::SetBpm(120.0),
        EngineCommand::add_track(a),
    ] {
        commands.push(command).unwrap();
    }
    engine.process(&mut [], 1);
    launch(
        &mut commands,
        vec![clip(a, 1, &[0.5; 48_000], true)],
        MusicalBoundary::OneBar,
    );
    engine.process(&mut vec![0.0; 1_000], 1);
    launch(
        &mut commands,
        vec![legato(clip(a, 2, &[0.5; 48_000], true))],
        MusicalBoundary::OneBeat,
    );
    // One beat at 120 BPM and 48 kHz is 24 000 samples.
    let boundary = 24_000 - 1_000;
    let mut output = vec![0.0; boundary + 200];
    engine.process(&mut output, 1);
    assert!((output[boundary - 200] - 0.5).abs() < 1e-5);
    assert!(output[boundary - 1] < 0.05, "{}", output[boundary - 1]);
    assert!(output[boundary] < 0.05, "{}", output[boundary]);
    assert!((output[boundary + 100] - 0.5).abs() < 1e-5);
    let dipped = output.iter().filter(|sample| **sample < 0.49).count();
    assert!((2..=100).contains(&dipped), "{dipped} dipped samples");
}
#[test]
fn an_at_end_launch_waits_for_the_playing_clip_to_finish_its_loop() {
    let (mut engine, mut commands, mut events, a, _b) = setup();
    launch(
        &mut commands,
        vec![clip(a, 1, &ramp(0.0, 16), true)],
        MusicalBoundary::OneBar,
    );
    engine.process(&mut [0.0; 3], 1);
    launch(
        &mut commands,
        vec![at_end(clip(a, 2, &ramp(1.0, 16), true))],
        MusicalBoundary::OneBeat,
    );
    let mut output = [0.0; 15];
    engine.process(&mut output, 1);
    assert_samples(&output[..2], &[0.03, 0.04]);
    assert_samples(&output[12..], &[0.15, 1.0, 1.01]);
    assert!(
        std::iter::from_fn(|| events.pop().ok()).any(|event| matches!(
            event,
            EngineEvent::ClipTransitioned {
                request_id: 2,
                effective_at_samples: 16,
                start_position: 0,
                ..
            }
        ))
    );
}
#[test]
fn an_at_end_launch_on_a_silent_track_uses_its_quantization() {
    let (mut engine, mut commands, _events, a, b) = setup();
    launch(
        &mut commands,
        vec![clip(b, 1, &[0.0; 16], true)],
        MusicalBoundary::OneBar,
    );
    engine.process(&mut [0.0; 6], 1);
    launch(
        &mut commands,
        vec![at_end(clip(a, 2, &ramp(1.0, 16), true))],
        MusicalBoundary::OneBeat,
    );
    let mut output = [0.0; 4];
    engine.process(&mut output, 1);
    assert_samples(&output, &[0.0, 0.0, 1.0, 1.01]);
}
#[test]
fn a_row_launch_lands_play_clips_on_the_boundary_and_at_end_clips_at_their_end() {
    let (mut engine, mut commands, _events, a, b) = setup();
    launch(
        &mut commands,
        vec![clip(a, 1, &[0.0; 32], true), clip(b, 2, &[0.0; 32], true)],
        MusicalBoundary::OneBar,
    );
    engine.process(&mut [0.0; 3], 1);
    launch(
        &mut commands,
        vec![
            at_end(clip(a, 3, &[0.5; 32], true)),
            clip(b, 4, &[0.25; 32], true),
        ],
        MusicalBoundary::OneBeat,
    );
    let mut output = [0.0; 30];
    engine.process(&mut output, 1);
    assert_samples(&output[..1], &[0.0]);
    assert_samples(&output[1..29], &[0.25; 28]);
    assert_samples(&output[29..], &[0.75]);
}

#[test]
fn a_synced_lfo_keeps_moving_on_the_perform_clock() {
    use foniq_core::automation::AutomationTarget;
    use foniq_core::modulation::{ModDivision, ModShape, ModulationLink, ModulatorSettings};

    let (mut engine, mut commands, _, a, _) = setup();
    let modulation = &mut engine.tracks[0].modulation;
    modulation.set_modulator(
        0,
        Some(ModulatorSettings {
            shape: ModShape::Square,
            division: ModDivision::Quarter,
            ..Default::default()
        }),
    );
    modulation.set_link(
        0,
        0,
        Some(ModulationLink {
            target: AutomationTarget::TrackGain,
            amount: 0.25,
        }),
    );
    launch(
        &mut commands,
        vec![clip(a, 1, &[0.2; 64], true)],
        MusicalBoundary::Immediate,
    );
    // A beat lasts four samples: the square is high for two, then low for two.
    let ends: Vec<f32> = (0..4)
        .map(|_| {
            let mut output = [0.0; 2];
            engine.process(&mut output, 1);
            output[1]
        })
        .collect();
    assert!(ends[0] > ends[1] + 0.05, "{ends:?}");
    assert!((ends[0] - ends[2]).abs() < 1e-5, "{ends:?}");
    assert!((ends[1] - ends[3]).abs() < 1e-5, "{ends:?}");
}

#[test]
fn an_at_end_launch_follows_an_edit_of_the_playing_clips_length() {
    let (mut engine, mut commands, _, a, _) = setup();
    let playing = clip(a, 1, &[0.1; 16], true);
    let id = playing.clip_id;
    launch(&mut commands, vec![playing], MusicalBoundary::Immediate);
    engine.process(&mut [0.0; 2], 1);
    let mut next = clip(a, 2, &[0.3; 16], true);
    next.launch_mode = foniq_core::perform::ClipLaunchMode::AtEnd;
    launch(&mut commands, vec![next], MusicalBoundary::Immediate);
    engine.process(&mut [0.0; 2], 1);
    // Halved while the other waits for its end, which now comes at 8.
    let mut active = clip(a, 3, &[0.2; 8], true);
    active.clip_id = id;
    let mut queued = clip(a, 4, &[0.2; 8], true);
    queued.clip_id = id;
    commands
        .push(EngineCommand::EditClip { active, queued })
        .unwrap();
    let mut output = [0.0; 6];
    engine.process(&mut output, 1);
    assert!((output[3] - 0.2).abs() < 1e-6, "{output:?}");
    assert!((output[4] - 0.3).abs() < 1e-6, "{output:?}");
}

#[test]
fn modulators_move_within_one_long_block_of_clips() {
    use foniq_core::automation::AutomationTarget;
    use foniq_core::modulation::{ModDivision, ModShape, ModulationLink, ModulatorSettings};

    let (mut engine, mut commands, _, a, _) = setup();
    // A beat lasts 128 samples.
    commands.push(EngineCommand::SetSampleRate(256)).unwrap();
    engine.process(&mut [], 1);
    let modulation = &mut engine.tracks[0].modulation;
    modulation.set_modulator(
        0,
        Some(ModulatorSettings {
            shape: ModShape::Square,
            division: ModDivision::Quarter,
            ..Default::default()
        }),
    );
    modulation.set_link(
        0,
        0,
        Some(ModulationLink {
            target: AutomationTarget::TrackGain,
            amount: 0.25,
        }),
    );
    launch(
        &mut commands,
        vec![clip(a, 1, &[0.2; 512], true)],
        MusicalBoundary::Immediate,
    );
    let mut output = [0.0; 128];
    engine.process(&mut output, 1);
    assert!(output[63] > output[127] + 0.05, "{output:?}");
}

#[test]
fn an_at_end_launch_follows_the_end_of_a_free_take() {
    let (mut engine, mut commands, _, a, _) = setup();
    let mut source = clip(a, 1, &[0.1; 32], false);
    source.length_samples = u64::MAX / 4;
    commands
        .push(EngineCommand::ArmClipRecord {
            prepared: source,
            count_in_bars: 0,
            free_length: true,
        })
        .unwrap();
    engine.process(&mut [0.0; 4], 1);
    launch(
        &mut commands,
        vec![at_end(clip(a, 2, &[0.3; 16], true))],
        MusicalBoundary::Immediate,
    );
    engine.process(&mut [0.0; 2], 1);
    commands
        .push(EngineCommand::StopClipRecord { immediate: true })
        .unwrap();
    // The take is six samples long: the other follows one loop later.
    let mut output = [0.0; 8];
    engine.process(&mut output, 1);
    assert!((output[5] - 0.1).abs() < 1e-6, "{output:?}");
    assert!((output[6] - 0.3).abs() < 1e-6, "{output:?}");
}
