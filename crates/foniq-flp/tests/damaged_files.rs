#![allow(clippy::unwrap_used)] // integration test: a failed unwrap is the test failing
//! A damaged FL Studio project must come back as an error, never as a panic.

#[path = "../../foniq-project-file/tests/fuzz_support/mod.rs"]
mod fuzz_support;
use fuzz_support::{damage_bytes, guard, report, rng_for, seed_count, seed_range};

fn original() -> Vec<u8> {
    let mut data = Vec::new();
    data.extend([199, 12]);
    data.extend(b"20.8.4.2576\0");
    data.extend([156]);
    data.extend(128_000u32.to_le_bytes());
    data.extend([64, 7, 0, 2, 1]);
    data.extend([224, 0x80, 0x02]);
    data.extend([0u8; 256]);
    let mut out = b"FLhd".to_vec();
    out.extend(6u32.to_le_bytes());
    out.extend([0, 0, 4, 0, 96, 0]);
    out.extend(b"FLdt");
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    out
}

#[test]
fn damaged_flp_files_are_read_or_refused() {
    let original = original();
    assert!(foniq_flp::inspect(&original).is_ok());
    let seeds = seed_count() * 10;
    let failures: Vec<_> = seed_range(seeds)
        .filter_map(|seed| {
            let bytes = damage_bytes(&original, &mut rng_for(seed));
            guard(seed, "flp", || {
                if let Ok(imported) = foniq_flp::import(&bytes, "x", 48_000) {
                    assert!((20.0..=999.0).contains(&imported.project.bpm));
                }
            })
            .err()
        })
        .collect();
    report(failures, seeds);
}
