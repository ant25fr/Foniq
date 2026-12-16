//! A device loaded from a project already plays at its saved settings, as one
//! that has worked for a while and been reset does.

use foniq_core::effect::EffectType;

use crate::effect::AudioEffect;
use crate::factory::create_effect_with_params;

fn sine(frames: usize) -> Vec<f32> {
    (0..frames)
        .flat_map(|frame| {
            let sample = 0.5 * (frame as f32 * 0.07).sin();
            [sample, -sample * 0.3]
        })
        .collect()
}

fn loaded(effect_type: EffectType, set: (usize, f32)) -> Box<dyn AudioEffect> {
    let mut params: Vec<f32> = crate::factory::param_descriptors(effect_type)
        .iter()
        .map(|descriptor| descriptor.default)
        .collect();
    params[set.0] = set.1;
    create_effect_with_params(effect_type, 48_000.0, &params)
}

#[test]
fn a_loaded_device_starts_as_one_that_was_reset() {
    for (effect_type, set) in [
        (EffectType::Imager, (crate::imager::WIDTH_PARAMS[1], 0.0)),
        (EffectType::Limiter, (crate::limiter::param::QUALITY, 0.0)),
        (EffectType::Tremolo, (crate::tremolo::param::DEPTH, 0.0)),
    ] {
        let mut fresh = loaded(effect_type, set);
        let mut used = loaded(effect_type, set);
        used.process(&mut sine(4_800), 2);
        used.reset();
        let (mut a, mut b) = (sine(4_800), sine(4_800));
        fresh.process(&mut a, 2);
        used.process(&mut b, 2);
        for (index, (a, b)) in a.iter().zip(&b).enumerate() {
            assert!((a - b).abs() < 1e-4, "{effect_type:?} {index}: {a} {b}");
        }
    }
}

#[test]
fn a_reset_rack_starts_at_its_chain_volume() {
    let build = || loaded(EffectType::Rack, (foniq_core::rack::CHAIN_VOLUME, 0.25));
    let mut fresh = create_effect_with_params(EffectType::Rack, 48_000.0, &[]);
    fresh.set_param(foniq_core::rack::CHAIN_VOLUME, 0.25);
    fresh.reset();
    let mut moved = build();
    moved.process(&mut sine(4_800), 2);
    moved.set_param(foniq_core::rack::CHAIN_VOLUME, 1.0);
    moved.set_param(foniq_core::rack::CHAIN_VOLUME, 0.25);
    moved.reset();
    let (mut a, mut b) = (sine(512), sine(512));
    fresh.process(&mut a, 2);
    moved.process(&mut b, 2);
    assert_eq!(a, b);
}

#[test]
fn a_resting_record_keeps_turning() {
    let run = |block: usize| {
        let mut vinyl = create_effect_with_params(EffectType::Vinyl, 8_000.0, &[]);
        vinyl.set_param(crate::vinyl::param::CRACKLE, 0.0);
        vinyl.set_param(crate::vinyl::param::WOW, 1.0);
        let mut buffer = vec![0.0f32; 2 * 48_000];
        buffer[2 * 40_000..].copy_from_slice(&sine(8_000));
        for part in buffer.chunks_mut(2 * block) {
            vinyl.process(part, 2);
        }
        buffer[2 * 40_000..].to_vec()
    };
    for (a, b) in run(1).iter().zip(run(8_000)) {
        assert!((a - b).abs() < 1e-2, "{a} {b}");
    }
}
