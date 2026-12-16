//! Device preset presentation tests: instrument presets.

use super::*;

#[test]
fn sampler_factory_presets_are_valid_distinct_and_start_from_init() {
    assert_instrument_presets(InstrumentKind::Sampler, "Warm Rhodes");
}

#[test]
fn a_sampler_preset_leaves_the_sample_s_own_points_alone() {
    use foniq_instruments::sampler::param;
    let mut track = instrument_track(InstrumentKind::Sampler);
    for (index, value) in [
        (param::ROOT_NOTE, 48.0),
        (param::START, 0.2),
        (param::END, 0.8),
        (param::LOOP_START, 0.3),
        (param::LOOP_END, 0.7),
    ] {
        track.instrument_params[index] = value;
    }
    let device = DeviceParams::instrument(&track).unwrap();
    for preset in presets_for(device.kind) {
        for (index, _) in prepare_updates(device, &preset).unwrap() {
            assert!(
                ![
                    param::ROOT_NOTE,
                    param::START,
                    param::END,
                    param::LOOP_START,
                    param::LOOP_END
                ]
                .contains(&index),
                "{} moves {index}",
                preset.name()
            );
        }
    }
    let captured = capture(device, "Current").unwrap();
    for key in ["root_note", "start", "end", "loop_start", "loop_end"] {
        assert!(!captured.parameters().contains_key(key), "{key}");
    }
    for key in ["loop", "one_shot", "reverse", "filter_type", "key_low"] {
        let mut parameters = captured.parameters().clone();
        assert!(parameters.contains_key(key), "{key}");
        parameters.insert(key.into(), 0.5);
        let fractional = DevicePreset::new(captured.kind(), "Fractional", parameters).unwrap();
        assert!(prepare_updates(device, &fractional).is_err(), "{key}");
    }
}

#[test]
fn fm_factory_presets_are_valid_distinct_and_start_from_init() {
    assert_instrument_presets(InstrumentKind::FmSynth, "Bell Keys");
}

#[test]
fn wavetable_factory_presets_are_valid_distinct_and_start_from_init() {
    assert_instrument_presets(InstrumentKind::WavetableSynth, "Glass Motion");
}

#[test]
fn synth_factory_presets_are_valid_distinct_and_start_from_init() {
    assert_instrument_presets(InstrumentKind::SubtractiveSynth, "Soft Analog");
}

#[test]
fn synth_choices_in_a_preset_must_be_whole() {
    let track = instrument_track(InstrumentKind::SubtractiveSynth);
    let device = DeviceParams::instrument(&track).unwrap();
    let captured = capture(device, "Current").unwrap();
    for key in [
        "waveform",
        "octave",
        "filter_type",
        "voice_mode",
        "voices",
        "lfo_target",
    ] {
        let mut parameters = captured.parameters().clone();
        assert!(parameters.contains_key(key), "{key}");
        parameters.insert(key.into(), 0.5);
        let fractional = DevicePreset::new(captured.kind(), "Fractional", parameters).unwrap();
        assert!(prepare_updates(device, &fractional).is_err(), "{key}");
    }
}


#[test]
fn phaser_factory_presets_are_valid_distinct_and_start_from_init() {
    let effect = phaser();
    let presets = factory_presets(EffectType::Phaser);
    assert!(presets.len() >= 6);
    assert_eq!(presets[0].name(), "Init");
    assert!(presets.iter().any(|preset| preset.name() == "Slow Sweep"));
    assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
    for preset in &presets[1..] {
        let mut applied = phaser();
        for (index, value) in prepare_updates(&effect, preset).unwrap() {
            applied.params[index] = value;
        }
        assert_ne!(applied.params, effect.params, "{}", preset.name());
        assert_eq!(capture(&applied, preset.name()).as_ref(), Ok(preset));
    }
    let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), presets.len(), "names are unique");
}

#[test]
fn phaser_choices_in_a_preset_must_be_whole() {
    let effect = phaser();
    let captured = capture(&effect, "Current").unwrap();
    for key in ["stages", "polarity", "shape", "sync"] {
        let mut parameters = captured.parameters().clone();
        assert!(parameters.contains_key(key), "{key}");
        parameters.insert(key.into(), 0.5);
        let fractional = DevicePreset::new(captured.kind(), "Fractional", parameters).unwrap();
        assert!(prepare_updates(&effect, &fractional).is_err(), "{key}");
    }
}
