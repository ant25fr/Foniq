//! Rendering an Audio Clip to another length, one way per stretch mode.
//!
//! Everything here runs off the audio thread, on whole buffers.

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::clip_stretch::StretchMode;
use foniq_core::onset::{detect_onsets, TransientSensitivity};

use crate::time_stretch::{
    pitch_preserving_stretch_mono, pitch_preserving_stretch_transposed_checked, signalsmith_fine,
    stretch_to, wsola_stretch_stereo,
};

/// A change of length smaller than this is only trimmed or padded.
const SAME_LENGTH: f64 = 0.005;
/// The range one WSOLA pass covers; more is done in several passes.
const TONES_PASS: (f64, f64) = (0.5, 2.0);
/// Texture grain, in frames: about 90 ms at 48 kHz.
const GRAIN: usize = 4096;
/// Cross-fade into and out of a Beats slice, in seconds.
const SLICE_FADE_SECONDS: f64 = 0.002;
/// Slices shorter than this are joined to the one before, in seconds.
const SHORTEST_SLICE_SECONDS: f64 = 0.03;

/// `audio` rendered to `target_frames`, transposed by `semitones`. The flag
/// says the pitch change could not be made.
pub fn render_stretch(
    audio: &DecodedAudio,
    target_frames: usize,
    semitones: f32,
    mode: StretchMode,
) -> (DecodedAudio, bool) {
    // Re-Pitch plays at another speed: the speed is its pitch, and its own
    // transposition is set aside, as Live greys it out.
    let semitones = if mode == StretchMode::RePitch {
        0.0
    } else {
        semitones
    };
    let transposed = semitones.is_finite() && semitones.abs() >= f32::EPSILON;
    if audio.num_frames() == 0 || target_frames == 0 {
        return (silence(audio, target_frames), false);
    }
    match mode {
        StretchMode::Complex => {
            pitch_preserving_stretch_transposed_checked(audio, target_frames, semitones)
        }
        StretchMode::ComplexPro => {
            let same = same_length(audio, target_frames);
            if same && !transposed {
                (resized(audio, target_frames), false)
            } else {
                signalsmith_fine(
                    audio,
                    target_frames,
                    if transposed { semitones } else { 0.0 },
                )
            }
        }
        _ => {
            // These modes only change the length: the pitch moves first.
            let (shifted, pitch_lost) = if transposed {
                let (shifted, lost) = pitch_preserving_stretch_transposed_checked(
                    audio,
                    audio.num_frames(),
                    semitones,
                );
                (Some(shifted), lost)
            } else {
                (None, false)
            };
            let source = shifted.as_ref().unwrap_or(audio);
            let rendered = if same_length(source, target_frames) {
                resized(source, target_frames)
            } else {
                match mode {
                    StretchMode::Beats => beats(source, target_frames),
                    StretchMode::Tones => tones(source, target_frames),
                    StretchMode::Texture => texture(source, target_frames),
                    _ => stretch_to(source, target_frames),
                }
            };
            (rendered, pitch_lost)
        }
    }
}

fn same_length(audio: &DecodedAudio, target_frames: usize) -> bool {
    (target_frames as f64 / audio.num_frames() as f64 - 1.0).abs() < SAME_LENGTH
}

fn with_channels(audio: &DecodedAudio, channels: Vec<Vec<f32>>) -> DecodedAudio {
    DecodedAudio {
        channels,
        sample_rate: audio.sample_rate,
    }
}

fn silence(audio: &DecodedAudio, frames: usize) -> DecodedAudio {
    with_channels(audio, vec![vec![0.0; frames]; audio.channels.len()])
}

fn resized(audio: &DecodedAudio, frames: usize) -> DecodedAudio {
    let channels = audio
        .channels
        .iter()
        .map(|channel| {
            let mut channel = channel.clone();
            channel.resize(frames, 0.0);
            channel
        })
        .collect();
    with_channels(audio, channels)
}

/// Where the hits start, from the first frame on.
fn slice_starts(audio: &DecodedAudio) -> Vec<usize> {
    let frames = audio.num_frames();
    let shortest = (f64::from(audio.sample_rate) * SHORTEST_SLICE_SECONDS) as usize;
    let mut starts = vec![0];
    for onset in detect_onsets(audio, TransientSensitivity::DEFAULT) {
        let onset = onset as usize;
        let last = starts[starts.len() - 1];
        if onset >= last + shortest.max(1) && onset + shortest <= frames {
            starts.push(onset);
        }
    }
    starts
}

/// Each slice keeps its audio and moves to its new place. A longer room is
/// filled by running back and forth over the slice's second half, fading out,
/// and a shorter one cuts the slice's tail.
fn beats(audio: &DecodedAudio, target_frames: usize) -> DecodedAudio {
    let frames = audio.num_frames();
    let ratio = target_frames as f64 / frames as f64;
    let fade = ((f64::from(audio.sample_rate) * SLICE_FADE_SECONDS) as usize).max(1);
    let starts = slice_starts(audio);
    let mut channels = vec![vec![0.0f32; target_frames]; audio.channels.len()];
    for (index, &start) in starts.iter().enumerate() {
        let end = starts.get(index + 1).copied().unwrap_or(frames);
        let source_len = end - start;
        let from = ((start as f64 * ratio).round() as usize).min(target_frames);
        let to = ((end as f64 * ratio).round() as usize).min(target_frames);
        let room = to.saturating_sub(from);
        if source_len == 0 || room == 0 {
            continue;
        }
        let tail = (source_len / 2).max(1);
        for (channel, output) in audio.channels.iter().zip(channels.iter_mut()) {
            for offset in 0..room {
                let (position, level) = if offset < source_len {
                    (offset, 1.0)
                } else {
                    let past = offset - source_len;
                    let step = past % (2 * tail);
                    let back = if step < tail {
                        step
                    } else {
                        2 * tail - 1 - step
                    };
                    let level = 1.0 - past as f32 / (room - source_len) as f32;
                    (source_len - 1 - back, level)
                };
                // The first slice keeps its attack: nothing comes before it.
                let fade_in = if from == 0 {
                    1.0
                } else {
                    ((offset + 1) as f32 / fade as f32).min(1.0)
                };
                let fade_out = ((room - offset) as f32 / fade as f32).min(1.0);
                output[from + offset] = channel[start + position] * level * fade_in.min(fade_out);
            }
        }
    }
    with_channels(audio, channels)
}

/// Waveform-similarity overlap-add, in as many passes as the ratio needs.
fn tones(audio: &DecodedAudio, target_frames: usize) -> DecodedAudio {
    let ratio = target_frames as f64 / audio.num_frames() as f64;
    let (shortest, longest) = TONES_PASS;
    if ratio > longest || ratio < shortest {
        let step = ratio.clamp(shortest, longest);
        let half_way = ((audio.num_frames() as f64 * step).round() as usize).max(1);
        return tones(&tones_pass(audio, half_way), target_frames);
    }
    tones_pass(audio, target_frames)
}

fn tones_pass(audio: &DecodedAudio, target_frames: usize) -> DecodedAudio {
    let channels = match audio.channels.as_slice() {
        [left, right] => {
            let (left, right) = wsola_stretch_stereo(left, right, target_frames);
            vec![left, right]
        }
        channels => channels
            .iter()
            .map(|channel| pitch_preserving_stretch_mono(channel, target_frames))
            .collect(),
    };
    with_channels(audio, channels)
}

/// Overlapping grains read from around their place in the source, each moved
/// by a repeatable random amount so that no period stands out.
fn texture(audio: &DecodedAudio, target_frames: usize) -> DecodedAudio {
    let frames = audio.num_frames();
    // A grain needs two frames to be read from.
    if frames < 2 {
        return resized(audio, target_frames);
    }
    let ratio = target_frames as f64 / frames as f64;
    let grain = GRAIN.min(frames);
    let hop = (grain / 4).max(1);
    let mut channels = vec![vec![0.0f32; target_frames]; audio.channels.len()];
    let mut weights = vec![0.0f32; target_frames];
    let mut random = 0x2545_f491_4f6c_dd1d_u64;
    let window: Vec<f32> = (0..grain)
        .map(|n| {
            let phase = (n as f32 + 0.5) / grain as f32;
            0.5 - 0.5 * (std::f32::consts::TAU * phase).cos()
        })
        .collect();
    // Grains start before the first frame so that it is fully covered.
    let mut at = -((grain - hop) as isize);
    while at < target_frames as isize {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        let spread = (grain / 4) as isize;
        let jitter = (random % (2 * spread as u64 + 1)) as isize - spread;
        let centre = (at + grain as isize / 2) as f64 / ratio;
        let from = (centre as isize - grain as isize / 2 + jitter)
            .clamp(0, (frames - grain) as isize) as usize;
        for (n, &weight) in window.iter().enumerate() {
            let Ok(position) = usize::try_from(at + n as isize) else {
                continue;
            };
            if position >= target_frames {
                break;
            }
            weights[position] += weight;
            for (channel, output) in audio.channels.iter().zip(channels.iter_mut()) {
                output[position] += channel[from + n] * weight;
            }
        }
        at += hop as isize;
    }
    for channel in &mut channels {
        for (sample, &weight) in channel.iter_mut().zip(&weights) {
            if weight > f32::EPSILON {
                *sample /= weight;
            }
        }
    }
    with_channels(audio, channels)
}

#[cfg(test)]
#[path = "stretch_modes_tests.rs"]
mod tests;
