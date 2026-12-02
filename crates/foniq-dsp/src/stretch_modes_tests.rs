//! Tests of the stretch modes.

use super::*;

const SAMPLE_RATE: u32 = 48_000;

fn tone(frames: usize) -> DecodedAudio {
    let channel: Vec<f32> = (0..frames)
        .map(|n| (std::f32::consts::TAU * 220.0 * n as f32 / SAMPLE_RATE as f32).sin() * 0.5)
        .collect();
    DecodedAudio {
        channels: vec![channel.clone(), channel],
        sample_rate: SAMPLE_RATE,
    }
}

/// Short decaying bursts a quarter of a second apart.
fn hits(count: usize) -> DecodedAudio {
    let spacing = SAMPLE_RATE as usize / 4;
    let mut channel = vec![0.0f32; spacing * count];
    for hit in 0..count {
        for n in 0..2_400 {
            let decay = (-(n as f32) / 400.0).exp();
            let wave = if n % 12 < 6 { 0.8 } else { -0.8 };
            channel[hit * spacing + n] = wave * decay;
        }
    }
    DecodedAudio {
        channels: vec![channel],
        sample_rate: SAMPLE_RATE,
    }
}

#[test]
fn every_mode_gives_the_asked_length_and_channels_with_sound_in_it() {
    let source = tone(24_000);
    for mode in StretchMode::ALL {
        for target in [6_000, 12_000, 24_000, 48_000, 96_000] {
            for semitones in [0.0, 5.0] {
                let (rendered, _) = render_stretch(&source, target, semitones, mode);
                assert_eq!(rendered.num_frames(), target, "{mode} to {target}");
                assert_eq!(rendered.num_channels(), 2, "{mode}");
                assert!(
                    rendered.channels[0]
                        .iter()
                        .all(|sample| sample.is_finite() && sample.abs() < 2.0),
                    "{mode} to {target}"
                );
                assert!(
                    rendered.channels[0].iter().any(|sample| sample.abs() > 0.1),
                    "{mode} to {target} is silent"
                );
            }
        }
    }
}

#[test]
fn a_source_shorter_than_a_grain_still_renders() {
    for mode in StretchMode::ALL {
        for frames in [1, 2, 3, 100] {
            let (rendered, _) = render_stretch(&tone(frames), 250, 0.0, mode);
            assert_eq!(rendered.num_frames(), 250, "{mode} from {frames}");
        }
    }
}

#[test]
fn beats_moves_each_hit_to_its_new_place_without_changing_it() {
    let source = hits(4);
    let spacing = SAMPLE_RATE as usize / 4;

    let (rendered, _) = render_stretch(&source, spacing * 8, 0.0, StretchMode::Beats);

    // The second hit now starts twice as far in, sample for sample once past
    // the short fade into its slice.
    let starts = slice_starts(&source);
    assert!(starts.len() >= 3, "hits found at {starts:?}");
    let from = starts[1];
    for offset in 200..1_200 {
        assert_eq!(
            rendered.channels[0][from * 2 + offset],
            source.channels[0][from + offset]
        );
    }
}

#[test]
fn beats_keeps_the_first_attack() {
    let source = hits(2);

    let (rendered, _) = render_stretch(
        &source,
        source.num_frames() * 3 / 2,
        0.0,
        StretchMode::Beats,
    );

    assert_eq!(rendered.channels[0][0], source.channels[0][0]);
}

#[test]
fn re_pitch_sets_the_clip_s_transposition_aside() {
    let audio = tone(24_000);
    let (plain, _) = render_stretch(&audio, 36_000, 0.0, StretchMode::RePitch);
    let (transposed, lost) = render_stretch(&audio, 36_000, 7.0, StretchMode::RePitch);
    assert!(!lost);
    assert_eq!(plain.channels, transposed.channels);
}
