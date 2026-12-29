use super::*;

const SR: f32 = 48_000.0;

fn tone(hz: f32, seconds: f32) -> Vec<f32> {
    (0..(SR * seconds) as usize)
        .flat_map(|i| {
            let s = (i as f32 * std::f32::consts::TAU * hz / SR).sin() * 0.6;
            [s, s]
        })
        .collect()
}

/// The pitch of the left channel's second half, from its rising crossings.
fn pitch_of(stereo: &[f32]) -> f32 {
    let left: Vec<f32> = stereo.iter().step_by(2).copied().collect();
    let tail = &left[left.len() / 2..];
    let rises: Vec<f32> = tail
        .windows(2)
        .enumerate()
        .filter(|(_, w)| w[0] <= 0.0 && w[1] > 0.0)
        .map(|(i, w)| i as f32 + w[0] / (w[0] - w[1]))
        .collect();
    let spans = (rises.len() - 1) as f32;
    SR / ((rises[rises.len() - 1] - rises[0]) / spans)
}

#[test]
fn notes_are_pulled_to_the_nearest_note_of_the_scale() {
    // C major: C# goes to C or D, F# to F or G, a sharp A back to A.
    assert_eq!(correction(61.0, 0, 0).abs(), 1.0);
    assert!((correction(69.3, 0, 0) + 0.3).abs() < 1e-4);
    assert!((correction(68.8, 0, 2) - 0.2).abs() < 1e-4);
}

#[test]
fn a_relative_key_needs_no_transposition() {
    assert_eq!(transposition((9, true), (0, false)), 0);
    assert_eq!(transposition((0, false), (2, false)), 2);
    assert_eq!(transposition((0, false), (10, false)), -2);
    assert_eq!(transposition((4, true), (9, true)), 5);
}

#[test]
fn a_flat_voice_comes_out_in_tune() {
    let mut fx = KeyMatchEffect::new(SR);
    fx.set_param(param::SPEED, 0.0);
    // 40 cents under A 440.
    let mut buffer = tone(440.0 * 2.0_f32.powf(-0.4 / 12.0), 2.0);
    for block in buffer.chunks_mut(512) {
        fx.process(block, 2);
    }
    let heard = pitch_of(&buffer);
    let cents = 1_200.0 * (heard / 440.0).log2();
    assert!(cents.abs() < 8.0, "{heard} Hz, {cents} cents off");
}

#[test]
fn amount_zero_leaves_the_signal_only_delayed() {
    let mut fx = KeyMatchEffect::new(SR);
    fx.set_param(param::AMOUNT, 0.0);
    let dry = tone(431.0, 0.5);
    let mut wet = dry.clone();
    fx.process(&mut wet, 2);
    let delay = fx.latency_samples() as usize * 2;
    for (out, input) in wet[delay..].iter().zip(&dry) {
        assert!((out - input).abs() < 1e-3);
    }
}

#[test]
fn the_key_of_the_sidechain_replaces_the_one_set_by_hand() {
    let mut fx = KeyMatchEffect::new(SR);
    // A D major arpeggio on the other track.
    let key: Vec<f32> = [293.66, 369.99, 440.0, 293.66, 440.0, 369.99]
        .iter()
        .flat_map(|&hz| tone(hz, 1.0))
        .collect();
    for block in key.chunks(1024) {
        let mut quiet = vec![0.0; block.len()];
        let inputs = [ExternalInputBlock {
            id: KEY_FROM,
            channels: 2,
            samples: block,
            connected: true,
        }];
        fx.process_with_inputs(&mut quiet, 2, &inputs);
    }
    let reading = fx.take_key_reading().expect("a reading");
    assert_eq!(reading.tonic_and_mode(), Some((2, false)));
    assert_eq!(reading.confidence, 255);
    // Unplugged, the card's own key is back.
    fx.process(&mut [0.0; 64], 2);
    let reading = fx.take_key_reading().expect("a reading");
    assert_eq!(reading.tonic_and_mode(), Some((0, false)));
}

#[test]
fn any_block_shape_and_hostile_input_stay_finite() {
    let mut fx = KeyMatchEffect::new(SR);
    fx.set_param(param::MODE, 1.0);
    fx.set_param(param::SPEED, f32::NAN);
    for channels in [1, 2, 6] {
        let mut buffer = vec![f32::NAN; channels * 1_000];
        buffer[0] = f32::INFINITY;
        fx.process(&mut buffer, channels);
        assert!(buffer.iter().take(channels.min(2)).all(|s| s.is_finite()));
    }
    fx.process(&mut [], 2);
    fx.process(&mut [0.5], 0);
    fx.reset();
}

#[test]
fn the_dry_side_of_the_mix_is_in_time_with_the_wet_one() {
    let mut fx = KeyMatchEffect::new(SR);
    fx.set_param(param::MIX, 0.0);
    let dry = tone(431.0, 0.2);
    let mut out = dry.clone();
    fx.process(&mut out, 2);
    let delay = fx.latency_samples() as usize * 2;
    assert!(out[..delay].iter().all(|s| *s == 0.0));
    assert_eq!(&out[delay..], &dry[..dry.len() - delay]);
}

#[test]
fn nothing_is_moved_while_the_other_track_has_given_no_key() {
    let mut fx = KeyMatchEffect::new(SR);
    fx.set_param(param::SPEED, 0.0);
    // C sharp, out of the C major set by hand.
    let mut buffer = tone(277.18, 0.5);
    let silent = vec![0.0; buffer.len()];
    let inputs = [ExternalInputBlock {
        id: KEY_FROM,
        channels: 2,
        samples: &silent,
        connected: true,
    }];
    fx.process_with_inputs(&mut buffer, 2, &inputs);
    assert_eq!(fx.applied, 0.0);
}
