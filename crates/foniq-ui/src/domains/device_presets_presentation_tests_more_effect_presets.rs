//! Device preset presentation tests: more effect presets.

use super::*;

#[test]
fn echo_factory_presets_are_valid_distinct_and_start_from_init() {
    let effect = echo();
    let presets = factory_presets(EffectType::Echo);
    assert!(presets.len() >= 6);
    assert_eq!(presets[0].name(), "Init");
    assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
    assert!(presets.iter().any(|preset| preset.name() == "Worn Tape"));
    for preset in &presets[1..] {
        let mut applied = echo();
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
fn saturator_factory_presets_are_valid_distinct_and_start_from_init() {
    let descriptors =
        foniq_dsp::factory::create_effect(EffectType::Saturator, 44_100.0).param_descriptors();
    let saturator = || UiEffect {
        effect_type: EffectType::Saturator,
        params: descriptors
            .iter()
            .map(|descriptor| descriptor.default)
            .collect(),
        descriptors,
        ..gain()
    };
    let effect = saturator();
    let presets = factory_presets(EffectType::Saturator);
    assert_eq!(presets[0].name(), "Init");
    assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
    assert!(presets
        .iter()
        .any(|preset| preset.name() == "Soft Harmonics"));
    for preset in &presets[1..] {
        let mut applied = saturator();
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
fn limiter_factory_presets_are_valid_distinct_and_start_from_init() {
    let descriptors =
        foniq_dsp::factory::create_effect(EffectType::Limiter, 44_100.0).param_descriptors();
    let limiter = || UiEffect {
        effect_type: EffectType::Limiter,
        params: descriptors
            .iter()
            .map(|descriptor| descriptor.default)
            .collect(),
        descriptors,
        ..gain()
    };
    let effect = limiter();
    let presets = factory_presets(EffectType::Limiter);
    assert_eq!(presets[0].name(), "Init");
    assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
    assert!(presets
        .iter()
        .any(|preset| preset.name() == "Transparent Ceiling"));
    for preset in &presets[1..] {
        let mut applied = limiter();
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
fn delay_choices_in_a_preset_must_be_whole() {
    let effect = delay();
    let captured = capture(&effect, "Current").unwrap();
    for key in ["sync", "left_division", "routing", "link", "time_change"] {
        let mut parameters = captured.parameters().clone();
        assert!(parameters.contains_key(key), "{key}");
        parameters.insert(key.into(), 0.5);
        let fractional = DevicePreset::new(captured.kind(), "Fractional", parameters).unwrap();
        assert!(prepare_updates(&effect, &fractional).is_err(), "{key}");
    }
}


#[test]
fn reverb_factory_presets_are_valid_distinct_and_start_from_init() {
    let effect = reverb();
    let presets = factory_presets(EffectType::Reverb);
    assert!(presets.len() >= 6);
    assert_eq!(presets[0].name(), "Init");
    assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
    for preset in &presets[1..] {
        let mut applied = reverb();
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
fn reverb_choices_in_a_preset_must_be_whole() {
    let effect = reverb();
    let captured = capture(&effect, "Current").unwrap();
    for key in ["predelay_sync", "freeze"] {
        let mut parameters = captured.parameters().clone();
        assert!(parameters.contains_key(key), "{key}");
        parameters.insert(key.into(), 0.5);
        let fractional = DevicePreset::new(captured.kind(), "Fractional", parameters).unwrap();
        assert!(prepare_updates(&effect, &fractional).is_err(), "{key}");
    }
}



#[test]
fn every_instrument_has_presets_that_apply_and_read_back() {
    use crate::domains::device_params::DeviceSlot;
    for instrument in [
        InstrumentKind::SubtractiveSynth,
        InstrumentKind::Sampler,
        InstrumentKind::WavetableSynth,
        InstrumentKind::FmSynth,
        InstrumentKind::PluckedString,
        InstrumentKind::AnalogDrums,
        InstrumentKind::Mallets,
        InstrumentKind::HybridSynth,
        InstrumentKind::GranularSynth,
    ] {
        let kind = DevicePresetKind::Instrument(instrument);
        let descriptors = foniq_instruments::descriptors_for(instrument);
        let defaults: Vec<f32> = descriptors.iter().map(|d| d.default).collect();
        fn device<'a>(
            kind: DevicePresetKind,
            params: &'a [f32],
            descriptors: &'static [foniq_core::effect::ParamDescriptor],
        ) -> DeviceParams<'a> {
            DeviceParams {
                slot: DeviceSlot::Instrument,
                kind,
                params,
                descriptors,
                bypass: false,
                plugin: false,
            }
        }
        let presets = presets_for(kind);
        assert!(presets.len() >= 12, "{instrument:?}: {}", presets.len());
        let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), presets.len(), "{instrument:?} repeats a name");
        for preset in &presets[1..] {
            let mut applied = defaults.clone();
            for (index, value) in
                prepare_updates(device(kind, &defaults, descriptors), preset).unwrap()
            {
                applied[index] = value;
            }
            assert_ne!(applied, defaults, "{instrument:?} {}", preset.name());
            assert_eq!(
                capture(device(kind, &applied, descriptors), preset.name()).as_ref(),
                Ok(preset),
                "{instrument:?} {}",
                preset.name()
            );
        }
    }
}

/// What a listen through the presets would catch first, measured: a
/// preset that is silent, overloads, or puts out something not a number.
#[test]
fn every_factory_preset_sounds_without_silence_overload_or_nan() {
    use crate::domains::device_params::DeviceSlot;
    const RATE: f32 = 48_000.0;
    let mut faults = Vec::new();
    let peak = |samples: &[f32]| samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    for instrument in [
        InstrumentKind::SubtractiveSynth,
        InstrumentKind::WavetableSynth,
        InstrumentKind::FmSynth,
        InstrumentKind::PluckedString,
        InstrumentKind::AnalogDrums,
        InstrumentKind::Mallets,
        InstrumentKind::HybridSynth,
        InstrumentKind::GranularSynth,
    ] {
        let kind = DevicePresetKind::Instrument(instrument);
        let descriptors = foniq_instruments::descriptors_for(instrument);
        let defaults: Vec<f32> = descriptors.iter().map(|d| d.default).collect();
        for preset in presets_for(kind) {
            let device = DeviceParams {
                slot: DeviceSlot::Instrument,
                kind,
                params: &defaults,
                descriptors,
                bypass: false,
                plugin: false,
            };
            let mut values = defaults.clone();
            for (index, value) in prepare_updates(device, &preset).unwrap() {
                values[index] = value;
            }
            let mut synth = foniq_instruments::create_instrument(instrument, RATE);
            for (index, value) in values.iter().enumerate() {
                synth.set_param(index, *value);
            }
            let notes: &[u8] = if instrument == InstrumentKind::AnalogDrums {
                &[36, 38, 42]
            } else {
                &[48, 60, 64]
            };
            for &note in notes {
                synth.note_on(note, 100);
            }
            let mut held = vec![0.0f32; RATE as usize * 2];
            synth.render(&mut held, 2);
            for &note in notes {
                synth.note_off(note);
            }
            let mut tail = vec![0.0f32; RATE as usize * 2];
            synth.render(&mut tail, 2);
            let top = peak(&held).max(peak(&tail));
            if !held.iter().chain(&tail).all(|s| s.is_finite()) {
                faults.push(format!("{instrument:?} {}: not a number", preset.name()));
            } else if top < 1e-3 {
                faults.push(format!("{instrument:?} {}: silent ({top})", preset.name()));
            } else if top > 4.0 {
                faults.push(format!("{instrument:?} {}: peak {top:.2}", preset.name()));
            }
        }
    }
    // A tone and bursts of noise at -12 dBFS, through every effect preset.
    let mut seed = 7u32;
    let input: Vec<f32> = (0..RATE as usize)
        .flat_map(|i| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let noise = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
            let burst = if i % 12_000 < 2_400 { noise } else { 0.0 };
            let tone = (std::f32::consts::TAU * 220.0 * i as f32 / RATE).sin();
            let sample = 0.25 * (0.7 * tone + 0.3 * burst);
            [sample, sample]
        })
        .collect();
    for &effect_type in EffectType::all() {
        if matches!(effect_type, EffectType::Rack | EffectType::Grid) {
            continue;
        }
        let effect = native(effect_type);
        for preset in factory_presets(effect_type) {
            let mut values = effect.params.clone();
            for (index, value) in prepare_updates(&effect, &preset).unwrap() {
                values[index] = value;
            }
            let mut fx =
                foniq_dsp::factory::create_effect_with_params(effect_type, RATE, &values);
            let mut output = input.clone();
            for block in output.chunks_mut(1024) {
                fx.process(block, 2);
            }
            let top = peak(&output);
            if !output.iter().all(|s| s.is_finite()) {
                faults.push(format!("{effect_type:?} {}: not a number", preset.name()));
            } else if top > 4.0 {
                faults.push(format!("{effect_type:?} {}: peak {top:.2}", preset.name()));
            } else if top < 1e-4 && !matches!(effect_type, EffectType::Gate) {
                faults.push(format!("{effect_type:?} {}: silent", preset.name()));
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn every_effect_has_presets_that_apply_and_read_back() {
    for &effect_type in EffectType::all() {
        if matches!(effect_type, EffectType::Rack | EffectType::Grid) {
            continue;
        }
        let effect = native(effect_type);
        let presets = factory_presets(effect_type);
        assert!(presets.len() >= 6, "{effect_type:?}: {}", presets.len());
        // The first is where the device starts: Init, or Unity for Gain.
        assert_eq!(
            prepare_updates(&effect, &presets[0]),
            Ok(Vec::new()),
            "{effect_type:?}"
        );
        let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), presets.len(), "{effect_type:?} repeats a name");
        for preset in &presets[1..] {
            let mut applied = native(effect_type);
            for (index, value) in prepare_updates(&effect, preset).unwrap() {
                applied.params[index] = value;
            }
            assert_ne!(
                applied.params,
                effect.params,
                "{effect_type:?} {}",
                preset.name()
            );
            assert_eq!(
                capture(&applied, preset.name()).as_ref(),
                Ok(preset),
                "{effect_type:?} {}",
                preset.name()
            );
        }
    }
}

#[test]
fn auto_pan_factory_presets_are_valid_distinct_and_start_from_init() {
    let effect = auto_pan();
    let presets = factory_presets(EffectType::AutoPan);
    assert!(presets.len() >= 6);
    assert_eq!(presets[0].name(), "Init");
    assert!(presets.iter().any(|preset| preset.name() == "Wide Eighths"));
    assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
    for preset in &presets[1..] {
        let mut applied = auto_pan();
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
fn auto_pan_choices_in_a_preset_must_be_whole() {
    let effect = auto_pan();
    let captured = capture(&effect, "Current").unwrap();
    for key in ["mode", "sync", "retrigger"] {
        let mut parameters = captured.parameters().clone();
        assert!(parameters.contains_key(key), "{key}");
        parameters.insert(key.into(), 0.5);
        let fractional = DevicePreset::new(captured.kind(), "Fractional", parameters).unwrap();
        assert!(prepare_updates(&effect, &fractional).is_err(), "{key}");
    }
}
