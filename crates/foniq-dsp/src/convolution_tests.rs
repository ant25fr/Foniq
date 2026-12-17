use super::*;

const RATE: f32 = 8_000.0;

/// An impulse through the device, Mix full wet, `frames` long.
fn impulse_through(effect: &mut ConvolutionEffect, frames: usize) -> Vec<f32> {
    let mut buffer = vec![0.0f32; frames * 2];
    buffer[0] = 1.0;
    buffer[1] = 1.0;
    for block in buffer.chunks_mut(2 * 37) {
        effect.process(block, 2);
    }
    buffer.iter().step_by(2).copied().collect()
}

fn wet(edits: &[(usize, f32)]) -> ConvolutionEffect {
    let mut effect = ConvolutionEffect::new(RATE);
    effect.set_param(param::MIX, 1.0);
    effect.set_param(param::PRE_DELAY, 0.0);
    for &(index, value) in edits {
        effect.set_param(index, value);
    }
    // Settle the response and the smoothed gains.
    let mut silence = vec![0.0f32; 2 * RATE as usize];
    effect.process(&mut silence, 2);
    effect.reset();
    effect
}

#[test]
fn the_device_plays_its_impulse_response_exactly_and_without_latency() {
    let mut effect = wet(&[]);
    let heard = impulse_through(&mut effect, 12_000);
    // The response as the device built it, through its flat EQ.
    let mut expected: Vec<f32> = (0..12_000).map(|i| effect.tap(0, i)).collect();
    let [low, mid, high] = &mut effect.eq[0];
    for sample in &mut expected {
        *sample = high.process(mid.process(low.process(*sample)));
    }
    // At Width one the left output is the left response alone.
    let largest = expected.iter().fold(0f32, |m, s| m.max(s.abs()));
    assert!(largest > 1e-3);
    for (index, sample) in heard.iter().enumerate() {
        let want = expected[index];
        assert!(
            (sample - want).abs() < 1e-3 * largest + 1e-6,
            "frame {index}: {sample} vs {want}"
        );
    }
}

#[test]
fn pre_delay_moves_the_response_later() {
    let mut effect = wet(&[(param::PRE_DELAY, 100.0), (param::SPACE, 5.0)]);
    let heard = impulse_through(&mut effect, 4_000);
    let first = heard.iter().position(|s| s.abs() > 1e-6).unwrap();
    // 100 ms at 8 kHz; the plate's response starts from nothing.
    assert!((800..=802).contains(&first), "{first}");
}

#[test]
fn a_dry_mix_passes_the_signal_untouched() {
    let mut effect = wet(&[(param::MIX, 0.0)]);
    let heard = impulse_through(&mut effect, 2_000);
    assert!((heard[0] - 1.0).abs() < 1e-4);
    assert!(heard[1..].iter().all(|s| s.abs() < 1e-6));
}

#[test]
fn a_longer_time_rings_longer() {
    let tail = |time: f32| {
        let mut effect = wet(&[(param::TIME, time)]);
        let heard = impulse_through(&mut effect, 30_000);
        heard[12_000..].iter().map(|s| s * s).sum::<f32>()
    };
    assert!(tail(3.0) > 10.0 * tail(0.5));
}

#[test]
fn reverse_builds_up_instead_of_dying_away() {
    let mut effect = wet(&[(param::REVERSE, 1.0), (param::SPACE, 0.0)]);
    let heard = impulse_through(&mut effect, 6_000);
    let energy = |range: std::ops::Range<usize>| heard[range].iter().map(|s| s * s).sum::<f32>();
    let length = effect.kernels[effect.active].length;
    assert!(energy(length - 400..length) > 10.0 * energy(0..400));
}

#[test]
fn a_new_space_arrives_while_playing_without_a_click() {
    let mut effect = wet(&[]);
    // A steady tone, then the space changes mid-stream.
    let tone = |i: usize| 0.3 * (i as f32 * std::f32::consts::TAU * 220.0 / RATE).sin();
    let mut output: Vec<f32> = Vec::new();
    for block in 0..400 {
        if block == 150 {
            effect.set_param(param::SPACE, 0.0);
        }
        let mut buffer: Vec<f32> = (0..64).flat_map(|f| [tone(block * 64 + f); 2]).collect();
        effect.process(&mut buffer, 2);
        output.extend(buffer.iter().step_by(2));
    }
    assert!(effect.kernels[effect.active].length < 2 * RATE as usize);
    assert_eq!(effect.swap, Swap::Steady);
    let largest_step = output
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0f32, f32::max);
    // A 220 Hz tone at 8 kHz moves at most ~0.05 a frame at this level.
    assert!(largest_step < 0.2, "{largest_step}");
}

#[test]
fn every_setting_and_channel_count_stays_finite() {
    for channels in [1usize, 2, 3] {
        let mut effect = ConvolutionEffect::new(RATE);
        for (index, descriptor) in CONVOLUTION_PARAMS.iter().enumerate() {
            effect.set_param(index, descriptor.max);
        }
        let mut buffer: Vec<f32> = (0..channels * 3_000)
            .map(|i| if i % 97 == 0 { 1.0e6 } else { 0.1 })
            .collect();
        effect.process(&mut buffer, channels);
        assert!(buffer.iter().all(|s| s.is_finite()));
    }
}

#[test]
fn the_plot_draws_the_response_the_device_plays() {
    let params: Vec<f32> = CONVOLUTION_PARAMS.iter().map(|d| d.default).collect();
    let drawn = impulse_response(&params, RATE);
    let effect = ConvolutionEffect::new(RATE);
    assert_eq!(drawn.len(), effect.kernels[effect.active].length);
    for (index, sample) in drawn.iter().enumerate().step_by(97) {
        assert!((sample - effect.tap(0, index)).abs() < 1e-6);
    }
    assert!((response_seconds(&params) - drawn.len() as f32 / RATE).abs() < 0.01);
}

#[test]
fn the_eq_curve_follows_its_bands() {
    let mut params: Vec<f32> = CONVOLUTION_PARAMS.iter().map(|d| d.default).collect();
    assert!(eq_response_db(&params, 1_000.0).abs() < 0.01);
    params[param::LOW_GAIN] = -12.0;
    params[param::HIGH_GAIN] = 6.0;
    assert!((eq_response_db(&params, 25.0) + 12.0).abs() < 0.5);
    assert!((eq_response_db(&params, 19_000.0) - 6.0).abs() < 0.8);
}

/// An export makes its effect and plays it at once: the first samples must
/// already be in the chosen space, not the default one still being replaced.
#[test]
fn an_effect_made_with_settings_sounds_them_from_its_first_block() {
    use foniq_core::effect::EffectType;
    let mut params: Vec<f32> = CONVOLUTION_PARAMS.iter().map(|d| d.default).collect();
    params[param::SPACE] = (SPACES.len() - 1) as f32;
    params[param::MIX] = 1.0;
    let mut made =
        crate::factory::create_effect_with_params(EffectType::Convolution, RATE, &params);
    let mut settled = ConvolutionEffect::new(RATE);
    for (index, value) in params.iter().enumerate() {
        settled.set_param(index, *value);
    }
    // Long enough on silence for the live device to have built and swapped.
    let mut silence = vec![0.0; 2 * RATE as usize * 3];
    settled.process(&mut silence, 2);
    let input: Vec<f32> = (0..2 * 9_600)
        .map(|i| if i < 2 { 1.0 } else { 0.0 })
        .collect();
    let (mut a, mut b) = (input.clone(), input);
    made.process(&mut a, 2);
    settled.process(&mut b, 2);
    assert!(
        b.iter().skip(2).any(|s| s.abs() > 1e-4),
        "no tail to compare"
    );
    for (index, (a, b)) in a.iter().zip(&b).enumerate() {
        assert!((a - b).abs() < 1e-4, "sample {index}: {a} {b}");
    }
}
