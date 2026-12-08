use super::*;

const RATE: f32 = 48_000.0;

/// Seconds of a chord-and-scale texture: `weights` of each pitch class
/// (C first) played as sines with two harmonics, at `tuning`.
fn texture(weights: &[f32; 12], tuning: f32, seconds: f32) -> Vec<f32> {
    let count = (seconds * RATE) as usize;
    let mut out = vec![0.0f32; count];
    for (class, weight) in weights.iter().enumerate() {
        if *weight <= 0.0 {
            continue;
        }
        // Around the octave of middle C.
        let midi = 60.0 + class as f32;
        let base = tuning * 2f32.powf((midi - 69.0) / 12.0);
        for (harmonic, level) in [(1.0, 1.0), (2.0, 0.4), (3.0, 0.2)] {
            let step = std::f32::consts::TAU * base * harmonic / RATE;
            for (index, sample) in out.iter_mut().enumerate() {
                *sample += 0.02 * weight * level * (step * index as f32).sin();
            }
        }
    }
    out
}

fn listen(effect: &mut KeyFinderEffect, mono: &[f32]) -> KeyMeter {
    let mut stereo: Vec<f32> = mono.iter().flat_map(|s| [*s, *s]).collect();
    let before = stereo.clone();
    effect.process(&mut stereo, 2);
    assert_eq!(stereo, before, "the signal must leave untouched");
    effect.take_key_reading().expect("a reading")
}

/// The major scale's pitch classes from `tonic`, the tonic and fifth
/// stressed.
fn major_weights(tonic: usize) -> [f32; 12] {
    let mut weights = [0.0; 12];
    for (degree, weight) in [
        (0, 3.0),
        (2, 1.0),
        (4, 2.0),
        (5, 1.0),
        (7, 2.5),
        (9, 1.0),
        (11, 1.0),
    ] {
        weights[(tonic + degree) % 12] = weight;
    }
    weights
}

fn minor_weights(tonic: usize) -> [f32; 12] {
    let mut weights = [0.0; 12];
    for (degree, weight) in [
        (0, 3.0),
        (2, 1.0),
        (3, 2.0),
        (5, 1.0),
        (7, 2.5),
        (8, 1.0),
        (10, 1.0),
    ] {
        weights[(tonic + degree) % 12] = weight;
    }
    weights
}

#[test]
fn a_c_major_texture_is_named_c_major() {
    let mut effect = KeyFinderEffect::new(RATE);
    let reading = listen(&mut effect, &texture(&major_weights(0), 440.0, 6.0));
    assert_eq!(reading.tonic_and_mode(), Some((0, false)), "{reading:?}");
    assert!(reading.confidence > 60, "{}", reading.confidence);
}

#[test]
fn a_minor_texture_is_named_minor_and_any_tonic_is_found() {
    for tonic in [9, 2, 6] {
        let mut effect = KeyFinderEffect::new(RATE);
        let reading = listen(&mut effect, &texture(&minor_weights(tonic), 440.0, 6.0));
        assert_eq!(reading.tonic_and_mode(), Some((tonic, true)), "{tonic}");
    }
    let mut effect = KeyFinderEffect::new(RATE);
    let reading = listen(&mut effect, &texture(&major_weights(7), 440.0, 6.0));
    assert_eq!(reading.tonic_and_mode(), Some((7, false)));
}

#[test]
fn the_tuning_knob_follows_a_song_that_is_not_at_440() {
    // A flat-tuned song is read as is only once Tuning follows it.
    let song = texture(&major_weights(0), 428.0, 6.0);
    let mut effect = KeyFinderEffect::new(RATE);
    effect.set_param(param::AUTO_TUNE, 0.0);
    effect.set_param(param::TUNING, 428.0);
    let reading = listen(&mut effect, &song);
    assert_eq!(reading.tonic_and_mode(), Some((0, false)), "{reading:?}");
}

#[test]
fn silence_names_no_key_and_a_reset_forgets() {
    let mut effect = KeyFinderEffect::new(RATE);
    let silent = listen(&mut effect, &vec![0.0; 48_000 * 3]);
    assert_eq!(silent.key, KeyMeter::NO_KEY);

    listen(&mut effect, &texture(&major_weights(0), 440.0, 6.0));
    effect.reset();
    assert_eq!(effect.take_key_reading(), Some(KeyMeter::SILENT));
}

#[test]
fn hostile_input_and_parameters_stay_finite_and_leave_the_signal() {
    let mut effect = KeyFinderEffect::new(RATE);
    for index in 0..param::COUNT {
        assert!(!effect.set_param(index, f32::NAN));
        assert!(effect.set_param(index, 1.0e9));
        assert!(effect.set_param(index, -1.0e9));
    }
    assert!(!effect.set_param(99, 1.0));
    let mut buffer: Vec<f32> = (0..2 * 20_000)
        .map(|i| match i % 5 {
            0 => f32::NAN,
            1 => f32::INFINITY,
            _ => 0.3,
        })
        .collect();
    effect.process(&mut buffer, 2);
    effect.process(&mut [], 0);
    let reading = effect.take_key_reading().expect("a reading");
    assert!(reading.key == KeyMeter::NO_KEY || reading.key < 24);
}

#[test]
fn the_profile_choice_changes_the_fit_without_new_audio() {
    let mut effect = KeyFinderEffect::new(RATE);
    listen(&mut effect, &texture(&major_weights(0), 440.0, 6.0));
    effect.set_param(param::PROFILE, 1.0);
    let reading = effect.take_key_reading().expect("a reading");
    assert_eq!(reading.tonic_and_mode(), Some((0, false)), "{reading:?}");
}

/// White noise of `rms` from a seed.
fn noise(seconds: f32, rms: f32, seed: u32) -> Vec<f32> {
    let mut state = seed.wrapping_mul(2_654_435_761) | 1;
    (0..(seconds * RATE) as usize)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state as f32 / u32::MAX as f32 - 0.5) * 3.464 * rms
        })
        .collect()
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

#[test]
fn the_key_is_found_under_noise_as_loud_as_the_music() {
    // Cymbals and distortion are noise to the key: the highs hold far more
    // bins per semitone than the lows, so summing bins let them tilt the
    // chroma towards the classes at the top of the range.
    for tonic in [0, 2, 5, 7, 10] {
        let music = texture(&major_weights(tonic), 440.0, 8.0);
        let hiss = noise(8.0, rms(&music), 3);
        let mixed: Vec<f32> = music.iter().zip(&hiss).map(|(a, b)| a + b).collect();
        let mut effect = KeyFinderEffect::new(RATE);
        let reading = listen(&mut effect, &mixed);
        assert_eq!(reading.tonic_and_mode(), Some((tonic, false)), "{tonic}");
    }
}

#[test]
fn noise_alone_leans_on_no_pitch_class() {
    // The chroma of noise, over several seeds, is nearly flat: before the
    // floor and the strongest bin per semitone, the classes at the top of
    // the range stood 1.7 times above the others.
    let mut mean = [0.0f32; 12];
    for seed in 1..=8 {
        let mut effect = KeyFinderEffect::new(RATE);
        let reading = listen(&mut effect, &noise(6.0, 0.1, seed));
        for (sum, value) in mean.iter_mut().zip(reading.chroma) {
            *sum += value as f32;
        }
    }
    let high = mean.iter().cloned().fold(f32::MIN, f32::max);
    let low = mean.iter().cloned().fold(f32::MAX, f32::min);
    assert!(high / low < 1.5, "{mean:?}");
}

/// Cents of `tuning` above 440 Hz.
fn cents(tuning: f32) -> f32 {
    1_200.0 * (tuning / 440.0).log2()
}

fn detuned(cents: f32) -> f32 {
    440.0 * 2f32.powf(cents / 1_200.0)
}

#[test]
fn auto_tune_finds_how_far_a_song_is_from_440() {
    for offset in [-40.0f32, -20.0, 0.0, 15.0, 30.0, 44.0] {
        let song = texture(&major_weights(7), detuned(offset), 8.0);
        let mut effect = KeyFinderEffect::new(RATE);
        let reading = listen(&mut effect, &song);
        let found = cents(effect.tuning_in_use());
        assert!((found - offset).abs() < 4.0, "{offset}: found {found}");
        assert_eq!(reading.tonic_and_mode(), Some((7, false)), "{offset}");
    }
}

#[test]
fn a_song_between_two_semitones_is_named_right_with_auto_tune() {
    // 45 cents either way, where a fixed 440 reads half the notes a semitone
    // away.
    for offset in [-45.0f32, 45.0] {
        for tonic in [0, 4, 9] {
            let song = texture(&major_weights(tonic), detuned(offset), 8.0);
            let mut effect = KeyFinderEffect::new(RATE);
            let reading = listen(&mut effect, &song);
            assert_eq!(
                reading.tonic_and_mode(),
                Some((tonic, false)),
                "{offset} cents, tonic {tonic}"
            );
        }
    }
}

#[test]
fn the_tuning_is_found_under_noise_and_not_made_up_from_noise() {
    let music = texture(&major_weights(2), detuned(-25.0), 8.0);
    let hiss = noise(8.0, rms(&music), 5);
    let mixed: Vec<f32> = music.iter().zip(&hiss).map(|(a, b)| a + b).collect();
    let mut effect = KeyFinderEffect::new(RATE);
    listen(&mut effect, &mixed);
    let found = cents(effect.tuning_in_use());
    assert!((found + 25.0).abs() < 5.0, "found {found}");

    for seed in 1..=8 {
        let mut effect = KeyFinderEffect::new(RATE);
        listen(&mut effect, &noise(6.0, 0.1, seed));
        assert_eq!(effect.tuning_in_use(), 440.0, "seed {seed}");
    }
}

#[test]
fn turning_auto_tune_off_uses_tuning_and_a_reset_goes_back_to_440() {
    let song = texture(&major_weights(0), detuned(30.0), 8.0);
    let mut effect = KeyFinderEffect::new(RATE);
    listen(&mut effect, &song);
    assert!(cents(effect.tuning_in_use()) > 20.0);

    effect.reset();
    assert_eq!(effect.tuning_in_use(), 440.0);

    effect.set_param(param::AUTO_TUNE, 0.0);
    effect.set_param(param::TUNING, 432.0);
    assert_eq!(effect.tuning_in_use(), 432.0);
    listen(&mut effect, &song);
    assert_eq!(effect.tuning_in_use(), 432.0);
}

#[test]
fn the_reading_says_the_tuning_it_was_made_under() {
    for offset in [-40.0f32, 0.0, 30.0] {
        let song = texture(&major_weights(7), detuned(offset), 8.0);
        let mut effect = KeyFinderEffect::new(RATE);
        let reading = listen(&mut effect, &song);
        assert!(
            (f32::from(reading.tuning_cents) - offset).abs() < 4.0,
            "{offset}: {}",
            reading.tuning_cents
        );
    }
    // Auto Tune off: the set Tuning, 432 Hz being about -31.8 cents.
    let song = texture(&major_weights(0), 432.0, 8.0);
    let mut effect = KeyFinderEffect::new(RATE);
    effect.set_param(param::AUTO_TUNE, 0.0);
    effect.set_param(param::TUNING, 432.0);
    assert_eq!(listen(&mut effect, &song).tuning_cents, -32);
}

#[test]
fn a_silent_finder_reports_no_tuning() {
    let mut effect = KeyFinderEffect::new(RATE);
    effect.set_param(param::AUTO_TUNE, 0.0);
    effect.set_param(param::TUNING, 432.0);
    let reading = listen(&mut effect, &vec![0.0; 48_000]);
    assert_eq!(reading, KeyMeter::SILENT);
}
