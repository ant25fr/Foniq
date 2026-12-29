//! Tests of the Effect Rack's parallel sum, macros and alignment.

use super::*;
use foniq_core::rack::{inner_param, RackChain, RackDevice};

fn gain_device(db: f32) -> RackDevice {
    RackDevice {
        effect_type: EffectType::Gain,
        params: vec![db],
        bypass: false,
    }
}

fn two_chains() -> RackState {
    RackState {
        chains: vec![RackChain::default(), RackChain::default()],
        mappings: Vec::new(),
    }
}

fn run(rack: &mut RackEffect, value: f32) -> f32 {
    let mut buffer = vec![value; 256];
    rack.process(&mut buffer, 2);
    // A second block, past any ramp.
    let mut buffer = vec![value; 256];
    rack.process(&mut buffer, 2);
    buffer[255]
}

#[test]
fn an_empty_chain_passes_the_signal_and_parallel_chains_add() {
    let mut one = RackEffect::new(&RackState::default(), 48_000.0, &[]);
    assert!((run(&mut one, 0.25) - 0.25).abs() < 1e-6);
    let mut two = RackEffect::new(&two_chains(), 48_000.0, &[]);
    assert!((run(&mut two, 0.25) - 0.5).abs() < 1e-6);
    two.set_param(CHAIN_ON + 1, 0.0);
    two.set_param(CHAIN_VOLUME, 0.5);
    assert!((run(&mut two, 0.25) - 0.125).abs() < 1e-6);
}

#[test]
fn a_macro_moves_the_parameters_it_is_mapped_to() {
    let state = RackState {
        chains: vec![RackChain {
            devices: vec![gain_device(1.0)],
        }],
        mappings: vec![MacroMapping {
            macro_index: 2,
            chain: 0,
            device: 0,
            param: 0,
            min: 0.25,
            max: 0.75,
        }],
    };
    let mut rack = RackEffect::new(&state, 48_000.0, &[]);
    let inner = inner_param(0, 0, 0);
    rack.set_param(2, 1.0);
    assert!((rack.get_param(inner) - 0.75).abs() < 1e-4);
    rack.set_param(2, 0.0);
    assert!((rack.get_param(inner) - 0.25).abs() < 1e-4);
}

#[test]
fn a_macro_s_range_is_set_in_place_and_moves_the_parameter_at_once() {
    let state = RackState {
        chains: vec![RackChain {
            devices: vec![gain_device(1.0)],
        }],
        mappings: vec![MacroMapping {
            macro_index: 0,
            chain: 0,
            device: 0,
            param: 0,
            min: 0.0,
            max: 2.0,
        }],
    };
    let mut rack = RackEffect::new(&state, 48_000.0, &[]);
    let inner = inner_param(0, 0, 0);
    rack.set_param(0, 1.0);
    assert!((rack.get_param(inner) - 2.0).abs() < 1e-4);
    let range = |high| foniq_core::rack::range_param(0, 0, 0, high);
    assert!(rack.set_param(range(true), 1.5));
    assert!((rack.get_param(inner) - 1.5).abs() < 1e-4);
    rack.set_param(0, 0.0);
    assert!(rack.set_param(range(false), 0.5));
    assert!((rack.get_param(inner) - 0.5).abs() < 1e-4);
    // A parameter no macro moves has no range to set.
    assert!(!rack.set_param(foniq_core::rack::range_param(1, 0, 0, true), 1.0));
}

#[test]
fn chains_wait_for_the_slowest_one() {
    let state = RackState {
        chains: vec![
            RackChain::default(),
            RackChain {
                devices: vec![RackDevice {
                    effect_type: EffectType::Limiter,
                    params: Vec::new(),
                    bypass: false,
                }],
            },
        ],
        mappings: Vec::new(),
    };
    let rack = RackEffect::new(&state, 48_000.0, &[]);
    assert!(rack.latency_samples() > 0);
    assert!(rack.chains[0].delay.is_some());
    assert!(rack.chains[1].delay.is_none());
}

#[test]
fn long_blocks_are_split() {
    let mut rack = RackEffect::new(&RackState::default(), 48_000.0, &[]);
    let mut buffer = vec![0.5; BLOCK_SAMPLES * 2 + 64];
    rack.process(&mut buffer, 2);
    assert!(buffer.iter().all(|sample| (sample - 0.5).abs() < 1e-6));
}

#[test]
fn a_rack_on_more_than_two_channels_works_the_first_pair_and_keeps_the_rest_in_time() {
    let state = RackState {
        chains: vec![
            RackChain {
                devices: vec![gain_device(-6.0)],
            },
            // A slower chain, so the rack has a latency to keep.
            RackChain {
                devices: vec![RackDevice {
                    effect_type: EffectType::Limiter,
                    params: Vec::new(),
                    bypass: false,
                }],
            },
        ],
        mappings: Vec::new(),
    };
    let channels = 12;
    let mut rack = RackEffect::new(&state, 48_000.0, &[]);
    let latency = rack.latency_samples() as usize;
    assert!(latency > 0);
    // An impulse on every channel, in a buffer longer than one block.
    let frames = BLOCK_SAMPLES + 100;
    let mut buffer = vec![0.0f32; frames * channels];
    let at = 10;
    buffer[at * channels..(at + 1) * channels].fill(0.25);
    rack.process(&mut buffer, channels);
    let channel = |index: usize| -> Vec<f32> {
        buffer
            .iter()
            .skip(index)
            .step_by(channels)
            .copied()
            .collect()
    };
    let peak = |samples: &[f32]| {
        samples
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .map(|(frame, _)| frame)
            .unwrap()
    };
    // The pair went through the chains: not the impulse as it came.
    let left = channel(0);
    assert_eq!(peak(&left), at + latency);
    assert!(
        (left[at + latency] - 0.25).abs() > 1e-3,
        "{}",
        left[at + latency]
    );
    // The others are untouched, only late by as much.
    for index in 2..channels {
        let samples = channel(index);
        assert_eq!(peak(&samples), at + latency, "channel {index}");
        assert!((samples[at + latency] - 0.25).abs() < 1e-6);
        assert!(samples.iter().all(|value| value.is_finite()));
    }
}

#[test]
fn a_rack_on_many_channels_never_crashes_and_leaves_those_past_the_pair() {
    let mut rack = RackEffect::new(&two_chains(), 48_000.0, &[]);
    for channels in [3, 5, 8, 12, 32] {
        let mut buffer = vec![0.5f32; 1_000 * channels + 3];
        rack.process(&mut buffer, channels);
        // Two empty chains add the pair to itself; past it, it passes.
        assert!((buffer[0] - 1.0).abs() < 1e-6, "{channels}: {}", buffer[0]);
        assert!(buffer[channels - 1..].iter().skip(1).all(|v| v.is_finite()));
        assert!((buffer[channels - 1] - 0.5).abs() < 1e-6, "{channels}");
    }
}

#[test]
fn a_spectral_band_inside_a_rack_is_given_its_stage() {
    use crate::parametric_eq::{band_param, field, spectral_param, ParametricEqEffect};
    let band_on = spectral_param(0);
    let defaults = ParametricEqEffect::new(48_000.0);
    let mut params: Vec<f32> = (0..defaults.param_descriptors().len())
        .map(|index| defaults.get_param(index))
        .collect();
    params[band_param(0, field::ENABLED)] = 1.0;
    let state = |params: Vec<f32>| RackState {
        chains: vec![RackChain {
            devices: vec![RackDevice {
                effect_type: foniq_core::effect::EffectType::ParametricEq,
                params,
                bypass: false,
            }],
        }],
        mappings: Vec::new(),
    };
    // Turned on while it plays, it asks, and the rack passes the question up.
    let mut rack = RackEffect::new(&state(params.clone()), 48_000.0, &[]);
    assert!(!rack.reconfiguration_requested());
    assert!(rack.set_param(inner_param(0, 0, band_on), 1.0));
    assert!(rack.reconfiguration_requested());
    rack.reconfigure_on_main_thread().unwrap();
    assert!(!rack.reconfiguration_requested());
    let latency = rack.latency_samples();
    assert!(latency > 0);
    // Saved on, it is there from the first block.
    params[band_on] = 1.0;
    let rack = RackEffect::new(&state(params), 48_000.0, &[]);
    assert!(!rack.reconfiguration_requested());
    assert_eq!(rack.latency_samples(), latency);
}
