//! Every built-in effect fed what a careless host, a corrupt project or a
//! broken plug-in upstream could hand it: extreme or non-finite settings,
//! odd channel counts and block sizes, non-finite and huge samples. None may
//! panic, and once the input is finite again the output must be finite.

use std::panic::{catch_unwind, AssertUnwindSafe};

use foniq_core::effect::EffectType;

use crate::factory::create_effect;

const RATES: [f32; 4] = [8_000.0, 44_100.0, 96_000.0, 384_000.0];
const CHANNELS: [usize; 6] = [1, 2, 3, 6, 8, 16];
const FRAMES: [usize; 5] = [0, 1, 7, 64, 2_048];

fn hostile_values(min: f32, max: f32, default: f32) -> [f32; 10] {
    [
        min,
        max,
        default,
        min - 1.0e6,
        max + 1.0e6,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        -0.0,
    ]
}

fn signal(frames: usize, channels: usize, rate: f32) -> Vec<f32> {
    (0..frames * channels)
        .map(|i| {
            let t = (i / channels) as f32 / rate;
            0.8 * (std::f32::consts::TAU * 220.0 * t).sin()
        })
        .collect()
}

/// Runs `check` for each effect type and collects every panic message, so
/// one run names all the effects that fail.
fn for_each_effect(check: impl Fn(EffectType)) {
    let failures: Vec<String> = EffectType::all()
        .iter()
        .filter_map(|&kind| {
            catch_unwind(AssertUnwindSafe(|| check(kind)))
                .err()
                .map(|panic| {
                    let message = panic
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_default();
                    format!("{kind:?}: {message}")
                })
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn effects_survive_every_channel_count_and_block_size() {
    for_each_effect(|kind| {
        for rate in RATES {
            let mut fx = create_effect(kind, rate);
            for channels in CHANNELS {
                for frames in FRAMES {
                    let mut buffer = signal(frames, channels, rate);
                    fx.process(&mut buffer, channels);
                    assert!(
                        buffer.iter().all(|s| s.is_finite()),
                        "non-finite output at {rate} Hz, {channels} ch, {frames} frames"
                    );
                }
            }
        }
    });
}

#[test]
fn effects_survive_hostile_settings() {
    for_each_effect(|kind| {
        let rate = 48_000.0;
        let descriptors = create_effect(kind, rate).param_descriptors();
        for (index, descriptor) in descriptors.iter().enumerate() {
            for value in hostile_values(descriptor.min, descriptor.max, descriptor.default) {
                let mut fx = create_effect(kind, rate);
                fx.set_param(index, value);
                fx.set_automated_param(index, value);
                let stored = fx.get_param(index);
                assert!(
                    stored.is_finite(),
                    "param {index} ({}) stores {stored} after {value}",
                    descriptor.name
                );
                for _ in 0..4 {
                    let mut buffer = signal(512, 2, rate);
                    fx.process(&mut buffer, 2);
                    assert!(
                        buffer.iter().all(|s| s.is_finite()),
                        "non-finite output with param {index} ({}) = {value}",
                        descriptor.name
                    );
                }
            }
        }
        // Indices past the end are refused, not indexed.
        let mut fx = create_effect(kind, rate);
        for index in [descriptors.len(), descriptors.len() + 1, usize::MAX] {
            fx.set_param(index, 1.0);
            fx.set_automated_param(index, 1.0);
            let _ = fx.get_param(index);
        }
    });
}

#[test]
fn effects_recover_from_non_finite_input() {
    for_each_effect(|kind| {
        let rate = 48_000.0;
        let mut fx = create_effect(kind, rate);
        for poison in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX, 1.0e30] {
            let mut buffer = signal(256, 2, rate);
            buffer[17] = poison;
            buffer[18] = poison;
            fx.process(&mut buffer, 2);
        }
        // A delay line or a reverb may hold the poison for its whole tail:
        // after a reset it must be gone.
        fx.reset();
        for _ in 0..8 {
            let mut buffer = signal(512, 2, rate);
            fx.process(&mut buffer, 2);
            assert!(
                buffer.iter().all(|s| s.is_finite()),
                "still non-finite after reset"
            );
        }
    });
}

#[test]
fn filters_recover_from_a_bad_sample_without_a_reset() {
    for kind in [
        EffectType::Eq,
        EffectType::Filter,
        EffectType::MultibandDynamics,
        EffectType::ParametricEq,
    ] {
        for poison in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut fx = create_effect(kind, 48_000.0);
            for (index, descriptor) in fx.param_descriptors().iter().enumerate() {
                if descriptor.name.contains("Enabled") || descriptor.name.ends_with(" On") {
                    fx.set_param(index, descriptor.max);
                }
            }
            let mut buffer = signal(256, 2, 48_000.0);
            buffer[16] = poison;
            buffer[17] = poison;
            fx.process(&mut buffer, 2);
            for _ in 0..4 {
                let mut buffer = signal(512, 2, 48_000.0);
                fx.process(&mut buffer, 2);
                assert!(buffer.iter().all(|s| s.is_finite()), "{kind:?} {poison}");
            }
        }
    }
}

#[test]
fn a_sample_near_the_largest_number_does_not_stay_in_a_loop() {
    for kind in [EffectType::Echo, EffectType::Exciter] {
        let mut fx = create_effect(kind, 8_000.0);
        for (index, descriptor) in fx.param_descriptors().iter().enumerate() {
            fx.set_param(index, descriptor.max);
        }
        let mut buffer = signal(256, 2, 8_000.0);
        buffer[16] = f32::MAX;
        buffer[17] = f32::MAX;
        fx.process(&mut buffer, 2);
        for _ in 0..80 {
            let mut buffer = signal(512, 2, 8_000.0);
            fx.process(&mut buffer, 2);
            assert!(buffer.iter().all(|s| s.is_finite()), "{kind:?}");
        }
    }
}

#[test]
fn effects_survive_a_ragged_buffer() {
    // A buffer whose length is not a multiple of the channel count must not
    // index past its end.
    for_each_effect(|kind| {
        let mut fx = create_effect(kind, 44_100.0);
        for (len, channels) in [(5, 2), (7, 3), (1, 2), (13, 8)] {
            let mut buffer = vec![0.25; len];
            fx.process(&mut buffer, channels);
        }
        let mut buffer = vec![0.25; 8];
        fx.process(&mut buffer, 0);
    });
}

#[test]
fn sidechain_inputs_of_any_shape_are_survived() {
    use foniq_core::routing::ExternalInputBlock;
    for_each_effect(|kind| {
        let mut fx = create_effect(kind, 44_100.0);
        let ids: Vec<_> = fx.external_inputs().iter().map(|d| d.id).collect();
        for id in ids {
            let short = [0.5; 3];
            let long = vec![f32::NAN; 4_000];
            let empty: Vec<f32> = Vec::new();
            for (samples, channels, connected) in [
                (&short[..], 2, true),
                (&long[..], 1, true),
                (&long[..], 8, true),
                (&empty[..], 2, true),
                (&short[..], 0, true),
                (&long[..], 2, false),
            ] {
                let input = ExternalInputBlock {
                    id,
                    channels,
                    samples,
                    connected,
                };
                let mut buffer = signal(256, 2, 44_100.0);
                fx.process_with_inputs(&mut buffer, 2, &[input, input]);
            }
            fx.reset();
            let mut buffer = signal(256, 2, 44_100.0);
            fx.process_with_inputs(&mut buffer, 2, &[]);
            assert!(buffer.iter().all(|s| s.is_finite()));
        }
    });
}

/// Small deterministic generator: a seed replays exactly.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n.max(1)
    }

    /// A value in, at the edges of or far outside `min..max`.
    fn value(&mut self, min: f32, max: f32) -> f32 {
        match self.below(10) {
            0 => min,
            1 => max,
            2 => min - 1.0e6,
            3 => max + 1.0e6,
            4 => f32::NAN,
            5 => f32::INFINITY,
            _ => min + (max - min) * (self.below(1_001) as f32 / 1_000.0),
        }
    }
}

/// `FONIQ_FUZZ_SEEDS=20000` runs a longer pass.
fn seeds() -> u64 {
    std::env::var("FONIQ_FUZZ_SEEDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .map_or(100, |count: u64| count / 10)
}

#[test]
fn seeded_settings_of_every_effect_stay_finite() {
    for_each_effect(|kind| {
        let rate = 44_100.0;
        let mut fx = create_effect(kind, rate);
        let descriptors = fx.param_descriptors();
        for seed in 1..=seeds() {
            let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
            if rng.below(16) == 0 {
                fx = create_effect(kind, rate);
            }
            for _ in 0..8 {
                let index = rng.below(descriptors.len() as u64 + 1) as usize;
                let (min, max) = descriptors
                    .get(index)
                    .map_or((0.0, 1.0), |d| (d.min, d.max));
                let value = rng.value(min, max);
                match rng.below(5) {
                    0 | 1 => {
                        fx.set_param(index, value);
                    }
                    2 => {
                        fx.set_automated_param(index, value);
                    }
                    3 if rng.below(8) == 0 => fx.reset(),
                    _ => {
                        let frames = [1, 7, 64, 256][rng.below(4) as usize];
                        let channels = 1 + rng.below(2) as usize;
                        let mut buffer = signal(frames, channels, rate);
                        fx.process(&mut buffer, channels);
                        assert!(
                            buffer.iter().all(|s| s.is_finite()),
                            "non-finite output, seed {seed}"
                        );
                    }
                }
            }
        }
    });
}
