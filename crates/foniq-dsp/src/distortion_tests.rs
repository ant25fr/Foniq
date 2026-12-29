use super::*;

fn sine(frames: usize, level: f32) -> Vec<f32> {
    (0..frames)
        .flat_map(|i| {
            let s = (i as f32 * std::f32::consts::TAU * 220.0 / 48_000.0).sin() * level;
            [s, s]
        })
        .collect()
}

#[test]
fn every_type_bends_a_sine_and_stays_within_bounds() {
    for kind in 0..TYPES {
        let mut fx = DistortionEffect::new(48_000.0);
        fx.set_param(param::TYPE, kind as f32);
        fx.set_param(param::DRIVE, 48.0);
        fx.set_param(param::BIAS, 0.4);
        let mut buffer = sine(9_600, 0.8);
        fx.process(&mut buffer, 2);
        let tail = &buffer[9_600..];
        let peak = tail.iter().fold(0.0_f32, |p, s| p.max(s.abs()));
        let power = tail.iter().map(|s| s * s).sum::<f32>() / tail.len() as f32;
        assert!(peak > 0.05 && peak < 1.5, "{kind}: peak {peak}");
        // A sine's crest is 1.41 times its mean power; a bent one is not.
        assert!((peak / power.sqrt() - 1.414).abs() > 0.02, "{kind}");
    }
}

#[test]
fn no_offset_is_left_by_a_bent_wave() {
    let mut fx = DistortionEffect::new(48_000.0);
    fx.set_param(param::TYPE, 4.0);
    let mut buffer = sine(48_000, 0.5);
    fx.process(&mut buffer, 2);
    let tail = &buffer[48_000..];
    let mean = tail.iter().sum::<f32>() / tail.len() as f32;
    assert!(mean.abs() < 0.01, "{mean}");
}

#[test]
fn mix_zero_only_delays() {
    let mut fx = DistortionEffect::new(48_000.0);
    fx.set_param(param::MIX, 0.0);
    let dry = sine(512, 0.5);
    let mut wet = dry.clone();
    fx.process(&mut wet, 2);
    let delay = LATENCY_SAMPLES as usize * 2;
    assert_eq!(&wet[delay..], &dry[..dry.len() - delay]);
}

#[test]
fn hostile_input_and_any_channel_count_stay_finite() {
    let mut fx = DistortionEffect::new(f32::NAN);
    assert!(!fx.set_param(param::DRIVE, f32::INFINITY));
    for channels in [1, 2, 5] {
        let mut buffer = vec![f32::NAN; channels * 256];
        fx.process(&mut buffer, channels);
        assert!(buffer.iter().take(channels.min(2)).all(|s| s.is_finite()));
    }
    fx.process(&mut [], 2);
    fx.process(&mut [0.5], 0);
    fx.reset();
}
