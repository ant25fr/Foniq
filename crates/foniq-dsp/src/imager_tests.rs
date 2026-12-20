use super::*;
use foniq_core::effect::{band_spectrum_edge, BAND_SPECTRUM_BINS};

const RATE: f32 = 48_000.0;

/// `seconds` of a stereo sine, `left` and `right` its two amplitudes.
fn tone(hz: f32, left: f32, right: f32, seconds: f32) -> Vec<f32> {
    let frames = (RATE * seconds) as usize;
    (0..frames)
        .flat_map(|index| {
            let phase = (std::f32::consts::TAU * hz * index as f32 / RATE).sin();
            [phase * left, phase * right]
        })
        .collect()
}

/// The root mean square of one side over the last half of `buffer`.
fn rms(buffer: &[f32], side: usize) -> f32 {
    let tail = &buffer[buffer.len() / 2..];
    let samples: Vec<f32> = tail
        .as_chunks::<2>()
        .0
        .iter()
        .map(|frame| frame[side])
        .collect();
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

fn run(effect: &mut ImagerEffect, mut buffer: Vec<f32>) -> Vec<f32> {
    effect.process(&mut buffer, 2);
    buffer
}

#[test]
fn width_one_keeps_every_frequency_at_its_level() {
    for hz in [
        50.0, 120.0, 150.0, 400.0, 1_200.0, 3_000.0, 6_000.0, 12_000.0,
    ] {
        let mut effect = ImagerEffect::new(RATE);
        let input = tone(hz, 0.5, 0.2, 1.0);
        let output = run(&mut effect, input.clone());
        for side in 0..2 {
            let ratio = rms(&output, side) / rms(&input, side);
            assert!((ratio - 1.0).abs() < 0.03, "{hz} Hz, side {side}: x{ratio}");
        }
    }
}

#[test]
fn width_zero_everywhere_is_mono() {
    let mut effect = ImagerEffect::new(RATE);
    for index in WIDTH_PARAMS {
        effect.set_param(index, 0.0);
    }
    for hz in [80.0, 700.0, 3_000.0, 10_000.0] {
        effect.reset();
        let output = run(&mut effect, tone(hz, 0.8, -0.3, 0.5));
        let worst = output
            .as_chunks::<2>()
            .0
            .iter()
            .skip(RATE as usize / 8)
            .map(|frame| (frame[0] - frame[1]).abs())
            .fold(0.0_f32, f32::max);
        assert!(worst < 0.01, "{hz} Hz is still wide: {worst}");
    }
}

#[test]
fn a_band_widens_only_its_own_frequencies() {
    // High Width at 2 alone: a 10 kHz tone panned left opens up, a 100 Hz
    // one does not change.
    let mut effect = ImagerEffect::new(RATE);
    effect.set_param(param::WIDTH_HIGH, 2.0);
    let high = run(&mut effect, tone(10_000.0, 0.5, 0.0, 1.0));
    // Side doubles: left = mid + 2 side = 0.25 + 0.5, right = 0.25 - 0.5.
    assert!(rms(&high, 0) > rms(&tone(10_000.0, 0.5, 0.0, 1.0), 0) * 1.2);
    effect.reset();
    let low_in = tone(100.0, 0.5, 0.0, 1.0);
    let low = run(&mut effect, low_in.clone());
    // A tone panned hard left stays hard left: its right side stays silent.
    let ratio = rms(&low, 0) / rms(&low_in, 0);
    assert!((ratio - 1.0).abs() < 0.05, "{ratio}");
    assert!(rms(&low, 1) < 0.02, "the low band opened: {}", rms(&low, 1));
}

#[test]
fn widths_move_without_a_click() {
    let mut effect = ImagerEffect::new(RATE);
    let settle = run(&mut effect, tone(500.0, 0.5, 0.1, 0.5));
    let steady = settle
        .as_chunks::<2>()
        .0
        .iter()
        .rev()
        .take(2_000)
        .collect::<Vec<_>>()
        .windows(2)
        .map(|w| (w[0][0] - w[1][0]).abs())
        .fold(0.0_f32, f32::max);
    effect.set_param(param::WIDTH_LOW_MID, 2.0);
    let after = run(&mut effect, tone(500.0, 0.5, 0.1, 0.1));
    let jump = after
        .as_chunks::<2>()
        .0
        .iter()
        .collect::<Vec<_>>()
        .windows(2)
        .map(|w| (w[0][0] - w[1][0]).abs())
        .fold(0.0_f32, f32::max);
    assert!(jump < steady * 2.5, "step {jump} against a steady {steady}");
}

#[test]
fn crossovers_stay_in_order_and_below_nyquist() {
    let [a, b, c] = crossovers(&[1_000.0, 150.0, 1_500.0], RATE);
    assert!(a < b && b < c && c <= RATE * 0.45, "{a} {b} {c}");
    let [a, b, c] = crossovers(&[f32::NAN, 2_000.0, f32::INFINITY], 8_000.0);
    assert!(
        a.is_finite() && a < b && b <= c && c <= 3_600.0,
        "{a} {b} {c}"
    );
    assert_eq!(
        crossovers(&[], RATE),
        crossovers(
            &IMAGER_PARAMS.iter().map(|p| p.default).collect::<Vec<_>>(),
            RATE
        )
    );
}

#[test]
fn each_band_spectrum_shows_what_the_band_holds_after_the_effect() {
    let mut effect = ImagerEffect::new(RATE);
    // 1 kHz sits in the low-mid band (150 Hz to 1.2 kHz).
    run(&mut effect, tone(1_000.0, 0.5, 0.5, 1.0));
    let meter = effect.take_band_spectra().unwrap();
    let loudest = |band: usize| {
        meter.levels[band]
            .iter()
            .enumerate()
            .max_by_key(|(_, level)| **level)
            .map(|(bin, level)| (bin, *level))
            .unwrap()
    };
    let (bin, level) = loudest(1);
    let hz = band_spectrum_edge(bin);
    assert!((800.0..1_300.0).contains(&hz), "peak at {hz} Hz");
    assert!(level > 200, "a half-scale sine reads {level}");
    // The bands above hear none of it but the crossover's skirt.
    assert!(loudest(3).1 < level / 2, "{:?}", loudest(3));
    assert!(meter.levels[1].len() == BAND_SPECTRUM_BINS);
}

#[test]
fn width_changes_what_the_scope_reads() {
    let level_of = |width: f32| {
        let mut effect = ImagerEffect::new(RATE);
        effect.set_param(param::WIDTH_HIGH_MID, width);
        // A tone panned hard left, in the high-mid band.
        run(&mut effect, tone(3_000.0, 0.8, 0.0, 1.0));
        let meter = effect.take_band_spectra().unwrap();
        meter.levels[2].iter().copied().max().unwrap()
    };
    // The scope measures each side, so collapsing to mono (-6 dB each side)
    // reads lower than the panned original.
    assert!(
        level_of(0.0) < level_of(1.0),
        "{} {}",
        level_of(0.0),
        level_of(1.0)
    );
}

#[test]
fn silence_empties_the_scopes() {
    let mut effect = ImagerEffect::new(RATE);
    run(&mut effect, tone(1_000.0, 0.5, 0.5, 0.5));
    assert!(effect.take_band_spectra().unwrap() != BandSpectraMeter::SILENT);
    // Long enough for the effect to rest.
    run(&mut effect, vec![0.0; (RATE as usize) * 2 * 6]);
    assert_eq!(
        effect.take_band_spectra().unwrap(),
        BandSpectraMeter::SILENT
    );
}

#[test]
fn hostile_input_and_parameters_do_no_harm() {
    let mut effect = ImagerEffect::new(RATE);
    assert!(!effect.set_param(param::WIDTH_LOW, f32::NAN));
    assert!(!effect.set_param(99, 1.0));
    assert!(effect.set_param(param::XOVER_1, 1.0e9));
    let mut buffer = vec![f32::NAN, f32::INFINITY, 1.0e30, -1.0e30, 0.5, 0.5, 0.0, 0.0];
    effect.process(&mut buffer, 2);
    assert!(buffer.iter().all(|sample| sample.is_finite()));
    // The filters recovered: a clean tone comes out clean.
    let output = run(&mut effect, tone(1_000.0, 0.5, 0.5, 0.5));
    assert!(output.iter().all(|sample| sample.is_finite()));
    // Empty buffers and no channels are left alone.
    let mut mono = vec![0.25; 16];
    effect.process(&mut [], 2);
    effect.process(&mut mono, 0);
    assert!(mono.iter().all(|sample| *sample == 0.25));
}

#[test]
fn a_mono_signal_keeps_its_level_and_still_hears_the_solo() {
    let mono_tone = |effect: &mut ImagerEffect| {
        let mut buffer: Vec<f32> = tone(5_000.0, 0.5, 0.5, 1.0)
            .chunks(2)
            .map(|frame| frame[0])
            .collect();
        effect.process(&mut buffer, 1);
        let tail = &buffer[buffer.len() / 2..];
        (tail.iter().map(|s| s * s).sum::<f32>() / tail.len() as f32).sqrt()
    };
    let level = 0.5 / 2.0_f32.sqrt();
    let mut effect = ImagerEffect::new(RATE);
    assert!((mono_tone(&mut effect) / level - 1.0).abs() < 0.03);
    // Only the lowest band is heard: a tone at 5 kHz is not.
    let mut soloed = ImagerEffect::new(RATE);
    soloed.set_param(param::SOLO, 1.0);
    soloed.settle();
    assert!(mono_tone(&mut soloed) < level * 0.1);
}

#[test]
fn it_runs_at_odd_sample_rates() {
    for rate in [8_000.0, 22_050.0, 44_100.0, 192_000.0, f32::NAN, 0.0] {
        let mut effect = ImagerEffect::new(rate);
        let mut buffer = vec![0.3; 4_096];
        effect.process(&mut buffer, 2);
        assert!(buffer.iter().all(|sample| sample.is_finite()));
        effect.take_band_spectra();
    }
}

#[test]
fn a_soloed_band_is_heard_alone() {
    let mut effect = ImagerEffect::new(RATE);
    effect.set_param(param::SOLO, 1.0);
    for (hz, heard) in [(50.0, true), (12_000.0, false)] {
        effect.reset();
        let input = tone(hz, 0.5, 0.5, 0.5);
        let output = run(&mut effect, input.clone());
        let ratio = rms(&output, 0) / rms(&input, 0);
        assert_eq!(ratio > 0.9, heard, "{hz} Hz: x{ratio}");
        assert_eq!(ratio < 0.02, !heard, "{hz} Hz: x{ratio}");
    }
    effect.set_param(param::SOLO, 0.0);
    effect.reset();
    let input = tone(12_000.0, 0.5, 0.5, 0.5);
    let output = run(&mut effect, input.clone());
    assert!(rms(&output, 0) / rms(&input, 0) > 0.95);
}
