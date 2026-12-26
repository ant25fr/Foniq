//! Random runs of everything a sampler takes: odd files and zones, any value
//! on any control, notes, bends and the wheel, loads under held notes, and
//! blocks of any size and channel count. It must never panic, its output must
//! stay finite and bounded, and every control must stay in its range. The
//! runs are seeded, so a failure repeats.
//!
//! `FONIQ_FUZZ_SEEDS=20000 cargo test -p foniq-instruments sampler` runs a
//! longer pass, and `FONIQ_FUZZ_FIRST=<seed>` starts from a seed.

use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;

use super::*;

const SEEDS: u64 = 300;
const STEPS: usize = 250;
/// Samples are within full scale here: eight voices and a zone table through
/// a resonant filter stay well under this unless the filter runs away.
const LOUDEST: f32 = 10_000.0;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    fn byte(&mut self) -> u8 {
        self.next() as u8
    }

    /// From -1 to 1.
    fn signed(&mut self) -> f32 {
        (self.next() % 20_001) as f32 / 10_000.0 - 1.0
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }

    /// A value for the control at `index`: in range, at an end, or hostile.
    fn value(&mut self, index: usize) -> f32 {
        let (min, max) = SAMPLER_PARAMS
            .get(index)
            .map_or((0.0, 1.0), |d| (d.min, d.max));
        match self.below(8) {
            0 => min,
            1 => max,
            2 => self.pick(&[f32::NAN, f32::INFINITY, f32::NEG_INFINITY]),
            3 => self.pick(&[-1e30, 1e30, -0.0, f32::MIN_POSITIVE]),
            _ => min + (max - min) * (self.signed() * 0.5 + 0.5),
        }
    }

    /// A file: often short, sometimes empty, mono to surround, with channels
    /// that need not be as long as the first.
    fn audio(&mut self) -> Arc<DecodedAudio> {
        let frames = match self.below(5) {
            0 => self.below(4),
            _ => self.below(3_000),
        };
        let count = self.pick(&[0, 1, 2, 2, 2, 6]);
        let channels = (0..count)
            .map(|channel| {
                let length = if channel > 0 && self.below(10) == 0 {
                    self.below(frames + 1)
                } else {
                    frames
                };
                (0..length).map(|_| self.signed()).collect()
            })
            .collect();
        Arc::new(DecodedAudio {
            channels,
            sample_rate: self.pick(&[0, 1, 8_000, 44_100, 48_000, 192_000, u32::MAX]),
        })
    }

    fn zone(&mut self) -> SampleZoneSpec {
        SampleZoneSpec {
            root: self.byte(),
            key_low: self.byte(),
            key_high: self.byte(),
            velocity_low: self.byte(),
            velocity_high: self.byte(),
        }
    }
}

fn step(sampler: &mut Sampler, rng: &mut Rng) {
    match rng.below(24) {
        0..=3 => sampler.note_on(rng.byte(), rng.byte()),
        // In MIDI range, where notes reach the zones and take voices over.
        4 => sampler.note_on(48 + rng.below(24) as u8, 1 + rng.below(127) as u8),
        5 => sampler.note_off(rng.byte()),
        6 => sampler.strike(rng.byte()),
        7 => sampler.choke(),
        8..=11 => {
            let index = rng.below(param::COUNT + 2);
            let value = rng.value(index);
            sampler.set_param(index, value);
        }
        12 => sampler.set_pitch_bend(rng.value(param::TUNE)),
        13 => sampler.set_modulation(rng.value(param::VOLUME)),
        14 => match rng.below(4) {
            0 => drop(sampler.unload()),
            1 => sampler.reset(),
            _ => drop(sampler.load_sample(rng.audio(), "fuzz".into())),
        },
        15 => {
            let (audio, spec) = (rng.audio(), rng.zone());
            drop(sampler.add_sample_zone(audio, "zone".into(), spec));
        }
        16 => drop(sampler.remove_sample_zone(rng.below(MAX_ZONES + 2))),
        // A map of the loaded sample, or of another that must be left out.
        17 => {
            let audio = match &sampler.sample {
                Some(sample) if rng.below(4) > 0 => Arc::clone(sample),
                _ => rng.audio(),
            };
            sampler.set_sample_slices(&SliceMap::analyse(&audio));
        }
        18 => {
            let mode = rng.below(3) as f32;
            sampler.set_param(param::SLICE_MODE, mode);
        }
        19 => {
            let (index, spec) = (rng.below(MAX_ZONES + 2), rng.zone());
            sampler.set_sample_zone_spec(index, spec);
        }
        20 => {
            let points: Vec<f32> = (0..rng.below(80))
                .map(|_| rng.below(1_200) as f32 / 1_000.0 - 0.1)
                .collect();
            let cuts = (rng.below(4) != 0).then(|| ManualCuts::new(&points));
            sampler.set_sample_cuts(cuts.as_ref());
        }
        _ => render_and_check(sampler, rng),
    }
}

fn render_and_check(sampler: &mut Sampler, rng: &mut Rng) {
    let channels = rng.pick(&[0, 1, 2, 2, 2, 6]);
    let length = rng.below(600);
    let mut buffer = vec![0.0; length];
    sampler.render(&mut buffer, channels);
    for sample in buffer {
        assert!(
            sample.is_finite() && sample.abs() < LOUDEST,
            "{sample} ({length} samples, {channels} channels)"
        );
    }
}

/// Plays one seeded run and says whether it was ever heard.
fn run(seed: u64) -> bool {
    let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let rate = rng.pick(&[8_000.0, 44_100.0, 48_000.0, 192_000.0, 0.0, f32::NAN]);
    let mut sampler = Sampler::new(rate);
    drop(sampler.load_sample(rng.audio(), "first".into()));
    let mut heard = false;
    for _ in 0..STEPS {
        step(&mut sampler, &mut rng);
        heard |= sampler.sounding();
        for (index, descriptor) in SAMPLER_PARAMS.iter().enumerate() {
            let value = sampler.get_param(index);
            assert!(
                (descriptor.min..=descriptor.max).contains(&value),
                "{} at {value}",
                descriptor.name
            );
        }
        assert!(sampler.sample_zones().len() <= MAX_ZONES);
    }
    heard
}

fn from_env(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

#[test]
fn random_runs_never_panic_and_stay_finite() {
    let first = from_env("FONIQ_FUZZ_FIRST", 0);
    let seeds = from_env("FONIQ_FUZZ_SEEDS", SEEDS);
    let mut heard = 0;
    for seed in first..first.saturating_add(seeds) {
        let outcome = std::panic::catch_unwind(|| run(seed));
        assert!(outcome.is_ok(), "seed {seed} failed (see above)");
        heard += u64::from(outcome.unwrap_or(false));
    }
    // A fuzz that never makes a voice would pass for the wrong reason.
    assert!(heard * 2 >= seeds, "{heard} of {seeds} runs took a voice");
}
