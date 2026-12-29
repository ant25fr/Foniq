//! Built-in device preset selection and validated parameter changes.

use foniq_core::device_preset::{DevicePreset, DevicePresetKind};
use foniq_core::effect::EffectType;
use foniq_core::id::TrackId;
use foniq_core::midi::InstrumentKind;

use crate::domains::device_params::{DeviceParams, DeviceSlot};
#[cfg(test)]
use crate::state::UiEffect;

#[derive(Debug, Clone)]
pub enum DevicePresetMsg {
    Load(TrackId, DeviceSlot),
    Save(TrackId, DeviceSlot),
    Loaded(PresetLoadRequest, Result<Option<DevicePreset>, String>),
    Saved(PresetSaveRequest, Result<Option<DevicePreset>, String>),
}

#[derive(Debug, Clone)]
pub struct PresetSaveRequest {
    pub token: u64,
    pub track_id: TrackId,
    pub slot: DeviceSlot,
    pub preset: DevicePreset,
}

#[derive(Debug, Clone)]
pub struct PresetLoadRequest {
    pub token: u64,
    pub track_id: TrackId,
    pub slot: DeviceSlot,
    pub expected: DevicePreset,
}

/// One stored parameter: its index, preset key and whether it only takes
/// whole numbers, as switches and choices do.
type PresetParam = (usize, &'static str, bool);

pub struct PresetPresentation {
    pub options: Vec<DevicePreset>,
    pub selected: Option<DevicePreset>,
    pub modified: bool,
    pub previous: Option<DevicePreset>,
    pub next: Option<DevicePreset>,
}

pub fn presentation<'a>(
    device: impl Into<DeviceParams<'a>>,
    remembered: Option<&DevicePreset>,
) -> PresetPresentation {
    let device = device.into();
    let presets = presets_for(device.kind);
    // One remembered from the instrument that was there is not this one's.
    let remembered = remembered.filter(|preset| preset.kind() == device.kind);
    let selected = remembered.cloned().or_else(|| {
        presets
            .iter()
            .find(|preset| prepare_updates(device, preset).is_ok_and(|updates| updates.is_empty()))
            .cloned()
    });
    let position = selected
        .as_ref()
        .and_then(|selected| presets.iter().position(|preset| preset == selected));
    let adjacent = |forward: bool| {
        if presets.is_empty() {
            return None;
        }
        let index = match (position, forward) {
            (Some(index), true) => (index + 1) % presets.len(),
            (Some(index), false) => (index + presets.len() - 1) % presets.len(),
            (None, true) => 0,
            (None, false) => presets.len() - 1,
        };
        Some(presets[index].clone())
    };
    let previous = adjacent(false);
    let next = adjacent(true);
    let modified = selected.as_ref().is_some_and(|preset| {
        prepare_updates(device, preset).map_or(true, |updates| !updates.is_empty())
    });
    PresetPresentation {
        options: presets,
        selected,
        modified,
        previous,
        next,
    }
}

fn parameter_keys(device: &DeviceParams) -> Result<Vec<PresetParam>, String> {
    if device.plugin {
        return Err("Use the plugin's own preset controls for this device".into());
    }
    let effect_type = match device.kind {
        DevicePresetKind::Effect(effect_type) => effect_type,
        DevicePresetKind::Instrument(InstrumentKind::SubtractiveSynth) => {
            return Ok(synth_keys());
        }
        DevicePresetKind::Instrument(InstrumentKind::Sampler) => {
            return Ok(sampler_keys());
        }
        DevicePresetKind::Instrument(InstrumentKind::WavetableSynth) => {
            return Ok(wavetable_keys());
        }
        DevicePresetKind::Instrument(InstrumentKind::FmSynth) => {
            return Ok(fm_keys());
        }
        DevicePresetKind::Instrument(InstrumentKind::PluckedString) => {
            return Ok(plucked_keys());
        }
        DevicePresetKind::Instrument(InstrumentKind::AnalogDrums) => {
            return Ok(ANALOG_DRUMS_KEYS.to_vec());
        }
        DevicePresetKind::Instrument(InstrumentKind::Mallets) => {
            return Ok(MALLETS_KEYS.to_vec());
        }
        DevicePresetKind::Instrument(InstrumentKind::HybridSynth) => {
            return Ok(HYBRID_KEYS.to_vec());
        }
        DevicePresetKind::Instrument(InstrumentKind::GranularSynth) => {
            return Ok(GRANULAR_KEYS.to_vec());
        }
        DevicePresetKind::Instrument(_) => {
            return Err("Presets are not yet supported by this built-in device".into());
        }
    };
    match effect_type {
        EffectType::Gain => Ok(GAIN_KEYS
            .iter()
            .enumerate()
            .map(|(index, key)| {
                let whole = foniq_dsp::gain::param::POLARITY.contains(&index);
                (index, *key, whole)
            })
            .collect()),
        EffectType::Eq => Ok(EQ_KEYS.to_vec()),
        EffectType::Compressor => Ok(COMPRESSOR_KEYS.to_vec()),
        EffectType::Filter => Ok(FILTER_KEYS.to_vec()),
        EffectType::Gate => Ok(GATE_KEYS.to_vec()),
        EffectType::Drive => Ok(DRIVE_KEYS.to_vec()),
        EffectType::Bitcrush => Ok(BITCRUSH_KEYS.to_vec()),
        EffectType::Delay => Ok(DELAY_KEYS.to_vec()),
        EffectType::Echo => Ok(ECHO_KEYS.to_vec()),
        EffectType::Limiter => Ok(LIMITER_KEYS.to_vec()),
        EffectType::Saturator => Ok(SATURATOR_KEYS.to_vec()),
        EffectType::Reverb => Ok(REVERB_KEYS.to_vec()),
        EffectType::AutoPan => Ok(AUTO_PAN_KEYS.to_vec()),
        EffectType::MultibandDynamics => Ok(MULTIBAND_DYNAMICS_KEYS.to_vec()),
        EffectType::Phaser => Ok(PHASER_KEYS.to_vec()),
        EffectType::Chorus => Ok(CHORUS_KEYS.to_vec()),
        EffectType::Flanger => Ok(FLANGER_KEYS.to_vec()),
        EffectType::StereoWidener => Ok(STEREO_WIDENER_KEYS.to_vec()),
        EffectType::Imager => Ok(IMAGER_KEYS.to_vec()),
        EffectType::KeyFinder => Ok(KEY_FINDER_KEYS.to_vec()),
        EffectType::KeyMatch => Ok(KEY_MATCH_KEYS.to_vec()),
        EffectType::Distortion => Ok(DISTORTION_KEYS.to_vec()),
        EffectType::PitchShifter => Ok(PITCH_SHIFTER_KEYS.to_vec()),
        EffectType::RingModulator => Ok(RING_MODULATOR_KEYS.to_vec()),
        EffectType::FrequencyShifter => Ok(FREQUENCY_SHIFTER_KEYS.to_vec()),
        EffectType::Tape => Ok(TAPE_KEYS.to_vec()),
        EffectType::Exciter => Ok(EXCITER_KEYS.to_vec()),
        EffectType::Microshift => Ok(MICROSHIFT_KEYS.to_vec()),
        EffectType::Tremolo => Ok(TREMOLO_KEYS.to_vec()),
        EffectType::DeEsser => Ok(DE_ESSER_KEYS.to_vec()),
        EffectType::TransientShaper => Ok(TRANSIENT_SHAPER_KEYS.to_vec()),
        EffectType::Duck => Ok(DUCK_KEYS.to_vec()),
        EffectType::Maximizer => Ok(MAXIMIZER_KEYS.to_vec()),
        EffectType::Vocoder => Ok(VOCODER_KEYS.to_vec()),
        EffectType::Cabinet => Ok(CABINET_KEYS.to_vec()),
        EffectType::Convolution => Ok(CONVOLUTION_KEYS.to_vec()),
        EffectType::Vinyl => Ok(VINYL_KEYS.to_vec()),
        EffectType::Spyglass => Ok(SPYGLASS_KEYS.to_vec()),
        EffectType::Rack => Err("Racks have no presets yet".into()),
        EffectType::ParametricEq => Ok(parametric_eq_keys().to_vec()),
        // A patch is more than its knobs.
        EffectType::Grid => Err("Grids have no presets yet".into()),
    }
}

pub fn capture<'a>(
    device: impl Into<DeviceParams<'a>>,
    name: &str,
) -> Result<DevicePreset, String> {
    let device = device.into();
    let parameters = parameter_keys(&device)?
        .into_iter()
        .map(|(index, key, _)| {
            let descriptor = device
                .descriptors
                .get(index)
                .ok_or_else(|| "The device's parameters are unavailable".to_string())?;
            let value = device
                .params
                .get(index)
                .copied()
                .unwrap_or(descriptor.default);
            Ok((key.to_owned(), value))
        })
        .collect::<Result<_, String>>()?;
    DevicePreset::new(device.kind, name, parameters).map_err(|error| error.to_string())
}

pub fn prepare_updates<'a>(
    device: impl Into<DeviceParams<'a>>,
    preset: &DevicePreset,
) -> Result<Vec<(usize, f32)>, String> {
    let device = device.into();
    let keys = parameter_keys(&device)?;
    if preset.kind() != device.kind {
        return Err("This preset belongs to a different device".into());
    }
    if preset.parameters().len() != keys.len() {
        return Err("The preset does not contain this device's complete parameter set".into());
    }
    let mut updates = Vec::new();
    for (index, key, whole) in keys {
        let value = *preset
            .parameters()
            .get(key)
            .ok_or_else(|| format!("The preset is missing parameter {key}"))?;
        let descriptor = device
            .descriptors
            .get(index)
            .ok_or_else(|| "The device's parameters are unavailable".to_string())?;
        if !value.is_finite()
            || !(descriptor.min..=descriptor.max).contains(&value)
            || (whole && value.fract() != 0.0)
        {
            return Err(format!(
                "Preset parameter {key} is outside its supported range"
            ));
        }
        if device
            .params
            .get(index)
            .copied()
            .unwrap_or(descriptor.default)
            != value
        {
            updates.push((index, value));
        }
    }
    Ok(updates)
}

/// Every built-in device's factory presets, by kind.
pub fn presets_for(kind: DevicePresetKind) -> Vec<DevicePreset> {
    match kind {
        DevicePresetKind::Effect(effect_type) => factory_presets(effect_type),
        DevicePresetKind::Instrument(instrument) => with_extras(
            kind,
            match instrument {
                InstrumentKind::SubtractiveSynth => synth_factory_presets(),
                InstrumentKind::Sampler => sampler_factory_presets(),
                InstrumentKind::WavetableSynth => wavetable_factory_presets(),
                InstrumentKind::FmSynth => fm_factory_presets(),
                InstrumentKind::PluckedString => plucked_factory_presets(),
                InstrumentKind::AnalogDrums => analog_drums_factory_presets(),
                InstrumentKind::Mallets => mallets_factory_presets(),
                InstrumentKind::HybridSynth => hybrid_factory_presets(),
                InstrumentKind::GranularSynth => granular_factory_presets(),
                _ => return Vec::new(),
            },
        ),
    }
}

pub fn factory_presets(effect_type: EffectType) -> Vec<DevicePreset> {
    let kind = DevicePresetKind::Effect(effect_type);
    with_extras(kind, first_factory_presets(effect_type))
}

/// `presets` followed by the presets [`extra`] adds for `kind`.
fn with_extras(kind: DevicePresetKind, mut presets: Vec<DevicePreset>) -> Vec<DevicePreset> {
    let extras = extra::extras(kind);
    if extras.is_empty() {
        return presets;
    }
    let descriptors = match kind {
        DevicePresetKind::Effect(effect_type) => foniq_dsp::factory::param_descriptors(effect_type),
        DevicePresetKind::Instrument(instrument) => foniq_instruments::descriptors_for(instrument),
    };
    let defaults: Vec<f32> = descriptors
        .iter()
        .map(|descriptor| descriptor.default)
        .collect();
    let device = DeviceParams {
        slot: crate::domains::device_params::DeviceSlot::Instrument,
        kind,
        params: &defaults,
        descriptors,
        bypass: false,
        plugin: false,
    };
    let Ok(keys) = parameter_keys(&device) else {
        return presets;
    };
    presets.extend(keyed_presets(kind, &keys, descriptors, extras));
    presets
}

#[path = "device_presets_extra.rs"]
mod extra;

#[path = "device_presets_factory.rs"]
mod factory;
use factory::*;
#[path = "device_presets_factory_dynamics.rs"]
mod factory_dynamics;
use factory_dynamics::*;
#[path = "device_presets_factory_time.rs"]
mod factory_time;
use factory_time::*;
#[path = "device_presets_instruments.rs"]
mod instruments;
use instruments::*;

/// Presets that start from the device's defaults and change the named keys.
fn keyed_presets(
    kind: DevicePresetKind,
    keys: &[PresetParam],
    descriptors: &[foniq_core::effect::ParamDescriptor],
    presets: &[(&str, &[(&str, f32)])],
) -> Vec<DevicePreset> {
    presets
        .iter()
        .filter_map(|(name, changes)| {
            debug_assert!(
                changes
                    .iter()
                    .all(|(changed, _)| keys.iter().any(|(_, key, _)| key == changed)),
                "{name} names a parameter the device does not store"
            );
            let parameters = keys
                .iter()
                .map(|(index, key, _)| {
                    let value = changes
                        .iter()
                        .find(|(changed, _)| changed == key)
                        .map_or(descriptors[*index].default, |(_, value)| *value);
                    ((*key).to_owned(), value)
                })
                .collect();
            DevicePreset::new(kind, *name, parameters).ok()
        })
        .collect()
}

#[path = "device_presets_keys.rs"]
mod keys;
use keys::*;

#[cfg(test)]
#[path = "device_presets_presentation_tests.rs"]
mod presentation_tests;
