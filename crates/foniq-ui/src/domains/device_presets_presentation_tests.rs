use super::*;
use foniq_core::id::EffectId;

fn gain() -> UiEffect {
    let descriptors =
        foniq_dsp::factory::create_effect(EffectType::Gain, 44_100.0).param_descriptors();
    UiEffect {
        grid: None,
        rack: None,
        reconfiguration_failed: false,
        latency_samples: Some(0),
        id: EffectId::new(),
        effect_type: EffectType::Gain,
        bypass: false,
        params: descriptors
            .iter()
            .map(|descriptor| descriptor.default)
            .collect(),
        descriptors,
        plugin_name: None,
        has_plugin_gui: false,
        plugin_ref: None,
        sidechains: Vec::new(),
        inactive_sidechains: Vec::new(),
        external_inputs: Vec::new(),
    }
}

fn eq() -> UiEffect {
    let descriptors =
        foniq_dsp::factory::create_effect(EffectType::Eq, 44_100.0).param_descriptors();
    UiEffect {
        effect_type: EffectType::Eq,
        params: descriptors
            .iter()
            .map(|descriptor| descriptor.default)
            .collect(),
        descriptors,
        ..gain()
    }
}

fn compressor() -> UiEffect {
    let descriptors =
        foniq_dsp::factory::create_effect(EffectType::Compressor, 44_100.0).param_descriptors();
    UiEffect {
        effect_type: EffectType::Compressor,
        params: descriptors
            .iter()
            .map(|descriptor| descriptor.default)
            .collect(),
        descriptors,
        ..gain()
    }
}

fn filter() -> UiEffect {
    let descriptors =
        foniq_dsp::factory::create_effect(EffectType::Filter, 44_100.0).param_descriptors();
    UiEffect {
        effect_type: EffectType::Filter,
        params: descriptors
            .iter()
            .map(|descriptor| descriptor.default)
            .collect(),
        descriptors,
        ..gain()
    }
}

fn gate() -> UiEffect {
    let descriptors =
        foniq_dsp::factory::create_effect(EffectType::Gate, 44_100.0).param_descriptors();
    UiEffect {
        effect_type: EffectType::Gate,
        params: descriptors
            .iter()
            .map(|descriptor| descriptor.default)
            .collect(),
        descriptors,
        ..gain()
    }
}

fn drive() -> UiEffect {
    let descriptors =
        foniq_dsp::factory::create_effect(EffectType::Drive, 44_100.0).param_descriptors();
    UiEffect {
        effect_type: EffectType::Drive,
        params: descriptors
            .iter()
            .map(|descriptor| descriptor.default)
            .collect(),
        descriptors,
        ..gain()
    }
}

fn bitcrush() -> UiEffect {
    let descriptors =
        foniq_dsp::factory::create_effect(EffectType::Bitcrush, 44_100.0).param_descriptors();
    UiEffect {
        effect_type: EffectType::Bitcrush,
        params: descriptors
            .iter()
            .map(|descriptor| descriptor.default)
            .collect(),
        descriptors,
        ..gain()
    }
}

fn delay() -> UiEffect {
    let descriptors =
        foniq_dsp::factory::create_effect(EffectType::Delay, 44_100.0).param_descriptors();
    UiEffect {
        effect_type: EffectType::Delay,
        params: descriptors
            .iter()
            .map(|descriptor| descriptor.default)
            .collect(),
        descriptors,
        ..gain()
    }
}

fn echo() -> UiEffect {
    let descriptors =
        foniq_dsp::factory::create_effect(EffectType::Echo, 44_100.0).param_descriptors();
    UiEffect {
        effect_type: EffectType::Echo,
        params: descriptors
            .iter()
            .map(|descriptor| descriptor.default)
            .collect(),
        descriptors,
        ..gain()
    }
}

fn reverb() -> UiEffect {
    let descriptors =
        foniq_dsp::factory::create_effect(EffectType::Reverb, 44_100.0).param_descriptors();
    UiEffect {
        effect_type: EffectType::Reverb,
        params: descriptors
            .iter()
            .map(|descriptor| descriptor.default)
            .collect(),
        descriptors,
        ..gain()
    }
}

fn auto_pan() -> UiEffect {
    let descriptors =
        foniq_dsp::factory::create_effect(EffectType::AutoPan, 44_100.0).param_descriptors();
    UiEffect {
        effect_type: EffectType::AutoPan,
        params: descriptors
            .iter()
            .map(|descriptor| descriptor.default)
            .collect(),
        descriptors,
        ..gain()
    }
}

/// A built-in effect of `effect_type` at its defaults.
fn native(effect_type: EffectType) -> UiEffect {
    let descriptors =
        foniq_dsp::factory::create_effect(effect_type, 44_100.0).param_descriptors();
    UiEffect {
        effect_type,
        params: descriptors
            .iter()
            .map(|descriptor| descriptor.default)
            .collect(),
        descriptors,
        ..gain()
    }
}

/// A track holding the native `kind` at its defaults.
fn instrument_track(kind: InstrumentKind) -> crate::state::ProjectTrack {
    let mut track = crate::state::ProjectTrack::new(TrackId::new(), "Keys".into(), 0);
    track.has_instrument = true;
    track.instrument_kind = Some(kind);
    track.instrument_params = foniq_instruments::descriptors_for(kind)
        .iter()
        .map(|descriptor| descriptor.default)
        .collect();
    track
}

/// `kind`'s factory presets start from Init and include `named`; each
/// of the others changes something and survives being captured again,
/// and no two share a name.
fn assert_instrument_presets(kind: InstrumentKind, named: &str) {
    let track = instrument_track(kind);
    let device = DeviceParams::instrument(&track).unwrap();
    let presets = presets_for(device.kind);
    assert!(presets.len() >= 6);
    assert_eq!(presets[0].name(), "Init");
    assert!(presets.iter().any(|preset| preset.name() == named));
    assert_eq!(prepare_updates(device, &presets[0]), Ok(Vec::new()));
    for preset in &presets[1..] {
        let mut applied = instrument_track(kind);
        for (index, value) in prepare_updates(device, preset).unwrap() {
            applied.instrument_params[index] = value;
        }
        assert_ne!(
            applied.instrument_params,
            track.instrument_params,
            "{}",
            preset.name()
        );
        let captured = capture(DeviceParams::instrument(&applied).unwrap(), preset.name());
        assert_eq!(captured.as_ref(), Ok(preset));
    }
    let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), presets.len(), "names are unique");
}

fn phaser() -> UiEffect {
    let descriptors =
        foniq_dsp::factory::create_effect(EffectType::Phaser, 44_100.0).param_descriptors();
    UiEffect {
        effect_type: EffectType::Phaser,
        params: descriptors
            .iter()
            .map(|descriptor| descriptor.default)
            .collect(),
        descriptors,
        ..gain()
    }
}

#[path = "device_presets_presentation_tests_effect_presets.rs"]
mod effect_presets;

#[path = "device_presets_presentation_tests_more_effect_presets.rs"]
mod more_effect_presets;

#[path = "device_presets_presentation_tests_instrument_presets.rs"]
mod instrument_presets;
