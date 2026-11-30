//! What Spyglass reads from signals whose measures are known.

use foniq_core::effect::{ANALYZER_BANDS, ANALYZER_FLOOR_DB};

use super::*;

const RATE: f32 = 48_000.0;

/// Interleaved stereo seconds of a sine, the right side scaled by `right`.
fn sine(hz: f32, amplitude: f32, right: f32, seconds: f32) -> Vec<f32> {
    (0..(RATE * seconds) as usize)
        .flat_map(|frame| {
            let phase = std::f32::consts::TAU * hz * frame as f32 / RATE;
            let sample = amplitude * phase.sin();
            [sample, sample * right]
        })
        .collect()
}

fn heard(signal: &[f32]) -> AnalyzerMeter {
    let mut effect = SpyglassEffect::new(RATE);
    for block in signal.to_vec().chunks_mut(1024) {
        effect.process(block, 2);
    }
    effect.reading()
}

fn loudest_band(reading: &AnalyzerMeter) -> usize {
    (0..ANALYZER_BANDS)
        .max_by(|&a, &b| reading.bands_db[a].total_cmp(&reading.bands_db[b]))
        .unwrap()
}

#[test]
fn the_signal_passes_untouched() {
    let mut effect = SpyglassEffect::new(RATE);
    let mut signal = sine(440.0, 1.5, -0.5, 0.1);
    signal[7] = f32::NAN;
    let before: Vec<u32> = signal.iter().map(|sample| sample.to_bits()).collect();
    effect.process(&mut signal, 2);
    let after: Vec<u32> = signal.iter().map(|sample| sample.to_bits()).collect();
    assert_eq!(after, before);
    assert!(effect.reading().peak_db.is_finite());
}

#[test]
fn a_sine_shows_in_its_band_at_its_level() {
    for (hz, band) in [(31.5, 2), (1_000.0, 17), (8_000.0, 26)] {
        let reading = heard(&sine(hz, 0.5, 1.0, 4.0));
        assert_eq!(loudest_band(&reading), band, "{hz} Hz");
        let level = reading.bands_db[band];
        assert!((level - -6.0).abs() < 1.0, "{hz} Hz reads {level} dB");
        // Two octaves away is well below it.
        let far = if band >= 6 { band - 6 } else { band + 6 };
        assert!(reading.bands_db[far] < level - 30.0, "{reading:?}");
    }
}

#[test]
fn loudness_and_peak_follow_the_signal() {
    let reading = heard(&sine(1_000.0, 0.5, 1.0, 4.0));
    assert!((reading.peak_db - -6.02).abs() < 0.05, "{reading:?}");
    // A stereo 1 kHz sine at -6 dBFS is -6 LUFS.
    for lufs in [
        reading.momentary_lufs,
        reading.short_term_lufs,
        reading.integrated_lufs,
    ] {
        assert!((lufs - -6.0).abs() < 0.2, "{reading:?}");
    }
}

#[test]
fn the_balance_and_correlation_describe_the_two_sides() {
    let centred = heard(&sine(500.0, 0.4, 1.0, 1.0));
    assert!(centred.balance_db.abs() < 0.01 && centred.correlation > 0.999);
    let left_heavy = heard(&sine(500.0, 0.4, 0.5, 1.0));
    assert!(
        (left_heavy.balance_db - -6.02).abs() < 0.05,
        "{left_heavy:?}"
    );
    let opposed = heard(&sine(500.0, 0.4, -1.0, 1.0));
    assert!(opposed.correlation < -0.999, "{opposed:?}");
}

#[test]
fn a_change_of_reset_starts_the_measures_again() {
    let mut effect = SpyglassEffect::new(RATE);
    effect.process(&mut sine(1_000.0, 1.0, 1.0, 1.0), 2);
    assert!(effect.set_param(param::RESET, 0.0));
    assert!(effect.reading().peak_db > -1.0, "no change, no reset");
    assert!(effect.set_param(param::RESET, 1.0));
    let reading = effect.reading();
    assert_eq!(reading.peak_db, ANALYZER_FLOOR_DB);
    assert_eq!(reading.bands_db, [ANALYZER_FLOOR_DB; ANALYZER_BANDS]);
    assert_eq!(reading.correlation, 0.0);
}

#[test]
fn the_view_is_a_whole_choice_that_leaves_the_measures_alone() {
    let mut effect = SpyglassEffect::new(RATE);
    effect.process(&mut sine(1_000.0, 0.5, 1.0, 0.5), 2);
    let before = effect.reading();
    assert!(effect.set_param(param::VIEW, 2.6));
    assert_eq!(effect.get_param(param::VIEW), 3.0);
    assert!(effect.set_param(param::VIEW, 99.0));
    assert_eq!(effect.get_param(param::VIEW), view::SPECTROGRAM as f32);
    assert_eq!(effect.reading(), before);
}

#[test]
fn every_band_is_measured_at_the_usual_rates() {
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        let mut effect = SpyglassEffect::new(rate);
        let top = band_centre(ANALYZER_BANDS - 1) as f32;
        let mut signal: Vec<f32> = (0..rate as usize / 2)
            .flat_map(|frame| {
                let sample = 0.5 * (std::f32::consts::TAU * top * frame as f32 / rate).sin();
                [sample, sample]
            })
            .collect();
        effect.process(&mut signal, 2);
        let level = effect.reading().bands_db[ANALYZER_BANDS - 1];
        assert!((level - -6.0).abs() < 1.5, "{rate} Hz reads {level} dB");
    }
}

#[test]
fn a_low_rate_leaves_out_the_bands_it_cannot_hold() {
    let mut effect = SpyglassEffect::new(22_050.0);
    effect.process(&mut sine(1_000.0, 0.5, 1.0, 0.5), 2);
    let reading = effect.reading();
    assert_eq!(reading.bands_db[ANALYZER_BANDS - 1], ANALYZER_FLOOR_DB);
    assert!(reading.bands_db.iter().all(|level| level.is_finite()));
}

#[test]
fn mono_and_empty_buffers_are_measured_safely() {
    let mut effect = SpyglassEffect::new(RATE);
    effect.process(&mut [], 2);
    effect.process(&mut [0.5; 64], 0);
    effect.process(&mut [0.5; 64], 1);
    assert!((effect.reading().peak_db - -6.02).abs() < 0.05);
}
