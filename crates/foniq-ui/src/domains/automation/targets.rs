//! What a lane automates: targets, their values, descriptors and labels.

use super::*;

/// The automation target a device control (instrument or effect slot)
/// automates, resolving plugin devices to `PluginParam`. `None` when the
/// slot cannot be automated (drum pads).
pub fn automation_target_for(
    slot: &crate::domains::device_params::DeviceSlot,
    param_index: usize,
    track: &ProjectTrack,
) -> Option<AutomationTarget> {
    use crate::domains::device_params::DeviceSlot;
    match slot {
        DeviceSlot::Effect(effect_id) => {
            let effect = track.effects.iter().find(|e| e.id == *effect_id)?;
            if effect.plugin_ref.is_some() || effect.plugin_name.is_some() {
                Some(AutomationTarget::PluginParam {
                    effect_id: Some(*effect_id),
                    param_id: param_index as u32,
                })
            } else {
                Some(AutomationTarget::EffectParam {
                    effect_id: *effect_id,
                    param_index,
                })
            }
        }
        DeviceSlot::Instrument => {
            if track.plugin_instrument_ref.is_some() || track.plugin_instrument_name.is_some() {
                Some(AutomationTarget::PluginParam {
                    effect_id: None,
                    param_id: param_index as u32,
                })
            } else {
                Some(AutomationTarget::InstrumentParam { param_index })
            }
        }
        DeviceSlot::DrumPad(_) => None,
    }
}

/// The same control as `target` of `from`, on `to`: itself for what every
/// track has, the parameter of the like device for a device's (the n-th of
/// its kind there). None where `to` has no such device.
pub fn target_on_track(
    target: AutomationTarget,
    from: &ProjectTrack,
    to: &ProjectTrack,
) -> Option<AutomationTarget> {
    let like = |a: &crate::state::UiEffect, b: &crate::state::UiEffect| {
        a.effect_type == b.effect_type && a.plugin_ref == b.plugin_ref
    };
    let effect_on_other = |effect_id| {
        let effect = from.effects.iter().find(|e| e.id == effect_id)?;
        let nth = from
            .effects
            .iter()
            .take_while(|e| e.id != effect_id)
            .filter(|e| like(e, effect))
            .count();
        to.effects
            .iter()
            .filter(|e| like(e, effect))
            .nth(nth)
            .map(|e| e.id)
    };
    let same_instrument = from.instrument_kind == to.instrument_kind
        && from.plugin_instrument_ref == to.plugin_instrument_ref;
    match target {
        AutomationTarget::EffectParam {
            effect_id,
            param_index,
        } => effect_on_other(effect_id).map(|effect_id| AutomationTarget::EffectParam {
            effect_id,
            param_index,
        }),
        AutomationTarget::PluginParam {
            effect_id: Some(effect_id),
            param_id,
        } => effect_on_other(effect_id).map(|effect_id| AutomationTarget::PluginParam {
            effect_id: Some(effect_id),
            param_id,
        }),
        AutomationTarget::InstrumentParam { .. }
        | AutomationTarget::PluginParam {
            effect_id: None, ..
        } => same_instrument.then_some(target),
        AutomationTarget::Tempo => None,
        other => copies_between_tracks(other).then_some(other),
    }
}

/// Whether a lane of this target does the same on any track.
pub fn copies_between_tracks(target: AutomationTarget) -> bool {
    matches!(
        target,
        AutomationTarget::TrackGain
            | AutomationTarget::TrackPan
            | AutomationTarget::TrackMute
            | AutomationTarget::TrackSwingOffset
            | AutomationTarget::Send { .. }
    )
}

/// The target's CURRENT (un-automated) value, normalized 0..1.
/// This seeds new lanes and draws the reference line. Track gain's
/// native range is 0..2 (see the arrangement domain clamp).
pub fn normalized_target_value(target: &AutomationTarget, track: &ProjectTrack) -> Option<f32> {
    match target {
        AutomationTarget::TrackGain => Some((track.gain / 2.0).clamp(0.0, 1.0)),
        AutomationTarget::TrackPan => Some(track.pan.clamp(0.0, 1.0)),
        AutomationTarget::TrackMute => Some(if track.mute { 1.0 } else { 0.0 }),
        AutomationTarget::TrackSwingOffset => Some(
            track
                .swing_offset
                .unwrap_or_default()
                .normalized()
                .clamp(0.0, 1.0),
        ),
        AutomationTarget::EffectParam {
            effect_id,
            param_index,
        } => {
            let effect = track.effects.iter().find(|e| e.id == *effect_id)?;
            let d = effect.descriptors.get(*param_index)?;
            let v = effect
                .params
                .get(*param_index)
                .copied()
                .unwrap_or(d.default);
            Some(((v - d.min) / (d.max - d.min).max(f32::EPSILON)).clamp(0.0, 1.0))
        }
        AutomationTarget::InstrumentParam { param_index } => {
            if !track.plugin_instrument_descriptors.is_empty() {
                let d = track.plugin_instrument_descriptors.get(*param_index)?;
                // Plugin values are not mirrored UI-side; use the default.
                Some(((d.default - d.min) / (d.max - d.min).max(f32::EPSILON)).clamp(0.0, 1.0))
            } else {
                let kind = track.instrument_kind?;
                let d = foniq_instruments::descriptors_for(kind).get(*param_index)?;
                let v = track
                    .instrument_params
                    .get(*param_index)
                    .copied()
                    .unwrap_or(d.default);
                Some(((v - d.min) / (d.max - d.min).max(f32::EPSILON)).clamp(0.0, 1.0))
            }
        }
        // The project tempo belongs to the transport: see `AddTempoLane`.
        AutomationTarget::PluginParam { .. } | AutomationTarget::Tempo => None,
        AutomationTarget::Send { bus_id } => Some(
            track
                .sends
                .iter()
                .find(|(b, _)| b == bus_id)
                .map(|(_, amount)| *amount)
                .unwrap_or(0.0)
                .clamp(0.0, 1.0),
        ),
    }
}

/// Descriptor for send lanes: native 0..1, off by default.
pub static SEND_DESCRIPTOR: foniq_core::effect::ParamDescriptor =
    foniq_core::effect::ParamDescriptor {
        name: "Send",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        unit: "",
    };

pub static TRACK_SWING_OFFSET_DESCRIPTOR: foniq_core::effect::ParamDescriptor =
    foniq_core::effect::ParamDescriptor {
        name: "Track Swing",
        min: -25.0,
        max: 25.0,
        default: 0.0,
        unit: "%",
    };

pub static TEMPO_DESCRIPTOR: foniq_core::effect::ParamDescriptor =
    foniq_core::effect::ParamDescriptor {
        name: "Tempo",
        min: foniq_core::tempo::MIN_AUTOMATED_BPM as f32,
        max: foniq_core::tempo::MAX_AUTOMATED_BPM as f32,
        default: foniq_core::constants::DEFAULT_BPM as f32,
        unit: "BPM",
    };

/// The static descriptor behind a target, when one exists (effect
/// and instrument params). Gain/pan have implicit ranges.
pub fn target_descriptor(
    target: &AutomationTarget,
    track: &ProjectTrack,
) -> Option<&'static foniq_core::effect::ParamDescriptor> {
    match target {
        AutomationTarget::EffectParam {
            effect_id,
            param_index,
        } => track
            .effects
            .iter()
            .find(|e| e.id == *effect_id)?
            .descriptors
            .get(*param_index),
        AutomationTarget::InstrumentParam { param_index } => {
            if !track.plugin_instrument_descriptors.is_empty() {
                track.plugin_instrument_descriptors.get(*param_index)
            } else {
                foniq_instruments::descriptors_for(track.instrument_kind?).get(*param_index)
            }
        }
        AutomationTarget::Send { .. } => Some(&SEND_DESCRIPTOR),
        AutomationTarget::TrackSwingOffset => Some(&TRACK_SWING_OFFSET_DESCRIPTOR),
        AutomationTarget::Tempo => Some(&TEMPO_DESCRIPTOR),
        _ => None,
    }
}

/// Human-readable name for a lane target, for lane headers and the
/// add-lane picker.
pub fn target_label(target: &AutomationTarget, track: &ProjectTrack) -> String {
    match target {
        AutomationTarget::TrackGain => "Volume".to_string(),
        AutomationTarget::TrackPan => "Pan".to_string(),
        AutomationTarget::TrackMute => "Track Mute".to_string(),
        AutomationTarget::TrackSwingOffset => "Track Swing".to_string(),
        AutomationTarget::EffectParam {
            effect_id,
            param_index,
        } => {
            let Some(effect) = track.effects.iter().find(|e| e.id == *effect_id) else {
                return "Missing effect".to_string();
            };
            let effect_name = effect
                .plugin_name
                .clone()
                .unwrap_or_else(|| format!("{:?}", effect.effect_type));
            match effect.descriptors.get(*param_index) {
                Some(d) => format!("{effect_name}: {}", d.name),
                None => format!("{effect_name}: P{param_index}"),
            }
        }
        AutomationTarget::InstrumentParam { param_index } => {
            let (name, descriptors) = if !track.plugin_instrument_descriptors.is_empty() {
                (
                    track.plugin_instrument_name.as_deref().unwrap_or("Plugin"),
                    track.plugin_instrument_descriptors,
                )
            } else {
                (
                    "Instrument",
                    track
                        .instrument_kind
                        .map(foniq_instruments::descriptors_for)
                        .unwrap_or(&[]),
                )
            };
            match descriptors.get(*param_index) {
                Some(d) => format!("{name}: {}", d.name),
                None => format!("{name} P{param_index}"),
            }
        }
        AutomationTarget::PluginParam { .. } => "Plugin param".to_string(),
        // The bus name isn't reachable from the owning track; the
        // caller-facing label fn below adds it when buses are known.
        AutomationTarget::Send { .. } => "Send".to_string(),
        AutomationTarget::Tempo => "Tempo".to_string(),
    }
}

/// [`target_label`], with bus names resolved for send lanes.
pub fn target_label_with_buses(
    target: &AutomationTarget,
    track: &ProjectTrack,
    buses: &[ProjectTrack],
) -> String {
    if let AutomationTarget::Send { bus_id } = target {
        if let Some(bus) = buses.iter().find(|b| b.id == *bus_id) {
            return format!("Send: {}", bus.name);
        }
        return "Send: (removed bus)".to_string();
    }
    target_label(target, track)
}

