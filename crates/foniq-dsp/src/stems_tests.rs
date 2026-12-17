//! Stem separation tests.

use super::*;

const RATE: u32 = 44_100;

fn energy(samples: &[f32]) -> f32 {
    samples.iter().map(|s| s * s).sum()
}

/// Two seconds: a kick-like click every half second, a 55 Hz bass, a
/// 900 Hz tone in the centre and a 3 kHz tone on the sides only.
fn mix() -> DecodedAudio {
    let frames = 2 * RATE as usize;
    let mut left = vec![0.0f32; frames];
    let mut right = vec![0.0f32; frames];
    for i in 0..frames {
        let t = i as f32 / RATE as f32;
        let bass = 0.3 * (std::f32::consts::TAU * 55.0 * t).sin();
        let centre = 0.2 * (std::f32::consts::TAU * 900.0 * t).sin();
        let side = 0.2 * (std::f32::consts::TAU * 3_000.0 * t).sin();
        let since_hit = i % (RATE as usize / 2);
        let click = if since_hit < 64 {
            0.8 * (if since_hit.is_multiple_of(2) {
                1.0
            } else {
                -1.0
            }) * (-(since_hit as f32) / 16.0).exp()
        } else {
            0.0
        };
        left[i] = bass + centre + side + click;
        right[i] = bass + centre - side + click;
    }
    DecodedAudio {
        channels: vec![left, right],
        sample_rate: RATE,
    }
}

/// The sung line, a note a beat.
const MELODY: [f32; 8] = [220.0, 246.9, 261.6, 293.7, 329.6, 293.7, 261.6, 246.9];

/// Four seconds of a song whose stems are known: a kit (kick, snare,
/// hats) and a bass in the centre, a sung line with vibrato in the
/// centre, chords spread to the sides.
fn song() -> [DecodedAudio; 4] {
    let frames = 4 * RATE as usize;
    let rate = RATE as f32;
    let mut seed = 0x1234_5678u32;
    let mut white = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    let beat = RATE as usize / 2;
    let mut stems: [Vec<[f32; 2]>; 4] = std::array::from_fn(|_| vec![[0.0; 2]; frames]);
    let tau = std::f32::consts::TAU;
    let (mut kick_phase, mut low, mut voice_phase) = (0.0f32, 0.0f32, 0.0f64);
    for i in 0..frames {
        let t = i as f32 / rate;
        // Drums.
        let since = (i % beat) as f32 / rate;
        let kick_hz = 50.0 * (1.0 + 3.0 * (-since / 0.03).exp());
        kick_phase = (kick_phase + kick_hz / rate).fract();
        let kick = (tau * kick_phase).sin() * (-since / 0.25).exp() * 0.7;
        let off = ((i + beat / 2) % beat) as f32 / rate;
        let noise = white();
        low += 0.3 * (noise - low);
        let snare = if (i / (beat / 2)) % 2 == 1 {
            (noise - low) * (-off / 0.08).exp() * 0.5
        } else {
            0.0
        };
        let quarter = (i % (beat / 2)) as f32 / rate;
        let hat = (noise - low) * (-quarter / 0.02).exp() * 0.15;
        let d = kick + snare + hat;
        stems[0][i] = [d, d];
        // Bass: a saw an octave below the line, changing each beat.
        let notes = [55.0, 55.0, 65.4, 49.0];
        let bass_hz = notes[(i / beat) % notes.len()];
        let mut b = 0.0;
        for k in 1..6 {
            b += (tau * bass_hz * k as f32 * t).sin() / k as f32;
        }
        b *= 0.25;
        stems[1][i] = [b, b];
        // Vocals: a voice with vibrato and its harmonics, note by note.
        let note = (i / beat) % MELODY.len();
        let vibrato = (tau * 5.5 * t).sin() * 0.015;
        let voice_hz = MELODY[note] * (1.0 + vibrato);
        // The phase follows the pitch, so the vibrato stays a vibrato.
        voice_phase = (voice_phase + f64::from(voice_hz) / f64::from(rate)).fract();
        let within = (i % beat) as f32 / beat as f32;
        let swell = (std::f32::consts::PI * within).sin().powf(0.5);
        let mut v = 0.0;
        for (k, level) in [1.0, 0.6, 0.45, 0.3, 0.2, 0.12].iter().enumerate() {
            v += level * (tau * (voice_phase * (k + 1) as f64).fract() as f32).sin();
        }
        v *= 0.12 * swell;
        stems[2][i] = [v, v];
        // Other: two chord voices on each side, held for two beats.
        let chords = [[392.0, 493.9, 587.3], [349.2, 440.0, 523.3]];
        let chord = chords[(i / (2 * beat)) % 2];
        let left = (tau * chord[0] * t).sin() + 0.7 * (tau * chord[1] * 2.0 * t).sin();
        let right = (tau * chord[2] * t).sin() + 0.7 * (tau * chord[1] * t).sin();
        // And keys in the centre, as a piano often sits: a struck chord
        // each two beats, above the voice.
        let since_chord = (i % (2 * beat)) as f32 / rate;
        let keys_chord = [[523.3, 659.3, 784.0], [587.3, 698.5, 880.0]][(i / (2 * beat)) % 2];
        let keys: f32 = keys_chord
            .iter()
            .map(|hz| (tau * hz * t).sin() + 0.3 * (tau * 2.0 * hz * t).sin())
            .sum::<f32>()
            * 0.03
            * (-since_chord / 0.6).exp();
        stems[3][i] = [0.08 * left + keys, 0.08 * right + keys];
    }
    stems.map(|stem| DecodedAudio {
        channels: vec![
            stem.iter().map(|s| s[0]).collect(),
            stem.iter().map(|s| s[1]).collect(),
        ],
        sample_rate: RATE,
    })
}

fn mixed(stems: &[DecodedAudio; 4]) -> DecodedAudio {
    let frames = stems[0].num_frames();
    DecodedAudio {
        channels: (0..2)
            .map(|c| {
                (0..frames)
                    .map(|i| stems.iter().map(|s| s.channels[c][i]).sum())
                    .collect()
            })
            .collect(),
        sample_rate: RATE,
    }
}

/// Signal to distortion ratio of each estimated stem, in dB.
fn sdr(truth: &[DecodedAudio; 4], estimate: &[DecodedAudio; 4]) -> [f32; 4] {
    std::array::from_fn(|stem| {
        let (mut signal, mut error) = (0.0f64, 0.0f64);
        for c in 0..2 {
            for (s, e) in truth[stem].channels[c]
                .iter()
                .zip(&estimate[stem].channels[c])
            {
                signal += f64::from(s * s);
                error += f64::from((s - e) * (s - e));
            }
        }
        (10.0 * (signal / error.max(1e-12)).log10()) as f32
    })
}

/// The settings of the first version, kept to measure against.
const FIRST_VERSION: Settings = Settings {
    size: 2048,
    time_reach: 0.1,
    frequency_reach: 170.0,
    mask_power: 2.0,
    centre_power: 4,
    centre_reach: 0,
    bass_to: BASS_TO,
    bass_harmonics: 0,
    excess: 0.0,
    broadband: 0.0,
    wiener: false,
    wiener_power: 2.0,
    wiener_seconds: 0.0,
    voice_pitch: 0.0,
    voicing: 0.3,
    pitch_protect: 0.0,
};

#[test]
fn the_excess_of_hit_frames_keeps_the_attacks_in_drums() {
    let truth = song();
    let mix = mixed(&truth);
    let base = Settings {
        wiener: false,
        ..Settings::for_rate(RATE)
    };
    let with = separate_with(&mix, base, |_| {});
    let without = separate_with(
        &mix,
        Settings {
            excess: 0.0,
            ..base
        },
        |_| {},
    );
    let [_, error, bleed] = attacks(&truth, &with);
    let [_, error_before, bleed_before] = attacks(&truth, &without);
    assert!(error < error_before - 0.3, "{error} {error_before}");
    assert!(bleed < bleed_before - 0.1, "{bleed} {bleed_before}");
    let (now, before) = (sdr(&truth, &with), sdr(&truth, &without));
    assert!(now[0] > before[0] + 0.3, "drums {now:?} {before:?}");
    assert!(now[1] > before[1] + 0.3, "bass {now:?} {before:?}");
    // The price: a little of the voice's vibrato.
    assert!(now[2] > before[2] - 0.2, "vocals {now:?} {before:?}");
}

#[test]
fn the_wiener_filter_improves_every_stem_and_keeps_the_sum() {
    let truth = song();
    let mix = mixed(&truth);
    let base = Settings::for_rate(RATE);
    assert!(base.wiener);
    let with = separate_with(&mix, base, |_| {});
    let without = separate_with(
        &mix,
        Settings {
            wiener: false,
            ..base
        },
        |_| {},
    );
    let (now, before) = (sdr(&truth, &with), sdr(&truth, &without));
    for stem in 0..4 {
        assert!(
            now[stem] > before[stem] - 0.02,
            "{stem}: {now:?} {before:?}"
        );
    }
    // The image tells the sides (chords) from the centre (voice, keys).
    let mean = |stems: [f32; 4]| stems.iter().sum::<f32>() / 4.0;
    assert!(mean(now) > mean(before) + 0.3, "{now:?} {before:?}");
    assert!(now[3] > before[3] + 0.4, "other {now:?} {before:?}");
    let [_, error, bleed] = attacks(&truth, &with);
    let [_, error_before, bleed_before] = attacks(&truth, &without);
    assert!(error <= error_before + 0.05 && bleed <= bleed_before + 0.05);
}

#[test]
fn the_settings_separate_better_than_the_first_version_on_every_stem() {
    let truth = song();
    let mix = mixed(&truth);
    let now = sdr(&truth, &separate(&mix, |_| {}));
    let before = sdr(&truth, &separate_with(&mix, FIRST_VERSION, |_| {}));
    for stem in 0..4 {
        assert!(now[stem] > before[stem], "{stem}: {now:?} {before:?}");
    }
    assert!(now.iter().sum::<f32>() / 4.0 > 2.4, "{now:?}");
}

#[test]
#[ignore = "times three minutes of stereo; run with --ignored --nocapture"]
fn time_three_minutes_of_stereo() {
    let short = mixed(&song());
    let repeats = 45;
    let long = DecodedAudio {
        channels: short
            .channels
            .iter()
            .map(|channel| channel.repeat(repeats))
            .collect(),
        sample_rate: RATE,
    };
    let started = std::time::Instant::now();
    let stems = separate(&long, |_| {});
    println!(
        "{:.0} s of stereo separated in {:.1} s",
        long.num_frames() as f32 / RATE as f32,
        started.elapsed().as_secs_f32()
    );
    assert_eq!(stems[0].num_frames(), long.num_frames());
}

/// Where the song's kick, snare and hats strike, in frames.
fn hits() -> Vec<usize> {
    let quarter = RATE as usize / 8;
    (1..4 * RATE as usize / quarter)
        .map(|k| k * quarter)
        .collect()
}

/// How the estimate keeps the attacks, in dB against the hits' energy:
/// the Drums stem's error in the 10 ms before each hit, its error in the
/// 10 ms after (lower is a truer attack), and what the other stems carry
/// there that is not theirs (lower is less bleed).
fn attacks(truth: &[DecodedAudio; 4], estimate: &[DecodedAudio; 4]) -> [f32; 3] {
    let span = RATE as usize / 100;
    let (mut hit, mut before, mut error, mut bleed) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for at in hits() {
        for c in 0..2 {
            let truth_drums = &truth[0].channels[c];
            let drums = &estimate[0].channels[c];
            for i in at - span..at {
                before += f64::from((drums[i] - truth_drums[i]).powi(2));
            }
            for i in at..at + span {
                hit += f64::from(truth_drums[i].powi(2));
                error += f64::from((drums[i] - truth_drums[i]).powi(2));
                for stem in 1..4 {
                    let wrong = estimate[stem].channels[c][i] - truth[stem].channels[c][i];
                    bleed += f64::from(wrong.powi(2));
                }
            }
        }
    }
    let db = |x: f64| (10.0 * (x / hit.max(1e-12)).log10()) as f32;
    [db(before), db(error), db(bleed)]
}

#[test]
fn the_voice_pitch_is_found_on_every_note_of_the_song() {
    let truth = song();
    let voice = &truth[2].channels[0];
    let size = 2048;
    let fft = FftPlanner::<f32>::new().plan_fft_forward(size);
    let beat = RATE as usize / 2;
    for (note, sung) in MELODY.iter().enumerate() {
        let at = note * beat + beat / 2 - size / 2;
        let mut buffer: Vec<Complex32> = (0..size)
            .map(|i| {
                let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / size as f32).cos();
                Complex32::new(voice[at + i] * w, 0.0)
            })
            .collect();
        fft.process(&mut buffer);
        let heard: Vec<f32> = buffer[..size / 2 + 1].iter().map(|c| c.norm()).collect();
        let bin_hz = RATE as f32 / size as f32;
        let found = voice_pitch(&heard, bin_hz).unwrap_or(0.0);
        assert!(
            (found / sung - 1.0).abs() < 0.03,
            "note {note}: {sung} -> {found}"
        );
        assert!(
            voice_comb(&heard, bin_hz, 0.3).is_some(),
            "note {note} not sung"
        );
    }
}

#[test]
#[ignore = "compares settings; run with --ignored --nocapture"]
fn compare_settings_on_a_song_with_known_stems() {
    let truth = song();
    let mix = mixed(&truth);
    let base = Settings::for_rate(RATE);
    let variants = [
        ("FONIQ", base),
        (
            "without the pitch",
            Settings {
                voice_pitch: 0.0,
                pitch_protect: 0.0,
                ..base
            },
        ),
        (
            "without Wiener",
            Settings {
                wiener: false,
                ..base
            },
        ),
        (
            "without excess",
            Settings {
                excess: 0.0,
                ..base
            },
        ),
        (
            "without bass harmonics",
            Settings {
                bass_harmonics: 0,
                ..base
            },
        ),
        ("first version", FIRST_VERSION),
    ];
    for (name, settings) in variants {
        let estimate = separate_with(&mix, settings, |_| {});
        let got = sdr(&truth, &estimate);
        let mean = got.iter().sum::<f32>() / 4.0;
        let [before, error, bleed] = attacks(&truth, &estimate);
        println!(
            "{name:>18}: drums {:5.2} bass {:5.2} vocals {:5.2} other {:5.2} | mean {mean:5.2} | before {before:6.2} attack error {error:6.2} bleed {bleed:6.2}",
            got[0], got[1], got[2], got[3]
        );
    }
}

#[test]
fn the_stems_add_up_to_the_source() {
    let source = mix();
    let stems = separate(&source, |_| {});
    for channel in 0..2 {
        let worst = (0..source.num_frames())
            .map(|i| {
                let sum: f32 = stems.iter().map(|stem| stem.channels[channel][i]).sum();
                (sum - source.channels[channel][i]).abs()
            })
            .fold(0.0f32, f32::max);
        assert!(worst < 1e-3, "{worst}");
    }
}

#[test]
fn each_part_of_the_mix_lands_mostly_in_its_stem() {
    let source = mix();
    let stems = separate(&source, |_| {});
    let level = |stem: Stem, hz: f32| {
        let audio = &stems[Stem::ALL.iter().position(|s| *s == stem).unwrap()];
        let w = std::f32::consts::TAU * hz / RATE as f32;
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (i, sample) in audio.channels[0].iter().enumerate() {
            re += sample * (w * i as f32).cos();
            im += sample * (w * i as f32).sin();
        }
        (re * re + im * im).sqrt()
    };
    let share = |hz: f32, stem: Stem| {
        let all: f32 = Stem::ALL.iter().map(|s| level(*s, hz)).sum();
        level(stem, hz) / all
    };
    assert!(
        share(55.0, Stem::Bass) > 0.6,
        "bass {}",
        share(55.0, Stem::Bass)
    );
    assert!(
        share(900.0, Stem::Vocals) > 0.6,
        "voice {}",
        share(900.0, Stem::Vocals)
    );
    assert!(
        share(3_000.0, Stem::Other) > 0.6,
        "sides {}",
        share(3_000.0, Stem::Other)
    );
    // The clicks: the drum stem is loud at each hit and quiet between.
    let hit = RATE as usize / 2;
    let at_hit = energy(&stems[0].channels[0][hit - 32..hit + 96]);
    let between = hit + RATE as usize / 4;
    let away = energy(&stems[0].channels[0][between - 32..between + 96]);
    assert!(at_hit > 4.0 * away, "{at_hit} {away}");
}

#[test]
fn silence_and_nothing_separate_into_silence() {
    let silent = DecodedAudio {
        channels: vec![vec![0.0; 5_000]],
        sample_rate: RATE,
    };
    for stem in separate(&silent, |_| {}) {
        assert_eq!(stem.channels.len(), 1);
        assert!(stem.channels[0].iter().all(|sample| *sample == 0.0));
    }
    let none = DecodedAudio {
        channels: vec![],
        sample_rate: RATE,
    };
    assert_eq!(separate(&none, |_| {})[0].num_frames(), 0);
}
