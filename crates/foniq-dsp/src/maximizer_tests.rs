//! The Maximizer raises loudness under its ceiling, lifts quiet material
//! with Density, and Gain Match undoes the raise.

use super::*;

const RATE: f32 = 48_000.0;

/// The peak of a stereo sine at `level_db`, once the device has settled.
fn settled_peak(settings: &[(usize, f32)], level_db: f32) -> f32 {
    let mut effect = MaximizerEffect::new(RATE);
    for &(index, value) in settings {
        assert!(effect.set_param(index, value));
    }
    effect.reset();
    let level = db_to_gain(level_db);
    let mut buffer: Vec<f32> = (0..48_000)
        .flat_map(|frame| {
            let sample = level * (frame as f32 * 997.0 * std::f32::consts::TAU / RATE).sin();
            [sample, sample]
        })
        .collect();
    for block in buffer.chunks_mut(512) {
        effect.process(block, 2);
    }
    buffer[buffer.len() / 2..]
        .iter()
        .fold(0.0, |peak, sample| peak.max(sample.abs()))
}

fn decibels(gain: f32) -> f32 {
    20.0 * gain.log10()
}

#[test]
fn the_threshold_raises_what_is_under_it() {
    let peak = settled_peak(&[(param::THRESHOLD_DB, -12.0)], -30.0);
    assert!((decibels(peak) + 18.0).abs() < 0.2, "{}", decibels(peak));
}

#[test]
fn nothing_passes_the_ceiling_however_loud() {
    for character in 0..3 {
        let peak = settled_peak(
            &[
                (param::THRESHOLD_DB, -24.0),
                (param::CEILING_DB, -1.0),
                (param::DENSITY, 1.0),
                (param::CHARACTER, character as f32),
            ],
            0.0,
        );
        assert!(decibels(peak) <= -1.0 + 0.01, "{}", decibels(peak));
        assert!(decibels(peak) > -3.0, "{}", decibels(peak));
    }
}

#[test]
fn density_lifts_quiet_material_and_leaves_the_floor() {
    let plain = settled_peak(&[(param::THRESHOLD_DB, -6.0)], -30.0);
    let dense = settled_peak(&[(param::THRESHOLD_DB, -6.0), (param::DENSITY, 1.0)], -30.0);
    // The follower rides a little under the sine's peak.
    let lift = decibels(dense / plain);
    assert!((10.0..=BOOST_MAX_DB + 0.01).contains(&lift), "{lift}");
    assert_eq!(boost_db(-70.0, -6.0, 1.0), 0.0);
    assert_eq!(boost_db(-3.0, -6.0, 1.0), 0.0);
    assert_eq!(boost_db(-40.0, 0.0, 1.0), BOOST_MAX_DB);
}

#[test]
fn gain_match_plays_the_result_at_the_level_it_came_in() {
    let peak = settled_peak(
        &[(param::THRESHOLD_DB, -12.0), (param::GAIN_MATCH, 1.0)],
        -30.0,
    );
    assert!((decibels(peak) + 30.0).abs() < 0.2, "{}", decibels(peak));
}

#[test]
fn it_reports_its_delay_and_reduction() {
    let mut effect = MaximizerEffect::new(RATE);
    // The limiter's, and Density's 5 ms of lookahead.
    assert_eq!(
        effect.latency_samples(),
        LimiterEffect::new(RATE).latency_samples() + 240
    );
    let mut loud = vec![0.9; 4_096];
    effect.process(&mut loud, 2);
    let meter = effect.take_dynamics_meter().expect("meter");
    assert!(meter.peak_reduction_db[0] > 3.0, "{meter:?}");
}

#[test]
fn an_impulse_leaves_after_the_declared_delay() {
    let mut effect = MaximizerEffect::new(RATE);
    effect.set_param(param::THRESHOLD_DB, 0.0);
    effect.set_param(param::DENSITY, 0.0);
    effect.reset();
    let delay = effect.latency_samples() as usize;
    let mut buffer = vec![0.0; (delay + 64) * 2];
    buffer[0] = 0.25;
    buffer[1] = 0.25;
    effect.process(&mut buffer, 2);
    let loudest = (0..delay + 64)
        .max_by(|&a, &b| buffer[a * 2].abs().total_cmp(&buffer[b * 2].abs()))
        .unwrap();
    assert!(loudest.abs_diff(delay) <= 1, "{loudest} for {delay}");
}

#[test]
fn density_has_come_down_when_a_peak_arrives() {
    // Quiet, lifted material followed at once by a loud step.
    let mut effect = MaximizerEffect::new(RATE);
    effect.set_param(param::THRESHOLD_DB, -6.0);
    effect.set_param(param::DENSITY, 1.0);
    effect.reset();
    let mut buffer = vec![0.01; 48_000 * 2];
    buffer[24_000 * 2..].fill(0.4);
    effect.process(&mut buffer, 2);
    let delay = effect.latency_samples() as usize;
    // Without hearing ahead the step would leave 12 dB up, then be limited.
    let arrival = buffer[(24_000 + delay + 48) * 2];
    let settled = buffer[(24_000 + delay + 4_000) * 2];
    assert!(
        (decibels(arrival / settled)).abs() < 0.6,
        "{arrival} then {settled}"
    );
}

#[test]
fn every_channel_leaves_together_under_the_ceiling() {
    for channels in [3, 4, 8] {
        let mut effect = MaximizerEffect::new(RATE);
        effect.set_param(param::THRESHOLD_DB, -18.0);
        effect.set_param(param::CEILING_DB, -1.0);
        effect.reset();
        let mut buffer: Vec<f32> = (0..9_600)
            .flat_map(|frame| {
                let sample = (frame as f32 * 0.13).sin();
                vec![sample; channels]
            })
            .collect();
        for block in buffer.chunks_mut(700 * channels) {
            effect.process(block, channels);
        }
        for frame in buffer.chunks_exact(channels) {
            for &sample in frame {
                // A channel on its own rounds its last digit differently.
                assert!((sample - frame[0]).abs() < 1e-5, "{channels} channels");
                assert!(decibels(sample.abs()) <= -1.0 + 0.01);
            }
        }
        assert!(buffer.iter().any(|sample| sample.abs() > 0.5));
    }
}
