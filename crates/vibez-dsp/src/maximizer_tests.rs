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
fn it_reports_the_limiter_s_delay_and_reduction() {
    let mut effect = MaximizerEffect::new(RATE);
    assert_eq!(
        effect.latency_samples(),
        LimiterEffect::new(RATE).latency_samples()
    );
    let mut loud = vec![0.9; 4_096];
    effect.process(&mut loud, 2);
    let meter = effect.take_dynamics_meter().expect("meter");
    assert!(meter.peak_reduction_db[0] > 3.0, "{meter:?}");
}
