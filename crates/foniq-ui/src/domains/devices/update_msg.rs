//! The handling of every [`DevicesMsg`].

use foniq_core::id::EffectId;
use foniq_core::midi::InstrumentKind;
use foniq_engine::commands::EngineCommand;
use foniq_plugin_host::gui::PluginGuiKey;

use super::EngineHandle;
use crate::state::{DeviceContextMenu, DeviceMenuCategory, ProjectTrack, UiDrumPad, UiEffect};

use super::*;

impl DevicesState {
    pub fn update(
        &mut self,
        msg: DevicesMsg,
        engine: &mut impl EngineHandle,
        tracks: &mut [ProjectTrack],
        master: &mut ProjectTrack,
        buses: &mut [ProjectTrack],
        ctx: DevicesCtx<'_>,
    ) -> DevicesAction {
        let mut action = DevicesAction::default();
        let sample_rate = ctx.sample_rate;
        match msg {
            DevicesMsg::SetSidechainSource {
                track_id,
                effect_id,
                input_id,
                source,
            } => {
                action.routing_changed = Some(ctx.routing.is_some_and(|routing| {
                    crate::domains::sidechain::edit_source_with_model(
                        tracks,
                        master,
                        buses,
                        (track_id, effect_id, input_id),
                        source,
                        routing,
                    )
                }));
            }
            DevicesMsg::SetSidechainTap {
                track_id,
                effect_id,
                input_id,
                tap,
            } => {
                action.routing_changed = Some(ctx.routing.is_some_and(|routing| {
                    crate::domains::sidechain::edit_tap_with_model(
                        tracks,
                        master,
                        buses,
                        (track_id, effect_id, input_id),
                        tap,
                        routing,
                    )
                }));
            }
            DevicesMsg::ReplaceRack(track_id, effect_id, preset) => {
                let Some(track) = find_track_mut(tracks, master, buses, track_id) else {
                    return action;
                };
                let Some(position) = track
                    .effects
                    .iter()
                    .position(|effect| effect.id == effect_id && effect.rack.is_some())
                else {
                    return action;
                };
                let effect = &mut track.effects[position];
                for (index, value) in effect.params.iter_mut().enumerate() {
                    if let (Some(saved), Some(descriptor)) =
                        (preset.params.get(index), effect.descriptors.get(index))
                    {
                        if saved.is_finite() {
                            *value = saved.clamp(descriptor.min, descriptor.max);
                        }
                    }
                }
                effect.rack = Some(preset.rack.clone());
                let (insert, latency) = crate::domains::rack::insert_command(
                    track_id,
                    effect,
                    &preset.rack,
                    sample_rate,
                    Some(position),
                );
                effect.latency_samples = Some(latency);
                let bypass = effect.bypass;
                engine.send(EngineCommand::RemoveEffect(track_id, effect_id));
                engine.send(insert);
                engine.send(EngineCommand::SetEffectBypass {
                    track_id,
                    effect_id,
                    bypass,
                });
                action.status = Some(format!("Loaded the rack {}", preset.name));
            }
            DevicesMsg::AddRackPreset(track_id, preset) => {
                if find_track_mut(tracks, master, buses, track_id)
                    .is_some_and(|track| !track.has_device_room())
                {
                    action.status = Some(DEVICE_CHAIN_FULL.to_string());
                    return action;
                }
                let effect_type = foniq_core::effect::EffectType::Rack;
                let fx = foniq_dsp::factory::create_effect(effect_type, sample_rate as f32);
                let descriptors = fx.param_descriptors();
                // Saved values where the file has them, defaults past them.
                let params: Vec<f32> = descriptors
                    .iter()
                    .enumerate()
                    .map(|(index, descriptor)| {
                        preset
                            .params
                            .get(index)
                            .copied()
                            .filter(|value| value.is_finite())
                            .unwrap_or(descriptor.default)
                            .clamp(descriptor.min, descriptor.max)
                    })
                    .collect();
                let effect = UiEffect {
                    grid: None,
                    rack: Some(preset.rack.clone()),
                    reconfiguration_failed: false,
                    latency_samples: None,
                    inactive_sidechains: Default::default(),
                    sidechains: Default::default(),
                    external_inputs: Vec::new(),
                    id: EffectId::new(),
                    effect_type,
                    bypass: false,
                    params,
                    descriptors,
                    plugin_name: None,
                    has_plugin_gui: false,
                    plugin_ref: None,
                };
                let (command, latency) = crate::domains::rack::insert_command(
                    track_id,
                    &effect,
                    &preset.rack,
                    sample_rate,
                    None,
                );
                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    track.effects.push(UiEffect {
                        latency_samples: Some(latency),
                        ..effect
                    });
                }
                engine.send(command);
                self.context_menu = None;
                action.status = Some(format!("Added the rack {}", preset.name));
            }
            DevicesMsg::AddEffect(track_id, effect_type) => {
                if find_track_mut(tracks, master, buses, track_id)
                    .is_some_and(|track| !track.has_device_room())
                {
                    self.context_menu = None;
                    action.status = Some(DEVICE_CHAIN_FULL.to_string());
                    return action;
                }
                let effect_id = EffectId::new();
                let fx = foniq_dsp::factory::create_effect(effect_type, sample_rate as f32);
                let descriptors = fx.param_descriptors();
                let params: Vec<f32> = descriptors.iter().map(|d| d.default).collect();

                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    track.effects.push(UiEffect {
                        rack: (effect_type == foniq_core::effect::EffectType::Rack)
                            .then(Default::default),
                        grid: (effect_type == foniq_core::effect::EffectType::Grid)
                            .then(foniq_core::grid::GridPatch::effect),
                        reconfiguration_failed: false,
                        latency_samples: Some(fx.latency_samples()),
                        inactive_sidechains: Default::default(),
                        sidechains: Default::default(),
                        external_inputs: fx.external_inputs().to_vec(),

                        id: effect_id,
                        effect_type,
                        bypass: false,
                        params,
                        descriptors,
                        plugin_name: None,
                        has_plugin_gui: false,
                        plugin_ref: None,
                    });
                }
                engine.insert_built_in_effect(track_id, effect_id, effect_type);
                self.context_menu = None;
                action.status = Some(format!("Added {} effect", effect_type.name()));
            }
            other => self.update_part_2(other, engine, tracks, master, buses, ctx, &mut action),
        }
        action
    }

    #[allow(clippy::too_many_arguments)]
    fn update_part_2(
        &mut self,
        msg: DevicesMsg,
        engine: &mut impl EngineHandle,
        tracks: &mut [ProjectTrack],
        master: &mut ProjectTrack,
        buses: &mut [ProjectTrack],
        ctx: DevicesCtx<'_>,
        action: &mut DevicesAction,
    ) {
        let sample_rate = ctx.sample_rate;
        match msg {
            DevicesMsg::RemoveEffect(track_id, effect_id) => {
                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    track.effects.retain(|e| e.id != effect_id);
                }
                engine.send(EngineCommand::RemoveEffect(track_id, effect_id));
                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    crate::domains::modulation::drop_effect_links(engine, track, effect_id);
                }
                action.removed_device = Some((track_id, Some(effect_id)));
                action.close_gui = Some(PluginGuiKey::Effect {
                    track_id,
                    effect_id,
                });
                action.status = Some("Removed effect".to_string());
            }
            DevicesMsg::SetEffectParam(track_id, effect_id, param_index, value) => {
                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    if let Some(effect) = track.effects.iter_mut().find(|e| e.id == effect_id) {
                        if param_index < effect.params.len() {
                            let desc = &effect.descriptors[param_index];
                            let clamped = value.clamp(desc.min, desc.max);
                            effect.params[param_index] = clamped;
                            engine.send(EngineCommand::SetEffectParam {
                                track_id,
                                effect_id,
                                param_index,
                                value: clamped,
                            });
                        }
                    }
                }
            }
            DevicesMsg::SetEffectParams(track_id, effect_id, updates) => {
                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    if let Some(effect) = track.effects.iter_mut().find(|e| e.id == effect_id) {
                        for (param_index, value) in updates {
                            if param_index < effect.params.len() {
                                let desc = &effect.descriptors[param_index];
                                let clamped = value.clamp(desc.min, desc.max);
                                effect.params[param_index] = clamped;
                                engine.send(EngineCommand::SetEffectParam {
                                    track_id,
                                    effect_id,
                                    param_index,
                                    value: clamped,
                                });
                            }
                        }
                    }
                }
            }
            DevicesMsg::ToggleEffectBypass(track_id, effect_id) => {
                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    if let Some(effect) = track.effects.iter_mut().find(|e| e.id == effect_id) {
                        effect.bypass = !effect.bypass;
                        engine.send(EngineCommand::SetEffectBypass {
                            track_id,
                            effect_id,
                            bypass: effect.bypass,
                        });
                    }
                }
            }
            DevicesMsg::MoveEffectUp(track_id, effect_id) => {
                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    if let Some(idx) = track.effects.iter().position(|e| e.id == effect_id) {
                        if idx > 0 {
                            track.effects.swap(idx, idx - 1);
                            engine.send(EngineCommand::MoveEffect {
                                track_id,
                                effect_id,
                                new_index: idx - 1,
                            });
                        }
                    }
                }
            }
            DevicesMsg::MoveEffectDown(track_id, effect_id) => {
                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    if let Some(idx) = track.effects.iter().position(|e| e.id == effect_id) {
                        if idx + 1 < track.effects.len() {
                            track.effects.swap(idx, idx + 1);
                            engine.send(EngineCommand::MoveEffect {
                                track_id,
                                effect_id,
                                new_index: idx + 1,
                            });
                        }
                    }
                }
            }
            DevicesMsg::MoveEffect {
                track_id,
                effect_id,
                to,
            } => {
                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    if let Some(from) = track.effects.iter().position(|e| e.id == effect_id) {
                        let to = to.min(track.effects.len() - 1);
                        if from != to {
                            let effect = track.effects.remove(from);
                            track.effects.insert(to, effect);
                            engine.send(EngineCommand::MoveEffect {
                                track_id,
                                effect_id,
                                new_index: to,
                            });
                        }
                    }
                }
            }
            DevicesMsg::SetTrackInstrument(track_id, instrument_kind) => {
                if let Some(refusal) = instrument_refusal(
                    find_track_mut(tracks, master, buses, track_id).as_deref(),
                    instrument_kind.name(),
                ) {
                    self.context_menu = None;
                    action.status = Some(refusal);
                    return;
                }
                let instrument_params =
                    default_instrument_params(instrument_kind, sample_rate as f32);
                let mut replaced_plugin = false;
                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    replaced_plugin = track.plugin_instrument_ref.is_some()
                        || track.plugin_instrument_name.is_some()
                        || !track.plugin_instrument_descriptors.is_empty()
                        || track.has_plugin_instrument_gui;
                    track.has_instrument = true;
                    track.instrument_latency_samples = Some(0);
                    track.instrument_kind = Some(instrument_kind);
                    track.sample_name = None;
                    track.sample_source = None;
                    track.sample_cuts = None;
                    track.sample_audio = None;
                    track.sample_zones.clear();
                    track.missing_zones.clear();
                    track.instrument_params = instrument_params.clone();
                    track.grid = (instrument_kind == InstrumentKind::Grid)
                        .then(foniq_core::grid::GridPatch::instrument);
                    track.drum_rack_pads = crate::state::default_drum_rack_pads();
                    track.selected_drum_pad = 0;
                    track.plugin_instrument_name = None;
                    track.plugin_instrument_ref = None;
                    track.plugin_instrument_descriptors = &[];
                    track.has_plugin_instrument_gui = false;
                }
                engine.set_built_in_instrument(track_id, instrument_kind);
                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    crate::domains::modulation::drop_instrument_links(engine, track);
                }
                action.removed_device = Some((track_id, None));
                for (param_index, value) in instrument_params.into_iter().enumerate() {
                    engine.send(EngineCommand::SetInstrumentParam {
                        track_id,
                        param_index,
                        value,
                    });
                }
                self.context_menu = None;
                if replaced_plugin {
                    action.close_gui = Some(PluginGuiKey::Instrument { track_id });
                }
                action.status = Some(format!("Added {}", instrument_kind.name()));
            }
            other => self.update_part_3(other, engine, tracks, master, buses, ctx, action),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn update_part_3(
        &mut self,
        msg: DevicesMsg,
        engine: &mut impl EngineHandle,
        tracks: &mut [ProjectTrack],
        master: &mut ProjectTrack,
        buses: &mut [ProjectTrack],
        ctx: DevicesCtx<'_>,
        action: &mut DevicesAction,
    ) {
        match msg {
            DevicesMsg::RemoveTrackInstrument(track_id) => {
                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    track.has_instrument = false;
                    track.instrument_latency_samples = None;
                    track.instrument_kind = None;
                    track.sample_name = None;
                    track.sample_source = None;
                    track.sample_cuts = None;
                    track.sample_audio = None;
                    track.sample_zones.clear();
                    track.missing_zones.clear();
                    track.instrument_params.clear();
                    track.drum_rack_pads = crate::state::default_drum_rack_pads();
                    track.selected_drum_pad = 0;
                    track.plugin_instrument_name = None;
                    track.plugin_instrument_ref = None;
                    track.plugin_instrument_descriptors = &[];
                    track.has_plugin_instrument_gui = false;
                }
                engine.send(EngineCommand::RemoveTrackInstrument(track_id));
                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    crate::domains::modulation::drop_instrument_links(engine, track);
                }
                action.removed_device = Some((track_id, None));
                action.close_gui = Some(PluginGuiKey::Instrument { track_id });
                action.status = Some("Removed instrument".to_string());
            }
            DevicesMsg::SetInstrumentParam(track_id, param_index, mut value) => {
                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    value = within_instrument_range(track, param_index, value);
                    store_instrument_values(track, &[(param_index, value)]);
                }
                engine.send(EngineCommand::SetInstrumentParam {
                    track_id,
                    param_index,
                    value,
                });
                action.status = Some(format!("Param {param_index} = {value:.2}"));
            }
            DevicesMsg::SetInstrumentParams(track_id, mut updates) => {
                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    for (index, value) in &mut updates {
                        *value = within_instrument_range(track, *index, *value);
                    }
                    store_instrument_values(track, &updates);
                }
                for (param_index, value) in updates {
                    engine.send(EngineCommand::SetInstrumentParam {
                        track_id,
                        param_index,
                        value,
                    });
                }
            }
            DevicesMsg::SelectDrumRackPad(track_id, pad_index) => {
                // Audition the pad like Ableton: hear it on click.
                let Some(pitch) = foniq_core::track::drum_rack_pad_pitch(pad_index) else {
                    return;
                };
                engine.send(EngineCommand::AuditionNote {
                    track_id,
                    pitch,
                    velocity: 100,
                    on: true,
                });
                engine.send(EngineCommand::AuditionNote {
                    track_id,
                    pitch,
                    velocity: 100,
                    on: false,
                });
                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    let max_index = track.drum_rack_pads.len().saturating_sub(1);
                    track.selected_drum_pad = pad_index.min(max_index);
                }
                action.select_track = Some(track_id);
            }
            DevicesMsg::SelectDrumRackBank(track_id, bank_index) => {
                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    let bank_index =
                        bank_index.min(foniq_core::track::DRUM_RACK_BANK_COUNT.saturating_sub(1));
                    let slot = track.selected_drum_pad % foniq_core::track::DRUM_RACK_BANK_SIZE;
                    track.selected_drum_pad = bank_index
                        .saturating_mul(foniq_core::track::DRUM_RACK_BANK_SIZE)
                        .saturating_add(slot)
                        .min(track.drum_rack_pads.len().saturating_sub(1));
                }
                action.select_track = Some(track_id);
            }
            DevicesMsg::ClearDrumRackPad(track_id, pad_index) => {
                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    if let Some(pad) = track.drum_rack_pads.get_mut(pad_index) {
                        *pad = UiDrumPad::default();
                    }
                }
                sync_pad(tracks, track_id, pad_index, engine);
                engine.send(EngineCommand::ClearDrumRackPad {
                    track_id,
                    pad_index,
                });
                action.status = Some(format!("Cleared pad {}", pad_index + 1));
            }
            DevicesMsg::SetDrumPadChokeGroup {
                track_id,
                pad_index,
                choke_group,
            } => {
                let mut changed = false;
                if let Some(track) = find_track_mut(tracks, master, buses, track_id) {
                    if let Some(pad) = track.drum_rack_pads.get_mut(pad_index) {
                        pad.choke_group = choke_group;
                        changed = true;
                    }
                }
                if changed {
                    sync_pad(tracks, track_id, pad_index, engine);
                    action.status = Some(format!("Pad {} updated", pad_index + 1));
                }
            }
            DevicesMsg::SetDrumPadParams(track_id, pad_index, updates) => {
                let Some(pad) = find_track_mut(tracks, master, buses, track_id)
                    .and_then(|track| track.drum_rack_pads.get_mut(pad_index))
                else {
                    return;
                };
                let params = pad.sampler_params_mut();
                for &(index, value) in &updates {
                    if let Some(slot) = params.get_mut(index) {
                        *slot = value;
                    }
                }
                for (param_index, value) in updates {
                    engine.send(EngineCommand::SetDrumRackPadParam {
                        track_id,
                        pad_index,
                        param_index,
                        value,
                    });
                }
            }
            DevicesMsg::RenameDrumPad(track_id, pad_index, name) => {
                if let Some(pad) = find_track_mut(tracks, master, buses, track_id)
                    .and_then(|track| track.drum_rack_pads.get_mut(pad_index))
                {
                    let name = name.trim();
                    pad.name = if name.is_empty() {
                        pad.source
                            .as_ref()
                            .map(foniq_core::track::MediaSourceRef::display_name)
                    } else {
                        Some(name.to_string())
                    };
                }
            }
            other => self.update_part_4(other, engine, tracks, master, buses, ctx, action),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn update_part_4(
        &mut self,
        msg: DevicesMsg,
        engine: &mut impl EngineHandle,
        tracks: &mut [ProjectTrack],
        master: &mut ProjectTrack,
        buses: &mut [ProjectTrack],
        _ctx: DevicesCtx<'_>,
        _action: &mut DevicesAction,
    ) {
        match msg {
            DevicesMsg::ReplaceDrumRackPads(track_id, pads) => {
                let Some(track) = find_track_mut(tracks, master, buses, track_id) else {
                    return;
                };
                track.drum_rack_pads = pads;
                for (pad_index, pad) in track.drum_rack_pads.iter().enumerate() {
                    // An emptied pad drops its old settings too, so a sample
                    // dropped on it later plays as the card shows.
                    engine.send(EngineCommand::set_drum_rack_pad_state(
                        track_id,
                        pad_index,
                        pad.to_state(),
                    ));
                    match &pad.audio {
                        Some(audio) => {
                            engine.send(EngineCommand::LoadDrumRackPadSample {
                                track_id,
                                pad_index,
                                sample: std::sync::Arc::clone(audio),
                                sample_name: pad.name.clone().unwrap_or_default(),
                            });
                        }
                        None => engine.send(EngineCommand::ClearDrumRackPad {
                            track_id,
                            pad_index,
                        }),
                    }
                }
            }
            DevicesMsg::AuditionNote {
                track_id,
                pitch,
                on,
            } => {
                engine.send(EngineCommand::AuditionNote {
                    track_id,
                    pitch,
                    velocity: 100,
                    on,
                });
            }
            DevicesMsg::ReleaseAuditionNotes { track_id, pitches } => {
                for pitch in pitches {
                    engine.send(EngineCommand::AuditionNote {
                        track_id,
                        pitch,
                        velocity: 100,
                        on: false,
                    });
                }
            }
            DevicesMsg::ShowContextMenu { x, y, track_id } => {
                let is_midi = tracks
                    .iter()
                    .find(|t| t.id == track_id)
                    .is_some_and(|t| t.kind.is_midi());
                self.context_menu = Some(DeviceContextMenu {
                    x,
                    y,
                    track_id,
                    category: Some(if is_midi {
                        DeviceMenuCategory::Instruments
                    } else {
                        DeviceMenuCategory::Effects
                    }),
                    search: String::new(),
                });
            }
            DevicesMsg::DismissContextMenu => {
                self.context_menu = None;
            }
            DevicesMsg::SetMenuCategory(category) => {
                if let Some(ref mut menu) = self.context_menu {
                    menu.category = Some(category);
                }
            }
            DevicesMsg::MenuSearch(query) => {
                if let Some(ref mut menu) = self.context_menu {
                    menu.search = query;
                }
            }
            DevicesMsg::SetSidechainSource { .. }
            | DevicesMsg::SetSidechainTap { .. }
            | DevicesMsg::ReplaceRack { .. }
            | DevicesMsg::AddRackPreset { .. }
            | DevicesMsg::AddEffect { .. }
            | DevicesMsg::RemoveEffect { .. }
            | DevicesMsg::SetEffectParam { .. }
            | DevicesMsg::SetEffectParams { .. }
            | DevicesMsg::ToggleEffectBypass { .. }
            | DevicesMsg::MoveEffectUp { .. }
            | DevicesMsg::MoveEffectDown { .. }
            | DevicesMsg::MoveEffect { .. }
            | DevicesMsg::SetTrackInstrument { .. }
            | DevicesMsg::RemoveTrackInstrument { .. }
            | DevicesMsg::SetInstrumentParam { .. }
            | DevicesMsg::SetInstrumentParams { .. }
            | DevicesMsg::SelectDrumRackPad { .. }
            | DevicesMsg::SelectDrumRackBank { .. }
            | DevicesMsg::ClearDrumRackPad { .. }
            | DevicesMsg::SetDrumPadChokeGroup { .. }
            | DevicesMsg::SetDrumPadParams { .. }
            | DevicesMsg::RenameDrumPad { .. } => {}
        }
    }
}
