use super::*;

/// Silence with a decaying click of each given level at each given frame.
fn clicks(at: &[(usize, f32)], frames: usize) -> DecodedAudio {
    let mut data = vec![0.0; frames];
    for &(start, level) in at {
        for i in 0..2_000.min(frames.saturating_sub(start)) {
            let t = i as f32;
            data[start + i] = level * (-t / 300.0).exp() * (t * 0.7).cos();
        }
    }
    DecodedAudio {
        channels: vec![data],
        sample_rate: 48_000,
    }
}

#[test]
fn the_attacks_of_a_sample_are_found_and_sensitivity_picks_among_them() {
    let audio = clicks(&[(4_800, 1.0), (24_000, 0.2), (48_000, 0.9)], 72_000);
    let map = SliceMap::analyse(&audio);
    assert_eq!(map.frames(), 72_000);
    let all = Cuts::at_attacks(0.0, 72_000.0, &map, 1.0);
    let loud = Cuts::at_attacks(0.0, 72_000.0, &map, 0.4);
    assert_eq!(all.len(), 4, "the start and three attacks");
    assert_eq!(loud.len(), 3, "the quiet one is passed over");
    let (second, _) = all.get(1).unwrap();
    assert!((second - 4_800.0).abs() < 480.0, "{second}");
}

#[test]
fn equal_parts_cover_the_region_without_gaps() {
    let cuts = Cuts::equal(100.0, 900.0, 8);
    assert_eq!(cuts.len(), 8);
    assert_eq!(cuts.get(0), Some((100.0, 200.0)));
    assert_eq!(cuts.get(7), Some((800.0, 900.0)));
    assert_eq!(cuts.get(8), None);
    assert!(Cuts::equal(5.0, 5.0, 8).is_empty());
    assert_eq!(Cuts::equal(0.0, 10.0, 0).len(), 1);
    assert_eq!(Cuts::equal(0.0, 1e6, 1_000).len(), MAX_SLICES);
}

#[test]
fn only_the_strongest_attacks_are_kept_and_in_order() {
    let attacks = (0..200).map(|n| (n * 10, (n % 256) as u8)).collect();
    let map = SliceMap::from_attacks(2_000, attacks);
    let cuts = Cuts::at_attacks(0.0, 2_000.0, &map, 1.0);
    assert_eq!(cuts.len(), MAX_SLICES);
    for n in 0..cuts.len() {
        let (from, to) = cuts.get(n).unwrap();
        assert!(from < to);
    }
    let (second, _) = cuts.get(1).unwrap();
    assert!(second >= 1_360.0, "the weak early ones are gone: {second}");
}

#[test]
fn a_sample_too_short_or_silent_has_no_attack() {
    for audio in [clicks(&[], 0), clicks(&[], 10), clicks(&[], 48_000)] {
        let map = SliceMap::analyse(&audio);
        let cuts = Cuts::at_attacks(0.0, audio.num_frames() as f64, &map, 1.0);
        assert!(cuts.len() <= 1);
    }
}

#[test]
fn cuts_placed_by_hand_are_sorted_and_kept_inside() {
    let placed = ManualCuts::new(&[0.75, f32::NAN, -0.5, 0.25, 1.0, 0.25, 2.0]);
    assert_eq!(placed.points(), [0.25, 0.25, 0.75]);
    assert_eq!(ManualCuts::new(&[0.5; 200]).points().len(), MAX_SLICES - 1);

    let cuts = Cuts::manual(0.0, 1_000.0, 1_000.0, &placed);
    assert_eq!(cuts.len(), 3);
    assert_eq!(cuts.get(1), Some((250.0, 750.0)));
    // Outside a trimmed sample, a cut waits.
    assert_eq!(Cuts::manual(500.0, 1_000.0, 1_000.0, &placed).len(), 2);
}
