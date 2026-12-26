use super::*;

const SR: f32 = 48_000.0;

fn synth(settings: &[(usize, f32)]) -> GranularSynth {
    let mut synth = GranularSynth::new(SR);
    for &(index, value) in settings {
        assert!(synth.set_param(index, value), "{index} {value}");
    }
    synth
}

fn render(synth: &mut GranularSynth, frames: usize) -> Vec<f32> {
    let mut buffer = vec![0.0; frames];
    synth.render(&mut buffer, 1);
    buffer
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0f32, |m, s| m.max(s.abs()))
}

/// The strongest frequency between `low` and `high` Hz, by single-bin DFTs.
fn loudest(samples: &[f32], low: f32, high: f32) -> f32 {
    let mut best = (0.0, 0.0);
    let mut hz = low;
    while hz < high {
        let w = std::f32::consts::TAU * hz / SR;
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (i, s) in samples.iter().enumerate() {
            re += s * (w * i as f32).cos();
            im += s * (w * i as f32).sin();
        }
        let level = re * re + im * im;
        if level > best.1 {
            best = (hz, level);
        }
        hz += 1.0;
    }
    best.0
}

#[test]
fn every_source_through_every_filter_sounds_bounded_and_ends() {
    for source in 0..source::COUNT {
        for filter in 0..filter_type::NAMES.len() {
            for (size, density, spray) in
                [(5.0, 200.0, 1.0), (120.0, 40.0, 0.2), (500.0, 200.0, 0.0)]
            {
                let mut synth = synth(&[
                    (param::SOURCE, source as f32),
                    (param::FILTER_TYPE, filter as f32),
                    (param::SIZE, size),
                    (param::DENSITY, density),
                    (param::SPRAY, spray),
                    (param::RESONANCE, 0.8),
                    (param::ATTACK, 0.002),
                    (param::RELEASE, 0.05),
                ]);
                for pitch in [24, 48, 60, 67, 127] {
                    synth.note_on(pitch, 127);
                }
                let held = render(&mut synth, 9_600);
                let label = format!("source {source} filter {filter} size {size}");
                assert!(held.iter().all(|s| s.is_finite()), "{label}");
                let loud = peak(&held);
                assert!(loud > 1e-3 && loud < 4.0, "{label}: {loud}");
                for pitch in [24, 48, 60, 67, 127] {
                    synth.note_off(pitch);
                }
                let tail = render(&mut synth, 48_000);
                assert!(tail.iter().all(|s| s.is_finite()), "{label}");
                assert!(
                    !synth.voices.iter().any(Voice::active),
                    "{label} still sounding"
                );
            }
        }
    }
}

#[test]
fn the_organ_plays_the_note_asked_for() {
    let mut plain = synth(&[
        (param::SOURCE, source::ORGAN as f32),
        (param::FILTER_TYPE, filter_type::OFF as f32),
        (param::JITTER, 0.0),
        (param::SPRAY, 0.0),
        (param::SIZE, 200.0),
        (param::ATTACK, 0.001),
    ]);
    plain.note_on(57, 100);
    let sound = render(&mut plain, 36_000);
    let found = loudest(&sound[9_600..], 150.0, 300.0);
    assert!((found - 220.0).abs() < 4.0, "{found}");

    let mut up = synth(&[
        (param::SOURCE, source::ORGAN as f32),
        (param::FILTER_TYPE, filter_type::OFF as f32),
        (param::JITTER, 0.0),
        (param::SPRAY, 0.0),
        (param::SIZE, 200.0),
        (param::ATTACK, 0.001),
        (param::OCTAVE, 1.0),
    ]);
    up.note_on(57, 100);
    let sound = render(&mut up, 36_000);
    let found = loudest(&sound[9_600..], 300.0, 600.0);
    assert!((found - 440.0).abs() < 6.0, "{found}");
}

#[test]
fn a_render_repeats_exactly_and_sounds_the_same_in_any_cut() {
    let settings = [
        (param::SPRAY, 0.6),
        (param::JITTER, 120.0),
        (param::REVERSE, 0.4),
        (param::SCAN, 0.5),
        (param::FILTER_ENV, 2.0),
    ];
    let play = |cut: usize| {
        let mut synth = synth(&settings);
        let mut out = vec![0.0; 2 * 6_000];
        let mut frame = 0;
        while frame < 6_000 {
            if frame == 0 {
                synth.note_on(60, 100);
            }
            if frame == 2_000 {
                synth.note_on(64, 90);
            }
            if frame == 4_000 {
                synth.note_off(60);
            }
            let end = (frame + cut).min(6_000).min(match frame {
                0..=1_999 => 2_000,
                2_000..=3_999 => 4_000,
                _ => 6_000,
            });
            synth.render(&mut out[2 * frame..2 * end], 2);
            frame = end;
        }
        out
    };
    let whole = play(6_000);
    assert!(peak(&whole) > 1e-3);
    assert_eq!(whole, play(6_000));
    for cut in [1, 7, 64, 333] {
        for (a, b) in whole.iter().zip(play(cut)) {
            assert!((a - b).abs() < 1e-5, "cut {cut}: {a} != {b}");
        }
    }
}

/// How much of a sound's energy is in its quick changes, a measure of how
/// bright it is.
fn brightness(samples: &[f32]) -> f32 {
    let quick: f32 = samples.windows(2).map(|p| (p[1] - p[0]).powi(2)).sum();
    let all: f32 = samples.iter().map(|s| s * s).sum();
    quick / all.max(1e-12)
}

#[test]
fn position_chooses_which_part_of_the_source_is_heard() {
    let bright = |position: f32| {
        let mut synth = synth(&[
            (param::SOURCE, source::STRINGS as f32),
            (param::POSITION, position),
            (param::SPRAY, 0.0),
            (param::FILTER_TYPE, filter_type::OFF as f32),
            (param::SIZE, 60.0),
            (param::ATTACK, 0.001),
        ]);
        synth.note_on(45, 100);
        let sound = render(&mut synth, 24_000);
        brightness(&sound[4_800..])
    };
    // The strings are at their brightest around two fifths of the loop and
    // at their dullest around three quarters.
    let open = bright(0.4);
    let closed = bright(0.75);
    assert!(open > closed * 1.5, "{open} vs {closed}");
}

#[test]
fn scan_carries_the_position_on_as_a_note_is_held() {
    let heard = |scan: f32| {
        let mut synth = synth(&[
            (param::SOURCE, source::STRINGS as f32),
            (param::POSITION, 0.4),
            (param::SCAN, scan),
            (param::SPRAY, 0.0),
            (param::FILTER_TYPE, filter_type::OFF as f32),
            (param::SIZE, 60.0),
            (param::ATTACK, 0.001),
        ]);
        synth.note_on(45, 100);
        render(&mut synth, 36_000)
    };
    // Scanning on from the bright part towards the dull one makes the end of
    // the note darker than holding still.
    let still = heard(0.0);
    let moving = heard(1.0);
    assert_ne!(still, moving);
    assert!(
        brightness(&moving[30_000..]) < brightness(&still[30_000..]) * 0.7,
        "{} vs {}",
        brightness(&moving[30_000..]),
        brightness(&still[30_000..])
    );
}

#[test]
fn reverse_and_jitter_change_the_sound() {
    let base = |settings: &[(usize, f32)]| {
        let mut synth = synth(settings);
        synth.note_on(57, 100);
        render(&mut synth, 9_600)
    };
    let plain = base(&[(param::SOURCE, source::CHOIR as f32)]);
    assert_ne!(
        plain,
        base(&[(param::SOURCE, source::CHOIR as f32), (param::REVERSE, 1.0)])
    );
    assert_ne!(
        plain,
        base(&[
            (param::SOURCE, source::CHOIR as f32),
            (param::JITTER, 400.0)
        ])
    );
}

#[test]
fn the_window_peaks_at_its_skew_and_a_flat_one_holds_the_top() {
    for skew in [0.1, 0.5, 0.9] {
        assert_eq!(window(skew, 0.0, 0.0), 0.0);
        assert_eq!(window(skew, 0.0, 1.0), 0.0);
        assert!((window(skew, 0.0, skew) - 1.0).abs() < 1e-5);
        for step in 0..=100 {
            let x = step as f32 / 100.0;
            let w = window(skew, 0.0, x);
            assert!((0.0..=1.0 + 1e-6).contains(&w), "{skew} {x} {w}");
        }
    }
    // With a flat top, full level reaches well before the peak.
    assert!(window(0.5, 1.0, 0.2) > 0.99);
    assert!(window(0.5, 0.0, 0.2) < 0.7);
    // And the window still closes at both ends.
    assert!(window(0.5, 1.0, 0.0) == 0.0 && window(0.5, 1.0, 1.0) == 0.0);
}

#[test]
fn the_drawn_filter_matches_its_mode() {
    let params = |mode: usize| {
        let mut params: Vec<f32> = GRANULAR_PARAMS.iter().map(|d| d.default).collect();
        params[param::FILTER_TYPE] = mode as f32;
        params[param::CUTOFF] = 1_000.0;
        params[param::RESONANCE] = 0.0;
        params
    };
    let low = params(filter_type::LOW);
    assert!(filter_response(&low, 50.0, SR).abs() < 0.2);
    assert!(filter_response(&low, 10_000.0, SR) < -30.0);
    let high = params(filter_type::HIGH);
    assert!(filter_response(&high, 50.0, SR) < -30.0);
    assert!(filter_response(&high, 10_000.0, SR).abs() < 0.5);
    let band = params(filter_type::BAND);
    assert!(filter_response(&band, 1_000.0, SR) > -1.0);
    assert!(filter_response(&band, 50.0, SR) < -20.0);
    let off = params(filter_type::OFF);
    assert_eq!(filter_response(&off, 1_000.0, SR), 0.0);
}

#[test]
fn settings_out_of_range_or_not_numbers_are_refused_or_held() {
    let mut synth = GranularSynth::new(SR);
    assert!(!synth.set_param(param::COUNT, 0.5));
    assert!(!synth.set_param(param::SIZE, f32::NAN));
    assert!(synth.set_param(param::SIZE, f32::MAX));
    assert_eq!(synth.get_param(param::SIZE), 500.0);
    assert!(synth.set_param(param::SOURCE, 9.4));
    assert_eq!(synth.get_param(param::SOURCE), (source::COUNT - 1) as f32);
    assert!(synth.set_param(param::VOICES, 0.2));
    assert_eq!(synth.get_param(param::VOICES), 1.0);
    synth.note_on(60, 100);
    assert!(render(&mut synth, 4_800).iter().all(|s| s.is_finite()));
}

#[test]
fn the_voices_setting_caps_how_many_notes_sound() {
    let mut synth = synth(&[(param::VOICES, 2.0), (param::RELEASE, 5.0)]);
    for pitch in [60, 64, 67, 71] {
        synth.note_on(pitch, 100);
    }
    assert_eq!(synth.voices.iter().filter(|v| v.active()).count(), 2);
}

#[test]
fn a_chord_at_the_default_stays_clear_of_clipping() {
    let mut synth = GranularSynth::new(SR);
    for pitch in [48, 55, 60, 64, 67, 72] {
        synth.note_on(pitch, 110);
    }
    let sound = render(&mut synth, 48_000);
    let loud = peak(&sound[24_000..]);
    assert!(loud > 0.02 && loud < 1.0, "{loud}");
}

#[test]
fn modulation_and_the_wheel_move_the_pitch() {
    let mut bent = synth(&[
        (param::SOURCE, source::ORGAN as f32),
        (param::FILTER_TYPE, filter_type::OFF as f32),
        (param::JITTER, 0.0),
        (param::SPRAY, 0.0),
        (param::SIZE, 200.0),
        (param::ATTACK, 0.001),
    ]);
    crate::Instrument::set_pitch_bend(&mut bent, 2.0);
    bent.note_on(57, 100);
    let sound = render(&mut bent, 36_000);
    let found = loudest(&sound[9_600..], 200.0, 300.0);
    // Two semitones above 220 Hz.
    assert!((found - 246.9).abs() < 5.0, "{found}");
}

#[test]
fn a_held_note_shows_its_grains_and_silence_shows_none() {
    use crate::Instrument;
    let mut synth = GranularSynth::new(48_000.0);
    let heads = |synth: &GranularSynth| synth.playheads().unwrap().get().to_vec();
    assert!(heads(&synth).is_empty());
    for pitch in [48, 60, 67] {
        synth.note_on(pitch, 100);
    }
    let mut buffer = vec![0.0; 19_200];
    synth.render(&mut buffer, 2);
    let first = heads(&synth);
    assert!(!first.is_empty() && first.len() <= crate::sampler_slices::MAX_PLAYHEADS);
    assert!(first
        .iter()
        .all(|&(at, level)| (0.0..=1.0).contains(&at) && (0.0..=1.0).contains(&level)));
    assert!(first.iter().any(|&(_, level)| level > 0.0));
    let mut buffer = vec![0.0; 960];
    synth.render(&mut buffer, 2);
    assert_ne!(first, heads(&synth), "the grains move");
    synth.reset();
    assert!(heads(&synth).is_empty());
}
