//! No built-in effect touches the heap in anything the audio thread calls:
//! processing from the first block, edits, automation, the song clock and
//! resets, alone and inside a rack.

#[path = "support/counting_allocator.rs"]
mod counting_allocator;

use counting_allocator::heap_calls;
use foniq_core::audio_context::DeviceAudioContext;
use foniq_core::effect::EffectType;
use foniq_core::rack::{MacroMapping, RackChain, RackDevice, RackState};
use foniq_core::routing::ExternalInputBlock;
use foniq_dsp::effect::AudioEffect;
use foniq_dsp::factory::create_effect;
use foniq_dsp::rack::RackEffect;

/// Block sizes in frames, from one sample to the largest the engine renders.
const BLOCKS: [usize; 4] = [1, 64, 517, 4_096];

/// A signal loud enough to open gates and drive dynamics, with the odd
/// sample no device should choke on.
fn signal(samples: usize) -> Vec<f32> {
    (0..samples)
        .map(|index| match index % 997 {
            500 => f32::NAN,
            501 => f32::INFINITY,
            _ => (index as f32 * 0.073).sin() * 0.8,
        })
        .collect()
}

/// Runs everything the engine may ask of `effect` and returns what touched
/// the heap.
fn exercise(effect: &mut dyn AudioEffect, name: &str) -> Vec<String> {
    let mut failures = Vec::new();
    let source = signal(4_096 * 2);
    let mut buffer = source.clone();
    let inputs: Vec<_> = effect.external_inputs().to_vec();
    let key = signal(4_096 * 2);
    let mut check = |what: &str, calls: usize| {
        if calls > 0 {
            failures.push(format!("{name}: {what} made {calls} heap calls"));
        }
    };
    let descriptors = effect.param_descriptors();
    let mut clock = 0u64;
    let mut run = |effect: &mut dyn AudioEffect, connected: bool| {
        let mut calls = 0;
        for (turn, frames) in BLOCKS.into_iter().enumerate() {
            for channels in [2, 1] {
                let samples = frames * channels;
                buffer[..samples].copy_from_slice(&source[..samples]);
                let blocks: Vec<_> = inputs
                    .iter()
                    .map(|input| ExternalInputBlock {
                        id: input.id,
                        samples: &key[..samples],
                        channels,
                        connected,
                    })
                    .collect();
                calls += heap_calls(|| {
                    effect.set_audio_context(DeviceAudioContext {
                        musical_sample: clock,
                        continuous_sample: clock,
                        sample_rate: 48_000,
                        bpm: 90.0 + 37.0 * turn as f64,
                        playing: turn % 3 != 2,
                    });
                    effect.process_with_inputs(&mut buffer[..samples], channels, &blocks);
                    let _ = effect.take_dynamics_meter();
                    let _ = effect.take_processing_error();
                    let _ = effect.latency_samples();
                });
                clock += frames as u64;
            }
        }
        calls
    };

    check("the first blocks", run(effect, false));
    check("blocks with a sidechain", run(effect, true));
    for (index, descriptor) in descriptors.iter().enumerate() {
        let middle = (descriptor.min + descriptor.max) / 2.0;
        for value in [descriptor.max, descriptor.min, middle, descriptor.default] {
            let edited = heap_calls(|| {
                effect.set_param(index, value);
            });
            check(&format!("setting {} to {value}", descriptor.name), edited);
            check(
                &format!("blocks with {} at {value}", descriptor.name),
                run(effect, true),
            );
        }
        let automated = heap_calls(|| {
            effect.set_automated_param(index, descriptor.max);
            effect.set_automated_param(index, descriptor.default);
        });
        check(&format!("automating {}", descriptor.name), automated);
    }
    // Every parameter at an extreme at once.
    for extreme in [true, false] {
        for (index, descriptor) in descriptors.iter().enumerate() {
            let value = if extreme {
                descriptor.max
            } else {
                descriptor.min
            };
            let edited = heap_calls(|| {
                effect.set_param(index, value);
            });
            check("setting every parameter", edited);
        }
        check("blocks at the extremes", run(effect, true));
    }
    check("reset", heap_calls(|| effect.reset()));
    check("blocks after a reset", run(effect, false));
    check("stopping", heap_calls(|| effect.stop_processing()));
    failures
}

#[test]
fn the_counter_sees_an_allocation() {
    assert!(heap_calls(|| drop(std::hint::black_box(vec![0u8; 64]))) >= 2);
}

#[test]
fn no_effect_touches_the_heap_while_processing() {
    let mut failures = Vec::new();
    for &effect_type in EffectType::all() {
        for sample_rate in [44_100.0, 96_000.0] {
            let mut effect = create_effect(effect_type, sample_rate);
            let name = format!("{} at {sample_rate} Hz", effect_type.name());
            failures.extend(exercise(effect.as_mut(), &name));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn no_effect_touches_the_heap_inside_a_rack() {
    let mut failures = Vec::new();
    for &effect_type in EffectType::all() {
        // Racks and Grids never sit inside a rack.
        if matches!(effect_type, EffectType::Rack | EffectType::Grid) {
            continue;
        }
        let first = create_effect(effect_type, 48_000.0)
            .param_descriptors()
            .first();
        let device = RackDevice {
            effect_type,
            params: Vec::new(),
            bypass: false,
        };
        // Two chains, so that their sum and its alignment run too.
        let state = RackState {
            chains: vec![
                RackChain {
                    devices: vec![device],
                },
                RackChain::default(),
            ],
            // Every macro moves the device's first parameter, if it has one.
            mappings: first
                .into_iter()
                .flat_map(|descriptor| {
                    (0..8).map(move |macro_index| MacroMapping {
                        macro_index,
                        chain: 0,
                        device: 0,
                        param: 0,
                        min: descriptor.min,
                        max: descriptor.max,
                    })
                })
                .collect(),
        };
        let mut rack = RackEffect::new(&state, 48_000.0, &[]);
        let name = format!("{} in a rack", effect_type.name());
        failures.extend(exercise(&mut rack, &name));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
