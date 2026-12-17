use super::*;
use crate::grid_voice::{GridInput, GridProgram, GridVoice};

const RATE: f32 = 8_000.0;

fn run(patch: &GridPatch, input: GridInput, frames: usize) -> Vec<f32> {
    let program = GridProgram::new(patch);
    let mut voice = GridVoice::new(&program, RATE);
    (0..frames)
        .map(|_| voice.tick(&program, &input)[0])
        .collect()
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |peak, s| peak.max(s.abs()))
}

#[test]
fn a_new_effect_passes_the_sound_through() {
    let input = GridInput {
        audio: [0.25, -0.5],
        ..Default::default()
    };
    let program = GridProgram::new(&GridPatch::effect());
    let mut voice = GridVoice::new(&program, RATE);
    assert_eq!(voice.tick(&program, &input), [0.25, -0.5]);
}

#[test]
fn a_new_instrument_sounds_while_the_key_is_down_and_stops_after_it() {
    let program = GridProgram::new(&GridPatch::instrument());
    let mut voice = GridVoice::new(&program, RATE);
    let mut input = GridInput {
        gate: true,
        ..Default::default()
    };
    let held: Vec<f32> = (0..800).map(|_| voice.tick(&program, &input)[0]).collect();
    assert!(peak(&held) > 0.05, "{}", peak(&held));
    input.gate = false;
    for _ in 0..4_000 {
        voice.tick(&program, &input);
    }
    assert!(voice.envelopes_idle(&program));
    assert_eq!(voice.tick(&program, &input), [0.0, 0.0]);
}

#[test]
fn every_example_stays_finite_and_within_reason() {
    for instrument in [true, false] {
        for (name, patch) in GridPatch::examples(instrument) {
            assert_eq!(patch, patch.sanitized(), "{name}");
            let input = GridInput {
                audio: [0.5, 0.5],
                gate: true,
                velocity: 1.0,
                ..Default::default()
            };
            let heard = run(&patch, input, 8_000);
            assert!(heard.iter().all(|s| s.is_finite()), "{name}");
            assert!(peak(&heard) > 0.01 && peak(&heard) < 8.0, "{name}");
        }
    }
}

#[test]
fn a_loop_and_a_missing_port_are_refused() {
    let mut patch = GridPatch::default();
    let a = patch.add(ModuleKind::Amp, 0.0, 0.0).unwrap();
    let b = patch.add(ModuleKind::Amp, 0.0, 0.0).unwrap();
    assert!(patch.connect(a, 0, b, 0));
    assert!(!patch.connect(a, 0, b, 0), "already there");
    assert!(!patch.connect(b, 0, a, 0), "a loop");
    assert!(!patch.connect(a, 0, a, 0), "onto itself");
    assert!(!patch.connect(a, 1, b, 1), "no such output");
    assert!(!patch.connect(a, 0, b, 7), "no such input");
}

#[test]
fn a_cable_into_a_taken_input_replaces_it() {
    let mut patch = GridPatch::effect();
    let noise = patch.add(ModuleKind::Noise, 0.0, 0.0).unwrap();
    assert!(patch.connect(noise, 0, 0, 0));
    assert_eq!(patch.cables.len(), 1);
    assert_eq!(patch.cables[0].from, noise);
}

#[test]
fn the_output_stays_and_removing_a_module_takes_its_cables() {
    let mut patch = GridPatch::effect();
    let input = patch
        .modules
        .iter()
        .find(|m| m.kind == ModuleKind::AudioIn)
        .unwrap()
        .id;
    assert!(!patch.remove(0));
    assert_eq!(patch.add(ModuleKind::Output, 0.0, 0.0), None);
    assert!(patch.remove(input));
    assert!(patch.cables.is_empty());
}

#[test]
fn a_broken_patch_is_made_playable() {
    let broken = GridPatch {
        modules: vec![Module {
            id: 5,
            kind: ModuleKind::Filter,
            x: f32::NAN,
            y: -20.0,
            params: [9.0, f32::INFINITY, -3.0, 0.0],
        }],
        cables: vec![Cable {
            from: 40,
            output: 0,
            to: 5,
            input: 0,
        }],
        mods: vec![Modulation {
            from: 40,
            output: 0,
            to: 5,
            param: 1,
            amount: f32::NAN,
        }],
        samples: Vec::new(),
    };
    let clean = broken.sanitized();
    let filter = clean.module(5).unwrap();
    // A place left of or above the origin is allowed; a NaN is not.
    assert_eq!((filter.x, filter.y), (0.0, -20.0));
    assert_eq!(filter.params, [2.0, 2_000.0, 0.0, 0.0]);
    assert!(clean.cables.is_empty());
    assert!(clean.mods.is_empty());
    assert!(clean.modules.iter().any(|m| m.kind == ModuleKind::Output));
}

#[test]
fn a_module_parameter_has_its_own_index() {
    assert_eq!(split_module_param(module_param(7, 3)), Some((7, 3)));
    assert_eq!(split_module_param(3), None);
}

#[test]
fn steps_move_on_at_each_rise_of_their_clock() {
    let mut patch = GridPatch::instrument();
    for id in patch.modules.iter().map(|m| m.id).collect::<Vec<_>>() {
        patch.remove(id);
    }
    let clock = patch.add(ModuleKind::Lfo, 0.0, 0.0).unwrap();
    let steps = patch.add(ModuleKind::Steps, 0.0, 0.0).unwrap();
    patch.set_param(clock, 0, 10.0);
    patch.set_param(clock, 1, 2.0);
    assert!(patch.connect(clock, 0, steps, 0));
    assert!(patch.connect(steps, 0, 0, 0));
    let program = GridProgram::new(&patch);
    let mut voice = GridVoice::new(&program, 1_000.0);
    // Ten clocks a second: read in the middle of each tenth.
    let heard: Vec<f32> = (0..500)
        .map(|_| voice.tick(&program, &GridInput::default())[0] * 12.0)
        .skip(25)
        .step_by(100)
        .map(f32::round)
        .collect();
    assert_eq!(heard, vec![0.0, 12.0, 7.0, 3.0, 0.0]);
}

/// A patch of one module between a source and the output, played for a while.
fn run_one(
    kind: ModuleKind,
    set: &[(usize, f32)],
    input: impl Fn(usize) -> [f32; 2],
    frames: usize,
) -> Vec<[f32; 2]> {
    let mut patch = GridPatch::effect();
    for id in patch.modules.iter().map(|m| m.id).collect::<Vec<_>>() {
        patch.remove(id);
    }
    let source = patch.add(ModuleKind::AudioIn, 0.0, 0.0).unwrap();
    let module = patch.add(kind, 0.0, 0.0).unwrap();
    for &(param, value) in set {
        patch.set_param(module, param, value);
    }
    assert!(patch.connect(source, 0, module, 0));
    assert!(patch.connect(module, 0, 0, 0));
    let program = GridProgram::new(&patch);
    let mut voice = GridVoice::new(&program, 1_000.0);
    (0..frames)
        .map(|n| {
            voice.tick(
                &program,
                &GridInput {
                    audio: input(n),
                    ..GridInput::default()
                },
            )
        })
        .collect()
}

#[test]
fn a_clock_pulses_at_its_rate_and_width() {
    let mut patch = GridPatch::instrument();
    for id in patch.modules.iter().map(|m| m.id).collect::<Vec<_>>() {
        patch.remove(id);
    }
    let clock = patch.add(ModuleKind::Clock, 0.0, 0.0).unwrap();
    patch.set_param(clock, 0, 10.0);
    patch.set_param(clock, 1, 0.25);
    assert!(patch.connect(clock, 0, 0, 0));
    let program = GridProgram::new(&patch);
    let mut voice = GridVoice::new(&program, 1_000.0);
    let heard: Vec<f32> = (0..1_000)
        .map(|_| voice.tick(&program, &GridInput::default())[0])
        .collect();
    let high = heard.iter().filter(|&&v| v > 0.5).count();
    assert!(
        (240..=260).contains(&high),
        "high for {high} of 1000 frames"
    );
    let rises = heard
        .windows(2)
        .filter(|w| w[0] < 0.5 && w[1] > 0.5)
        .count();
    assert!((9..=10).contains(&rises), "{rises} pulses");
}

#[test]
fn random_holds_a_value_until_the_next_clock_rise() {
    let mut patch = GridPatch::instrument();
    for id in patch.modules.iter().map(|m| m.id).collect::<Vec<_>>() {
        patch.remove(id);
    }
    let clock = patch.add(ModuleKind::Clock, 0.0, 0.0).unwrap();
    let random = patch.add(ModuleKind::Random, 0.0, 0.0).unwrap();
    patch.set_param(clock, 0, 10.0);
    assert!(patch.connect(clock, 0, random, 0));
    assert!(patch.connect(random, 0, 0, 0));
    let program = GridProgram::new(&patch);
    let mut voice = GridVoice::new(&program, 1_000.0);
    let heard: Vec<f32> = (0..500)
        .map(|_| voice.tick(&program, &GridInput::default())[0])
        .collect();
    // Read in the middle of each tenth of a second: flat, and new each time.
    let held: Vec<f32> = heard.iter().copied().skip(50).step_by(100).collect();
    for (index, value) in held.iter().enumerate() {
        assert!(value.abs() <= 1.0);
        assert_eq!(heard[index * 100 + 20], heard[index * 100 + 90]);
    }
    assert!(held.windows(2).all(|pair| pair[0] != pair[1]));
}

#[test]
fn slew_takes_time_to_follow_a_step() {
    let heard = run_one(
        ModuleKind::Slew,
        &[(0, 100.0), (1, 100.0)],
        |_| [1.0; 2],
        500,
    );
    assert!(heard[5][0] > 0.0 && heard[5][0] < 0.2);
    assert!(heard[100][0] > 0.5 && heard[100][0] < 0.8);
    assert!(heard[499][0] > 0.98);
}

#[test]
fn the_folder_folds_a_loud_signal_back_and_is_bounded() {
    let wave = |n: usize| [(n as f32 * 0.05).sin(); 2];
    let heard = run_one(ModuleKind::Folder, &[(0, 6.0)], wave, 400);
    assert!(heard.iter().all(|s| s[0].abs() <= 1.0 + 1e-4));
    // Pushed past a quarter turn the output turns back down while the input
    // is still rising.
    assert!((0..39).any(|n| wave(n + 1)[0] > wave(n)[0] && heard[n + 1][0] < heard[n][0]));
}

#[test]
fn the_crusher_holds_samples_and_rounds_them() {
    let ramp = |n: usize| [n as f32 / 100.0; 2];
    let heard = run_one(ModuleKind::Crusher, &[(0, 2.0), (1, 4.0)], ramp, 40);
    // Held for four frames at a time.
    assert_eq!(heard[0], heard[3]);
    assert_eq!(heard[4], heard[7]);
    // Two bits leave steps of one half.
    assert!(heard
        .iter()
        .all(|s| (s[0] * 2.0 - (s[0] * 2.0).round()).abs() < 1e-5));
}

#[test]
fn pan_places_a_signal_with_equal_power() {
    let center = run_one(ModuleKind::Pan, &[], |_| [1.0; 2], 2);
    assert!((center[1][0] - 1.0).abs() < 1e-5 && (center[1][1] - 1.0).abs() < 1e-5);
    let left = run_one(ModuleKind::Pan, &[(0, -1.0)], |_| [1.0; 2], 2);
    assert!((left[1][0] - SQRT_2_F32).abs() < 1e-4 && left[1][1].abs() < 1e-4);
}

const SQRT_2_F32: f32 = std::f32::consts::SQRT_2;

#[test]
fn every_addable_module_survives_a_save_and_a_noisy_run() {
    for kind in ModuleKind::ADDABLE {
        let mut patch = GridPatch::effect();
        patch.add(kind, 0.0, 0.0).unwrap();
        let json = serde_json::to_string(&patch).unwrap();
        let back: GridPatch = serde_json::from_str(&json).unwrap();
        assert_eq!(back, patch);
        assert!(kind.params().len() <= MODULE_PARAMS);
        let program = GridProgram::new(&back);
        let mut voice = GridVoice::new(&program, 48_000.0);
        for n in 0..2_000 {
            let heard = voice.tick(
                &program,
                &GridInput {
                    audio: [(n as f32).sin() * 4.0; 2],
                    gate: n % 500 < 250,
                    ..GridInput::default()
                },
            );
            assert!(heard[0].is_finite() && heard[1].is_finite());
        }
    }
}

/// A patch of one `kind` module wired to the output, and that module's id.
fn lone(kind: ModuleKind) -> (GridPatch, u8) {
    let mut patch = GridPatch::effect();
    patch.disconnect(0, 0);
    let id = patch.add(kind, 100.0, 100.0).unwrap();
    assert!(patch.connect(id, 0, 0, 0));
    (patch, id)
}

fn heard(patch: &GridPatch, pitch: f32, frames: usize) -> Vec<f32> {
    let program = GridProgram::new(patch);
    let mut voice = GridVoice::new(&program, 8_000.0);
    let input = GridInput {
        audio: [0.0; 2],
        pitch,
        gate: true,
        velocity: 1.0,
    };
    (0..frames)
        .map(|_| voice.tick(&program, &input)[0])
        .collect()
}

/// A Sampler holding a second of a rising line at the voice's own rate.
fn sampler(mode: f32) -> (GridPatch, u8) {
    let (mut patch, id) = lone(ModuleKind::Sampler);
    patch.set_param(id, 0, mode);
    let line: Vec<f32> = (0..8_000).map(|i| i as f32 / 8_000.0).collect();
    let audio = std::sync::Arc::new(crate::audio_buffer::DecodedAudio {
        channels: vec![line],
        sample_rate: 8_000,
    });
    assert!(patch.set_sample(GridSample {
        module: id,
        source: MediaSourceRef::LocalFile {
            path: "line.wav".into(),
        },
        audio: Some(SampleAudio::new(audio)),
    }));
    (patch, id)
}

#[test]
fn a_sampler_plays_its_file_from_start_at_the_pitch_played() {
    let (mut patch, id) = sampler(0.0);
    let out = heard(&patch, 0.0, 9_000);
    assert!((out[4_000] - 0.5).abs() < 1.0e-3, "{}", out[4_000]);
    assert!(out[8_500..].iter().all(|&s| s == 0.0));
    // An octave up reads twice as far.
    assert!((heard(&patch, 1.0, 2_001)[2_000] - 0.5).abs() < 1.0e-3);
    patch.set_param(id, 1, 0.5);
    assert!((heard(&patch, 0.0, 101)[100] - 0.5125).abs() < 1.0e-3);
}

#[test]
fn a_sampler_loops_or_runs_backwards_as_its_mode_says() {
    let looped = heard(&sampler(1.0).0, 0.0, 20_000);
    assert!(looped[16_500..].iter().any(|&s| s > 0.1));
    let back = heard(&sampler(2.0).0, 0.0, 4_001);
    assert!((back[2_000] - 0.75).abs() < 1.0e-3, "{}", back[2_000]);
}

/// A Sampler playing `line`, its samples at the voice's own rate.
fn sampler_of(mode: f32, line: Vec<f32>) -> GridPatch {
    let (mut patch, _) = sampler(mode);
    let mut sample = patch.samples[0].clone();
    sample.audio = Some(SampleAudio::new(std::sync::Arc::new(
        crate::audio_buffer::DecodedAudio {
            channels: vec![line],
            sample_rate: 8_000,
        },
    )));
    assert!(patch.set_sample(sample));
    patch
}

#[test]
fn a_sampler_s_loop_holds_its_level_on_the_way_round() {
    let out = heard(&sampler_of(1.0, vec![0.5; 4_000]), 0.0, 20_000);
    assert!(out[100..].iter().all(|s| (s - 0.5).abs() < 1.0e-3));
}

#[test]
fn a_sampler_transposed_up_does_not_fold_the_highs_down() {
    // The highest tone the file holds: an octave up there is no room for it,
    // and reading every other frame would turn it into a constant.
    let tone = (0..8_000)
        .map(|i| if i % 2 == 0 { 0.5 } else { -0.5 })
        .collect();
    let out = heard(&sampler_of(0.0, tone), 1.0, 2_000);
    assert!(out[100..].iter().all(|s| s.abs() < 0.05));
}

#[test]
fn a_sampler_without_its_file_is_silent_and_forgets_it_when_removed() {
    let (mut patch, id) = lone(ModuleKind::Sampler);
    assert!(heard(&patch, 0.0, 100).iter().all(|&s| s == 0.0));
    let (with, _) = sampler(0.0);
    let mut sample = with.samples[0].clone();
    sample.module = id;
    assert!(patch.set_sample(sample));
    assert!(patch.remove(id));
    assert!(patch.samples.is_empty());
}

#[test]
fn a_saved_patch_keeps_a_sample_s_file_and_not_its_sound() {
    let (patch, _) = sampler(0.0);
    let saved = serde_json::to_string(&patch).unwrap();
    let read: GridPatch = serde_json::from_str(&saved).unwrap();
    assert_eq!(read.samples[0].source, patch.samples[0].source);
    assert!(read.samples[0].audio.is_none());
    assert_eq!(read.sanitized().samples.len(), 1);
}

#[test]
fn a_wavetable_cycles_at_the_pitch_played_and_position_morphs_it() {
    let (mut patch, id) = lone(ModuleKind::Wavetable);
    let dark = heard(&patch, 0.0, 800);
    assert!(dark.iter().any(|s| s.abs() > 0.1));
    assert!(dark.iter().all(|s| s.is_finite() && s.abs() <= 1.1));
    patch.set_param(id, 1, 1.0);
    assert_ne!(heard(&patch, 0.0, 800), dark);
    patch.set_param(id, 3, 0.0);
    assert!(heard(&patch, 0.0, 800).iter().all(|&s| s == 0.0));
}

#[test]
fn a_clocked_envelope_lets_the_voice_end_once_the_key_is_up() {
    let (mut patch, envelope) = lone(ModuleKind::Envelope);
    let clock = patch.add(ModuleKind::Clock, 20.0, 230.0).unwrap();
    assert!(patch.connect(clock, 0, envelope, 0));
    let program = GridProgram::new(&patch);
    let mut voice = GridVoice::new(&program, 8_000.0);
    let mut input = GridInput {
        audio: [0.0; 2],
        pitch: 0.0,
        gate: true,
        velocity: 1.0,
    };
    for _ in 0..8_000 {
        voice.tick(&program, &input);
    }
    input.gate = false;
    // Well past the release, the clock still running.
    for _ in 0..16_000 {
        voice.tick(&program, &input);
        if voice.envelopes_idle(&program) {
            return;
        }
    }
    for _ in 0..16_000 {
        assert_eq!(voice.tick(&program, &input)[0], 0.0);
    }
    assert!(voice.envelopes_idle(&program));
}

#[test]
fn a_patch_holds_sixty_four_modules_and_no_more() {
    let mut patch = GridPatch::instrument();
    while patch.add(ModuleKind::Lfo, 0.0, 0.0).is_some() {}
    assert_eq!(patch.modules.len(), 64);
    assert_eq!(patch.sanitized().modules.len(), 64);
}

/// What comes in, through an Amp closed by its knob, its gain moved by the
/// note's velocity.
fn velocity_opens_an_amp() -> (GridPatch, u8) {
    let mut patch = GridPatch::effect();
    patch.disconnect(0, 0);
    let input = patch.modules.iter().find(|m| m.kind == ModuleKind::AudioIn);
    let input = input.unwrap().id;
    let amp = patch.add(ModuleKind::Amp, 100.0, 100.0).unwrap();
    let note = patch.add(ModuleKind::NoteIn, 100.0, 300.0).unwrap();
    assert!(patch.connect(input, 0, amp, 0));
    assert!(patch.connect(amp, 0, 0, 0));
    assert!(patch.set_param(amp, 0, 0.0));
    assert!(patch.modulate(note, 2, amp, 0));
    assert!(patch.set_amount(amp, 0, 0.5));
    (patch, amp)
}

#[test]
fn a_modulation_moves_its_parameter_around_the_knob() {
    let (patch, amp) = velocity_opens_an_amp();
    let mut program = GridProgram::new(&patch);
    let mut voice = GridVoice::new(&program, RATE);
    let input = GridInput {
        audio: [0.4; 2],
        velocity: 0.5,
        ..Default::default()
    };
    // Half the velocity over half of a range of 2.
    assert!((voice.tick(&program, &input)[0] - 0.2).abs() < 1.0e-6);
    assert!(program.set_amount(amp, 0, -1.0));
    assert_eq!(voice.tick(&program, &input)[0], 0.0, "held at the bottom");
    assert!(!program.set_amount(amp, 3, 1.0));
}

#[test]
fn a_frequency_is_modulated_by_ratio_and_stays_in_range() {
    let filter = ModuleKind::Filter;
    let up = filter.modulated(1, 1_000.0, 0.25);
    let down = filter.modulated(1, 1_000.0, -0.25);
    assert!((up * down - 1_000_000.0).abs() < 1_000.0, "{up} {down}");
    assert_eq!(filter.modulated(1, 1_000.0, 64.0), 18_000.0);
    assert_eq!(filter.modulated(0, 0.0, 0.4), 1.0, "a choice is whole");
}

#[test]
fn a_modulation_is_wiring_and_its_depth_a_live_setting() {
    let (patch, amp) = velocity_opens_an_amp();
    let mut deeper = patch.clone();
    assert!(deeper.set_amount(amp, 0, 1.0));
    assert!(patch.same_wiring(&deeper));
    assert_eq!(
        patch.changed_params(&deeper),
        vec![(amount_param(amp, 0), 1.0)]
    );
    let mut unplugged = patch.clone();
    assert!(unplugged.unmodulate(amp, 0));
    assert!(!patch.same_wiring(&unplugged));
    assert_eq!(split_amount_param(amount_param(7, 3)), Some((7, 3)));
    assert_eq!(split_module_param(amount_param(0, 0)), None);
}

#[test]
fn a_modulation_cannot_close_a_loop_and_leaves_with_its_modules() {
    let (mut patch, amp) = velocity_opens_an_amp();
    let filter = patch.add(ModuleKind::Filter, 0.0, 0.0).unwrap();
    assert!(patch.connect(amp, 0, filter, 0));
    assert!(!patch.modulate(filter, 0, amp, 0));
    assert!(!patch.modulate(amp, 0, amp, 0));
    assert!(!patch.modulate(filter, 0, filter, 9));
    assert_eq!(patch.sanitized().mods, patch.mods);
    assert!(patch.remove(amp));
    assert!(patch.mods.is_empty());
}

#[test]
fn every_addable_module_is_in_exactly_one_family() {
    for kind in ModuleKind::ADDABLE {
        let homes = ModuleFamily::ALL
            .iter()
            .filter(|family| family.kinds().contains(&kind))
            .count();
        assert_eq!(homes, 1, "{}", kind.name());
        assert!(kind.family().is_some());
    }
    let listed: usize = ModuleFamily::ALL.iter().map(|f| f.kinds().len()).sum();
    assert_eq!(listed, ModuleKind::ADDABLE.len());
}

#[test]
fn an_adsr_shapes_the_voice_like_an_envelope() {
    for kind in [ModuleKind::Envelope, ModuleKind::Adsr] {
        let (patch, _) = lone(kind);
        let program = GridProgram::new(&patch);
        let mut voice = GridVoice::new(&program, RATE);
        let mut input = GridInput {
            gate: true,
            ..Default::default()
        };
        for _ in 0..2_000 {
            voice.tick(&program, &input);
        }
        assert!(!voice.envelopes_idle(&program), "{}", kind.name());
        input.gate = false;
        for _ in 0..8_000 {
            voice.tick(&program, &input);
        }
        assert!(voice.envelopes_idle(&program), "{}", kind.name());
    }
    assert_eq!(ModuleKind::Adsr.params().len(), 4);
}

#[test]
fn a_split_takes_the_two_sides_apart() {
    for (output, expected) in [(0u8, [0.5, 0.5]), (1, [-0.25, -0.25]), (2, [0.125, 0.125])] {
        let mut patch = GridPatch::effect();
        for id in patch.modules.iter().map(|m| m.id).collect::<Vec<_>>() {
            patch.remove(id);
        }
        let source = patch.add(ModuleKind::AudioIn, 0.0, 0.0).unwrap();
        let split = patch.add(ModuleKind::Split, 0.0, 0.0).unwrap();
        assert!(patch.connect(source, 0, split, 0));
        assert!(patch.connect(split, output, 0, 0));
        let program = GridProgram::new(&patch);
        let mut voice = GridVoice::new(&program, RATE);
        let input = GridInput {
            audio: [0.5, -0.25],
            ..Default::default()
        };
        assert_eq!(voice.tick(&program, &input), expected, "output {output}");
    }
}

#[test]
fn a_module_can_sit_left_of_and_above_the_origin() {
    let mut patch = GridPatch::default();
    let id = patch.add(ModuleKind::Filter, -300.0, -120.0).unwrap();
    let module = patch.module(id).unwrap();
    assert_eq!((module.x, module.y), (-300.0, -120.0));
    assert!(patch.move_to(id, -500.0, 10.0));
    assert_eq!(patch.module(id).unwrap().x, -500.0);
    // Farther than the surface reaches is brought back.
    patch.move_to(id, -99_999.0, 0.0);
    assert_eq!(patch.module(id).unwrap().x, -4_000.0);
    assert_eq!(patch.sanitized().module(id).unwrap().x, -4_000.0);
}

#[test]
fn a_merge_puts_its_two_inputs_on_the_two_sides() {
    let mut patch = GridPatch::effect();
    for id in patch.modules.iter().map(|m| m.id).collect::<Vec<_>>() {
        patch.remove(id);
    }
    let source = patch.add(ModuleKind::AudioIn, 0.0, 0.0).unwrap();
    let split = patch.add(ModuleKind::Split, 0.0, 0.0).unwrap();
    let merge = patch.add(ModuleKind::Merge, 0.0, 0.0).unwrap();
    assert!(patch.connect(source, 0, split, 0));
    // Swapped: right on the left side, left on the right.
    assert!(patch.connect(split, 1, merge, 0));
    assert!(patch.connect(split, 0, merge, 1));
    assert!(patch.connect(merge, 0, 0, 0));
    let program = GridProgram::new(&patch);
    let mut voice = GridVoice::new(&program, RATE);
    let input = GridInput {
        audio: [0.5, -0.25],
        ..Default::default()
    };
    assert_eq!(voice.tick(&program, &input), [-0.25, 0.5]);
}

#[test]
fn a_width_narrows_to_mono_keeps_or_widens_the_sides() {
    let heard = |width: f32| run_one(ModuleKind::Width, &[(0, width)], |_| [0.75, 0.25], 1)[0];
    assert_eq!(heard(0.0), [0.5, 0.5]);
    assert_eq!(heard(1.0), [0.75, 0.25]);
    assert_eq!(heard(2.0), [1.0, 0.0]);
}
