//! An Audio Clip's sound laid out as it plays, from its first frame to its
//! last: loop passes, reverse and Warp Markers written into the samples.

use foniq_core::audio_buffer::DecodedAudio;

use crate::state::UiClip;

/// What `clip` plays over its length, before its gain and fades.
pub(crate) fn played_audio(clip: &UiClip) -> DecodedAudio {
    render(clip, |_| 1.0)
}

/// What `clip` is heard as: its gain, fades and gain envelope written in too.
pub(crate) fn heard_audio(clip: &UiClip) -> DecodedAudio {
    let gain = clip.gain_db.linear();
    render(clip, |frame| {
        gain * clip.fades.gain_at(frame, clip.duration)
            * clip.gain_envelope.gain_at(frame, clip.duration)
    })
}

/// Whether `clip` sounds like anything other than its source file played
/// through its window and loop.
pub(crate) fn differs_from_its_source(clip: &UiClip) -> bool {
    clip.warped
        || !clip.warp_markers.is_empty()
        || clip.transpose.semitones() != 0
        || !clip.stretch.is_neutral()
        || clip.playback_direction != Default::default()
        || clip.gain_db != Default::default()
        || clip.fades.fade_in_frames() > 0
        || clip.fades.fade_out_frames() > 0
}

fn render(clip: &UiClip, level: impl Fn(u64) -> f32) -> DecodedAudio {
    let frames = clip.duration as usize;
    let mut channels = vec![vec![0.0f32; frames]; clip.audio.channels.len()];
    for frame in 0..frames {
        let at = clip.source_frame_position_at(frame as u64).max(0.0);
        let before = at.floor() as usize;
        let share = (at - before as f64) as f32;
        let level = level(frame as u64);
        for (source, output) in clip.audio.channels.iter().zip(channels.iter_mut()) {
            // Past the sample's end there is silence.
            let first = source.get(before).copied().unwrap_or(0.0);
            let next = source.get(before + 1).copied().unwrap_or(first);
            output[frame] = (first + (next - first) * share) * level;
        }
    }
    DecodedAudio {
        channels,
        sample_rate: clip.audio.sample_rate,
    }
}

#[cfg(test)]
#[path = "played_audio_tests.rs"]
mod tests;
