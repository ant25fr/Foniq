//! Brings the engine's copy of one channel's mixer and device values to a target with control commands.

use foniq_core::effect::ParamDescriptor;
use foniq_engine::commands::EngineCommand;

use crate::state::{ProjectTrack, UiDrumPad, UiEffect};

use super::EngineHandle;

/// The values `target` sets differently from `current`. A list saved before a
/// device gained settings is shorter, and holds those at their defaults.
fn changed_values<'a>(
    current: &'a [f32],
    target: &'a [f32],
    descriptors: &'a [ParamDescriptor],
) -> impl Iterator<Item = (usize, f32)> + 'a {
    (0..current.len().max(target.len())).filter_map(move |index| {
        let held = |values: &[f32]| {
            let default = || descriptors.get(index).map(|d| d.default);
            values.get(index).copied().or_else(default)
        };
        let value = held(target)?;
        (held(current) != Some(value)).then_some((index, value))
    })
}

/// `current` and `target` share a channel layout
/// ([`crate::state::ProjectTracksState::same_channel_layout`]); only values
/// that differ are sent.
pub fn swap_changed_controls(
    engine: &mut impl EngineHandle,
    current: &ProjectTrack,
    target: &ProjectTrack,
    key: Option<foniq_core::scale::Scale>,
) {
    // Every field is named, as in `same_channel_layout`, so a new one has to
    // be sent here, held equal there, or reach the engine some other way
    // (MIDI From goes through the routing sync).
    let ProjectTrack {
        id: track_id,
        gain,
        pan,
        mute,
        solo,
        swing_offset,
        track_delay_ms,
        midi_output,
        sends,
        pre_fader_sends,
        output: _,
        is_group: _,
        folded: _,
        frozen_clip,
        midi_effects,
        modulators,
        effects,
        instrument_params,
        drum_rack_pads,
        name: _,
        audio_input_route: _,
        input_monitoring: _,
        midi_from: _,
        peak_l: _,
        peak_r: _,
        kind: _,
        color_index: _,
        has_instrument: _,
        instrument_kind: _,
        sample_name: _,
        sample_source: _,
        sample_audio: _,
        sample_zones,
        missing_zones: _,
        sample_cuts,
        selected_drum_pad: _,
        plugin_instrument_name: _,
        plugin_instrument_ref: _,
        plugin_instrument_descriptors: _,
        has_plugin_instrument_gui: _,
        instrument_latency_samples: _,
        grid,
    } = target;
    let track_id = *track_id;
    if current.gain != *gain {
        engine.send(EngineCommand::SetTrackGain(track_id, *gain));
    }
    if current.pan != *pan {
        engine.send(EngineCommand::SetTrackPan(track_id, *pan));
    }
    if current.mute != *mute {
        engine.send(EngineCommand::SetTrackMute(track_id, *mute));
    }
    if current.solo != *solo {
        engine.send(EngineCommand::SetTrackSolo(track_id, *solo));
    }
    for (index, (zone, current_zone)) in sample_zones.iter().zip(&current.sample_zones).enumerate()
    {
        if zone.spec != current_zone.spec {
            engine.send(EngineCommand::SetSamplerZoneSpec {
                track_id,
                index,
                spec: zone.spec,
            });
        }
    }
    if *sample_cuts != current.sample_cuts {
        engine.send(EngineCommand::SetSamplerCuts {
            track_id,
            cuts: sample_cuts
                .as_deref()
                .map(foniq_instruments::sampler_slices::ManualCuts::new),
        });
    }
    if current.swing_offset != *swing_offset {
        engine.send(EngineCommand::SetTrackSwingOffset(track_id, *swing_offset));
    }
    if current.track_delay_ms != *track_delay_ms {
        engine.send(EngineCommand::SetTrackDelay(track_id, *track_delay_ms));
    }
    if current.midi_output != *midi_output {
        engine.send(EngineCommand::SetTrackMidiOutput(track_id, *midi_output));
    }
    for (&(bus_id, amount), &(_, current_amount)) in sends.iter().zip(&current.sends) {
        if amount != current_amount {
            engine.send(EngineCommand::SetSend {
                track_id,
                bus_id,
                amount,
            });
        }
    }
    if *frozen_clip != current.frozen_clip {
        engine.send(EngineCommand::SetTrackFrozen(track_id, *frozen_clip));
    }
    if *midi_effects != current.midi_effects {
        engine.send(EngineCommand::SetMidiEffects(
            track_id,
            midi_effects.in_key(key),
        ));
    }
    crate::domains::modulation::sync_modulators(engine, track_id, &current.modulators, modulators);
    // Every switch that differs, on whichever side it is on.
    let turned_on = pre_fader_sends
        .iter()
        .filter(|bus| !current.pre_fader_sends.contains(bus))
        .map(|bus| (*bus, true));
    let turned_off = current
        .pre_fader_sends
        .iter()
        .filter(|bus| !pre_fader_sends.contains(bus))
        .map(|bus| (*bus, false));
    for (bus_id, pre_fader) in turned_on.chain(turned_off) {
        engine.send(EngineCommand::SetSendPreFader {
            track_id,
            bus_id,
            pre_fader,
        });
    }
    for (effect, current_effect) in effects.iter().zip(&current.effects) {
        let UiEffect {
            rack,
            id: effect_id,
            bypass,
            params,
            reconfiguration_failed: _,
            latency_samples: _,
            effect_type: _,
            descriptors,
            plugin_name: _,
            has_plugin_gui: _,
            plugin_ref: _,
            sidechains: _,
            inactive_sidechains: _,
            external_inputs: _,
            grid,
        } = effect;
        if let (Some(rack), Some(current_rack)) = (rack, &current_effect.rack) {
            for (chain, (devices, current_devices)) in
                rack.chains.iter().zip(&current_rack.chains).enumerate()
            {
                for (device, (slot, current_slot)) in devices
                    .devices
                    .iter()
                    .zip(&current_devices.devices)
                    .enumerate()
                {
                    for (param, (&value, &current_value)) in
                        slot.params.iter().zip(&current_slot.params).enumerate()
                    {
                        if value != current_value {
                            engine.send(EngineCommand::SetEffectParam {
                                track_id,
                                effect_id: *effect_id,
                                param_index: foniq_core::rack::inner_param(chain, device, param),
                                value,
                            });
                        }
                    }
                }
            }
        }
        if let (Some(grid), Some(current_grid)) = (grid, &current_effect.grid) {
            for (param_index, value) in current_grid.changed_params(grid) {
                engine.send(EngineCommand::SetEffectParam {
                    track_id,
                    effect_id: *effect_id,
                    param_index,
                    value,
                });
            }
        }
        if current_effect.bypass != *bypass {
            engine.send(EngineCommand::SetEffectBypass {
                track_id,
                effect_id: *effect_id,
                bypass: *bypass,
            });
        }
        for (param_index, value) in changed_values(&current_effect.params, params, descriptors) {
            engine.send(EngineCommand::SetEffectParam {
                track_id,
                effect_id: *effect_id,
                param_index,
                value,
            });
        }
    }
    if let (Some(grid), Some(current_grid)) = (grid, &current.grid) {
        for (param_index, value) in current_grid.changed_params(grid) {
            engine.send(EngineCommand::SetInstrumentParam {
                track_id,
                param_index,
                value,
            });
        }
    }
    let descriptors = target
        .instrument_kind
        .map_or(target.plugin_instrument_descriptors, |kind| {
            foniq_instruments::descriptors_for(kind)
        });
    for (param_index, value) in
        changed_values(&current.instrument_params, instrument_params, descriptors)
    {
        engine.send(EngineCommand::SetInstrumentParam {
            track_id,
            param_index,
            value,
        });
    }
    for (pad_index, (pad, current_pad)) in drum_rack_pads
        .iter()
        .zip(&current.drum_rack_pads)
        .enumerate()
    {
        let UiDrumPad {
            params,
            name: _,
            source: _,
            audio: _,
            choke_group: _,
        } = pad;
        for (param_index, (&value, &current_value)) in
            params.iter().zip(&current_pad.params).enumerate()
        {
            if value != current_value {
                engine.send(EngineCommand::SetDrumRackPadParam {
                    track_id,
                    pad_index,
                    param_index,
                    value,
                });
            }
        }
    }
}
