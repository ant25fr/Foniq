//! A level or mix knob turned while an effect plays must not step the signal.

use foniq_core::effect::EffectType;
use foniq_dsp::effect::AudioEffect;
use foniq_dsp::factory::create_effect;

const RATE: f32 = 48_000.0;

/// `blocks` blocks of a 110 Hz sine through `effect`, its left channel.
fn play(effect: &mut dyn AudioEffect, phase: &mut usize, blocks: usize) -> Vec<f32> {
    let mut out = Vec::new();
    for _ in 0..blocks {
        let mut buffer = vec![0.0f32; 512];
        for frame in buffer.chunks_mut(2) {
            let sample = (*phase as f32 * std::f32::consts::TAU * 110.0 / RATE).sin() * 0.5;
            frame.fill(sample);
            *phase += 1;
        }
        effect.process(&mut buffer, 2);
        out.extend(buffer.iter().step_by(2).copied());
    }
    out
}

fn steepest(samples: &[f32]) -> f32 {
    samples
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0, f32::max)
}

#[test]
fn a_turned_knob_does_not_step_the_signal() {
    let turns = [
        (EffectType::Cabinet, "Distance"),
        (EffectType::Cabinet, "Cabinet"),
        (EffectType::Cabinet, "Mix"),
        (EffectType::Cabinet, "Output"),
        (EffectType::DeEsser, "Output"),
        (EffectType::DeEsser, "Listen"),
        (EffectType::Grid, "Output"),
        (EffectType::Microshift, "Mix"),
        (EffectType::MultibandDynamics, "Output"),
        (EffectType::ParametricEq, "Output"),
        (EffectType::TransientShaper, "Output"),
        (EffectType::Tremolo, "Output"),
        (EffectType::Vinyl, "Wow"),
        (EffectType::Vinyl, "Mix"),
        (EffectType::Vocoder, "Mix"),
        (EffectType::Vocoder, "Gain"),
        (EffectType::AutoPan, "Shape"),
        (EffectType::Imager, "Xover 3"),
        (EffectType::Phaser, "Stages"),
        (EffectType::Phaser, "Centre"),
        (EffectType::Phaser, "Feedback"),
        (EffectType::Reverb, "Low Cut"),
        (EffectType::Reverb, "High Cut"),
        (EffectType::Saturator, "Post Filter"),
        (EffectType::TransientShaper, "Attack"),
    ];
    for (kind, name) in turns {
        let descriptors = create_effect(kind, RATE).param_descriptors();
        let index = descriptors
            .iter()
            .position(|d| d.name == name)
            .unwrap_or_else(|| panic!("{kind:?} has no {name}"));
        let d = descriptors[index];
        for (from, to) in [(d.min, d.max), (d.max, d.min)] {
            let mut effect = create_effect(kind, RATE);
            effect.set_param(index, from);
            let mut phase = 0;
            let before = play(effect.as_mut(), &mut phase, 100);
            effect.set_param(index, to);
            let mut turning = vec![before[before.len() - 1]];
            turning.extend(play(effect.as_mut(), &mut phase, 40));
            // No steeper while turning than before or once there, with room
            // for the way between the two levels.
            let settled = steepest(&turning[turning.len() - 2000..])
                .max(steepest(&before[before.len() - 2000..]));
            let turned = steepest(&turning[..3000]);
            assert!(
                turned <= (settled * 2.0).max(0.05),
                "{kind:?} {name} {from} to {to}: {turned} against {settled}"
            );
        }
    }
}
