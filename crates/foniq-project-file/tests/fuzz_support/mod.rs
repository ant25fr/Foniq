//! What the fuzz tests of the file formats share: seeds, a generator and the
//! damage a disk, a sync client or a half-finished copy cause. Each format's
//! crate includes this file with `#[path]`.
#![allow(dead_code)] // each test file uses part of it

use std::panic::{catch_unwind, AssertUnwindSafe};

pub const SEEDS: u64 = 150;

pub fn seed_count() -> u64 {
    std::env::var("FONIQ_FUZZ_SEEDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(SEEDS)
}

/// The seeds to run: `FONIQ_FUZZ_FIRST` (default 1) and the `count` after it.
/// The nightly run moves it each day, so each night explores seeds not seen before.
pub fn seed_range(count: u64) -> std::ops::RangeInclusive<u64> {
    let first = std::env::var("FONIQ_FUZZ_FIRST")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1u64);
    first..=first.saturating_add(count.saturating_sub(1))
}

pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

pub fn rng_for(seed: u64) -> Rng {
    Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
}

/// Damage of the kinds a disk, a sync client or a half-finished copy cause.
pub fn damage_bytes(bytes: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut out = bytes.to_vec();
    match rng.below(5) {
        0 => out.truncate(rng.below(out.len() + 1)),
        1 => {
            for _ in 0..1 + rng.below(8) {
                let at = rng.below(out.len());
                out[at] ^= 1 << rng.below(8);
            }
        }
        2 => {
            let start = rng.below(out.len());
            let end = (start + 1 + rng.below(4096)).min(out.len());
            out[start..end].fill(0);
        }
        3 => out.extend((0..1 + rng.below(512)).map(|_| rng.below(256) as u8)),
        _ => {
            // The header is the part every reader trusts first.
            for _ in 0..1 + rng.below(4) {
                let at = rng.below(out.len().min(128));
                out[at] = rng.below(256) as u8;
            }
        }
    }
    out
}

pub fn guard(seed: u64, what: &str, body: impl FnOnce()) -> Result<(), String> {
    catch_unwind(AssertUnwindSafe(body)).map_err(|_| format!("{what}, seed {seed}: panic"))
}

pub fn report(failures: Vec<String>, total: u64) {
    assert!(
        failures.is_empty(),
        "{} of {total} damaged files panicked, first ones:\n{}",
        failures.len(),
        failures
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
