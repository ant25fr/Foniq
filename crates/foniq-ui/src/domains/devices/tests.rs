use super::super::test_support::RecordingEngine;
use super::*;
use crate::state::UiEffect;

fn surge_device() -> foniq_core::effect::PluginDeviceInfo {
    foniq_core::effect::PluginDeviceInfo {
        format: "clap".to_string(),
        uid: "org.surge-synth-team.surge-xt".to_string(),
        path: "/usr/lib/clap/Surge XT.clap".into(),
        name: "Surge XT".to_string(),
        state_b64: Some("plugin-state".to_string()),
    }
}

fn midi_track_with_effect() -> (Vec<ProjectTrack>, TrackId, EffectId) {
    let track_id = TrackId::new();
    let mut track = ProjectTrack::new_instrument(
        track_id,
        "MIDI 1".to_string(),
        foniq_core::midi::TrackKind::Midi,
        0,
    );
    let effect_id = EffectId::new();
    track.effects.push(UiEffect {
        grid: None,
        rack: None,
        reconfiguration_failed: false,
        latency_samples: Some(0),
        inactive_sidechains: Default::default(),
        sidechains: Default::default(),
        external_inputs: Default::default(),
        id: effect_id,
        effect_type: EffectType::Gain,
        bypass: false,
        params: vec![1.0],
        descriptors: foniq_dsp::factory::create_effect(EffectType::Gain, 44_100.0)
            .param_descriptors(),
        plugin_name: None,
        has_plugin_gui: false,
        plugin_ref: None,
    });
    (vec![track], track_id, effect_id)
}

#[test]
fn a_full_device_chain_refuses_another_device_without_reaching_the_engine() {
    let (mut tracks, track_id, _) = midi_track_with_effect();
    let template = tracks[0].effects[0].clone();
    while tracks[0].has_device_room() {
        let mut effect = template.clone();
        effect.id = EffectId::new();
        tracks[0].effects.push(effect);
    }
    let mut devices = DevicesState::default();
    let mut engine = RecordingEngine::default();
    let action = devices.update(
        DevicesMsg::AddEffect(track_id, EffectType::Reverb),
        &mut engine,
        &mut tracks,
        &mut crate::state::new_master_track(),
        &mut [],
        DevicesCtx {
            sample_rate: 44_100,
            ..Default::default()
        },
    );
    assert_eq!(
        tracks[0].effects.len(),
        foniq_engine::mixer::DEVICE_CHAIN_CAPACITY
    );
    assert!(engine.0.is_empty());
    assert_eq!(action.status.as_deref(), Some(DEVICE_CHAIN_FULL));
}

#[test]
fn a_removed_effect_frees_the_modulation_links_it_held() {
    use foniq_core::automation::AutomationTarget;
    use foniq_core::modulation::{ModulationLink, Modulator};
    let (mut tracks, track_id, effect_id) = midi_track_with_effect();
    tracks[0].modulators.push(Modulator {
        links: vec![ModulationLink {
            target: AutomationTarget::EffectParam {
                effect_id,
                param_index: 0,
            },
            amount: 0.5,
        }],
        ..Default::default()
    });
    let action = DevicesState::default().update(
        DevicesMsg::RemoveEffect(track_id, effect_id),
        &mut RecordingEngine::default(),
        &mut tracks,
        &mut crate::state::new_master_track(),
        &mut [],
        DevicesCtx::default(),
    );
    assert!(tracks[0].modulators[0].links.is_empty());
    assert_eq!(action.removed_device, Some((track_id, Some(effect_id))));
}

#[test]
fn remove_effect_requests_gui_teardown() {
    let (mut tracks, track_id, effect_id) = midi_track_with_effect();
    let mut devices = DevicesState::default();
    let mut engine = RecordingEngine::default();
    let action = devices.update(
        DevicesMsg::RemoveEffect(track_id, effect_id),
        &mut engine,
        &mut tracks,
        &mut crate::state::new_master_track(),
        &mut [],
        DevicesCtx {
            sample_rate: 44_100,
            ..Default::default()
        },
    );
    assert!(tracks[0].effects.is_empty());
    assert_eq!(
        action.close_gui,
        Some(PluginGuiKey::Effect {
            track_id,
            effect_id
        })
    );
    assert!(matches!(engine.0[0], EngineCommand::RemoveEffect(..)));
}

#[test]
fn selecting_sampler_atomically_replaces_a_plugin_instrument() {
    let (mut tracks, track_id, _) = midi_track_with_effect();
    tracks[0].has_instrument = true;
    tracks[0].plugin_instrument_name = Some("Surge XT".to_string());
    tracks[0].plugin_instrument_ref = Some(surge_device());
    tracks[0].plugin_instrument_descriptors =
        foniq_dsp::factory::create_effect(EffectType::Gain, 44_100.0).param_descriptors();
    tracks[0].has_plugin_instrument_gui = true;
    let mut devices = DevicesState::default();
    let mut engine = RecordingEngine::default();

    let action = devices.update(
        DevicesMsg::SetTrackInstrument(track_id, InstrumentKind::Sampler),
        &mut engine,
        &mut tracks,
        &mut crate::state::new_master_track(),
        &mut [],
        DevicesCtx {
            sample_rate: 44_100,
            ..Default::default()
        },
    );

    assert_eq!(tracks[0].instrument_kind, Some(InstrumentKind::Sampler));
    assert!(tracks[0].plugin_instrument_name.is_none());
    assert!(tracks[0].plugin_instrument_ref.is_none());
    assert!(tracks[0].plugin_instrument_descriptors.is_empty());
    assert!(!tracks[0].has_plugin_instrument_gui);
    assert_eq!(
        action.close_gui,
        Some(PluginGuiKey::Instrument { track_id })
    );
}

#[test]
fn removing_plugin_instrument_clears_its_persisted_identity() {
    let (mut tracks, track_id, _) = midi_track_with_effect();
    tracks[0].has_instrument = true;
    tracks[0].plugin_instrument_name = Some("Surge XT".to_string());
    tracks[0].plugin_instrument_ref = Some(surge_device());
    tracks[0].plugin_instrument_descriptors =
        foniq_dsp::factory::create_effect(EffectType::Gain, 44_100.0).param_descriptors();
    tracks[0].has_plugin_instrument_gui = true;
    let mut devices = DevicesState::default();
    let mut engine = RecordingEngine::default();

    devices.update(
        DevicesMsg::RemoveTrackInstrument(track_id),
        &mut engine,
        &mut tracks,
        &mut crate::state::new_master_track(),
        &mut [],
        DevicesCtx {
            sample_rate: 44_100,
            ..Default::default()
        },
    );

    assert!(tracks[0].plugin_instrument_name.is_none());
    assert!(tracks[0].plugin_instrument_ref.is_none());
    assert!(tracks[0].plugin_instrument_descriptors.is_empty());
    assert!(!tracks[0].has_plugin_instrument_gui);
}

#[test]
fn effect_param_clamps_to_descriptor_range() {
    let (mut tracks, track_id, effect_id) = midi_track_with_effect();
    let mut devices = DevicesState::default();
    let mut engine = RecordingEngine::default();
    devices.update(
        DevicesMsg::SetEffectParam(track_id, effect_id, 0, 9999.0),
        &mut engine,
        &mut tracks,
        &mut crate::state::new_master_track(),
        &mut [],
        DevicesCtx {
            sample_rate: 44_100,
            ..Default::default()
        },
    );
    let max = tracks[0].effects[0].descriptors[0].max;
    assert_eq!(tracks[0].effects[0].params[0], max);
}

#[test]
fn move_effect_up_at_top_is_a_no_op() {
    let (mut tracks, track_id, effect_id) = midi_track_with_effect();
    let mut devices = DevicesState::default();
    let mut engine = RecordingEngine::default();
    devices.update(
        DevicesMsg::MoveEffectUp(track_id, effect_id),
        &mut engine,
        &mut tracks,
        &mut crate::state::new_master_track(),
        &mut [],
        DevicesCtx {
            sample_rate: 44_100,
            ..Default::default()
        },
    );
    assert!(engine.0.is_empty());
}

#[test]
fn pad_click_auditions_and_selects_track() {
    let (mut tracks, track_id, _) = midi_track_with_effect();
    tracks[0].drum_rack_pads = (0..16).map(|_| UiDrumPad::default()).collect();
    let mut devices = DevicesState::default();
    let mut engine = RecordingEngine::default();
    let action = devices.update(
        DevicesMsg::SelectDrumRackPad(track_id, 3),
        &mut engine,
        &mut tracks,
        &mut crate::state::new_master_track(),
        &mut [],
        DevicesCtx {
            sample_rate: 44_100,
            ..Default::default()
        },
    );
    assert_eq!(tracks[0].selected_drum_pad, 3);
    assert_eq!(action.select_track, Some(track_id));
    assert!(matches!(
        engine.0[0],
        EngineCommand::AuditionNote {
            pitch: 39,
            on: true,
            ..
        }
    ));
}

#[test]
fn rack_bank_navigation_preserves_the_selected_slot_without_auditioning() {
    let (mut tracks, track_id, _) = midi_track_with_effect();
    tracks[0].drum_rack_pads = crate::state::default_drum_rack_pads();
    tracks[0].selected_drum_pad = 3;
    let mut devices = DevicesState::default();
    let mut engine = RecordingEngine::default();

    devices.update(
        DevicesMsg::SelectDrumRackBank(track_id, 1),
        &mut engine,
        &mut tracks,
        &mut crate::state::new_master_track(),
        &mut [],
        DevicesCtx {
            sample_rate: 44_100,
            ..Default::default()
        },
    );

    assert_eq!(tracks[0].selected_drum_pad, 19);
    assert!(engine.0.is_empty());
    assert!(!DevicesMsg::SelectDrumRackBank(track_id, 2).marks_dirty());
}

#[test]
fn a_pad_edit_keeps_the_values_an_older_pad_was_saved_with() {
    use foniq_instruments::sampler::param;
    let (mut tracks, track_id, _) = midi_track_with_effect();
    tracks[0].drum_rack_pads = (0..16).map(|_| UiDrumPad::default()).collect();
    tracks[0].drum_rack_pads[2] = UiDrumPad::from_state(&foniq_core::track::DrumPadState {
        coarse_tune: 5,
        ..Default::default()
    });
    // As saved by an older Sampler with fewer controls.
    tracks[0].drum_rack_pads[2]
        .params
        .truncate(param::LFO_AMOUNT);
    let mut devices = DevicesState::default();
    let mut engine = RecordingEngine::default();
    devices.update(
        DevicesMsg::SetDrumPadParams(track_id, 2, vec![(param::PAN, -0.5)]),
        &mut engine,
        &mut tracks,
        &mut crate::state::new_master_track(),
        &mut [],
        DevicesCtx {
            sample_rate: 44_100,
            ..Default::default()
        },
    );

    let params = &tracks[0].drum_rack_pads[2].params;
    assert_eq!(params.len(), param::COUNT);
    assert_eq!(params[param::PAN], -0.5);
    assert_eq!(params[param::TUNE], 5.0, "the saved tuning carried over");
    assert!(matches!(
        engine.0[..],
        [EngineCommand::SetDrumRackPadParam {
            pad_index: 2,
            param_index: param::PAN,
            value,
            ..
        }] if value == -0.5
    ));
}

#[test]
fn renaming_a_pad_keeps_a_name_and_an_empty_one_falls_back_to_the_sample() {
    let (mut tracks, track_id, _) = midi_track_with_effect();
    tracks[0].drum_rack_pads = (0..16).map(|_| UiDrumPad::default()).collect();
    tracks[0].drum_rack_pads[1].source = Some(foniq_core::track::MediaSourceRef::LocalFile {
        path: "/kits/snare_02.wav".into(),
    });
    let mut devices = DevicesState::default();
    let mut engine = RecordingEngine::default();
    let mut rename = |tracks: &mut Vec<ProjectTrack>, name: &str| {
        devices.update(
            DevicesMsg::RenameDrumPad(track_id, 1, name.into()),
            &mut engine,
            tracks,
            &mut crate::state::new_master_track(),
            &mut [],
            DevicesCtx::default(),
        );
    };
    rename(&mut tracks, "  Snare  ");
    let renamed = tracks[0].drum_rack_pads[1].name.clone();
    rename(&mut tracks, "   ");

    assert_eq!(renamed.as_deref(), Some("Snare"));
    assert_eq!(
        tracks[0].drum_rack_pads[1].name.as_deref(),
        Some("snare_02.wav")
    );
    assert!(engine.0.is_empty());
}

#[test]
fn replacing_the_pads_loads_each_sounding_pad_and_clears_the_rest() {
    let (mut tracks, track_id, _) = midi_track_with_effect();
    tracks[0].drum_rack_pads = crate::state::default_drum_rack_pads();
    let mut pads = crate::state::default_drum_rack_pads();
    pads[2].name = Some("Snare".into());
    pads[2].audio = Some(std::sync::Arc::new(
        foniq_core::audio_buffer::DecodedAudio {
            channels: vec![vec![0.5; 16]],
            sample_rate: 44_100,
        },
    ));
    let mut devices = DevicesState::default();
    let mut engine = RecordingEngine::default();
    devices.update(
        DevicesMsg::ReplaceDrumRackPads(track_id, pads),
        &mut engine,
        &mut tracks,
        &mut crate::state::new_master_track(),
        &mut [],
        DevicesCtx::default(),
    );

    assert_eq!(tracks[0].drum_rack_pads[2].name.as_deref(), Some("Snare"));
    let loads = engine
        .0
        .iter()
        .filter(|command| {
            matches!(
                command,
                EngineCommand::LoadDrumRackPadSample { pad_index: 2, .. }
            )
        })
        .count();
    let clears = engine
        .0
        .iter()
        .filter(|command| matches!(command, EngineCommand::ClearDrumRackPad { .. }))
        .count();
    assert_eq!(loads, 1);
    assert_eq!(clears, foniq_core::track::DRUM_RACK_PAD_COUNT - 1);
}

#[test]
fn menu_lifecycle() {
    let (mut tracks, track_id, _) = midi_track_with_effect();
    let mut devices = DevicesState::default();
    let mut engine = RecordingEngine::default();
    devices.update(
        DevicesMsg::ShowContextMenu {
            x: 10.0,
            y: 20.0,
            track_id,
        },
        &mut engine,
        &mut tracks,
        &mut crate::state::new_master_track(),
        &mut [],
        DevicesCtx {
            sample_rate: 44_100,
            ..Default::default()
        },
    );
    // MIDI track opens on the Instruments tab.
    assert_eq!(
        devices.context_menu.as_ref().and_then(|m| m.category),
        Some(DeviceMenuCategory::Instruments)
    );
    devices.update(
        DevicesMsg::DismissContextMenu,
        &mut engine,
        &mut tracks,
        &mut crate::state::new_master_track(),
        &mut [],
        DevicesCtx {
            sample_rate: 44_100,
            ..Default::default()
        },
    );
    assert!(devices.context_menu.is_none());
}

#[test]
fn channels_that_play_no_notes_refuse_a_built_in_instrument_and_say_why() {
    let audio_track = ProjectTrack::new(TrackId::new(), "Audio 1".to_string(), 0);
    let bus = ProjectTrack::new(TrackId::new(), "Return A".to_string(), 0);
    for target in [audio_track.id, bus.id, TrackId::MASTER] {
        let mut tracks = vec![audio_track.clone()];
        let mut master = crate::state::new_master_track();
        let mut buses = vec![bus.clone()];
        let mut devices = DevicesState::default();
        let mut engine = RecordingEngine::default();
        devices.update(
            DevicesMsg::ShowContextMenu {
                x: 0.0,
                y: 0.0,
                track_id: target,
            },
            &mut engine,
            &mut tracks,
            &mut master,
            &mut buses,
            DevicesCtx::default(),
        );
        assert!(devices.context_menu.is_some());
        let action = devices.update(
            DevicesMsg::SetTrackInstrument(target, InstrumentKind::Sampler),
            &mut engine,
            &mut tracks,
            &mut master,
            &mut buses,
            DevicesCtx {
                sample_rate: 44_100,
                ..Default::default()
            },
        );
        for channel in tracks.iter().chain(&buses).chain([&master]) {
            assert!(!channel.has_instrument);
            assert_eq!(channel.instrument_kind, None);
        }
        assert!(engine.0.is_empty());
        assert!(devices.context_menu.is_none());
        assert_eq!(
            action.status.as_deref(),
            Some("Sampler is an instrument; only MIDI tracks take instruments")
        );
    }
}

#[test]
fn dirty_classification() {
    assert!(DevicesMsg::AddEffect(TrackId::new(), EffectType::Gain).marks_dirty());
    assert!(!DevicesMsg::DismissContextMenu.marks_dirty());
    assert!(!DevicesMsg::AuditionNote {
        track_id: TrackId::new(),
        pitch: 60,
        on: true
    }
    .marks_dirty());
}
