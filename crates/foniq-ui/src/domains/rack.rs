//! Editing an Effect Rack: its chains, the devices inside them and what the
//! macros move.

use std::collections::HashMap;

use foniq_core::automation::AutomationTarget;
use foniq_core::effect::{EffectInfo, EffectType, ParamDescriptor};
use foniq_core::id::{EffectId, TrackId};
use foniq_core::rack::{
    index_after_move, inner_param, range_param, split_inner_param, split_range_param, MacroMapping,
    RackChain, RackDevice, RackState, CHAIN_ON, CHAIN_VOLUME, MACROS, MAX_CHAINS,
    MAX_CHAIN_DEVICES, MAX_MAPPINGS, RACK_PARAMS,
};
use foniq_dsp::rack::RackEffect;
use foniq_engine::commands::EngineCommand;

use super::EngineHandle;
use crate::state::{ProjectTracksState, UiEffect};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RackEdit {
    /// Show a chain and one of its devices.
    Select {
        chain: usize,
        device: usize,
    },
    AddChain,
    RemoveChain(usize),
    AddDevice {
        chain: usize,
        effect_type: EffectType,
    },
    RemoveDevice {
        chain: usize,
        device: usize,
    },
    ToggleDevice {
        chain: usize,
        device: usize,
    },
    MoveDevice {
        chain: usize,
        from: usize,
        to: usize,
    },
    SetDeviceParam {
        chain: usize,
        device: usize,
        param: usize,
        value: f32,
    },
    /// Give a parameter to a macro, or take it back.
    Map {
        chain: usize,
        device: usize,
        param: usize,
        macro_index: Option<usize>,
    },
    /// Sets the low (`high` false) or high end of the range a macro moves a
    /// parameter through, as Live's Min and Max in Map mode.
    SetMapRange {
        chain: usize,
        device: usize,
        param: usize,
        high: bool,
        value: f32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RackMsg {
    pub track_id: TrackId,
    pub effect_id: EffectId,
    pub edit: RackEdit,
}

/// The parameters of a built-in effect a rack can hold.
pub fn descriptors(effect_type: EffectType) -> &'static [ParamDescriptor] {
    // The card asks on every frame: the factory keeps them, built once.
    foniq_dsp::factory::param_descriptors(effect_type)
}

/// Where `target` points once `edit` has changed the rack `effect_id`: what
/// moved is followed, what left is gone. Other edits leave it as it is.
pub fn target_after_rack_edit(
    target: AutomationTarget,
    effect_id: EffectId,
    edit: RackEdit,
) -> Option<AutomationTarget> {
    let AutomationTarget::EffectParam {
        effect_id: of,
        param_index,
    } = target
    else {
        return Some(target);
    };
    if of != effect_id {
        return Some(target);
    }
    // Where the device that was at `(chain, device)` is now.
    let place = |chain: usize, device: usize| match edit {
        RackEdit::RemoveChain(gone) => {
            (chain != gone).then(|| (chain - usize::from(chain > gone), device))
        }
        RackEdit::RemoveDevice {
            chain: of_chain,
            device: gone,
        } if chain == of_chain => {
            (device != gone).then(|| (chain, device - usize::from(device > gone)))
        }
        RackEdit::MoveDevice {
            chain: of_chain,
            from,
            to,
        } if chain == of_chain => Some((chain, index_after_move(device, from, to))),
        _ => Some((chain, device)),
    };
    let param_index = if let Some((chain, device, param)) = split_inner_param(param_index) {
        let (chain, device) = place(chain, device)?;
        inner_param(chain, device, param)
    } else if let Some((chain, device, param, high)) = split_range_param(param_index) {
        let (chain, device) = place(chain, device)?;
        range_param(chain, device, param, high)
    } else {
        // A chain's volume and switch move down with the later chains.
        let chain = [CHAIN_VOLUME, CHAIN_ON]
            .into_iter()
            .find_map(|start| param_index.checked_sub(start).filter(|c| *c < MAX_CHAINS));
        match (edit, chain) {
            (RackEdit::RemoveChain(gone), Some(chain)) if chain == gone => return None,
            (RackEdit::RemoveChain(gone), Some(chain)) if chain > gone => param_index - 1,
            _ => param_index,
        }
    };
    Some(AutomationTarget::EffectParam {
        effect_id,
        param_index,
    })
}

/// The rack of a saved effect, within the limits the card and engine expect.
pub fn loaded_rack(info: &EffectInfo) -> Option<RackState> {
    (info.effect_type == EffectType::Rack)
        .then(|| fit_to_devices(info.rack.clone().unwrap_or_default()))
}

/// A rack read from a file, its device values and mapping ends inside what
/// each device's parameters reach.
pub fn fit_to_devices(rack: RackState) -> RackState {
    let mut rack = rack.sanitized();
    for device in rack.chains.iter_mut().flat_map(|chain| &mut chain.devices) {
        let ranges = descriptors(device.effect_type);
        for (value, range) in device.params.iter_mut().zip(ranges) {
            *value = if value.is_finite() {
                value.clamp(range.min, range.max)
            } else {
                range.default
            };
        }
    }
    let chains = &rack.chains;
    for mapping in &mut rack.mappings {
        let range = chains
            .get(usize::from(mapping.chain))
            .and_then(|chain| chain.devices.get(usize::from(mapping.device)))
            .and_then(|device| descriptors(device.effect_type).get(usize::from(mapping.param)));
        if let Some(range) = range {
            mapping.min = mapping.min.clamp(range.min, range.max);
            mapping.max = mapping.max.clamp(range.min, range.max);
        }
    }
    rack
}

/// A device's value for `param`: its macro's when mapped, else its own.
pub fn device_value(
    rack: &RackState,
    params: &[f32],
    chain: usize,
    device: usize,
    param: usize,
    descriptor: &ParamDescriptor,
) -> f32 {
    if let Some(mapping) = rack.mapping_of(chain, device, param) {
        let amount = params
            .get(usize::from(mapping.macro_index))
            .copied()
            .unwrap_or(0.0);
        return mapping.value_at(amount);
    }
    rack.chains
        .get(chain)
        .and_then(|chain| chain.devices.get(device))
        .and_then(|device| device.params.get(param))
        .copied()
        .unwrap_or(descriptor.default)
}

impl RackMsg {
    /// The effect after this message, when it changes it.
    pub fn edited(&self, tracks: &ProjectTracksState) -> Option<UiEffect> {
        let effect = tracks
            .find(self.track_id)?
            .effects
            .iter()
            .find(|effect| effect.id == self.effect_id)?;
        let mut next = effect.clone();
        let rack = next.rack.as_mut()?;
        match self.edit {
            RackEdit::Select { .. } => return None,
            RackEdit::AddChain => {
                if rack.chains.len() >= MAX_CHAINS {
                    return None;
                }
                rack.chains.push(RackChain::default());
                let index = rack.chains.len() - 1;
                set(&mut next.params, CHAIN_VOLUME + index, 1.0);
                set(&mut next.params, CHAIN_ON + index, 1.0);
            }
            RackEdit::RemoveChain(chain) => {
                if chain >= rack.chains.len() || rack.chains.len() == 1 {
                    return None;
                }
                rack.remove_chain(chain);
                // The later chains keep their volume and switch.
                for start in [CHAIN_VOLUME, CHAIN_ON] {
                    for index in chain..MAX_CHAINS {
                        let value = if index + 1 < MAX_CHAINS {
                            next.params.get(start + index + 1).copied().unwrap_or(1.0)
                        } else {
                            1.0
                        };
                        set(&mut next.params, start + index, value);
                    }
                }
            }
            RackEdit::AddDevice { chain, effect_type } => {
                let devices = &mut rack.chains.get_mut(chain)?.devices;
                if devices.len() >= MAX_CHAIN_DEVICES
                    || matches!(effect_type, EffectType::Rack | EffectType::Grid)
                {
                    return None;
                }
                devices.push(RackDevice {
                    effect_type,
                    params: descriptors(effect_type)
                        .iter()
                        .map(|descriptor| descriptor.default)
                        .collect(),
                    bypass: false,
                });
            }
            RackEdit::RemoveDevice { chain, device } => rack.remove_device(chain, device),
            RackEdit::MoveDevice { chain, from, to } => {
                if !rack.move_device(chain, from, to) {
                    return None;
                }
            }
            RackEdit::ToggleDevice { chain, device } => {
                let device = rack.chains.get_mut(chain)?.devices.get_mut(device)?;
                device.bypass = !device.bypass;
            }
            RackEdit::SetDeviceParam {
                chain,
                device,
                param,
                value,
            } => {
                // A mapped parameter belongs to its macro.
                if !value.is_finite() || rack.mapping_of(chain, device, param).is_some() {
                    return None;
                }
                let slot = rack.chains.get_mut(chain)?.devices.get_mut(device)?;
                let descriptor = descriptors(slot.effect_type).get(param)?;
                if slot.params.len() <= param {
                    slot.params = descriptors(slot.effect_type)
                        .iter()
                        .enumerate()
                        .map(|(index, descriptor)| {
                            slot.params
                                .get(index)
                                .copied()
                                .unwrap_or(descriptor.default)
                        })
                        .collect();
                }
                slot.params[param] = value.clamp(descriptor.min, descriptor.max);
            }
            RackEdit::SetMapRange {
                chain,
                device,
                param,
                high,
                value,
            } => {
                if !value.is_finite() {
                    return None;
                }
                let effect_type = rack.chains.get(chain)?.devices.get(device)?.effect_type;
                let descriptor = descriptors(effect_type).get(param)?;
                let mapping = rack
                    .mappings
                    .iter_mut()
                    .find(|mapping| mapping.targets(chain, device, param))?;
                let value = value.clamp(descriptor.min, descriptor.max);
                if high {
                    mapping.max = value;
                } else {
                    mapping.min = value;
                }
            }
            RackEdit::Map {
                chain,
                device,
                param,
                macro_index,
            } => {
                let effect_type = rack.chains.get(chain)?.devices.get(device)?.effect_type;
                let descriptor = descriptors(effect_type).get(param)?;
                let current = device_value(rack, &next.params, chain, device, param, descriptor);
                rack.mappings
                    .retain(|mapping| !mapping.targets(chain, device, param));
                match macro_index {
                    // The parameter keeps the value the macro gave it.
                    None => {
                        let slot = &mut rack.chains[chain].devices[device];
                        if let Some(value) = slot.params.get_mut(param) {
                            *value = current;
                        }
                    }
                    Some(index) => {
                        if index >= MACROS || rack.mappings.len() >= MAX_MAPPINGS {
                            return None;
                        }
                        let unused = !rack
                            .mappings
                            .iter()
                            .any(|mapping| usize::from(mapping.macro_index) == index);
                        rack.mappings.push(MacroMapping {
                            macro_index: index as u8,
                            chain: chain as u8,
                            device: device as u8,
                            param: param as u8,
                            min: descriptor.min,
                            max: descriptor.max,
                        });
                        // A free macro starts where the parameter is, so
                        // mapping it does not change the sound.
                        let span = descriptor.max - descriptor.min;
                        if unused && span.abs() > f32::EPSILON {
                            set(
                                &mut next.params,
                                index,
                                ((current - descriptor.min) / span).clamp(0.0, 1.0),
                            );
                        }
                    }
                }
            }
        }
        let changed = next.rack != effect.rack || next.params != effect.params;
        changed.then_some(next)
    }
}

fn set(params: &mut Vec<f32>, index: usize, value: f32) {
    while params.len() <= index {
        let default = RACK_PARAMS.get(params.len()).map_or(0.0, |d| d.default);
        params.push(default);
    }
    params[index] = value;
}

/// The command putting `effect`'s rack into a chain at `position`.
pub fn insert_command(
    track_id: TrackId,
    effect: &UiEffect,
    rack: &RackState,
    sample_rate: u32,
    position: Option<usize>,
) -> (EngineCommand, u32) {
    let device = RackEffect::new(rack, sample_rate as f32, &effect.params);
    let latency = foniq_dsp::effect::AudioEffect::latency_samples(&device);
    (
        EngineCommand::InsertEffect {
            track_id,
            effect_id: effect.id,
            effect: Box::new(device),
            position,
        },
        latency,
    )
}

/// Which chain and device each rack's card shows. Not saved with the project.
#[derive(Debug, Default)]
pub struct RackUiState {
    selected: HashMap<EffectId, (usize, usize)>,
}

impl RackUiState {
    /// The chain and device shown, kept within what `rack` holds.
    pub fn selected(&self, effect_id: EffectId, rack: &RackState) -> (usize, usize) {
        let (chain, device) = self.selected.get(&effect_id).copied().unwrap_or((0, 0));
        let chain = chain.min(rack.chains.len().saturating_sub(1));
        let devices = rack
            .chains
            .get(chain)
            .map_or(0, |chain| chain.devices.len());
        (chain, device.min(devices.saturating_sub(1)))
    }

    /// Apply `msg`; returns whether the rack was rebuilt, which needs the
    /// routing prepared again.
    pub fn update(
        &mut self,
        msg: RackMsg,
        engine: &mut impl EngineHandle,
        tracks: &mut std::sync::Arc<ProjectTracksState>,
        sample_rate: u32,
    ) -> bool {
        if let RackEdit::Select { chain, device } = msg.edit {
            self.selected.insert(msg.effect_id, (chain, device));
            return false;
        }
        let Some(mut next) = msg.edited(tracks) else {
            return false;
        };
        let Some(rack) = next.rack.clone() else {
            return false;
        };
        let Some(track) = std::sync::Arc::make_mut(tracks).find_mut(msg.track_id) else {
            return false;
        };
        let Some(position) = track
            .effects
            .iter()
            .position(|effect| effect.id == msg.effect_id)
        else {
            return false;
        };
        // A knob turn reaches the running rack; anything else rebuilds it.
        if let RackEdit::SetDeviceParam {
            chain,
            device,
            param,
            ..
        } = msg.edit
        {
            if let Some(value) = rack.chains[chain].devices[device].params.get(param) {
                engine.send(EngineCommand::SetEffectParam {
                    track_id: msg.track_id,
                    effect_id: msg.effect_id,
                    param_index: inner_param(chain, device, param),
                    value: *value,
                });
            }
            track.effects[position] = next;
            return false;
        }
        // So does a range: the running rack takes it in place.
        if let RackEdit::SetMapRange {
            chain,
            device,
            param,
            high,
            ..
        } = msg.edit
        {
            if let Some(mapping) = rack.mapping_of(chain, device, param) {
                engine.send(EngineCommand::SetEffectParam {
                    track_id: msg.track_id,
                    effect_id: msg.effect_id,
                    param_index: foniq_core::rack::range_param(chain, device, param, high),
                    value: if high { mapping.max } else { mapping.min },
                });
            }
            track.effects[position] = next;
            return false;
        }
        match msg.edit {
            // The moved device stays the one shown.
            RackEdit::MoveDevice { chain, to, .. } => {
                self.selected.insert(msg.effect_id, (chain, to));
            }
            RackEdit::AddChain => {
                self.selected
                    .insert(msg.effect_id, (rack.chains.len() - 1, 0));
            }
            // What was shown stays shown when something before it goes.
            RackEdit::RemoveChain(gone) => {
                if let Some((chain, device)) = self.selected.get_mut(&msg.effect_id) {
                    if *chain > gone {
                        *chain -= 1;
                    } else if *chain == gone {
                        *device = 0;
                    }
                }
            }
            RackEdit::RemoveDevice {
                chain: of_chain,
                device: gone,
            } => {
                if let Some((chain, device)) = self.selected.get_mut(&msg.effect_id) {
                    if *chain == of_chain && *device > gone {
                        *device -= 1;
                    }
                }
            }
            RackEdit::AddDevice { chain, .. } => {
                let device = rack.chains[chain].devices.len() - 1;
                self.selected.insert(msg.effect_id, (chain, device));
            }
            _ => {}
        }
        let (insert, latency) =
            insert_command(msg.track_id, &next, &rack, sample_rate, Some(position));
        engine.send(EngineCommand::RemoveEffect(msg.track_id, msg.effect_id));
        engine.send(insert);
        engine.send(EngineCommand::SetEffectBypass {
            track_id: msg.track_id,
            effect_id: msg.effect_id,
            bypass: next.bypass,
        });
        next.latency_samples = Some(latency);
        track.effects[position] = next;
        true
    }
}

#[cfg(test)]
#[path = "rack_domain_tests.rs"]
mod tests;
