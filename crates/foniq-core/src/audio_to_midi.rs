//! Reading notes out of a sound: the hits of a drum part, or the line of a
//! single voice. Offline work, never on the audio thread.

use rustfft::num_complex::Complex;
use rustfft::FftPlanner;

use crate::audio_buffer::DecodedAudio;
use crate::onset::{detect_onsets, TransientSensitivity};

/// The notes drum hits are written on, as General MIDI places them.
pub const KICK_NOTE: u8 = 36;
pub const SNARE_NOTE: u8 = 38;
pub const HAT_NOTE: u8 = 42;

/// A note found in a sound, placed in frames of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeardNote {
    pub pitch: u8,
    pub velocity: u8,
    pub start: u64,
    pub end: u64,
}

/// What a sound holds, which decides how it is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// Kick, snare and hi-hat hits.
    Drums,
    /// One note at a time.
    Melody,
}

/// The notes of `audio` read as `reading`, in the order they start.
pub fn notes_of(audio: &DecodedAudio, reading: Reading) -> Vec<HeardNote> {
    if audio.sample_rate == 0 {
        return Vec::new();
    }
    let mono = mono(audio);
    let peak = mono.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
    if !peak.is_finite() || peak < 1e-4 {
        return Vec::new();
    }
    match reading {
        Reading::Drums => drum_hits(audio, &mono, peak),
        Reading::Melody => melody(audio, &mono, peak),
    }
}

pub(crate) fn mono(audio: &DecodedAudio) -> Vec<f32> {
    let channels = audio.channels.len().max(1) as f32;
    (0..audio.num_frames())
        .map(|frame| {
            let sum: f32 = audio
                .channels
                .iter()
                .map(|channel| channel.get(frame).copied().unwrap_or(0.0))
                .sum();
            let sample = sum / channels;
            if sample.is_finite() {
                sample
            } else {
                0.0
            }
        })
        .collect()
}

/// A velocity for a sound whose loudest sample is `level`, the loudest of the
/// whole file being `peak`.
fn velocity(level: f32, peak: f32) -> u8 {
    (40.0 + 87.0 * (level / peak).clamp(0.0, 1.0)).round() as u8
}

/// Where sounds begin, the file's own start among them when it is not silent.
fn attacks(audio: &DecodedAudio, mono: &[f32], peak: f32) -> Vec<usize> {
    let mut attacks: Vec<usize> = detect_onsets(audio, TransientSensitivity::DEFAULT)
        .into_iter()
        .map(|onset| onset as usize)
        .collect();
    let early = (audio.sample_rate as usize * 30 / 1_000).min(mono.len());
    let starts_sounding = mono[..early].iter().any(|s| s.abs() > peak * 0.1);
    if starts_sounding && attacks.first().is_none_or(|&first| first > early) {
        attacks.insert(0, 0);
    }
    attacks
}

/// The shares of a hit's energy below 150 Hz and above 5 kHz.
fn spectrum_shares(hit: &[f32], sample_rate: u32) -> (f32, f32) {
    const SIZE: usize = 4_096;
    let mut bins: Vec<Complex<f32>> = (0..SIZE)
        .map(|n| Complex::new(hit.get(n).copied().unwrap_or(0.0), 0.0))
        .collect();
    FftPlanner::new().plan_fft_forward(SIZE).process(&mut bins);
    let (mut low, mut high, mut all) = (0.0f32, 0.0f32, 0.0f32);
    for (index, bin) in bins.iter().take(SIZE / 2).enumerate().skip(1) {
        let frequency = index as f32 * sample_rate as f32 / SIZE as f32;
        let energy = bin.norm_sqr();
        all += energy;
        if frequency < 150.0 {
            low += energy;
        } else if frequency > 5_000.0 {
            high += energy;
        }
    }
    if all <= 0.0 {
        (0.0, 0.0)
    } else {
        (low / all, high / all)
    }
}

fn drum_hits(audio: &DecodedAudio, mono: &[f32], peak: f32) -> Vec<HeardNote> {
    let rate = audio.sample_rate;
    // A hit is judged by its first 60 ms, its attack and body.
    let judged = rate as usize * 60 / 1_000;
    let longest = rate as usize / 10;
    let attacks = attacks(audio, mono, peak);
    let mut notes = Vec::new();
    for (index, &start) in attacks.iter().enumerate() {
        let next = attacks.get(index + 1).copied().unwrap_or(mono.len());
        let hit = &mono[start..next.min(start + judged).min(mono.len())];
        if hit.is_empty() {
            continue;
        }
        let level = hit.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
        let (low, high) = spectrum_shares(hit, rate);
        let end = next.min(start + longest) as u64;
        let mut push = |pitch| {
            notes.push(HeardNote {
                pitch,
                velocity: velocity(level, peak),
                start: start as u64,
                end,
            })
        };
        // A kick and a hat struck together show both ends of the spectrum.
        if low >= 0.4 {
            push(KICK_NOTE);
            if high >= 0.3 {
                push(HAT_NOTE);
            }
        } else if high >= 0.6 {
            push(HAT_NOTE);
        } else {
            push(SNARE_NOTE);
        }
    }
    notes
}

/// `samples` brought to 48 kHz or less, with the rate and the factor. A
/// pitch is read over a fixed number of samples, which at 96 or 192 kHz is
/// too short a time for a low note.
pub(crate) fn for_pitch(samples: &[f32], sample_rate: u32) -> (Vec<f32>, f32, usize) {
    let factor = sample_rate.div_ceil(48_000).max(1) as usize;
    let low = samples
        .chunks(factor)
        .map(|chunk| chunk.iter().sum::<f32>() / chunk.len() as f32)
        .collect();
    (low, sample_rate as f32 / factor as f32, factor)
}

/// The pitch of `window` in hertz by the YIN method, if it has a clear one.
pub(crate) fn pitch_of(window: &[f32], sample_rate: f32) -> Option<f32> {
    const THRESHOLD: f32 = 0.15;
    let longest = ((sample_rate / 50.0) as usize).min(window.len() / 2);
    let shortest = ((sample_rate / 1_500.0) as usize).max(2);
    if longest <= shortest {
        return None;
    }
    let span = window.len() - longest;
    // The difference of the window with itself shifted, each against the mean
    // of those before it.
    let mut normalized = vec![1.0f32; longest];
    let mut sum = 0.0f32;
    for lag in 1..longest {
        let difference: f32 = (0..span)
            .map(|n| {
                let d = window[n] - window[n + lag];
                d * d
            })
            .sum();
        sum += difference;
        normalized[lag] = if sum > 0.0 {
            difference * lag as f32 / sum
        } else {
            1.0
        };
    }
    let mut lag = shortest;
    while lag < longest && normalized[lag] >= THRESHOLD {
        lag += 1;
    }
    if lag >= longest {
        return None;
    }
    while lag + 1 < longest && normalized[lag + 1] < normalized[lag] {
        lag += 1;
    }
    // A parabola through the minimum and its neighbours places it between
    // samples.
    let offset = if lag + 1 < longest {
        let (a, b, c) = (normalized[lag - 1], normalized[lag], normalized[lag + 1]);
        let curve = a - 2.0 * b + c;
        if curve.abs() > f32::EPSILON {
            (0.5 * (a - c) / curve).clamp(-1.0, 1.0)
        } else {
            0.0
        }
    } else {
        0.0
    };
    Some(sample_rate / (lag as f32 + offset))
}

fn note_of(frequency: f32) -> Option<u8> {
    let note = 69.0 + 12.0 * (frequency / 440.0).log2();
    (0.0..=127.0).contains(&note).then(|| note.round() as u8)
}

fn melody(audio: &DecodedAudio, mono: &[f32], peak: f32) -> Vec<HeardNote> {
    const WINDOW: usize = 2_048;
    let rate = audio.sample_rate;
    let hop = (rate as usize / 100).max(1);
    let (low, low_rate, factor) = for_pitch(mono, rate);
    // One reading every 10 ms, taken from the sound that follows it.
    let mut readings: Vec<(Option<u8>, f32)> = (0..mono.len())
        .step_by(hop)
        .map(|start| {
            let head = &mono[start..(start + hop).min(mono.len())];
            let level = head.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
            let heard = (level > peak * 0.05)
                .then(|| {
                    let from = (start / factor).min(low.len());
                    pitch_of(&low[from..(from + WINDOW).min(low.len())], low_rate)
                })
                .flatten()
                .and_then(note_of);
            (heard, level)
        })
        .collect();
    // A single reading unlike both its neighbours is a slip.
    for at in 1..readings.len().saturating_sub(1) {
        let (before, after) = (readings[at - 1].0, readings[at + 1].0);
        if before == after && readings[at].0 != before {
            readings[at].0 = before;
        }
    }
    let struck: Vec<usize> = detect_onsets(audio, TransientSensitivity::DEFAULT)
        .into_iter()
        .map(|onset| onset as usize / hop)
        .collect();
    // Notes shorter than 50 ms are passing readings.
    const SHORTEST: usize = 5;
    let mut notes = Vec::new();
    let mut from = 0;
    while from < readings.len() {
        let Some(pitch) = readings[from].0 else {
            from += 1;
            continue;
        };
        let mut to = from + 1;
        while to < readings.len()
            && readings[to].0 == Some(pitch)
            // The same pitch struck again is a second note.
            && !(to >= from + SHORTEST && struck.contains(&to))
        {
            to += 1;
        }
        if to - from >= SHORTEST {
            let level = readings[from..to]
                .iter()
                .fold(0.0f32, |peak, (_, level)| peak.max(*level));
            notes.push(HeardNote {
                pitch,
                velocity: velocity(level, peak),
                start: (from * hop) as u64,
                end: (to * hop).min(mono.len()) as u64,
            });
        }
        from = to;
    }
    notes
}

#[cfg(test)]
#[path = "audio_to_midi_tests.rs"]
mod tests;
