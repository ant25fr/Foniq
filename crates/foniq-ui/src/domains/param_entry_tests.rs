//! Reading, typing and wheel-turning of device values.

use super::*;

const AMPLITUDE: ParamFormat = ParamFormat::Amplitude { floor_db: -60.0 };

fn descriptor(min: f32, max: f32, unit: &'static str) -> ParamDescriptor {
    ParamDescriptor {
        name: "Test",
        min,
        max,
        default: min,
        unit,
    }
}

#[test]
fn a_decimal_comma_reads_as_a_point() {
    assert_eq!(ParamFormat::Decibels.parse("-6,5", -60.0, 0.0), Some(-6.5));
    assert_eq!(ParamFormat::Seconds.parse("1,5 s", 0.001, 5.0), Some(1.5));
    let ms = ParamFormat::Milliseconds;
    assert_eq!(ms.parse("1,5 s", 0.0, 5_000.0), Some(1_500.0));
}

#[test]
fn an_auto_release_reads_and_types_as_auto() {
    let format = ParamFormat::AutoMilliseconds { auto_below: 1.0 };
    assert_eq!(format.format(0.0), "Auto");
    assert_eq!(format.edit_text(0.5), "Auto");
    assert_eq!(format.format(120.0), "120.0 ms");
    assert_eq!(format.parse("auto", 0.0, 500.0), Some(0.0));
    assert_eq!(format.parse("80 ms", 0.0, 500.0), Some(80.0));
    assert_eq!(format.parse("900", 0.0, 500.0), None);
}

#[test]
fn values_read_the_way_a_producer_says_them() {
    assert_eq!(ParamFormat::Hertz.format(80.0), "80 Hz");
    assert_eq!(ParamFormat::Hertz.format(1200.0), "1.2 kHz");
    assert_eq!(ParamFormat::Hertz.format(12_000.0), "12.0 kHz");
    assert_eq!(ParamFormat::Decibels.format(-18.0), "-18.0 dB");
    assert_eq!(AMPLITUDE.format(1.0), "0.0 dB");
    assert_eq!(AMPLITUDE.format(0.0), "-inf dB");
    assert_eq!(ParamFormat::Seconds.format(0.12), "120 ms");
    assert_eq!(ParamFormat::Seconds.format(1.5), "1.50 s");
    assert_eq!(ParamFormat::Milliseconds.format(10.0), "10.0 ms");
    assert_eq!(ParamFormat::Percent.format(0.24), "24 %");
    assert_eq!(ParamFormat::Ratio.format(4.0), "4.0 :1");
}

#[test]
fn slow_rates_percent_units_and_angles_read_sensibly() {
    assert_eq!(ParamFormat::Hertz.format(0.25), "0.25 Hz");
    assert_eq!(ParamFormat::Hertz.format(4.5), "4.50 Hz");
    assert_eq!(ParamFormat::Hertz.format(42.0), "42 Hz");
    assert_eq!(ParamFormat::Hertz.parse("0.25", 0.05, 20.0), Some(0.25));
    let mix = ParamDescriptor {
        name: "Mix",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "%",
    };
    assert_eq!(ParamFormat::for_descriptor(&mix), ParamFormat::Percent);
    let phase = ParamDescriptor {
        name: "Stereo Phase",
        min: 0.0,
        max: 180.0,
        default: 0.0,
        unit: "deg",
    };
    assert_eq!(ParamFormat::for_descriptor(&phase).format(90.0), "90 deg");
}

#[test]
fn the_drive_output_reads_in_decibels() {
    let index = foniq_dsp::drive::param::OUTPUT;
    let format = param_format(
        DevicePresetKind::Effect(EffectType::Drive),
        index,
        &foniq_dsp::drive::DRIVE_PARAMS[index],
        None,
    );
    assert_eq!(format.format(1.0), "0.0 dB");
    assert_eq!(format.format(0.0), "-inf dB");
    let half = format.parse("-6", 0.0, 2.0).unwrap();
    assert!((half - 0.501).abs() < 1e-3);
}

#[test]
fn the_drive_amount_reads_as_decibels_of_gain_into_the_shaper() {
    let index = foniq_dsp::drive::param::AMOUNT;
    let format = param_format(
        DevicePresetKind::Effect(EffectType::Drive),
        index,
        &foniq_dsp::drive::DRIVE_PARAMS[index],
        None,
    );
    assert_eq!(format.format(0.0), "0.0 dB");
    assert_eq!(format.format(1.0), "29.5 dB");
    let amount = format.parse("6 dB", 0.0, 1.0).unwrap();
    let gain_db = foniq_core::level::amplitude_to_db(foniq_dsp::drive::drive_gain(amount));
    assert!((gain_db - 6.0).abs() < 1e-3);
    assert_eq!(format.parse("40", 0.0, 1.0), None);
    assert_eq!(format.parse("-3", 0.0, 1.0), None);
}

#[test]
fn the_bitcrush_reads_whole_bits_and_its_rate_as_a_frequency() {
    use foniq_dsp::bitcrush::{param, BITCRUSH_PARAMS};
    let format = |index: usize, host_rate| {
        param_format(
            DevicePresetKind::Effect(EffectType::Bitcrush),
            index,
            &BITCRUSH_PARAMS[index],
            host_rate,
        )
    };
    assert_eq!(format(param::BITS, None).format(12.0), "12 bit");
    let rate = format(param::SR_REDUCE, Some(44_100));
    assert_eq!(rate.format(4.0), "11.0 kHz");
    assert_eq!(rate.parse("11k", 1.0, 32.0), Some(4.0));
    assert_eq!(rate.parse("48 kHz", 1.0, 32.0), Some(1.0));
    assert_eq!(rate.parse("1k", 1.0, 32.0), None);
    assert_eq!(format(param::SR_REDUCE, None).format(4.0), "1/4");
}

#[test]
fn a_unitless_share_below_one_reads_as_a_percentage() {
    let feedback = descriptor(0.0, 0.95, "");
    assert_eq!(ParamFormat::for_descriptor(&feedback), ParamFormat::Percent);
    assert_eq!(
        ParamFormat::for_descriptor(&descriptor(0.0, 2.0, "")),
        ParamFormat::Number {
            decimals: 2,
            unit: ""
        }
    );
}

#[test]
fn the_reverb_room_size_reads_as_its_decay_time() {
    use foniq_dsp::reverb::{decay_seconds, param, REVERB_PARAMS};
    let format = param_format(
        DevicePresetKind::Effect(EffectType::Reverb),
        param::ROOM_SIZE,
        &REVERB_PARAMS[param::ROOM_SIZE],
        None,
    );
    assert_eq!(format.format(0.5), format!("{:.1} s", decay_seconds(0.5)));
    let room = format.parse("2.4 s", 0.0, 1.0).unwrap();
    assert!((decay_seconds(room) - 2.4).abs() < 1e-3);
    assert_eq!(format.parse("0", 0.0, 1.0), None);
}

#[test]
fn typed_text_accepts_units_and_shorthand() {
    assert_eq!(
        ParamFormat::Hertz.parse("1.2k", 20.0, 20_000.0),
        Some(1200.0)
    );
    assert_eq!(
        ParamFormat::Hertz.parse("1.2 kHz", 20.0, 20_000.0),
        Some(1200.0)
    );
    assert_eq!(ParamFormat::Hertz.parse("440", 20.0, 20_000.0), Some(440.0));
    assert_eq!(ParamFormat::Decibels.parse("-6 dB", -60.0, 0.0), Some(-6.0));
    assert_eq!(ParamFormat::Percent.parse("24%", 0.0, 1.0), Some(0.24));
    assert_eq!(ParamFormat::Seconds.parse("120", 0.001, 5.0), Some(0.12));
    assert_eq!(ParamFormat::Seconds.parse("1.5 s", 0.001, 5.0), Some(1.5));
    assert_eq!(AMPLITUDE.parse("-inf", 0.0, 2.0), Some(0.0));
    let unity = AMPLITUDE.parse("0", 0.0, 2.0).unwrap();
    assert!((unity - 1.0).abs() < 1e-6);
}

#[test]
fn typed_text_outside_the_range_or_not_a_number_is_refused() {
    assert_eq!(ParamFormat::Hertz.parse("30k", 20.0, 20_000.0), None);
    assert_eq!(ParamFormat::Decibels.parse("loud", -60.0, 0.0), None);
    assert_eq!(ParamFormat::Decibels.parse("", -60.0, 0.0), None);
    assert_eq!(AMPLITUDE.parse("+12", 0.0, 2.0), None);
    assert_eq!(AMPLITUDE.parse("-90", 0.0, 2.0), None);
}

#[test]
fn edit_text_parses_back_to_the_value_it_shows() {
    for (format, value, min, max) in [
        (ParamFormat::Hertz, 1200.0, 20.0, 20_000.0),
        (ParamFormat::Decibels, -18.0, -60.0, 0.0),
        (ParamFormat::Seconds, 0.12, 0.001, 5.0),
        (ParamFormat::Seconds, 1.5, 0.001, 5.0),
        (ParamFormat::Milliseconds, 10.0, 0.0, 5_000.0),
        (ParamFormat::Percent, 0.24, 0.0, 1.0),
    ] {
        let parsed = format.parse(&format.edit_text(value), min, max).unwrap();
        assert!((parsed - value).abs() < 1e-4, "{format:?}");
    }
}

#[test]
fn descriptors_choose_their_format_from_the_unit() {
    assert_eq!(
        ParamFormat::for_descriptor(&descriptor(20.0, 20_000.0, "Hz")),
        ParamFormat::Hertz
    );
    assert_eq!(
        ParamFormat::for_descriptor(&descriptor(0.0, 1.0, "")),
        ParamFormat::Percent
    );
    assert_eq!(
        ParamFormat::for_descriptor(&descriptor(1.0, 16.0, "bit")),
        ParamFormat::Number {
            decimals: 0,
            unit: "bit"
        }
    );
    assert_eq!(
        param_format(
            DevicePresetKind::Effect(EffectType::Gain),
            foniq_dsp::gain::param::GAIN,
            &descriptor(0.0, 2.0, ""),
            None,
        ),
        ParamFormat::Amplitude { floor_db: -60.0 }
    );
}

#[test]
fn gain_and_trim_keep_their_typed_ranges() {
    use foniq_dsp::effect::AudioEffect;
    use foniq_dsp::gain::param;
    let descriptors = foniq_dsp::gain::GainEffect::new().param_descriptors();
    let read = |index: usize, text: &str| {
        let descriptor = &descriptors[index];
        param_format(
            DevicePresetKind::Effect(EffectType::Gain),
            index,
            descriptor,
            None,
        )
        .parse(text, descriptor.min, descriptor.max)
    };
    assert_eq!(read(param::GAIN, "0"), Some(1.0));
    assert!((read(param::GAIN, " -6.0 ").unwrap() - 0.501_187_2).abs() < 1e-6);
    assert_eq!(read(param::GAIN, "-inf"), Some(0.0));
    assert_eq!(read(param::GAIN, "-∞"), Some(0.0));
    assert!((read(param::GAIN, "-60").unwrap() - 0.001).abs() < 1e-6);
    assert!((read(param::GAIN, "6.0205999").unwrap() - 2.0).abs() < 1e-6);
    for invalid in ["", "NaN", "inf", "+inf", "100", "-61", "oops"] {
        assert_eq!(read(param::GAIN, invalid), None, "accepted {invalid}");
    }
    for index in param::TRIM {
        for db in [-24.0, -6.0, 0.0, 6.0, 24.0] {
            assert_eq!(read(index, &db.to_string()), Some(db));
        }
        for invalid in ["-inf", "-∞", "NaN", "inf", "-24.1", "24.1", "oops"] {
            assert_eq!(read(index, invalid), None, "accepted {invalid}");
        }
    }
}

#[test]
fn synth_levels_read_in_decibels_and_tuning_in_its_steps() {
    use foniq_instruments::synth::{param, SYNTH_PARAMS};
    let format = |index: usize, value: f32| {
        param_format(
            DevicePresetKind::Instrument(InstrumentKind::SubtractiveSynth),
            index,
            &SYNTH_PARAMS[index],
            None,
        )
        .format(value)
    };
    assert_eq!(format(param::VOLUME, 0.5), "-6.0 dB");
    assert_eq!(format(param::OCTAVE_2, -1.0), "-1 oct");
    assert_eq!(format(param::DETUNE, 0.26), "0.3 st");
    assert_eq!(format(param::VOICES, 8.0), "8");
    assert_eq!(format(param::CUTOFF, 2_400.0), "2.4 kHz");
}

#[test]
fn a_named_choice_reads_and_types_by_name() {
    let names = ParamFormat::Names(&["1/8", "1/4 D", "1/2"]);
    assert_eq!(names.format(1.0), "1/4 D");
    assert_eq!(names.parse("1/4 d", 0.0, 2.0), Some(1.0));
    assert_eq!(names.parse("1/2", 0.0, 2.0), Some(2.0));
    assert_eq!(names.parse("1/16", 0.0, 2.0), None);
}

#[test]
fn pan_reads_and_types_as_the_mixer_shows_it() {
    let pan = ParamFormat::Pan;
    assert_eq!(pan.format(0.0), "C");
    assert_eq!(pan.format(-0.5), "L50");
    assert_eq!(pan.format(0.3), "R30");
    for (text, value) in [
        ("C", 0.0),
        ("l50", -0.5),
        ("50 L", -0.5),
        ("R30", 0.3),
        ("-25", -0.25),
    ] {
        assert_eq!(pan.parse(text, -1.0, 1.0), Some(value), "{text}");
    }
    for text in ["L150", "X20", "oops"] {
        assert_eq!(pan.parse(text, -1.0, 1.0), None, "{text}");
    }
    assert_eq!(pan.parse(&pan.edit_text(-0.4), -1.0, 1.0), Some(-0.4));
}

#[test]
fn notes_read_and_type_by_name() {
    let note = ParamFormat::Note;
    assert_eq!(note.format(60.0), "C4");
    assert_eq!(note.format(0.0), "C-1");
    for (text, pitch) in [
        ("C4", 60.0),
        ("c#3", 49.0),
        ("Db3", 49.0),
        ("A-1", 9.0),
        ("64", 64.0),
    ] {
        assert_eq!(note.parse(text, 0.0, 127.0), Some(pitch), "{text}");
    }
    for text in ["H2", "C", "C10", "oops"] {
        assert_eq!(note.parse(text, 0.0, 127.0), None, "{text}");
    }
    assert_eq!(note.parse(&note.edit_text(61.0), 0.0, 127.0), Some(61.0));
}

fn begin(entry: &mut Option<ValueEntry>, index: usize) -> (TrackId, DeviceSlot) {
    let (track_id, slot) = (
        TrackId::new(),
        DeviceSlot::Effect(foniq_core::id::EffectId::new()),
    );
    update(
        entry,
        EntryMsg::Begin {
            track_id,
            slot,
            index,
            text: "1.0".into(),
        },
        |_| None,
        None,
    );
    (track_id, slot)
}

#[test]
fn submitting_a_valid_entry_sets_the_parameter_and_closes_it() {
    let mut entry = None;
    let (track_id, slot) = begin(&mut entry, 3);
    update(&mut entry, EntryMsg::Edit("2.5".into()), |_| None, None);
    let action = update(
        &mut entry,
        EntryMsg::Submit,
        |open| open.text.parse().ok(),
        Some(1.0),
    );
    assert_eq!(
        action,
        EntryAction::SetParameter {
            track_id,
            slot,
            index: 3,
            value: 2.5
        }
    );
    assert!(entry.is_none());
}

#[test]
fn an_invalid_entry_stays_open_and_marked_until_edited() {
    let mut entry = None;
    begin(&mut entry, 0);
    let action = update(&mut entry, EntryMsg::Submit, |_| None, Some(1.0));
    assert_eq!(action, EntryAction::None);
    assert!(entry.as_ref().unwrap().invalid);
    update(&mut entry, EntryMsg::Edit("2".into()), |_| None, None);
    assert!(!entry.as_ref().unwrap().invalid);
}

#[test]
fn submitting_the_current_value_closes_without_an_edit() {
    let mut entry = None;
    begin(&mut entry, 0);
    let action = update(&mut entry, EntryMsg::Submit, |_| Some(1.0), Some(1.0));
    assert_eq!(action, EntryAction::None);
    assert!(entry.is_none());
}

#[test]
fn beginning_another_entry_replaces_the_open_one() {
    let mut entry = None;
    begin(&mut entry, 0);
    let (_, slot) = begin(&mut entry, 2);
    assert!(entry.as_ref().unwrap().is_for(slot, 2));
}

#[test]
fn the_wheel_moves_a_level_by_a_decibel_not_by_a_share_of_the_range() {
    // Sub reads -34 dB; a share of the 0..1 range would jump 6 dB.
    let level = foniq_core::level::db_to_amplitude(-34.0);
    let up = AMPLITUDE.wheel(level, 0.0, 1.0, 1.0, false);
    let db = foniq_core::level::amplitude_to_db(up);
    assert!((db + 33.0).abs() < 0.05, "one notch up reads {db} dB");
    let fine = AMPLITUDE.wheel(level, 0.0, 1.0, 1.0, true);
    let db = foniq_core::level::amplitude_to_db(fine);
    assert!((db + 33.8).abs() < 0.05, "a fine notch reads {db} dB");
}

#[test]
fn the_wheel_enters_and_leaves_silence_at_the_floor() {
    assert_eq!(AMPLITUDE.wheel(0.0, 0.0, 1.0, -1.0, false), 0.0);
    let first = AMPLITUDE.wheel(0.0, 0.0, 1.0, 1.0, false);
    let db = foniq_core::level::amplitude_to_db(first);
    assert!((db + 60.0).abs() < 0.05, "silence rises to {db} dB");
    let floor = foniq_core::level::db_to_amplitude(-60.0);
    assert_eq!(AMPLITUDE.wheel(floor, 0.0, 1.0, -1.0, false), 0.0);
}

#[test]
fn the_wheel_steps_a_whole_choice_one_at_a_time() {
    let octave = ParamFormat::Number {
        decimals: 0,
        unit: "oct",
    };
    assert!(octave.is_stepped());
    assert_eq!(octave.wheel(0.0, -3.0, 3.0, 1.0, false), 1.0);
    assert_eq!(octave.wheel(0.0, -3.0, 3.0, -1.0, false), -1.0);
    assert_eq!(octave.wheel(3.0, -3.0, 3.0, 1.0, false), 3.0);
    let names: &'static [&'static str] = &["Sine", "Saw", "Square", "Noise"];
    assert_eq!(
        ParamFormat::Names(names).wheel(1.0, 0.0, 3.0, 1.0, false),
        2.0
    );
}

#[test]
fn the_wheel_moves_a_frequency_by_a_ratio() {
    let low = ParamFormat::Hertz.wheel(40.0, 20.0, 20_000.0, 1.0, false);
    let high = ParamFormat::Hertz.wheel(10_000.0, 20.0, 20_000.0, 1.0, false);
    assert!((low / 40.0 - high / 10_000.0).abs() < 1e-4, "{low} {high}");
    assert!(
        low > 40.0 && low < 43.0,
        "a notch in the bass is a few hertz: {low}"
    );
    assert_eq!(
        ParamFormat::Hertz.wheel(20_000.0, 20.0, 20_000.0, 1.0, false),
        20_000.0
    );
}

#[test]
fn the_wheel_reads_a_percentage_in_whole_points() {
    let up = ParamFormat::Percent.wheel(0.5, 0.0, 1.0, 1.0, false);
    assert!((up - 0.51).abs() < 1e-5, "{up}");
}

#[test]
fn a_rate_divider_typed_as_it_reads_is_that_divider() {
    let format = ParamFormat::RateDivider { host_rate: None };
    for value in [1.0, 8.0, 32.0] {
        assert_eq!(format.parse(&format.format(value), 1.0, 64.0), Some(value));
    }
    assert_eq!(format.parse("8", 1.0, 64.0), Some(8.0));
}
