//! Every built-in instrument fed what a faulty controller, a corrupt project or
//! a careless caller could hand it: pitches and velocities past MIDI's range,
//! non-finite settings, bends and modulation, event offsets past the block,
//! hundreds of held notes, odd channel counts and block sizes. None may panic,
//! and the output must stay finite.

use std::panic::{catch_unwind, AssertUnwindSafe};

use foniq_core::midi::InstrumentKind;

use crate::create_instrument;

const KINDS: [InstrumentKind; 10] = [
    InstrumentKind::SubtractiveSynth,
    InstrumentKind::WavetableSynth,
    InstrumentKind::FmSynth,
    InstrumentKind::PluckedString,
    InstrumentKind::AnalogDrums,
    InstrumentKind::Mallets,
    InstrumentKind::HybridSynth,
    InstrumentKind::GranularSynth,
    InstrumentKind::Sampler,
    InstrumentKind::DrumRack,
];

fn for_each_instrument(check: impl Fn(InstrumentKind)) {
    let failures: Vec<String> = KINDS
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

fn render_finite(instrument: &mut dyn crate::Instrument, frames: usize, channels: usize) {
    let mut buffer = vec![0.0; frames * channels];
    instrument.render(&mut buffer, channels);
    assert!(
        buffer.iter().all(|s| s.is_finite()),
        "non-finite output ({frames} frames, {channels} channels)"
    );
}

#[test]
fn instruments_survive_every_pitch_and_velocity_byte() {
    for_each_instrument(|kind| {
        let mut instrument = create_instrument(kind, 44_100.0);
        for pitch in 0..=u8::MAX {
            instrument.note_on(pitch, 100);
            instrument.note_on(pitch, 0);
            instrument.note_on(pitch, u8::MAX);
        }
        render_finite(instrument.as_mut(), 256, 2);
        for pitch in 0..=u8::MAX {
            instrument.note_off(pitch);
            instrument.note_off(pitch);
        }
        render_finite(instrument.as_mut(), 256, 2);
        for pitch in 0..=u8::MAX {
            instrument.note_on_at(pitch, 127, u32::MAX);
            instrument.note_off_at(pitch, 1_000_000);
        }
        render_finite(instrument.as_mut(), 64, 2);
        render_finite(instrument.as_mut(), 0, 2);
    });
}

#[test]
fn instruments_survive_hostile_settings_bends_and_modulation() {
    for_each_instrument(|kind| {
        let rate = 48_000.0;
        let descriptors = create_instrument(kind, rate).param_descriptors();
        for (index, d) in descriptors.iter().enumerate() {
            for value in [
                d.min,
                d.max,
                d.min - 1.0e6,
                d.max + 1.0e6,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
                f32::MAX,
            ] {
                let mut instrument = create_instrument(kind, rate);
                instrument.set_param(index, value);
                assert!(
                    instrument.get_param(index).is_finite(),
                    "param {index} ({}) stores a non-finite value after {value}",
                    d.name
                );
                instrument.note_on(60, 127);
                instrument.note_on(36, 90);
                for _ in 0..3 {
                    render_finite(instrument.as_mut(), 512, 2);
                }
                instrument.note_off(60);
                render_finite(instrument.as_mut(), 512, 2);
            }
        }
        let mut instrument = create_instrument(kind, rate);
        for index in [descriptors.len(), descriptors.len() + 7, usize::MAX] {
            instrument.set_param(index, 1.0);
            let _ = instrument.get_param(index);
            instrument.set_drum_pad_param(index, index, f32::NAN);
        }
        instrument.note_on(60, 100);
        for bend in [f32::NAN, f32::INFINITY, -1.0e9, 1.0e9, 48.0, -48.0] {
            instrument.set_pitch_bend(bend);
            render_finite(instrument.as_mut(), 256, 2);
        }
        instrument.set_pitch_bend(0.0);
        for amount in [f32::NAN, f32::INFINITY, -5.0, 5.0] {
            instrument.set_modulation(amount);
            render_finite(instrument.as_mut(), 256, 2);
        }
    });
}

#[test]
fn instruments_survive_odd_channels_and_rates() {
    for_each_instrument(|kind| {
        for rate in [8_000.0, 22_050.0, 192_000.0, 384_000.0] {
            let mut instrument = create_instrument(kind, rate);
            instrument.note_on(69, 127);
            for channels in [1, 2, 3, 6, 16] {
                for frames in [0, 1, 7, 4_096] {
                    render_finite(instrument.as_mut(), frames, channels);
                }
            }
            // A ragged buffer and no channels at all.
            let mut buffer = vec![0.0; 5];
            instrument.render(&mut buffer, 2);
            instrument.render(&mut buffer, 0);
            instrument.reset();
        }
    });
}

#[test]
fn drum_rack_pads_out_of_range_are_refused() {
    let mut rack = create_instrument(InstrumentKind::DrumRack, 44_100.0);
    for pad in [16, 127, 128, 255, usize::MAX] {
        let _ = rack.clear_drum_pad(pad);
        rack.set_drum_pad_param(pad, 0, 0.5);
    }
    render_finite(rack.as_mut(), 64, 2);
}

#[test]
fn samplers_survive_degenerate_samples() {
    use std::sync::Arc;

    use foniq_core::audio_buffer::DecodedAudio;

    let samples = [
        DecodedAudio {
            channels: vec![],
            sample_rate: 44_100,
        },
        DecodedAudio {
            channels: vec![vec![]],
            sample_rate: 44_100,
        },
        DecodedAudio {
            channels: vec![vec![0.5]],
            sample_rate: 44_100,
        },
        DecodedAudio {
            channels: vec![vec![0.5; 100], vec![0.5; 3]],
            sample_rate: 44_100,
        },
        DecodedAudio {
            channels: vec![vec![f32::NAN; 64]; 2],
            sample_rate: 44_100,
        },
        DecodedAudio {
            channels: vec![vec![0.1; 64]; 12],
            sample_rate: 48_000,
        },
        DecodedAudio {
            channels: vec![vec![0.1; 64]],
            sample_rate: 0,
        },
        DecodedAudio {
            channels: vec![vec![0.1; 64]],
            sample_rate: u32::MAX,
        },
    ];
    for kind in [InstrumentKind::Sampler, InstrumentKind::DrumRack] {
        for (n, sample) in samples.iter().enumerate() {
            let result = catch_unwind(AssertUnwindSafe(|| {
                let mut instrument = create_instrument(kind, 44_100.0);
                let sample = Arc::new(sample.clone());
                let _ = instrument.load_sample(sample.clone(), "s".into());
                let _ = instrument.load_drum_pad_sample(0, sample.clone(), "s".into());
                let _ = instrument.load_drum_pad_sample(usize::MAX, sample, "s".into());
                for descriptor_index in 0..instrument.param_descriptors().len() {
                    let d = instrument.param_descriptors()[descriptor_index];
                    for value in [d.min, d.max] {
                        instrument.set_param(descriptor_index, value);
                        instrument.set_drum_pad_param(0, descriptor_index, value);
                        for pitch in [0, 36, 60, 127] {
                            instrument.note_on(pitch, 127);
                        }
                        let mut buffer = vec![0.0; 1_024];
                        instrument.render(&mut buffer, 2);
                        for pitch in [0, 36, 60, 127] {
                            instrument.note_off(pitch);
                        }
                    }
                }
                for pitch in [0, 36, 60, 127] {
                    instrument.note_on(pitch, 127);
                }
                for _ in 0..4 {
                    let mut buffer = vec![0.0; 1_024];
                    instrument.render(&mut buffer, 2);
                }
            }));
            if let Err(panic) = result {
                let message = panic
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                panic!("{kind:?} with sample #{n}: {message}");
            }
        }
    }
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
fn seeded_play_of_every_instrument_stays_finite() {
    use std::sync::Arc;

    use foniq_core::audio_buffer::DecodedAudio;

    for_each_instrument(|kind| {
        let sample = Arc::new(DecodedAudio {
            channels: vec![(0..4_800).map(|n| (n as f32 * 0.05).sin()).collect()],
            sample_rate: 48_000,
        });
        let mut instrument = create_instrument(kind, 44_100.0);
        let descriptors = instrument.param_descriptors();
        for seed in 1..=seeds() {
            let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
            // A fresh instrument now and then: state must not be needed.
            if rng.below(16) == 0 {
                instrument = create_instrument(kind, 44_100.0);
            }
            for _ in 0..12 {
                match rng.below(10) {
                    0..=2 => {
                        let index = rng.below(descriptors.len() as u64 + 2) as usize;
                        let (min, max) = descriptors
                            .get(index)
                            .map_or((0.0, 1.0), |d| (d.min, d.max));
                        instrument.set_param(index, rng.value(min, max));
                    }
                    3 | 4 => instrument.note_on(rng.below(128) as u8, rng.below(128) as u8),
                    5 => instrument.note_off(rng.below(128) as u8),
                    6 => instrument.set_pitch_bend(rng.value(-48.0, 48.0)),
                    7 => {
                        let pad = rng.below(20) as usize;
                        instrument.set_drum_pad_param(
                            pad,
                            rng.below(12) as usize,
                            rng.value(0.0, 1.0),
                        );
                        if rng.below(4) == 0 {
                            drop(instrument.load_sample(sample.clone(), "s".into()));
                            drop(instrument.load_drum_pad_sample(pad, sample.clone(), "s".into()));
                        }
                    }
                    8 if rng.below(6) == 0 => instrument.reset(),
                    _ => {
                        let frames = [1, 7, 64, 256][rng.below(4) as usize];
                        let channels = 1 + rng.below(3) as usize;
                        render_finite(instrument.as_mut(), frames, channels);
                        let _ = instrument.playheads();
                    }
                }
            }
            render_finite(instrument.as_mut(), 64, 2);
        }
    });
}
