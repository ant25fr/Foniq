//! Notes read back from sounds made here, whose notes are known.

use std::f32::consts::TAU;

use super::*;

const RATE: u32 = 44_100;

fn sound(samples: Vec<f32>) -> DecodedAudio {
    DecodedAudio {
        channels: vec![samples],
        sample_rate: RATE,
    }
}

/// A burst `frames` long of what `wave` gives at each second, dying away.
fn burst(into: &mut [f32], at: usize, frames: usize, mut wave: impl FnMut(f32) -> f32) {
    for n in 0..frames {
        let time = n as f32 / RATE as f32;
        let fall = (-6.0 * n as f32 / frames as f32).exp();
        into[at + n] += wave(time) * fall;
    }
}

/// White noise from a fixed seed.
fn noise() -> impl FnMut() -> f32 {
    let mut state = 0x2545_F491u32;
    move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

#[test]
fn kick_snare_and_hat_are_told_apart() {
    let mut samples = vec![0.0f32; RATE as usize * 2];
    let step = RATE as usize / 2;
    burst(&mut samples, step / 2, 8_000, |t| {
        (TAU * 60.0 * t).sin() * 0.9
    });
    let mut rattle = noise();
    let mut low = 0.0;
    // A snare: its drum, and noise darkened below the hats'.
    burst(&mut samples, step / 2 + step, 6_000, |t| {
        low += (rattle() - low) * 0.25;
        (TAU * 220.0 * t).sin() * 0.4 + low * 0.7
    });
    let mut hiss = noise();
    let mut before = 0.0;
    // A hat: noise with its lows taken off.
    burst(&mut samples, step / 2 + 2 * step, 3_000, |_| {
        let now = hiss();
        let high = now - before;
        before = now;
        high * 0.4
    });

    let notes = notes_of(&sound(samples), Reading::Drums);

    let pitches: Vec<u8> = notes.iter().map(|note| note.pitch).collect();
    assert_eq!(pitches, [KICK_NOTE, SNARE_NOTE, HAT_NOTE], "{notes:?}");
    for (index, note) in notes.iter().enumerate() {
        let expected = (step / 2 + index * step) as i64;
        assert!(
            (note.start as i64 - expected).abs() < RATE as i64 / 50,
            "{note:?}"
        );
    }
    assert!(notes[0].velocity > notes[2].velocity);
}

#[test]
fn a_line_of_tones_gives_its_notes() {
    let mut samples = vec![0.0f32; RATE as usize * 2];
    let length = RATE as usize / 3;
    for (index, frequency) in [440.0f32, 523.25, 329.63].into_iter().enumerate() {
        let at = 2_000 + index * (length + RATE as usize / 10);
        for n in 0..length {
            // Faded ends, so each tone starts and stops without a click.
            let edge = (n.min(length - n) as f32 / 400.0).min(1.0);
            samples[at + n] = (TAU * frequency * n as f32 / RATE as f32).sin() * 0.6 * edge;
        }
    }

    let notes = notes_of(&sound(samples), Reading::Melody);

    let pitches: Vec<u8> = notes.iter().map(|note| note.pitch).collect();
    assert_eq!(pitches, [69, 72, 64], "{notes:?}");
    for note in &notes {
        let length = (note.end - note.start) as f32 / RATE as f32;
        assert!((0.25..0.4).contains(&length), "{note:?}");
    }
}

#[test]
fn silence_and_noise_hold_no_melody() {
    assert!(notes_of(&sound(vec![0.0; 44_100]), Reading::Melody).is_empty());
    assert!(notes_of(&sound(vec![0.0; 44_100]), Reading::Drums).is_empty());
    assert!(notes_of(&sound(Vec::new()), Reading::Drums).is_empty());
    let mut hiss = noise();
    let samples = (0..44_100).map(|_| hiss() * 0.5).collect();
    assert!(notes_of(&sound(samples), Reading::Melody).is_empty());
    assert!(notes_of(&sound(vec![f32::NAN; 4_096]), Reading::Melody).is_empty());
}

#[test]
fn a_low_note_is_heard_at_high_sample_rates_too() {
    for rate in [48_000u32, 96_000, 192_000] {
        // C2, 65.4 Hz, for half a second.
        let length = rate as usize / 2;
        let channel: Vec<f32> = (0..length)
            .map(|n| (TAU * 65.406 * n as f32 / rate as f32).sin() * 0.6)
            .collect();
        let audio = DecodedAudio {
            channels: vec![channel],
            sample_rate: rate,
        };

        let notes = notes_of(&audio, Reading::Melody);

        let pitches: Vec<u8> = notes.iter().map(|note| note.pitch).collect();
        assert_eq!(pitches.first(), Some(&36), "{rate} Hz: {notes:?}");
        assert!(
            crate::pitch_correction::analyze(&audio)
                .iter()
                .any(|note| (note.center - 36.0).abs() < 0.3),
            "{rate} Hz"
        );
    }
}
