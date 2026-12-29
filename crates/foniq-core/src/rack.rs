//! An audio effect rack: parallel chains of built-in effects, with macros that
//! move their parameters.

use serde::{Deserialize, Serialize};

use crate::effect::{EffectType, ParamDescriptor};

pub const MAX_CHAINS: usize = 4;
pub const MAX_CHAIN_DEVICES: usize = 4;
pub const MACROS: usize = 8;
pub const MAX_MAPPINGS: usize = 32;

/// Rack parameter indices: the macros, then each chain's volume and switch.
pub const CHAIN_VOLUME: usize = MACROS;
pub const CHAIN_ON: usize = CHAIN_VOLUME + MAX_CHAINS;
pub const PARAM_COUNT: usize = CHAIN_ON + MAX_CHAINS;

/// Parameters of devices inside chains are addressed above the rack's own.
const INNER_BASE: usize = 1_000;
const DEVICE_SPAN: usize = 100;
const CHAIN_SPAN: usize = DEVICE_SPAN * MAX_CHAIN_DEVICES;
/// Parameters from [`DEVICE_SPAN`] on (the higher bands of a Parametric EQ)
/// are addressed here, so that the addresses of the others stay as they were.
const WIDE_BASE: usize = 1_000_000;
const WIDE_DEVICE_SPAN: usize = 1_000;
const WIDE_CHAIN_SPAN: usize = WIDE_DEVICE_SPAN * MAX_CHAIN_DEVICES;

/// Where what was at `at` is once the device at `from` has moved to `to`.
pub fn index_after_move(at: usize, from: usize, to: usize) -> usize {
    if at == from {
        to
    } else if from < at && at <= to {
        at - 1
    } else if to <= at && at < from {
        at + 1
    } else {
        at
    }
}

/// The index that sets `param` of the device at `device` in `chain`.
pub fn inner_param(chain: usize, device: usize, param: usize) -> usize {
    if param < DEVICE_SPAN {
        INNER_BASE + chain * CHAIN_SPAN + device * DEVICE_SPAN + param
    } else {
        WIDE_BASE + chain * WIDE_CHAIN_SPAN + device * WIDE_DEVICE_SPAN + param
    }
}

/// Where a macro's range over a device parameter is set: each mapping's
/// low and high end, addressed by the parameter it moves. Changing it never
/// rebuilds the rack.
const RANGE_BASE: usize = 10_000;

/// The index that sets the low (`high` false) or high end of the range a
/// macro moves `param` of `device` in `chain` through.
pub fn range_param(chain: usize, device: usize, param: usize, high: bool) -> usize {
    RANGE_BASE + inner_param(chain, device, param) * 2 + usize::from(high)
}

/// The chain, device, parameter and end a range index addresses.
pub fn split_range_param(index: usize) -> Option<(usize, usize, usize, bool)> {
    let offset = index.checked_sub(RANGE_BASE)?;
    let (chain, device, param) = split_inner_param(offset / 2)?;
    Some((chain, device, param, offset % 2 == 1))
}

/// The chain, device and parameter an inner index addresses.
pub fn split_inner_param(index: usize) -> Option<(usize, usize, usize)> {
    let (offset, device_span, chain_span) = match index.checked_sub(WIDE_BASE) {
        Some(offset) => (offset, WIDE_DEVICE_SPAN, WIDE_CHAIN_SPAN),
        None => (index.checked_sub(INNER_BASE)?, DEVICE_SPAN, CHAIN_SPAN),
    };
    let chain = offset / chain_span;
    let rest = offset % chain_span;
    (chain < MAX_CHAINS).then_some((chain, rest / device_span, rest % device_span))
}

const fn macro_knob(name: &'static str) -> ParamDescriptor {
    ParamDescriptor {
        name,
        min: 0.0,
        max: 1.0,
        default: 0.0,
        unit: "",
    }
}

const fn chain_volume(name: &'static str) -> ParamDescriptor {
    ParamDescriptor {
        name,
        min: 0.0,
        max: 2.0,
        default: 1.0,
        unit: "",
    }
}

const fn chain_switch(name: &'static str) -> ParamDescriptor {
    ParamDescriptor {
        name,
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "",
    }
}

pub static RACK_PARAMS: &[ParamDescriptor] = &[
    macro_knob("Macro 1"),
    macro_knob("Macro 2"),
    macro_knob("Macro 3"),
    macro_knob("Macro 4"),
    macro_knob("Macro 5"),
    macro_knob("Macro 6"),
    macro_knob("Macro 7"),
    macro_knob("Macro 8"),
    chain_volume("Chain 1 Volume"),
    chain_volume("Chain 2 Volume"),
    chain_volume("Chain 3 Volume"),
    chain_volume("Chain 4 Volume"),
    chain_switch("Chain 1 On"),
    chain_switch("Chain 2 On"),
    chain_switch("Chain 3 On"),
    chain_switch("Chain 4 On"),
];

/// One effect inside a chain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RackDevice {
    pub effect_type: EffectType,
    #[serde(default)]
    pub params: Vec<f32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bypass: bool,
}

/// Effects in series; an empty chain passes the dry signal.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RackChain {
    #[serde(default)]
    pub devices: Vec<RackDevice>,
}

/// A macro moving one parameter from `min` (macro at zero) to `max`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MacroMapping {
    pub macro_index: u8,
    pub chain: u8,
    pub device: u8,
    pub param: u8,
    pub min: f32,
    pub max: f32,
}

impl MacroMapping {
    pub fn value_at(&self, amount: f32) -> f32 {
        self.min + amount.clamp(0.0, 1.0) * (self.max - self.min)
    }

    pub fn targets(&self, chain: usize, device: usize, param: usize) -> bool {
        (
            usize::from(self.chain),
            usize::from(self.device),
            usize::from(self.param),
        ) == (chain, device, param)
    }
}

/// What a rack holds. Its macros, chain volumes and switches are the effect's
/// parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RackState {
    #[serde(default)]
    pub chains: Vec<RackChain>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mappings: Vec<MacroMapping>,
}

impl Default for RackState {
    /// One empty chain, which passes the signal unchanged.
    fn default() -> Self {
        Self {
            chains: vec![RackChain::default()],
            mappings: Vec::new(),
        }
    }
}

impl RackState {
    /// Brought within the rack's limits: no nested racks, no mapping to a
    /// parameter that is not there.
    pub fn sanitized(mut self) -> Self {
        self.chains.truncate(MAX_CHAINS);
        // Where each device lands once the ones a rack cannot hold are gone:
        // a mapping follows its device, it does not slide onto the next.
        let places: Vec<Vec<Option<u8>>> = self
            .chains
            .iter_mut()
            .map(|chain| {
                let mut next = 0usize;
                let places: Vec<Option<u8>> = chain
                    .devices
                    .iter()
                    .map(|device| {
                        let held =
                            !matches!(device.effect_type, EffectType::Rack | EffectType::Grid)
                                && next < MAX_CHAIN_DEVICES;
                        held.then(|| {
                            next += 1;
                            (next - 1) as u8
                        })
                    })
                    .collect();
                let mut places_iter = places.iter();
                chain
                    .devices
                    .retain(|_| places_iter.next().is_some_and(Option::is_some));
                places
            })
            .collect();
        self.mappings.retain_mut(|mapping| {
            let place = places
                .get(usize::from(mapping.chain))
                .and_then(|chain| chain.get(usize::from(mapping.device)))
                .copied()
                .flatten();
            if let Some(place) = place {
                mapping.device = place;
            }
            place.is_some()
        });
        let chains = &self.chains;
        self.mappings.retain(|mapping| {
            usize::from(mapping.macro_index) < MACROS
                && mapping.min.is_finite()
                && mapping.max.is_finite()
                && chains
                    .get(usize::from(mapping.chain))
                    .is_some_and(|chain| usize::from(mapping.device) < chain.devices.len())
        });
        self.mappings.truncate(MAX_MAPPINGS);
        self
    }

    /// Everything but the device parameter values: what needs the running
    /// rack rebuilt when it differs.
    pub fn same_structure(&self, other: &Self) -> bool {
        self.mappings == other.mappings
            && self.chains.len() == other.chains.len()
            && self.chains.iter().zip(&other.chains).all(|(a, b)| {
                a.devices.len() == b.devices.len()
                    && a.devices
                        .iter()
                        .zip(&b.devices)
                        .all(|(a, b)| a.effect_type == b.effect_type && a.bypass == b.bypass)
            })
    }

    pub fn mapping_of(&self, chain: usize, device: usize, param: usize) -> Option<MacroMapping> {
        self.mappings
            .iter()
            .copied()
            .find(|mapping| mapping.targets(chain, device, param))
    }

    /// Remove `chain`, keeping the mappings of the chains after it.
    pub fn remove_chain(&mut self, chain: usize) {
        if chain >= self.chains.len() {
            return;
        }
        self.chains.remove(chain);
        self.mappings
            .retain(|mapping| usize::from(mapping.chain) != chain);
        for mapping in &mut self.mappings {
            if usize::from(mapping.chain) > chain {
                mapping.chain -= 1;
            }
        }
    }

    /// Move a chain's device to another place in it, its mappings with it.
    /// Returns whether anything moved.
    pub fn move_device(&mut self, chain: usize, from: usize, to: usize) -> bool {
        let Some(devices) = self.chains.get_mut(chain).map(|chain| &mut chain.devices) else {
            return false;
        };
        if from == to || from >= devices.len() || to >= devices.len() {
            return false;
        }
        let moved = devices.remove(from);
        devices.insert(to, moved);
        for mapping in &mut self.mappings {
            if usize::from(mapping.chain) != chain {
                continue;
            }
            mapping.device = index_after_move(usize::from(mapping.device), from, to) as u8;
        }
        true
    }

    /// Remove a device, keeping the mappings of the devices after it.
    pub fn remove_device(&mut self, chain: usize, device: usize) {
        let Some(devices) = self.chains.get_mut(chain).map(|chain| &mut chain.devices) else {
            return;
        };
        if device >= devices.len() {
            return;
        }
        devices.remove(device);
        self.mappings.retain(|mapping| {
            (usize::from(mapping.chain), usize::from(mapping.device)) != (chain, device)
        });
        for mapping in &mut self.mappings {
            if usize::from(mapping.chain) == chain && usize::from(mapping.device) > device {
                mapping.device -= 1;
            }
        }
    }
}

#[cfg(test)]
mod range_tests {
    use super::*;

    #[test]
    fn a_range_index_names_its_parameter_and_end_and_no_inner_one() {
        for (chain, device, param) in [(0, 0, 0), (3, 3, 99), (1, 2, 7)] {
            for high in [false, true] {
                let index = range_param(chain, device, param, high);
                assert_eq!(split_range_param(index), Some((chain, device, param, high)));
                assert_eq!(split_inner_param(index), None);
            }
        }
        assert_eq!(split_range_param(inner_param(1, 1, 1)), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_high_parameter_keeps_to_its_own_device() {
        for (chain, device, param) in [(0, 0, 99), (0, 0, 100), (1, 2, 265), (3, 3, 288)] {
            let index = inner_param(chain, device, param);
            assert_eq!(split_inner_param(index), Some((chain, device, param)));
            assert_eq!(split_range_param(index), None);
            let range = range_param(chain, device, param, true);
            assert_eq!(split_range_param(range), Some((chain, device, param, true)));
        }
        // The addresses already in use are unchanged.
        assert_eq!(inner_param(1, 2, 3), 1_000 + 400 + 200 + 3);
    }

    #[test]
    fn a_mapping_follows_its_device_when_a_nested_rack_is_dropped() {
        let device = |effect_type| RackDevice {
            effect_type,
            params: Vec::new(),
            bypass: false,
        };
        let rack = RackState {
            chains: vec![RackChain {
                devices: vec![
                    device(EffectType::Rack),
                    device(EffectType::Saturator),
                    device(EffectType::Reverb),
                ],
            }],
            mappings: vec![
                MacroMapping {
                    macro_index: 0,
                    chain: 0,
                    device: 2,
                    param: 0,
                    min: 0.0,
                    max: 1.0,
                },
                MacroMapping {
                    macro_index: 1,
                    chain: 0,
                    device: 0,
                    param: 0,
                    min: 0.0,
                    max: 1.0,
                },
            ],
        }
        .sanitized();
        assert_eq!(rack.chains[0].devices.len(), 2);
        assert_eq!(rack.chains[0].devices[1].effect_type, EffectType::Reverb);
        // The reverb moved up to place 1, and its mapping with it; the
        // dropped rack's mapping is gone.
        assert_eq!(rack.mappings.len(), 1);
        assert_eq!(rack.mappings[0].device, 1);
    }

    fn device() -> RackDevice {
        RackDevice {
            effect_type: EffectType::Filter,
            params: Vec::new(),
            bypass: false,
        }
    }

    fn mapping(chain: u8, device: u8) -> MacroMapping {
        MacroMapping {
            macro_index: 0,
            chain,
            device,
            param: 0,
            min: 100.0,
            max: 200.0,
        }
    }

    #[test]
    fn inner_indices_round_trip_and_stay_above_the_rack_s_own() {
        assert!(inner_param(0, 0, 0) >= PARAM_COUNT);
        assert_eq!(split_inner_param(inner_param(3, 2, 41)), Some((3, 2, 41)));
        assert_eq!(split_inner_param(5), None);
        assert_eq!(RACK_PARAMS.len(), PARAM_COUNT);
    }

    #[test]
    fn a_mapping_spans_its_range() {
        assert_eq!(mapping(0, 0).value_at(0.5), 150.0);
        assert_eq!(mapping(0, 0).value_at(3.0), 200.0);
    }

    #[test]
    fn removing_a_chain_or_device_keeps_the_other_mappings_on_target() {
        let mut rack = RackState {
            chains: vec![
                RackChain {
                    devices: vec![device(), device()],
                },
                RackChain {
                    devices: vec![device()],
                },
            ],
            mappings: vec![mapping(0, 0), mapping(0, 1), mapping(1, 0)],
        };
        rack.remove_device(0, 0);
        assert_eq!(rack.mappings, vec![mapping(0, 0), mapping(1, 0)]);
        rack.remove_chain(0);
        assert_eq!(rack.mappings, vec![mapping(0, 0)]);
    }

    #[test]
    fn a_moved_device_keeps_its_mappings() {
        let kinds = [EffectType::Filter, EffectType::Delay, EffectType::Reverb];
        let mut rack = RackState {
            chains: vec![RackChain {
                devices: kinds
                    .iter()
                    .map(|&effect_type| RackDevice {
                        effect_type,
                        ..device()
                    })
                    .collect(),
            }],
            mappings: vec![mapping(0, 0), mapping(0, 1), mapping(0, 2)],
        };
        let held = |rack: &RackState| {
            rack.chains[0]
                .devices
                .iter()
                .map(|device| device.effect_type)
                .collect::<Vec<_>>()
        };

        assert!(rack.move_device(0, 0, 2));
        assert_eq!(held(&rack), [kinds[1], kinds[2], kinds[0]]);
        assert_eq!(rack.mappings, [mapping(0, 2), mapping(0, 0), mapping(0, 1)]);

        assert!(rack.move_device(0, 2, 0));
        assert_eq!(held(&rack), kinds);
        assert_eq!(rack.mappings, [mapping(0, 0), mapping(0, 1), mapping(0, 2)]);

        assert!(!rack.move_device(0, 1, 1));
        assert!(!rack.move_device(0, 0, 3));
        assert!(!rack.move_device(1, 0, 0));
    }

    #[test]
    fn nested_racks_and_dangling_mappings_are_dropped() {
        let rack = RackState {
            chains: vec![RackChain {
                devices: vec![RackDevice {
                    effect_type: EffectType::Rack,
                    params: Vec::new(),
                    bypass: false,
                }],
            }],
            mappings: vec![mapping(0, 0), mapping(2, 0)],
        }
        .sanitized();
        assert!(rack.chains[0].devices.is_empty());
        assert!(rack.mappings.is_empty());
    }
}
