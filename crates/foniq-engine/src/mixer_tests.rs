//! Mixer tests: pan laws, clip rendering and loops.

use super::*;
use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::id::ClipId;
use std::sync::Arc;

fn make_test_audio(frames: usize, value: f32) -> Arc<DecodedAudio> {
    Arc::new(DecodedAudio {
        channels: vec![vec![value; frames], vec![value; frames]],
        sample_rate: 44_100,
    })
}

#[test]
fn pan_law_hard_left() {
    let (l, r) = equal_power_pan(0.0);
    assert!((l - 1.0).abs() < 1e-6);
    assert!(r.abs() < 1e-6);
}

#[test]
fn channels_beyond_the_stereo_pair_skip_the_pan_gain() {
    let (left, right) = equal_power_pan(1.0);
    // A hard-right pan must not tilt a wider channel's later channels.
    assert_eq!(crate::mixer::post_fader_pan_gain(left, right, 4, 0), left);
    assert_eq!(crate::mixer::post_fader_pan_gain(left, right, 4, 1), right);
    assert_eq!(
        crate::mixer::post_fader_pan_gain(left, right, 4, 2),
        1.0,
        "channel 3 must pass the pan untouched, not ride the right gain"
    );
    assert_eq!(crate::mixer::post_fader_pan_gain(left, right, 4, 3), 1.0);
    // Mono skips the pan entirely; stereo keeps its pair.
    assert_eq!(crate::mixer::post_fader_pan_gain(left, right, 1, 0), 1.0);
    assert_eq!(crate::mixer::post_fader_pan_gain(left, right, 2, 1), right);
}

#[test]
fn pan_law_hard_right() {
    let (l, r) = equal_power_pan(1.0);
    assert!(l.abs() < 1e-6);
    assert!((r - 1.0).abs() < 1e-6);
}

#[test]
fn pan_law_center() {
    let (l, r) = equal_power_pan(0.5);
    let expected = std::f32::consts::FRAC_1_SQRT_2; // ~0.707
    assert!((l - expected).abs() < 1e-6);
    assert!((r - expected).abs() < 1e-6);
}

#[test]
fn balance_law_passes_center_at_unity() {
    assert_eq!(balance_pan(0.5), (1.0, 1.0));
    assert_eq!(balance_pan(0.0), (1.0, 0.0));
    assert_eq!(balance_pan(1.0), (0.0, 1.0));
    let (l, r) = balance_pan(0.25);
    assert_eq!(l, 1.0);
    assert!((r - 0.5).abs() < 1e-6);
}

#[test]
fn pan_law_clamps_out_of_range() {
    let (l, r) = equal_power_pan(-0.5);
    assert!((l - 1.0).abs() < 1e-6);
    assert!(r.abs() < 1e-6);

    let (l, r) = equal_power_pan(1.5);
    assert!(l.abs() < 1e-6);
    assert!((r - 1.0).abs() < 1e-6);
}

#[test]
fn single_clip_render() {
    let audio = make_test_audio(64, 0.5);
    let mut track = EngineTrack::new(TrackId::new());
    track.playback_source.push_audio_clip(EngineClip {
        gain_envelope: Default::default(),
        muted: false,
        tempo_rate: 1.0,
        follows_tempo: false,
        audition: false,
        id: ClipId::new(),
        audio,
        position: 0,
        source_offset: 0,
        start_marker: 0,
        duration: 64,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 0,
        linear_gain: 1.0,
        fades: Default::default(),
        playback_direction: Default::default(),
        warp_markers: Default::default(),
    });

    let rendered = track.render(0, 8, 2, None);
    assert!(rendered);

    // Check that samples were written
    for sample in &track.mix_buffer[..16] {
        assert!((sample - 0.5).abs() < 1e-6);
    }
}

#[test]
fn clip_with_offset() {
    let audio = Arc::new(DecodedAudio {
        channels: vec![
            (0..64).map(|i| i as f32 / 64.0).collect(),
            (0..64).map(|i| i as f32 / 64.0).collect(),
        ],
        sample_rate: 44_100,
    });

    let mut track = EngineTrack::new(TrackId::new());
    track.playback_source.push_audio_clip(EngineClip {
        gain_envelope: Default::default(),
        muted: false,
        tempo_rate: 1.0,
        follows_tempo: false,
        audition: false,
        id: ClipId::new(),
        audio: audio.clone(),
        position: 0,
        source_offset: 10,
        start_marker: 10,
        duration: 20,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 0,
        linear_gain: 1.0,
        fades: Default::default(),
        playback_direction: Default::default(),
        warp_markers: Default::default(),
    });

    let rendered = track.render(0, 4, 2, None);
    assert!(rendered);

    // First frame should come from source_offset 10
    let expected = audio.sample(0, 10);
    assert!((track.mix_buffer[0] - expected).abs() < 1e-6);
}

#[test]
fn no_clips_returns_false() {
    let mut track = EngineTrack::new(TrackId::new());
    let rendered = track.render(0, 8, 2, None);
    assert!(!rendered);
}

#[test]
fn any_solo_detection() {
    let mut tracks = vec![
        Box::new(EngineTrack::new(TrackId::new())),
        Box::new(EngineTrack::new(TrackId::new())),
    ];
    assert!(!any_solo(&tracks));

    tracks[1].solo = true;
    assert!(any_solo(&tracks));
}

#[test]
fn clip_not_active_before_position() {
    let audio = make_test_audio(100, 0.5);
    let clip = EngineClip {
        gain_envelope: Default::default(),
        muted: false,
        tempo_rate: 1.0,
        follows_tempo: false,
        audition: false,
        id: ClipId::new(),
        audio,
        position: 100,
        source_offset: 0,
        start_marker: 0,
        duration: 50,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 0,
        linear_gain: 1.0,
        fades: Default::default(),
        playback_direction: Default::default(),
        warp_markers: Default::default(),
    };
    // Requesting frames 0..50 — clip starts at 100, not active
    assert!(!clip.is_active(0, 50));
}

#[test]
fn clip_active_when_overlapping() {
    let audio = make_test_audio(100, 0.5);
    let clip = EngineClip {
        gain_envelope: Default::default(),
        muted: false,
        tempo_rate: 1.0,
        follows_tempo: false,
        audition: false,
        id: ClipId::new(),
        audio,
        position: 40,
        source_offset: 0,
        start_marker: 0,
        duration: 50,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 0,
        linear_gain: 1.0,
        fades: Default::default(),
        playback_direction: Default::default(),
        warp_markers: Default::default(),
    };
    // Requesting frames 30..60 — clip is at 40..90, overlaps
    assert!(clip.is_active(30, 30));
}

#[test]
fn clip_loop_renders_audio_past_source() {
    let audio = make_test_audio(100, 0.5);
    let mut track = EngineTrack::new(TrackId::new());
    track.playback_source.push_audio_clip(EngineClip {
        gain_envelope: Default::default(),
        muted: false,
        tempo_rate: 1.0,
        follows_tempo: false,
        audition: false,
        id: ClipId::new(),
        audio,
        position: 0,
        source_offset: 0,
        start_marker: 0,
        duration: 200,
        loop_enabled: true,
        loop_start: 0,
        loop_end: 100,
        linear_gain: 1.0,
        fades: Default::default(),
        playback_direction: Default::default(),
        warp_markers: Default::default(),
    });

    // Render frames 100..108 (in looped region, past source length)
    let rendered = track.render(100, 8, 2, None);
    assert!(rendered);

    // Output should be source audio (0.5), not silence
    for (i, sample) in track.mix_buffer[..16].iter().enumerate() {
        assert!(
            (sample - 0.5).abs() < 1e-6,
            "sample {i}: expected 0.5, got {sample}"
        );
    }
}

#[test]
fn clip_loop_wraps_correctly() {
    // Source: 100 frames with ascending values 0.0..0.99
    let audio = Arc::new(DecodedAudio {
        channels: vec![
            (0..100).map(|i| i as f32 / 100.0).collect(),
            (0..100).map(|i| i as f32 / 100.0).collect(),
        ],
        sample_rate: 44_100,
    });

    let mut track = EngineTrack::new(TrackId::new());
    track.playback_source.push_audio_clip(EngineClip {
        gain_envelope: Default::default(),
        muted: false,
        tempo_rate: 1.0,
        follows_tempo: false,
        audition: false,
        id: ClipId::new(),
        audio: audio.clone(),
        position: 0,
        source_offset: 0,
        start_marker: 0,
        duration: 250,
        loop_enabled: true,
        loop_start: 0,
        loop_end: 100,
        linear_gain: 1.0,
        fades: Default::default(),
        playback_direction: Default::default(),
        warp_markers: Default::default(),
    });

    // Render all 250 frames
    let rendered = track.render(0, 250, 2, None);
    assert!(rendered);

    // frame 150 should wrap to source frame 50 (150 % 100 = 50)
    let val_150 = track.mix_buffer[150 * 2]; // left channel
    let expected_50 = audio.sample(0, 50);
    assert!(
        (val_150 - expected_50).abs() < 1e-6,
        "frame 150: expected {expected_50} (same as frame 50), got {val_150}",
    );

    // frame 200 should wrap to source frame 0 (200 % 100 = 0)
    let val_200 = track.mix_buffer[200 * 2];
    let expected_0 = audio.sample(0, 0);
    assert!(
        (val_200 - expected_0).abs() < 1e-6,
        "frame 200: expected {expected_0} (same as frame 0), got {val_200}",
    );
}

#[test]
fn clip_loop_with_source_offset() {
    // Source: 100 frames ascending
    let audio = Arc::new(DecodedAudio {
        channels: vec![
            (0..100).map(|i| i as f32 / 100.0).collect(),
            (0..100).map(|i| i as f32 / 100.0).collect(),
        ],
        sample_rate: 44_100,
    });

    let mut track = EngineTrack::new(TrackId::new());
    track.playback_source.push_audio_clip(EngineClip {
        gain_envelope: Default::default(),
        muted: false,
        tempo_rate: 1.0,
        follows_tempo: false,
        audition: false,
        id: ClipId::new(),
        audio: audio.clone(),
        position: 0,
        source_offset: 20,
        start_marker: 20,
        duration: 200,
        loop_enabled: true,
        loop_start: 20,
        loop_end: 100,
        linear_gain: 1.0,
        fades: Default::default(),
        playback_direction: Default::default(),
        warp_markers: Default::default(),
    });

    let rendered = track.render(0, 200, 2, None);
    assert!(rendered);

    // First frame maps to source frame 20
    let val_0 = track.mix_buffer[0];
    assert!(
        (val_0 - audio.sample(0, 20)).abs() < 1e-6,
        "frame 0: expected source[20]={}, got {}",
        audio.sample(0, 20),
        val_0
    );

    // frame 80: source_offset + 80 = 100 which is >= loop_end (100)
    // wraps: loop_start + (100 - loop_start) % loop_len = 20 + (100 - 20) % 80 = 20 + 0 = 20
    let val_80 = track.mix_buffer[80 * 2];
    assert!(
        (val_80 - audio.sample(0, 20)).abs() < 1e-6,
        "frame 80: expected source[20]={}, got {}",
        audio.sample(0, 20),
        val_80
    );
}

#[test]
fn clip_start_plays_once_before_loop_start_repeats() {
    let audio = Arc::new(DecodedAudio {
        channels: vec![
            (0..100).map(|frame| frame as f32 / 100.0).collect(),
            (0..100).map(|frame| frame as f32 / 100.0).collect(),
        ],
        sample_rate: 44_100,
    });
    let mut track = EngineTrack::new(TrackId::new());
    track.playback_source.push_audio_clip(EngineClip {
        gain_envelope: Default::default(),
        muted: false,
        tempo_rate: 1.0,
        follows_tempo: false,
        audition: false,
        id: ClipId::new(),
        audio: Arc::clone(&audio),
        position: 0,
        source_offset: 0,
        start_marker: 10,
        duration: 60,
        loop_enabled: true,
        loop_start: 20,
        loop_end: 40,
        linear_gain: 1.0,
        fades: Default::default(),
        playback_direction: Default::default(),
        warp_markers: Default::default(),
    });

    assert!(track.render(0, 40, 2, None));
    assert!((track.mix_buffer[0] - audio.sample(0, 10)).abs() < 1e-6);
    assert!((track.mix_buffer[10 * 2] - audio.sample(0, 20)).abs() < 1e-6);
    assert!((track.mix_buffer[30 * 2] - audio.sample(0, 20)).abs() < 1e-6);
}

#[test]
fn clip_start_does_not_read_past_source_end_without_looping() {
    let audio = Arc::new(DecodedAudio {
        channels: vec![vec![1.0; 100], vec![1.0; 100]],
        sample_rate: 44_100,
    });
    let mut track = EngineTrack::new(TrackId::new());
    track.playback_source.push_audio_clip(EngineClip {
        gain_envelope: Default::default(),
        muted: false,
        tempo_rate: 1.0,
        follows_tempo: false,
        audition: false,
        id: ClipId::new(),
        audio,
        position: 0,
        source_offset: 10,
        start_marker: 20,
        duration: 20,
        loop_enabled: false,
        loop_start: 10,
        loop_end: 30,
        linear_gain: 1.0,
        fades: Default::default(),
        playback_direction: Default::default(),
        warp_markers: Default::default(),
    });

    assert!(track.render(0, 20, 2, None));
    assert_eq!(track.mix_buffer[9 * 2], 1.0);
    assert_eq!(track.mix_buffer[10 * 2], 0.0);
}

#[test]
fn clip_no_loop_silence_past_source() {
    let audio = make_test_audio(100, 0.5);
    let mut track = EngineTrack::new(TrackId::new());
    track.playback_source.push_audio_clip(EngineClip {
        gain_envelope: Default::default(),
        muted: false,
        tempo_rate: 1.0,
        follows_tempo: false,
        audition: false,
        id: ClipId::new(),
        audio,
        position: 0,
        source_offset: 0,
        start_marker: 0,
        duration: 200,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 0,
        linear_gain: 1.0,
        fades: Default::default(),
        playback_direction: Default::default(),
        warp_markers: Default::default(),
    });

    // Render frames 100..108 (past source, no loop)
    let rendered = track.render(100, 8, 2, None);
    assert!(rendered); // clip is still "active" (duration=200)

    // Output should be silence since DecodedAudio returns 0.0 for out-of-bounds
    for (i, sample) in track.mix_buffer[..16].iter().enumerate() {
        assert!(
            sample.abs() < 1e-6,
            "sample {i}: expected silence, got {sample}"
        );
    }
}

#[test]
fn arrangement_loop_wraps_mid_block_within_clip() {
    // Simulate the reported "double beat" bug: a clip that extends
    // past the arrangement loop end. Before the fix, the mixer
    // rendered the clip's audio past loop_end in the block that
    // straddled the boundary. With the loop-region wrap, frames
    // past loop_end are re-mapped to the start of the loop so
    // playback stays inside the bar.
    let audio = Arc::new(DecodedAudio {
        // Ramp from 0.0..1.0 so we can tell positions apart.
        channels: vec![
            (0..200).map(|i| i as f32 / 200.0).collect(),
            (0..200).map(|i| i as f32 / 200.0).collect(),
        ],
        sample_rate: 44_100,
    });
    let mut track = EngineTrack::new(TrackId::new());
    track.playback_source.push_audio_clip(EngineClip {
        gain_envelope: Default::default(),
        muted: false,
        tempo_rate: 1.0,
        follows_tempo: false,
        audition: false,
        id: ClipId::new(),
        audio: Arc::clone(&audio),
        position: 0,
        source_offset: 0,
        start_marker: 0,
        duration: 200,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 0,
        linear_gain: 1.0,
        fades: Default::default(),
        playback_direction: Default::default(),
        warp_markers: Default::default(),
    });

    // Loop is [0, 100), clip extends to 200.
    // Render a block that crosses loop_end (pos=90, 20 frames -> 90..110).
    let rendered = track.render(90, 20, 2, Some((0, 100)));
    assert!(rendered);

    // Frames 0..10 (global 90..100) should read source[90..100].
    for f in 0..10 {
        let expected = (90 + f) as f32 / 200.0;
        let got = track.mix_buffer[f * 2];
        assert!(
            (got - expected).abs() < 1e-6,
            "pre-wrap frame {f}: expected {expected}, got {got}",
        );
    }
    // Frames 10..20 (global 100..110) should have wrapped to source[0..10],
    // NOT source[100..110]. This is the regression the fix prevents.
    for f in 10..20 {
        let expected = (f - 10) as f32 / 200.0;
        let got = track.mix_buffer[f * 2];
        assert!(
            (got - expected).abs() < 1e-6,
            "post-wrap frame {f}: expected source[{}]={}, got {} \
             (would be {} without the fix)",
            f - 10,
            expected,
            got,
            (90 + f) as f32 / 200.0,
        );
    }
}

#[test]
fn arrangement_loop_without_crossing_is_unchanged() {
    // When the block doesn't cross the loop boundary, behaviour
    // should be identical to rendering without a loop.
    let audio = Arc::new(DecodedAudio {
        channels: vec![
            (0..100).map(|i| i as f32 / 100.0).collect(),
            (0..100).map(|i| i as f32 / 100.0).collect(),
        ],
        sample_rate: 44_100,
    });
    let mut track = EngineTrack::new(TrackId::new());
    track.playback_source.push_audio_clip(EngineClip {
        gain_envelope: Default::default(),
        muted: false,
        tempo_rate: 1.0,
        follows_tempo: false,
        audition: false,
        id: ClipId::new(),
        audio,
        position: 0,
        source_offset: 0,
        start_marker: 0,
        duration: 100,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 0,
        linear_gain: 1.0,
        fades: Default::default(),
        playback_direction: Default::default(),
        warp_markers: Default::default(),
    });
    let rendered = track.render(10, 20, 2, Some((0, 100)));
    assert!(rendered);
    for f in 0..20 {
        let expected = (10 + f) as f32 / 100.0;
        let got = track.mix_buffer[f * 2];
        assert!(
            (got - expected).abs() < 1e-6,
            "frame {f}: expected {expected}, got {got}",
        );
    }
}

#[test]
fn audio_past_the_arrangement_loop_plays_where_it_is() {
    // A playhead started past the loop end plays on: what it reads is
    // there, not wrapped back into the loop.
    let mut track = EngineTrack::new(TrackId::new());
    track.playback_source.push_audio_clip(EngineClip {
        gain_envelope: Default::default(),
        muted: false,
        tempo_rate: 1.0,
        follows_tempo: false,
        audition: false,
        id: ClipId::new(),
        audio: make_test_audio(64, 0.5),
        position: 200,
        source_offset: 0,
        start_marker: 0,
        duration: 64,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 0,
        linear_gain: 1.0,
        fades: Default::default(),
        playback_direction: Default::default(),
        warp_markers: Default::default(),
    });
    for loop_end in [100, 200] {
        assert!(track.render(200, 8, 2, Some((0, loop_end))));
        assert_eq!(&track.mix_buffer[..16], &[0.5; 16]);
    }
}
