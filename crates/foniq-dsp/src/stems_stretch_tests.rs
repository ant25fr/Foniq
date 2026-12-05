//! The stereo image learnt stretch by stretch, more than two channels, and
//! a separation stopped on the way.

use super::*;

const RATE: u32 = 22_050;
const PAN: (f32, f32) = (1.0, 0.0);

fn sine(hz: f32, i: usize) -> f32 {
    (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin()
}

/// Signal to distortion ratio of `estimate` against `truth`, all channels.
fn sdr(truth: &DecodedAudio, estimate: &DecodedAudio) -> f32 {
    let (mut signal, mut error) = (0.0f64, 0.0f64);
    for (t, e) in truth.channels.iter().zip(&estimate.channels) {
        for (s, x) in t.iter().zip(e) {
            signal += f64::from(s * s);
            error += f64::from((s - x) * (s - x));
        }
    }
    (10.0 * (signal / error.max(1e-12)).log10()) as f32
}

/// Eight seconds: a centred voice and a guitar a fifth above it, hard left
/// for four seconds then hard right. Returns the mix, the voice and
/// the guitar.
fn moving_guitar() -> (DecodedAudio, DecodedAudio, DecodedAudio) {
    let frames = 8 * RATE as usize;
    let half = frames / 2;
    let (mut voice, mut guitar) = (vec![vec![0.0f32; frames]; 2], vec![vec![0.0f32; frames]; 2]);
    for i in 0..frames {
        let note = [330.0, 392.0, 440.0, 392.0][(i / (RATE as usize / 2)) % 4];
        let v = 0.12 * (sine(note, i) + 0.5 * sine(2.0 * note, i) + 0.3 * sine(3.0 * note, i));
        let g =
            0.12 * (sine(1.5 * note, i) + 0.6 * sine(3.0 * note, i) + 0.4 * sine(4.5 * note, i));
        voice[0][i] = v;
        voice[1][i] = v;
        let (l, r) = if i < half { PAN } else { (PAN.1, PAN.0) };
        guitar[0][i] = g * l;
        guitar[1][i] = g * r;
    }
    let mix = (0..2)
        .map(|c| (0..frames).map(|i| voice[c][i] + guitar[c][i]).collect())
        .collect();
    let audio = |channels| DecodedAudio {
        channels,
        sample_rate: RATE,
    };
    (audio(mix), audio(voice), audio(guitar))
}

#[test]
fn an_instrument_that_moves_is_followed_stretch_by_stretch() {
    let (mix, voice, guitar) = moving_guitar();
    let settings = Settings {
        wiener_seconds: 2.0,
        ..Settings::for_rate(RATE)
    };
    let whole = Settings {
        wiener_seconds: 0.0,
        ..settings
    };
    let by_stretch = separate_with(&mix, settings, |_| {});
    let at_once = separate_with(&mix, whole, |_| {});
    // The voice is Vocals, the guitar Other.
    let now = [sdr(&voice, &by_stretch[2]), sdr(&guitar, &by_stretch[3])];
    let before = [sdr(&voice, &at_once[2]), sdr(&guitar, &at_once[3])];
    // Learnt over the whole clip, the guitar's image is wide and Other
    // takes a little of the voice: 7.3 dB against 8.0 stretch by stretch.
    assert!(now[1] > before[1] + 0.5, "other {now:?} {before:?}");
    assert!(now[0] > before[0] - 0.1, "vocals {now:?} {before:?}");
    // The stems still add up to the mix.
    for c in 0..2 {
        for i in (0..mix.num_frames()).step_by(97) {
            let sum: f32 = by_stretch.iter().map(|stem| stem.channels[c][i]).sum();
            assert!((sum - mix.channels[c][i]).abs() < 1e-3);
        }
    }
}

#[test]
fn each_pair_of_channels_is_separated_on_its_own() {
    let frames = RATE as usize;
    let channel = |hz: f32| (0..frames).map(|i| 0.3 * sine(hz, i)).collect::<Vec<f32>>();
    let source = DecodedAudio {
        channels: vec![
            channel(55.0),
            channel(55.0),
            vec![0.0; frames],
            channel(3_000.0),
            channel(900.0),
        ],
        sample_rate: RATE,
    };
    let stems = separate(&source, |_| {});
    for stem in &stems {
        assert_eq!(stem.channels.len(), 5);
        assert_eq!(stem.num_frames(), frames);
    }
    for c in 0..5 {
        let worst = (0..frames)
            .map(|i| {
                let sum: f32 = stems.iter().map(|stem| stem.channels[c][i]).sum();
                (sum - source.channels[c][i]).abs()
            })
            .fold(0.0f32, f32::max);
        assert!(worst < 1e-3, "channel {c}: {worst}");
    }
    // The third channel is silent: none of the second's sound lands there.
    assert!(stems
        .iter()
        .all(|stem| stem.channels[2].iter().all(|s| s.abs() < 1e-4)));
}

#[test]
fn a_separation_stops_when_asked() {
    let (mix, _, _) = moving_guitar();
    let mut heard = 0;
    let stopped = separate_until(&mix, Settings::for_rate(RATE), |done| {
        heard += 1;
        done < 0.2
    });
    assert!(stopped.is_none());
    assert!(heard < 40, "{heard}");
}
