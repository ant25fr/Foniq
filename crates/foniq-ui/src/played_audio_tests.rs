//! Tests of an Audio Clip laid out as it plays.

use std::sync::Arc;

use foniq_core::track::{ClipGainDb, ClipPlaybackDirection};

use super::*;

/// A Clip over a ramp whose samples are their own frame numbers.
fn ramp_clip() -> UiClip {
    let mut clip = UiClip::test_clip(0, 4);
    clip.audio = Arc::new(DecodedAudio {
        channels: vec![(0..8).map(|frame| frame as f32).collect()],
        sample_rate: 48_000,
    });
    clip.source_offset = 0;
    clip.start_marker = 2;
    clip.duration = 4;
    clip
}

#[test]
fn a_plain_clip_plays_its_window_from_the_start_marker() {
    let clip = ramp_clip();

    assert_eq!(played_audio(&clip).channels[0], [2.0, 3.0, 4.0, 5.0]);
    assert!(!differs_from_its_source(&clip));
}

#[test]
fn loop_passes_and_reverse_are_written_out() {
    let mut clip = ramp_clip();
    clip.start_marker = 0;
    clip.loop_enabled = true;
    clip.loop_start = 0;
    clip.loop_end = 2;
    assert_eq!(played_audio(&clip).channels[0], [0.0, 1.0, 0.0, 1.0]);

    clip.playback_direction = ClipPlaybackDirection::Reverse;

    assert_eq!(played_audio(&clip).channels[0], [1.0, 0.0, 1.0, 0.0]);
    assert!(differs_from_its_source(&clip));
}

#[test]
fn what_is_heard_carries_the_gain() {
    let mut clip = ramp_clip();
    clip.gain_db = ClipGainDb::new(-6.0).unwrap();

    let heard = heard_audio(&clip);

    assert!((heard.channels[0][1] - 3.0 * clip.gain_db.linear()).abs() < 1e-6);
    assert!(differs_from_its_source(&clip));
}

#[test]
fn past_the_sample_s_end_there_is_silence() {
    let mut clip = ramp_clip();
    clip.start_marker = 6;

    assert_eq!(played_audio(&clip).channels[0], [6.0, 7.0, 0.0, 0.0]);
}
