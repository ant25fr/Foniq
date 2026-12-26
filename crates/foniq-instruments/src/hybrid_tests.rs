use super::*;

const SR: f32 = 48_000.0;

fn synth(settings: &[(usize, f32)]) -> HybridSynth {
    let mut synth = HybridSynth::new(SR);
    for &(index, value) in settings {
        assert!(synth.set_param(index, value), "{index} {value}");
    }
    synth
}

fn render(synth: &mut HybridSynth, frames: usize) -> Vec<f32> {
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
fn every_oscillator_through_every_filter_sounds_bounded_and_ends() {
    for oscillator in 0..oscillator::NAMES.len() {
        for filter in 0..filter::NAMES.len() {
            for (shape, timbre, resonance, character) in [
                (0.0, 0.0, 0.0, 0.0),
                (0.5, 0.5, 0.5, 0.5),
                (1.0, 1.0, 1.0, 1.0),
            ] {
                let mut synth = synth(&[
                    (param::OSCILLATOR, oscillator as f32),
                    (param::FILTER, filter as f32),
                    (param::SHAPE, shape),
                    (param::TIMBRE, timbre),
                    (param::RESONANCE, resonance),
                    (param::CHARACTER, character),
                    (param::SUB, 0.5),
                    (param::NOISE, 0.2),
                    (param::RELEASE, 0.05),
                ]);
                for pitch in [24, 48, 60, 67, 127] {
                    synth.note_on(pitch, 127);
                }
                let held = render(&mut synth, 9_600);
                let label = format!("osc {oscillator} filter {filter} at {shape}");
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
fn a_classic_saw_without_filter_plays_its_note_and_octave() {
    let mut plain = synth(&[(param::FILTER, filter::OFF as f32)]);
    plain.note_on(57, 100);
    let sound = render(&mut plain, 24_000);
    let found = loudest(&sound[4_800..], 150.0, 300.0);
    assert!((found - 220.0).abs() < 2.0, "{found}");

    let mut up = synth(&[(param::FILTER, filter::OFF as f32), (param::OCTAVE, 1.0)]);
    up.note_on(57, 100);
    let sound = render(&mut up, 24_000);
    let found = loudest(&sound[4_800..], 300.0, 600.0);
    assert!((found - 440.0).abs() < 2.0, "{found}");
}

#[test]
fn rendering_in_any_cut_sounds_the_same() {
    for oscillator in 0..oscillator::NAMES.len() {
        for filter in 0..filter::NAMES.len() {
            let settings = [
                (param::OSCILLATOR, oscillator as f32),
                (param::FILTER, filter as f32),
                (param::GLIDE, 0.05),
                (param::NOISE, 0.1),
            ];
            let play = |cut: usize| {
                let mut synth = synth(&settings);
                let mut out = vec![0.0; 2 * 4_000];
                let mut frame = 0;
                while frame < 4_000 {
                    if frame == 0 {
                        synth.note_on(60, 100);
                    }
                    if frame == 1_000 {
                        synth.note_on(64, 90);
                    }
                    if frame == 2_500 {
                        synth.note_off(60);
                    }
                    let next = [1_000, 2_500, 4_000]
                        .into_iter()
                        .find(|&at| at > frame)
                        .unwrap()
                        .min(frame + cut);
                    synth.render(&mut out[frame * 2..next * 2], 2);
                    frame = next;
                }
                out
            };
            assert_eq!(play(1), play(4_000), "osc {oscillator} filter {filter}");
            assert_eq!(play(37), play(4_000), "osc {oscillator} filter {filter}");
        }
    }
}

#[test]
fn legato_moves_the_pitch_without_starting_again_and_falls_back_to_a_held_key() {
    let mut legato = synth(&[
        (param::VOICE_MODE, voice_mode::LEGATO as f32),
        (param::ATTACK, 0.5),
    ]);
    legato.note_on(60, 100);
    render(&mut legato, 4_800);
    let level = legato.voices[0].amp_level();
    legato.note_on(67, 100);
    render(&mut legato, 1);
    assert_eq!(legato.voices[0].pitch, 67);
    // Still climbing from where it was: no restart.
    assert!(legato.voices[0].amp_level() > level);
    legato.note_off(67);
    assert_eq!(legato.voices[0].pitch, 60);
    assert!(!legato.voices[0].released());
    legato.note_off(60);
    assert!(legato.voices[0].released());
    // Only one voice ever sounded.
    assert!(!legato.voices[1..].iter().any(Voice::active));

    // Mono starts the envelope again from where it is.
    let mut mono = synth(&[(param::VOICE_MODE, voice_mode::MONO as f32)]);
    mono.note_on(60, 100);
    mono.note_on(64, 100);
    assert_eq!(mono.voices[0].pitch, 64);
    assert!(!mono.voices[1..].iter().any(Voice::active));
}

#[test]
fn glide_slides_between_notes_and_none_jumps() {
    let mut gliding = synth(&[
        (param::VOICE_MODE, voice_mode::MONO as f32),
        (param::GLIDE, 0.2),
    ]);
    gliding.note_on(48, 100);
    render(&mut gliding, 480);
    gliding.note_on(60, 100);
    render(&mut gliding, 480);
    let between = gliding.voices[0].sounding();
    assert!(between > 48.5 && between < 59.5, "{between}");
    render(&mut gliding, 48_000);
    assert_eq!(gliding.voices[0].sounding(), 60.0);

    let mut jumping = synth(&[(param::VOICE_MODE, voice_mode::MONO as f32)]);
    jumping.note_on(48, 100);
    render(&mut jumping, 480);
    jumping.note_on(60, 100);
    render(&mut jumping, 1);
    assert_eq!(jumping.voices[0].sounding(), 60.0);
}

#[test]
fn an_ad_envelope_ends_while_the_key_is_held_and_ar_holds_full() {
    let mut ad = synth(&[
        (param::ENV_MODE, envelope_mode::AD as f32),
        (param::DECAY, 0.1),
    ]);
    ad.note_on(60, 100);
    render(&mut ad, 48_000);
    assert!(!ad.voices.iter().any(Voice::active));

    let mut ar = synth(&[
        (param::ENV_MODE, envelope_mode::AR as f32),
        (param::SUSTAIN, 0.0),
        (param::DECAY, 0.01),
    ]);
    ar.note_on(60, 100);
    render(&mut ar, 24_000);
    assert_eq!(ar.voices[0].amp_level(), 1.0);
}

#[test]
fn a_silent_synth_writes_nothing_and_params_reject_garbage() {
    let mut synth = HybridSynth::new(SR);
    let mut buffer = vec![0.25; 512];
    synth.render(&mut buffer, 2);
    assert!(buffer.iter().all(|&s| s == 0.25));
    assert!(!synth.set_param(param::CUTOFF, f32::NAN));
    assert!(!synth.set_param(param::COUNT, 1.0));
    assert!(synth.set_param(param::OSCILLATOR, 2.6));
    assert_eq!(synth.get_param(param::OSCILLATOR), 3.0);
    assert!(synth.set_param(param::CUTOFF, 1e9));
    assert_eq!(synth.get_param(param::CUTOFF), 20_000.0);
    // A broken sample rate falls back to a usable one.
    let mut odd = HybridSynth::new(f32::NAN);
    odd.note_on(60, 100);
    assert!(render(&mut odd, 480).iter().all(|s| s.is_finite()));
}

#[test]
fn the_low_pass_response_passes_lows_and_cuts_highs() {
    let mut params: Vec<f32> = HYBRID_PARAMS.iter().map(|d| d.default).collect();
    params[param::CUTOFF] = 1_000.0;
    params[param::RESONANCE] = 0.0;
    for filter in [filter::LADDER, filter::SVF] {
        params[param::FILTER] = filter as f32;
        params[param::CHARACTER] = 0.0;
        let low = filter_response(&params, 50.0, SR);
        let high = filter_response(&params, 10_000.0, SR);
        assert!(low.abs() < 1.5, "{filter}: {low}");
        assert!(high < -30.0, "{filter}: {high}");
    }
    params[param::FILTER] = filter::OFF as f32;
    assert_eq!(filter_response(&params, 5_000.0, SR), 0.0);
    for filter in [filter::COMB, filter::VOWEL] {
        params[param::FILTER] = filter as f32;
        params[param::RESONANCE] = 1.0;
        for hz in [20.0, 440.0, 20_000.0] {
            assert!(filter_response(&params, hz, SR).is_finite());
        }
    }
    for phase in [0.0, 0.3, 0.99] {
        for oscillator in 0..oscillator::NAMES.len() {
            params[param::OSCILLATOR] = oscillator as f32;
            let sample = oscillator_preview(&params, phase);
            assert!(sample.is_finite() && sample.abs() <= 2.0, "{oscillator}");
        }
    }
}

#[test]
fn saved_values_applied_in_order_read_back_and_sound_as_before() {
    // A project reload sets every parameter in index order, as the save
    // listed them; a voice-mode change along the way must not lose them.
    let saved: Vec<f32> = HYBRID_PARAMS
        .iter()
        .map(|d| {
            (d.min + 0.37 * (d.max - d.min))
                .round()
                .max(d.min)
                .min(d.max)
        })
        .collect();
    let mut first = HybridSynth::new(SR);
    let mut second = HybridSynth::new(SR);
    for (index, value) in saved.iter().enumerate() {
        assert!(first.set_param(index, *value));
        assert!(second.set_param(index, first.get_param(index)));
    }
    for index in 0..param::COUNT {
        assert_eq!(first.get_param(index), second.get_param(index), "{index}");
    }
    first.note_on(60, 100);
    second.note_on(60, 100);
    assert_eq!(render(&mut first, 4_800), render(&mut second, 4_800));
}

#[test]
fn the_vowel_keeps_the_width_of_a_swarm() {
    let mut synth = synth(&[
        (param::OSCILLATOR, oscillator::SWARM as f32),
        (param::FILTER, filter::VOWEL as f32),
        (param::SHAPE, 1.0),
        (param::TIMBRE, 1.0),
    ]);
    synth.note_on(48, 100);
    let mut buffer = vec![0.0; 2 * 9_600];
    synth.render(&mut buffer, 2);
    let apart: Vec<f32> = buffer
        .as_chunks::<2>()
        .0
        .iter()
        .map(|f| f[0] - f[1])
        .collect();
    assert!(peak(&apart) > 0.01, "{}", peak(&apart));
}

#[test]
fn a_key_let_go_in_ad_still_ends_when_the_envelope_mode_changes() {
    let mut hybrid = synth(&[(param::ENV_MODE, envelope_mode::AD as f32)]);
    hybrid.note_on(57, 100);
    render(&mut hybrid, 256);
    hybrid.note_off(57);
    hybrid.set_param(param::ENV_MODE, envelope_mode::ADSR as f32);
    hybrid.set_param(param::RELEASE, 0.01);
    render(&mut hybrid, 48_000);
    assert!(peak(&render(&mut hybrid, 4_800)) < 1e-4);
}

#[test]
fn an_imported_table_is_played_once_chosen_and_nothing_else_is_taken() {
    use std::sync::Arc;
    let play = |synth: &mut HybridSynth| {
        synth.note_on(60, 100);
        let mut out = vec![0.0f32; 9_600];
        synth.render(&mut out, 2);
        synth.reset();
        out
    };
    let mut synth = HybridSynth::new(48_000.0);
    synth.set_param(param::OSCILLATOR, oscillator::WAVETABLE as f32);
    synth.set_param(param::TABLE, IMPORTED_TABLE as f32);
    let without = play(&mut synth);

    // Not a prepared table: handed back.
    let raw = DecodedAudio {
        channels: vec![(0..2_048).map(|n| ((n % 64) as f32 / 32.0) - 1.0).collect()],
        sample_rate: 48_000,
    };
    let back = crate::Instrument::load_sample(&mut synth, Arc::new(raw.clone()), "raw".into());
    assert!(back.sample.is_some());
    assert_eq!(play(&mut synth), without);

    let table = Arc::new(table_audio(&raw).unwrap());
    let back = crate::Instrument::load_sample(&mut synth, Arc::clone(&table), "mine".into());
    assert!(back.sample.is_none());
    let with = play(&mut synth);
    assert_ne!(with, without);
    assert!(with.iter().all(|s| s.is_finite() && s.abs() <= 2.0));
    for choice in [-4.0, 0.0, 12.0, 99.0, f32::NAN] {
        synth.set_param(param::TABLE, choice);
        assert!(play(&mut synth).iter().all(|s| s.is_finite()));
    }
}

#[test]
fn seeded_edits_notes_and_tables_never_break_the_output() {
    use std::sync::Arc;
    let seeds = std::env::var("FONIQ_FUZZ_SEEDS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(200);
    let audio = |channels: Vec<Vec<f32>>| {
        Arc::new(DecodedAudio {
            channels,
            sample_rate: 48_000,
        })
    };
    let good = Arc::new(table_audio(&audio(vec![vec![1.0, -1.0, 0.5, -0.5]])).unwrap());
    let odd = [
        audio(Vec::new()),
        audio(vec![vec![f32::NAN; 64]]),
        audio(vec![vec![0.5; 16], Vec::new()]),
    ];
    let mut synth = HybridSynth::new(44_100.0);
    for seed in 1..=seeds {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut next = move |below: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % below
        };
        match next(5) {
            0 => {
                let value = [-1e9, -1.0, 0.0, 0.5, 1.0, 4.0, 13.0, 1e9, f32::NAN];
                synth.set_param(next(30) as usize, value[next(9) as usize]);
            }
            1 => synth.note_on(next(128) as u8, next(128) as u8),
            2 => synth.note_off(next(128) as u8),
            3 => {
                let sample = match next(4) {
                    0 => Arc::clone(&good),
                    n => Arc::clone(&odd[n as usize - 1]),
                };
                drop(crate::Instrument::load_sample(
                    &mut synth,
                    sample,
                    "t".into(),
                ));
            }
            _ => {
                let mut out = [0.0f32; 128];
                synth.render(&mut out, 1 + next(2) as usize);
                assert!(out.iter().all(|s| s.is_finite()), "seed {seed}");
            }
        }
    }
}
