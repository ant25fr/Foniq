//! Grid FX: an effect the user wires out of modules (see
//! [`foniq_core::grid`]).

use crate::glide::Glide;
use foniq_core::effect::{EffectType, ParamDescriptor};
use foniq_core::grid::{split_amount_param, split_module_param, GridPatch};
use foniq_core::grid_voice::{GridInput, GridProgram, GridVoice};

use crate::effect::AudioEffect;

pub mod param {
    pub const MIX: usize = 0;
    pub const OUTPUT: usize = 1;
    pub const COUNT: usize = 2;
}

pub static GRID_FX_PARAMS: &[ParamDescriptor] = &[
    ParamDescriptor {
        name: "Mix",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "",
    },
    ParamDescriptor {
        name: "Output",
        min: 0.0,
        max: 2.0,
        default: 1.0,
        unit: "",
    },
];

pub struct GridEffect {
    program: GridProgram,
    voice: GridVoice,
    params: [f32; param::COUNT],
    sample_rate: f32,
    /// Mix and Output as they glide to their knobs.
    knobs: Glide<2>,
}

impl GridEffect {
    pub fn new(patch: &GridPatch, sample_rate: f32, params: &[f32]) -> Self {
        let program = GridProgram::new(patch);
        let voice = GridVoice::new(&program, sample_rate);
        let mut effect = Self {
            program,
            voice,
            params: std::array::from_fn(|index| GRID_FX_PARAMS[index].default),
            sample_rate,
            knobs: Glide::new(sample_rate),
        };
        for (index, &value) in params.iter().take(param::COUNT).enumerate() {
            effect.set_param(index, value);
        }
        effect
    }
}

impl AudioEffect for GridEffect {
    fn supports_level_meter(&self) -> bool {
        true
    }

    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate as u32)
    }

    fn may_sleep(&self) -> bool {
        // An oscillator or a long echo plays with nothing coming in.
        !self.program.makes_sound_alone()
    }

    fn effect_type(&self) -> EffectType {
        EffectType::Grid
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        GRID_FX_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        if let Some((id, module_param)) = split_amount_param(index) {
            return self.program.set_amount(id, module_param, value);
        }
        if let Some((id, module_param)) = split_module_param(index) {
            return self.program.set_param(id, module_param, value);
        }
        let Some(descriptor) = GRID_FX_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        self.params[index] = value.clamp(descriptor.min, descriptor.max);
        true
    }

    fn get_param(&self, index: usize) -> f32 {
        if let Some((id, module_param)) = split_amount_param(index) {
            return self.program.amount(id, module_param).unwrap_or(0.0);
        }
        match split_module_param(index) {
            Some((id, module_param)) => self.program.param(id, module_param).unwrap_or(0.0),
            None => self.params.get(index).copied().unwrap_or(0.0),
        }
    }

    fn process(&mut self, buffer: &mut [f32], channels: usize) {
        if channels == 0 {
            return;
        }
        let mix = self.params[param::MIX];
        let level = self.params[param::OUTPUT];
        for frame in buffer.chunks_exact_mut(channels) {
            let finite = |sample: f32| if sample.is_finite() { sample } else { 0.0 };
            let left = finite(frame[0]);
            let right = frame.get(1).copied().map_or(left, finite);
            let wet = self.voice.tick(
                &self.program,
                &GridInput {
                    audio: [left, right],
                    pitch: 0.0,
                    gate: true,
                    velocity: 1.0,
                },
            );
            let [mix, level] = self.knobs.frame([mix, level]);
            let blend = |dry: f32, wet: f32| (dry * (1.0 - mix) + wet * mix) * level;
            if channels == 1 {
                frame[0] = blend(left, 0.5 * (wet[0] + wet[1]));
            } else {
                frame[0] = blend(left, wet[0]);
                frame[1] = blend(right, wet[1]);
            }
        }
    }

    fn reset(&mut self) {
        self.voice.reset();
        self.knobs.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use foniq_core::grid::ModuleKind;

    #[test]
    fn a_new_grid_leaves_every_channel_as_it_was() {
        let mut effect = GridEffect::new(&GridPatch::effect(), 48_000.0, &[]);
        let mut buffer = [0.25, -0.5, 0.75, 0.1];
        effect.process(&mut buffer, 4);
        assert_eq!(buffer, [0.25, -0.5, 0.75, 0.1]);
        assert!(effect.may_sleep());
    }

    #[test]
    fn an_lfo_wired_to_the_output_keeps_the_grid_awake() {
        let mut patch = GridPatch::effect();
        let out = patch.modules[0].id;
        let lfo = patch.add(ModuleKind::Lfo, 0.0, 0.0).unwrap();
        patch.connect(lfo, 0, out, 0);
        assert!(!GridEffect::new(&patch, 48_000.0, &[]).may_sleep());
    }

    #[test]
    fn a_module_parameter_is_set_while_playing() {
        let mut effect = GridEffect::new(&GridPatch::effect(), 48_000.0, &[]);
        let output = foniq_core::grid::module_param(0, 0);
        assert!(effect.set_param(output, 0.5));
        assert_eq!(effect.get_param(output), 0.5);
        let mut buffer = [0.8, 0.8];
        effect.process(&mut buffer, 2);
        assert_eq!(buffer, [0.4, 0.4]);
    }
}
