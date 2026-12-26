//! What a sample seems to be: the note it sounds and the tempo it plays at.
//! Allocates and takes time: not for the audio thread.

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::onset::detect_bpm;

/// The frames compared with their own delay.
const WINDOW: usize = 4_096;
/// The lowest and highest notes looked for.
const LOWEST_HZ: f32 = 40.0;
const HIGHEST_HZ: f32 = 2_000.0;
/// How unlike its delayed self a periodic signal may still be.
const THRESHOLD: f32 = 0.15;
/// Rates past this are not audio.
const FASTEST_RATE: u32 = 384_000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SampleAnalysis {
    /// The note sounded, as a fractional MIDI note.
    pub note: Option<f32>,
    pub bpm: Option<f64>,
}

impl SampleAnalysis {
    pub fn of(audio: &DecodedAudio) -> Self {
        if audio.sample_rate == 0 || audio.sample_rate > FASTEST_RATE {
            return Self::default();
        }
        Self {
            note: detect_note(audio),
            bpm: detect_bpm(audio, audio.sample_rate)
                .map(|estimate| estimate.bpm)
                .filter(|bpm| bpm.is_finite() && *bpm > 0.0),
        }
    }

    /// The root note and fine tune, in cents, that bring the note to pitch.
    pub fn tuning(&self) -> Option<(f32, f32)> {
        let note = self.note?;
        let root = note.round();
        Some((root, ((root - note) * 100.0).round()))
    }
}

/// The period of the sample, after YIN (de Cheveigné and Kawahara, 2002):
/// the first delay at which the signal nearly repeats.
fn detect_note(audio: &DecodedAudio) -> Option<f32> {
    let rate = audio.sample_rate as f32;
    let longest = (rate / LOWEST_HZ) as usize;
    let shortest = ((rate / HIGHEST_HZ) as usize).max(2);
    let data = audio.channels.first()?;
    // Past the attack: a little after the loudest frame, where there is room.
    let loudest = data
        .iter()
        .enumerate()
        .fold((0, 0.0f32), |best, (frame, sample)| {
            if sample.abs() > best.1 {
                (frame, sample.abs())
            } else {
                best
            }
        });
    if loudest.1 <= 0.001 {
        return None;
    }
    let needed = WINDOW + longest;
    let from = (loudest.0 + audio.sample_rate as usize / 20).min(data.len().checked_sub(needed)?);
    let heard = &data[from..from + needed];

    // The difference at each delay, against the mean of those before it.
    let mut unlike = vec![1.0f32; longest + 1];
    let mut sum = 0.0;
    for delay in 1..=longest {
        let difference: f32 = (0..WINDOW)
            .map(|i| {
                let d = heard[i] - heard[i + delay];
                d * d
            })
            .sum();
        sum += difference;
        if sum > 0.0 {
            unlike[delay] = difference * delay as f32 / sum;
        }
    }
    let mut delay = (shortest..longest).find(|&delay| unlike[delay] < THRESHOLD)?;
    while delay + 1 < longest && unlike[delay + 1] < unlike[delay] {
        delay += 1;
    }
    // Between the frames, at the bottom of a parabola.
    let (before, here, after) = (unlike[delay - 1], unlike[delay], unlike[delay + 1]);
    let curve = before - 2.0 * here + after;
    let shift = if curve.abs() > f32::EPSILON {
        (0.5 * (before - after) / curve).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    let note = 69.0 + 12.0 * (rate / (delay as f32 + shift) / 440.0).log2();
    (note.is_finite() && (0.0..=127.0).contains(&note)).then_some(note)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, frames: usize) -> DecodedAudio {
        DecodedAudio {
            channels: vec![(0..frames)
                .map(|i| (std::f32::consts::TAU * hz * i as f32 / 48_000.0).sin() * 0.8)
                .collect()],
            sample_rate: 48_000,
        }
    }

    #[test]
    fn a_tone_is_named_to_within_a_few_cents() {
        for (hz, note) in [
            (55.0, 33.0),
            (261.626, 60.0),
            (440.0, 69.0),
            (1_046.5, 84.0),
        ] {
            let heard = SampleAnalysis::of(&tone(hz, 48_000)).note.unwrap();
            assert!((heard - note).abs() < 0.05, "{hz} Hz: {heard}");
        }
        let (root, cents) = SampleAnalysis::of(&tone(446.0, 48_000)).tuning().unwrap();
        assert_eq!(root, 69.0);
        assert!((cents + 23.0).abs() <= 1.0, "{cents}");
    }

    #[test]
    fn noise_silence_and_odd_files_have_no_note() {
        let mut seed = 1u32;
        let noise = DecodedAudio {
            channels: vec![(0..48_000)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    seed as f32 / u32::MAX as f32 - 0.5
                })
                .collect()],
            sample_rate: 48_000,
        };
        let odd = |sample_rate, data: Vec<f32>| DecodedAudio {
            channels: vec![data],
            sample_rate,
        };
        for audio in [
            noise,
            tone(440.0, 100),
            odd(48_000, vec![0.0; 48_000]),
            odd(48_000, vec![f32::NAN; 48_000]),
            odd(0, vec![0.5; 48_000]),
            odd(u32::MAX, vec![0.5; 48_000]),
            odd(1, vec![0.5; 48_000]),
            DecodedAudio {
                channels: Vec::new(),
                sample_rate: 48_000,
            },
        ] {
            assert_eq!(SampleAnalysis::of(&audio).note, None);
        }
    }
}
