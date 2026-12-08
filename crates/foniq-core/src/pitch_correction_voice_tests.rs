//! The reading on sounds nearer to a recording than a few sine waves: a
//! voice with formants, jitter, breath and a scooped attack, and what is not
//! one voice: chords, a note over another, noise.

use std::f32::consts::TAU;

use super::*;

const RATE: u32 = 44_100;

/// A cheap noise that gives the same sound every run.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }
}

fn frequency(note: f32) -> f32 {
    440.0 * 2.0f32.powf((note - 69.0) / 12.0)
}

/// How loud a partial at `hertz` is for a vowel "ah": a falling source
/// shaped by three formants.
fn vowel(hertz: f32) -> f32 {
    let formant =
        |centre: f32, width: f32, gain: f32| gain / (1.0 + ((hertz - centre) / width).powi(2));
    let source = 1.0 / (1.0 + hertz / 250.0);
    source
        * (0.15
            + formant(700.0, 110.0, 1.0)
            + formant(1_150.0, 130.0, 0.6)
            + formant(2_600.0, 200.0, 0.25))
}

/// A sung vowel of one note: breath, jitter, shimmer, a slow vibrato and a
/// scoop up into the pitch at the start.
fn sung(note: f32, seconds: f32, seed: u32) -> Vec<f32> {
    let mut noise = Noise(seed);
    let mut phase = 0.0f32;
    let mut jitter = 0.0f32;
    (0..(seconds * RATE as f32) as usize)
        .map(|n| {
            let t = n as f32 / RATE as f32;
            let scoop = -1.2 * (-t / 0.07).exp();
            let vibrato = if t > 0.3 {
                0.25 * (TAU * 5.4 * t).sin()
            } else {
                0.0
            };
            jitter = 0.995 * jitter + 0.001 * noise.next() * 0.9;
            let hertz = frequency(note + scoop + vibrato) * (1.0 + jitter);
            phase = (phase + hertz / RATE as f32).fract();
            let partials: f32 = (1..=18)
                .filter(|h| hertz * (*h as f32) < RATE as f32 * 0.45)
                .map(|h| vowel(hertz * h as f32) * (TAU * phase * h as f32).sin())
                .sum();
            let shimmer = 1.0 + 0.04 * noise.next();
            let envelope = (t / 0.04).min(1.0).min(((seconds - t) / 0.06).max(0.0));
            envelope * (0.35 * partials * shimmer + 0.012 * noise.next())
        })
        .collect()
}

fn audio(samples: Vec<f32>) -> DecodedAudio {
    DecodedAudio {
        channels: vec![samples],
        sample_rate: RATE,
    }
}

/// `parts` played at once.
fn together(parts: &[Vec<f32>]) -> DecodedAudio {
    let longest = parts.iter().map(Vec::len).max().unwrap_or(0);
    audio(
        (0..longest)
            .map(|n| {
                parts
                    .iter()
                    .map(|part| part.get(n).copied().unwrap_or(0.0))
                    .sum::<f32>()
                    / parts.len() as f32
            })
            .collect(),
    )
}

#[test]
fn a_voice_with_breath_jitter_and_a_scooped_attack_is_one_note_at_its_pitch() {
    for note in [48.0, 55.0, 62.0, 69.0, 76.0] {
        let notes = analyze(&audio(sung(note, 1.2, 7)));
        assert_eq!(notes.len(), 1, "{note}: {notes:?}");
        assert!(
            (notes[0].center - note).abs() < 0.3,
            "{note}: found {}",
            notes[0].center
        );
        assert!(notes[0].end - notes[0].start > RATE as usize / 2, "{note}");
    }
}

#[test]
fn a_sung_phrase_gives_its_notes_in_order() {
    let mut phrase = Vec::new();
    for (note, seed) in [(60.0, 1), (64.0, 2), (62.0, 3)] {
        phrase.extend(sung(note, 0.6, seed));
        phrase.extend(vec![0.0; RATE as usize / 10]);
    }
    let notes = analyze(&audio(phrase));
    let centres: Vec<i32> = notes.iter().map(|n| n.center.round() as i32).collect();
    assert_eq!(centres, [60, 64, 62], "{notes:?}");
}

#[test]
fn a_chord_gives_no_false_note() {
    let chord = together(&[sung(60.0, 1.0, 1), sung(64.0, 1.0, 2), sung(67.0, 1.0, 3)]);
    let notes = analyze(&chord);
    let sounding: usize = notes.iter().map(|n| n.end - n.start).sum();
    assert!(
        sounding < RATE as usize / 5,
        "a chord was read as {} samples of notes: {notes:?}",
        sounding
    );
}

#[test]
fn two_voices_at_once_give_no_false_note() {
    let duo = together(&[sung(57.0, 1.0, 4), sung(62.0, 1.0, 5)]);
    let notes = analyze(&duo);
    let sounding: usize = notes.iter().map(|n| n.end - n.start).sum();
    assert!(sounding < RATE as usize / 5, "{notes:?}");
}

#[test]
fn a_hiss_and_a_roar_give_no_note() {
    let mut noise = Noise(9);
    let hiss: Vec<f32> = (0..RATE as usize).map(|_| 0.4 * noise.next()).collect();
    assert!(analyze(&audio(hiss)).is_empty());
    let mut low = 0.0f32;
    let roar: Vec<f32> = (0..RATE as usize)
        .map(|_| {
            low = 0.97 * low + 0.03 * noise.next();
            low * 8.0
        })
        .collect();
    assert!(analyze(&audio(roar)).is_empty());
}
