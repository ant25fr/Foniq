//! Zero crossings: where a cut can fall without a click. The search is short
//! and bounded, so it may run on the audio thread.

use foniq_core::audio_buffer::DecodedAudio;

/// How far a cut may move to find a crossing.
const REACH_SECONDS: f64 = 0.005;
/// The most frames looked at each way, whatever the file says its rate is.
const REACH_FRAMES: usize = 1_024;

/// Both channels together at `frame`.
fn level(audio: &DecodedAudio, frame: usize) -> f32 {
    audio.sample(0, frame) + audio.sample(1, frame)
}

/// Whether the signal is at zero at `frame`, or passes it just before.
fn crosses(audio: &DecodedAudio, frame: usize) -> bool {
    let here = level(audio, frame);
    if here == 0.0 {
        return true;
    }
    frame > 0 && {
        let before = level(audio, frame - 1);
        (before < 0.0 && here > 0.0) || (before > 0.0 && here < 0.0)
    }
}

/// The crossing nearest `position`, in source frames, or `position` itself
/// when none lies within reach. The sample's two ends stay where they are.
pub fn snap(audio: &DecodedAudio, position: f64) -> f64 {
    let frames = audio.num_frames();
    if !position.is_finite() || position <= 0.0 || position >= frames as f64 {
        return position;
    }
    let from = position.round() as usize;
    let reach = ((f64::from(audio.sample_rate) * REACH_SECONDS) as usize).min(REACH_FRAMES);
    for away in 0..=reach {
        let later = from.saturating_add(away);
        if later < frames && crosses(audio, later) {
            return later as f64;
        }
        if let Some(earlier) = from.checked_sub(away) {
            if earlier < frames && crosses(audio, earlier) {
                return earlier as f64;
            }
        }
    }
    position
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mono(data: Vec<f32>) -> DecodedAudio {
        DecodedAudio {
            channels: vec![data],
            sample_rate: 48_000,
        }
    }

    #[test]
    fn a_cut_moves_to_the_nearest_crossing() {
        // Positive up to 100, negative after.
        let audio = mono((0..200).map(|i| if i < 100 { 0.5 } else { -0.5 }).collect());
        assert_eq!(snap(&audio, 90.0), 100.0);
        assert_eq!(snap(&audio, 130.0), 100.0);
        assert_eq!(snap(&audio, 100.0), 100.0);
    }

    #[test]
    fn a_cut_with_no_crossing_in_reach_stays() {
        let audio = mono(vec![0.5; 4_000]);
        assert_eq!(snap(&audio, 2_000.0), 2_000.0);
        assert_eq!(snap(&audio, 0.0), 0.0);
        assert_eq!(snap(&audio, 4_000.0), 4_000.0);
        assert_eq!(snap(&mono(Vec::new()), 3.0), 3.0);
        assert!(snap(&audio, f64::NAN).is_nan());
    }
}
