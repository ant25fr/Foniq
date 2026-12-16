//! Device preset presentation tests: effect presets.

use super::*;

#[test]
fn gain_factory_presets_cover_balance_and_single_channel_polarity() {
    let presets = factory_presets(EffectType::Gain);
    let values = |name: &str| {
        let preset = presets
            .iter()
            .find(|preset| preset.name() == name)
            .unwrap_or_else(|| panic!("missing {name}"));
        GAIN_KEYS.map(|key| preset.parameters()[key])
    };
    assert_eq!(values("Balance left 3 dB"), [1.0, 0.0, -3.0, 0.0, 0.0]);
    assert_eq!(values("Balance right 3 dB"), [1.0, -3.0, 0.0, 0.0, 0.0]);
    assert_eq!(values("Invert left"), [1.0, 0.0, 0.0, 1.0, 0.0]);
    assert_eq!(values("Invert right"), [1.0, 0.0, 0.0, 0.0, 1.0]);
    assert!(values("Boost 6 dB")[0] > 1.99);
    let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), presets.len(), "names are unique");
}


#[test]
fn matching_factory_selection_cycles_in_both_directions() {
    let mut effect = gain();
    let initial = presentation(&effect, None);
    assert_eq!(initial.selected, Some(initial.options[0].clone()));
    assert!(!initial.modified);
    assert_eq!(initial.previous, initial.options.last().cloned());
    assert_eq!(initial.next, Some(initial.options[1].clone()));

    let last = initial.previous.unwrap();
    for (index, value) in prepare_updates(&effect, &last).unwrap() {
        effect.params[index] = value;
    }
    let inverted = presentation(&effect, None);
    assert_eq!(inverted.selected, Some(last));
    assert!(!inverted.modified);
    assert_eq!(inverted.next, Some(initial.options[0].clone()));
    assert_eq!(
        inverted.previous,
        Some(initial.options[initial.options.len() - 2].clone())
    );
}

#[test]
fn edited_factory_and_user_presets_keep_their_selection_and_modified_state() {
    let mut effect = gain();
    let unity = factory_presets(EffectType::Gain)[0].clone();
    effect.params[0] = 0.25;
    let edited = presentation(&effect, Some(&unity));
    assert_eq!(edited.selected, Some(unity));
    assert!(edited.modified);
    assert_eq!(edited.next, Some(edited.options[1].clone()));

    let user = capture(&effect, "Quiet bass").unwrap();
    let unchanged = presentation(&effect, Some(&user));
    assert_eq!(unchanged.selected, Some(user));
    assert!(!unchanged.modified);
    assert_eq!(unchanged.previous, unchanged.options.last().cloned());
    assert_eq!(unchanged.next, unchanged.options.first().cloned());

    let custom = presentation(&effect, None);
    assert!(custom.selected.is_none());
    assert!(!custom.modified);
    assert_eq!(custom.previous, custom.options.last().cloned());
    assert_eq!(custom.next, custom.options.first().cloned());
}


#[test]
fn eq_factory_presets_are_valid_distinct_and_start_from_flat() {
    let effect = eq();
    let presets = factory_presets(EffectType::Eq);
    assert!(presets.len() >= 6);
    assert_eq!(presets[0].name(), "Flat");
    assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
    for preset in &presets[1..] {
        let updates = prepare_updates(&effect, preset).unwrap();
        assert!(!updates.is_empty(), "{} changes nothing", preset.name());
    }
    let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), presets.len(), "names are unique");
}

#[test]
fn eq_presets_leave_the_soloed_band_alone() {
    let audition = foniq_dsp::eq::param::AUDITION;
    let mut effect = eq();
    effect.params[audition] = 3.0;
    let captured = capture(&effect, "Soloed").unwrap();
    effect.params[audition] = 0.0;
    assert_eq!(prepare_updates(&effect, &captured), Ok(Vec::new()));
    for preset in factory_presets(EffectType::Eq) {
        let updates = prepare_updates(&effect, &preset).unwrap();
        assert!(updates.iter().all(|(index, _)| *index != audition));
    }
}

#[test]
fn eq_switches_in_a_preset_must_be_on_or_off() {
    let effect = eq();
    let mut parameters = capture(&effect, "Half").unwrap().parameters().clone();
    parameters.insert("lf_bell".into(), 0.5);
    let half = DevicePreset::new(DevicePresetKind::Effect(EffectType::Eq), "Half", parameters)
        .unwrap();
    assert!(prepare_updates(&effect, &half).is_err());
}


#[test]
fn compressor_factory_presets_are_valid_distinct_and_start_from_init() {
    let effect = compressor();
    let presets = factory_presets(EffectType::Compressor);
    assert!(presets.len() >= 6);
    assert_eq!(presets[0].name(), "Init");
    assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
    for preset in &presets[1..] {
        assert!(!prepare_updates(&effect, preset).unwrap().is_empty());
    }
    let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), presets.len(), "names are unique");
}

#[test]
fn compressor_presets_leave_detector_listening_alone() {
    let listen = foniq_dsp::compressor::param::DETECTOR_LISTEN;
    let mut effect = compressor();
    effect.params[listen] = 1.0;
    let captured = capture(&effect, "Listening").unwrap();
    effect.params[listen] = 0.0;
    assert_eq!(prepare_updates(&effect, &captured), Ok(Vec::new()));
}


#[test]
fn filter_factory_presets_are_valid_distinct_and_start_from_init() {
    let effect = filter();
    let presets = factory_presets(EffectType::Filter);
    assert!(presets.len() >= 6);
    assert_eq!(presets[0].name(), "Init");
    assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
    for preset in &presets[1..] {
        let mut applied = filter();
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
fn filter_choices_in_a_preset_must_be_whole() {
    use foniq_dsp::filter::param;
    let effect = filter();
    let captured = capture(&effect, "Current").unwrap();
    for key in ["mode", "slope", "mod_source", "sync"] {
        let mut parameters = captured.parameters().clone();
        assert!(parameters.contains_key(key), "{key}");
        parameters.insert(key.into(), 0.5);
        let fractional = DevicePreset::new(captured.kind(), "Fractional", parameters).unwrap();
        assert!(prepare_updates(&effect, &fractional).is_err(), "{key}");
    }
    let mut parameters = captured.parameters().clone();
    parameters.insert("sync".into(), 7.0);
    let synced = DevicePreset::new(captured.kind(), "Synced", parameters).unwrap();
    assert_eq!(
        prepare_updates(&effect, &synced),
        Ok(vec![(param::SYNC, 7.0)])
    );
}


#[test]
fn gate_factory_presets_are_valid_distinct_and_start_from_init() {
    let effect = gate();
    let presets = factory_presets(EffectType::Gate);
    assert!(presets.len() >= 6);
    assert_eq!(presets[0].name(), "Init");
    assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
    for preset in &presets[1..] {
        let mut applied = gate();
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
fn gate_presets_leave_detector_audition_alone() {
    let listen = foniq_dsp::gate::param::DETECTOR_LISTEN;
    let mut effect = gate();
    effect.params[listen] = 1.0;
    let captured = capture(&effect, "Auditioning").unwrap();
    effect.params[listen] = 0.0;
    assert_eq!(prepare_updates(&effect, &captured), Ok(Vec::new()));
    let mut parameters = captured.parameters().clone();
    parameters.insert("mode".into(), 0.5);
    let half = DevicePreset::new(captured.kind(), "Half", parameters).unwrap();
    assert!(prepare_updates(&effect, &half).is_err());
}


#[test]
fn drive_factory_presets_are_valid_distinct_and_start_from_init() {
    let effect = drive();
    let presets = factory_presets(EffectType::Drive);
    assert!(presets.len() >= 6);
    assert_eq!(presets[0].name(), "Init");
    assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
    for preset in &presets[1..] {
        let mut applied = drive();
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
fn drive_choices_in_a_preset_must_be_whole() {
    let effect = drive();
    let captured = capture(&effect, "Current").unwrap();
    for key in ["character", "quality", "pre_hp_enabled", "post_lp_enabled"] {
        let mut parameters = captured.parameters().clone();
        assert!(parameters.contains_key(key), "{key}");
        parameters.insert(key.into(), 0.5);
        let fractional = DevicePreset::new(captured.kind(), "Fractional", parameters).unwrap();
        assert!(prepare_updates(&effect, &fractional).is_err(), "{key}");
    }
}


#[test]
fn bitcrush_factory_presets_are_valid_distinct_and_start_from_init() {
    let effect = bitcrush();
    let presets = factory_presets(EffectType::Bitcrush);
    assert!(presets.len() >= 6);
    assert_eq!(presets[0].name(), "Init");
    assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
    for preset in &presets[1..] {
        let mut applied = bitcrush();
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
fn bitcrush_switches_in_a_preset_must_be_whole() {
    let effect = bitcrush();
    let captured = capture(&effect, "Current").unwrap();
    for key in ["rounding", "dither", "post_lp_enabled"] {
        let mut parameters = captured.parameters().clone();
        assert!(parameters.contains_key(key), "{key}");
        parameters.insert(key.into(), 0.5);
        let fractional = DevicePreset::new(captured.kind(), "Fractional", parameters).unwrap();
        assert!(prepare_updates(&effect, &fractional).is_err(), "{key}");
    }
}


#[test]
fn delay_factory_presets_are_valid_distinct_and_start_from_init() {
    let effect = delay();
    let presets = factory_presets(EffectType::Delay);
    assert!(presets.len() >= 6);
    assert_eq!(presets[0].name(), "Init");
    assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
    for preset in &presets[1..] {
        let mut applied = delay();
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
