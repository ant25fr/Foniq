//! Notes found in, and moved in, sounds made here whose pitch is known.

use std::f32::consts::TAU;

use super::*;

const RATE: u32 = 44_100;

fn frequency(note: f32) -> f32 {
    440.0 * 2.0f32.powf((note - 69.0) / 12.0)
}

/// A voice-like sound: a few harmonics, at `note(time)` MIDI notes, for
/// `seconds`.
fn voice(seconds: f32, mut note: impl FnMut(f32) -> f32) -> DecodedAudio {
    let mut phase = 0.0f32;
    let samples = (0..(seconds * RATE as f32) as usize)
        .map(|n| {
            let time = n as f32 / RATE as f32;
            phase = (phase + frequency(note(time)) / RATE as f32).fract();
            (1..=4)
                .map(|h| (TAU * phase * h as f32).sin() / h as f32)
                .sum::<f32>()
                * 0.4
        })
        .collect();
    DecodedAudio {
        channels: vec![samples],
        sample_rate: RATE,
    }
}

fn centre_of(audio: &DecodedAudio) -> f32 {
    let notes = analyze(audio);
    assert_eq!(notes.len(), 1, "one note expected, found {}", notes.len());
    notes[0].center
}

#[test]
fn a_steady_note_is_found_with_its_pitch_in_cents() {
    let audio = voice(1.0, |_| 57.45);
    let notes = analyze(&audio);
    assert_eq!(notes.len(), 1);
    assert!(
        (notes[0].center - 57.45).abs() < 0.08,
        "{}",
        notes[0].center
    );
    assert!(notes[0].end - notes[0].start > RATE as usize * 8 / 10);
}

#[test]
fn two_pitches_are_two_notes() {
    let audio = voice(1.2, |time| if time < 0.6 { 60.0 } else { 64.0 });
    let notes = analyze(&audio);
    assert_eq!(notes.len(), 2);
    assert!((notes[0].center - 60.0).abs() < 0.1);
    assert!((notes[1].center - 64.0).abs() < 0.1);
    assert!(notes[0].end <= notes[1].start + 1_000);
}

#[test]
fn a_vibrato_stays_one_note() {
    let audio = voice(1.5, |time| 62.0 + 0.35 * (TAU * 5.5 * time).sin());
    assert!((centre_of(&audio) - 62.0).abs() < 0.15);
}

#[test]
fn silence_and_noise_hold_no_note() {
    let silent = DecodedAudio {
        channels: vec![vec![0.0; 44_100]],
        sample_rate: RATE,
    };
    assert!(analyze(&silent).is_empty());
    let mut state = 0x2545_F491u32;
    let noise = DecodedAudio {
        channels: vec![(0..44_100)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                (state as f32 / u32::MAX as f32 - 0.5) * 0.5
            })
            .collect()],
        sample_rate: RATE,
    };
    assert!(analyze(&noise).is_empty());
}

#[test]
fn hostile_sounds_do_not_panic() {
    let empty = DecodedAudio {
        channels: Vec::new(),
        sample_rate: RATE,
    };
    assert!(analyze(&empty).is_empty());
    let no_rate = DecodedAudio {
        channels: vec![vec![0.5; 4_096]],
        sample_rate: 0,
    };
    assert!(analyze(&no_rate).is_empty());
    let mut bad = voice(0.5, |_| 60.0);
    bad.channels[0][1_000] = f32::NAN;
    bad.channels[0][2_000] = f32::INFINITY;
    let _ = analyze(&bad);
    assert_eq!(correct(&bad, &[]).num_frames(), bad.num_frames());
}

#[test]
fn a_flat_note_is_brought_to_the_semitone() {
    let audio = voice(1.0, |_| 57.4);
    let notes = analyze(&audio);
    let edit = Correction::to_semitone(&notes[0], 1.0);
    assert_eq!(edit.target, 57.0);
    let fixed = correct(&audio, &[(&notes[0], edit)]);
    assert_eq!(fixed.num_frames(), audio.num_frames());
    assert!(fixed.channels[0].iter().all(|s| s.is_finite()));
    assert!(
        (centre_of(&fixed) - 57.0).abs() < 0.1,
        "{}",
        centre_of(&fixed)
    );
}

#[test]
fn a_half_correction_goes_half_way() {
    let audio = voice(1.0, |_| 57.4);
    let notes = analyze(&audio);
    let edit = Correction::to_semitone(&notes[0], 0.5);
    let fixed = correct(&audio, &[(&notes[0], edit)]);
    assert!((centre_of(&fixed) - 57.2).abs() < 0.1);
}

#[test]
fn removing_the_drift_flattens_a_vibrato() {
    let audio = voice(1.5, |time| 62.0 + 0.4 * (TAU * 5.0 * time).sin());
    let notes = analyze(&audio);
    let edit = Correction {
        target: notes[0].center,
        center_amount: 0.0,
        drift_amount: 1.0,
    };
    let fixed = correct(&audio, &[(&notes[0], edit)]);
    let after = &analyze(&fixed)[0];
    let spread = |note: &PitchNote| {
        let heard: Vec<f32> = note.curve.iter().flatten().copied().collect();
        let mean = heard.iter().sum::<f32>() / heard.len() as f32;
        (heard.iter().map(|p| (p - mean).powi(2)).sum::<f32>() / heard.len() as f32).sqrt()
    };
    assert!(spread(&notes[0]) > 0.2);
    assert!(spread(after) < spread(&notes[0]) / 2.0, "{}", spread(after));
}

#[test]
fn the_scale_picks_the_nearest_allowed_pitch() {
    let note = PitchNote {
        start: 0,
        end: 100,
        hop: 10,
        curve: vec![Some(61.2); 10],
        center: 61.2,
    };
    // C major has no C sharp: 61.2 is 0.8 from D and 1.2 from C.
    let c_major = [0, 2, 4, 5, 7, 9, 11];
    assert_eq!(Correction::to_scale(&note, &c_major, 1.0).target, 62.0);
    assert_eq!(Correction::to_scale(&note, &[], 1.0).target, 61.0);
}

#[test]
fn a_note_that_does_not_fit_or_is_not_a_number_is_left_alone() {
    let audio = voice(0.5, |_| 57.4);
    let mut note = analyze(&audio)[0].clone();
    let edit = Correction::to_semitone(&note, 1.0);
    let broken = Correction {
        target: f32::NAN,
        ..edit
    };
    assert_eq!(correct(&audio, &[(&note, broken)]).channels, audio.channels);
    note.end = audio.num_frames() + 10;
    assert_eq!(correct(&audio, &[(&note, edit)]).channels, audio.channels);
}

#[test]
fn what_is_outside_the_note_is_untouched() {
    let audio = voice(1.0, |_| 57.4);
    let mut note = analyze(&audio)[0].clone();
    note.start = 10_000;
    note.end = 30_000;
    let edit = Correction::to_semitone(&note, 1.0);
    let fixed = correct(&audio, &[(&note, edit)]);
    assert_eq!(fixed.channels[0][..10_000], audio.channels[0][..10_000]);
    assert_eq!(fixed.channels[0][30_000..], audio.channels[0][30_000..]);
}

/// Notes with a soft attack and release between silences, as sung.
fn sung(notes: &[(f32, f32, f32)]) -> DecodedAudio {
    let mut phase = 0.0f32;
    let samples = (0..(notes.last().map_or(0.0, |n| n.2 + 0.2) * RATE as f32) as usize)
        .map(|n| {
            let time = n as f32 / RATE as f32;
            let Some(&(midi, from, to)) = notes
                .iter()
                .find(|(_, from, to)| time >= *from && time < *to)
            else {
                return 0.0;
            };
            phase = (phase + frequency(midi) / RATE as f32).fract();
            let envelope = ((time - from) / 0.05).min(1.0).min((to - time) / 0.08);
            envelope.max(0.0)
                * 0.5
                * (1..=4)
                    .map(|h| (TAU * phase * h as f32).sin() / h as f32)
                    .sum::<f32>()
        })
        .collect();
    DecodedAudio {
        channels: vec![samples],
        sample_rate: RATE,
    }
}

#[test]
fn a_note_is_not_cut_by_its_own_attack() {
    // The onset of each note is reported a little after it starts: it
    // belongs to the note it begins, not to a second one.
    let audio = sung(&[(57.0, 0.1, 0.8), (59.0, 0.95, 1.6), (62.0, 1.75, 3.0)]);
    let notes = analyze(&audio);
    assert_eq!(notes.len(), 3, "{notes:?}");
    for (note, wanted) in notes.iter().zip([57.0, 59.0, 62.0]) {
        assert!((note.center - wanted).abs() < 0.1, "{note:?}");
    }
}

#[test]
fn the_same_pitch_struck_again_after_a_pause_is_a_second_note() {
    let audio = sung(&[(60.0, 0.1, 0.6), (60.0, 0.7, 1.3)]);
    assert_eq!(analyze(&audio).len(), 2);
}
