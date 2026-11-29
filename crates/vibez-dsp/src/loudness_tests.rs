//! Reference signals of ITU-R BS.1770 read at their stated loudness.

use super::*;

/// `seconds` of a 997 Hz sine at `level_db` on both channels.
fn sine(rate: u32, level_db: f32, seconds: f32) -> Vec<f32> {
    let level = 10f32.powf(level_db / 20.0);
    (0..(rate as f32 * seconds) as usize)
        .flat_map(|frame| {
            let angle = frame as f64 * 997.0 * std::f64::consts::TAU / f64::from(rate);
            let sample = level * angle.sin() as f32;
            [sample, sample]
        })
        .collect()
}

#[test]
fn a_stereo_sine_reads_its_own_level() {
    for rate in [44_100, 48_000, 96_000] {
        let mut meter = LoudnessMeter::new(rate);
        for block in sine(rate, -23.0, 5.0).chunks(512) {
            meter.process(block, 2, true);
        }
        let reading = meter.reading();
        for value in [reading.momentary, reading.short_term, reading.integrated] {
            assert!((value + 23.0).abs() < 0.1, "{rate}: {reading:?}");
        }
    }
}

#[test]
fn one_channel_alone_reads_three_units_less() {
    let mut meter = LoudnessMeter::new(48_000);
    let mut audio = sine(48_000, 0.0, 2.0);
    audio.iter_mut().skip(1).step_by(2).for_each(|s| *s = 0.0);
    meter.process(&audio, 2, true);
    let momentary = meter.reading().momentary;
    assert!((momentary + 3.01).abs() < 0.1, "{momentary}");
}

#[test]
fn the_gates_leave_quiet_passages_out_of_the_whole() {
    let mut meter = LoudnessMeter::new(48_000);
    meter.process(&sine(48_000, -20.0, 5.0), 2, true);
    // Far under the programme, then silent.
    meter.process(&sine(48_000, -50.0, 5.0), 2, true);
    meter.process(&vec![0.0; 48_000 * 2 * 5], 2, true);
    let reading = meter.reading();
    assert!((reading.integrated + 20.0).abs() < 0.2, "{reading:?}");
    assert_eq!(reading.momentary, SILENCE_LUFS);
}

#[test]
fn what_is_not_counted_leaves_the_whole_alone() {
    let mut meter = LoudnessMeter::new(48_000);
    meter.process(&sine(48_000, -20.0, 2.0), 2, true);
    let before = meter.reading().integrated;
    meter.process(&sine(48_000, -6.0, 2.0), 2, false);
    assert_eq!(meter.reading().integrated, before);
    assert!((meter.reading().momentary + 6.0).abs() < 0.2);
    meter.reset();
    assert_eq!(meter.reading(), Loudness::default());
}

#[test]
fn the_range_spans_the_quiet_and_loud_parts() {
    // EBU Tech 3342's first case: 20 s at -20 LUFS, then 20 s at -30, read
    // 10 LU apart.
    let mut meter = LoudnessMeter::new(48_000);
    meter.process(&sine(48_000, -20.0, 2.0), 2, true);
    assert_eq!(meter.reading().range, None, "too short to say");
    meter.process(&sine(48_000, -20.0, 18.0), 2, true);
    meter.process(&sine(48_000, -30.0, 20.0), 2, true);
    let range = meter.reading().range.unwrap();
    assert!((range - 10.0).abs() <= 1.0, "{range}");
}

#[test]
fn the_true_peak_holds_the_highest_level_of_what_counts() {
    let mut meter = LoudnessMeter::new(48_000);
    meter.process(&sine(48_000, 0.0, 0.5), 2, false);
    assert_eq!(meter.reading().true_peak, SILENCE_LUFS, "stopped");
    // The reading between samples reaches back a few of them.
    meter.process(&[0.0; 200], 2, false);
    meter.process(&sine(48_000, -6.0, 1.0), 2, true);
    meter.process(&sine(48_000, -20.0, 1.0), 2, true);
    let peak = meter.reading().true_peak;
    assert!((peak + 6.0).abs() < 0.3, "{peak}");
    meter.reset();
    assert_eq!(meter.reading().true_peak, SILENCE_LUFS);
}
