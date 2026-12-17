//! Regression tests: racks read from files, frozen tracks, edits that change
//! nothing, and what follows a replaced instrument or rack.

use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::automation::AutomationTarget;
use foniq_core::effect::EffectType;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::{InstrumentKind, TrackKind};
use foniq_core::rack::{inner_param, RackDevice, RackState};
use foniq_core::scale::ChordKind;
use foniq_core::track::MediaSourceRef;

use super::test_support::app;
use super::App;
use crate::domains::arrangement::ArrangementMsg;
use crate::domains::automation::AutomationMsg;
use crate::domains::devices::DevicesMsg;
use crate::domains::project::ProjectMsg;
use crate::domains::rack_presets::{self, RackPreset};
use crate::domains::transport::TransportMsg;
use crate::message::Message;
use crate::state::ProjectTrack;

fn midi_track(app: &mut App, instrument: InstrumentKind) -> TrackId {
    let mut track = ProjectTrack::new(TrackId::new(), "Keys".into(), 0);
    track.kind = TrackKind::Midi;
    let id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    let _ = app.update(Message::set_track_instrument(id, instrument));
    id
}

fn freeze(app: &mut App, track: TrackId) {
    Arc::make_mut(&mut app.state.project_tracks)
        .find_mut(track)
        .unwrap()
        .frozen_clip = Some(ClipId::new());
}

/// Leaves one step to redo, so that a refused or empty edit can be seen.
fn with_a_redo(app: &mut App, track: TrackId) {
    let _ = app.update(Message::Arrangement(ArrangementMsg::SetTrackPan(
        track, 0.2,
    )));
    let _ = app.update(Message::Project(ProjectMsg::Undo));
    assert!(app.state.project.history.can_redo());
    app.state.project.dirty = false;
}

fn lane_targets(app: &App, track: TrackId) -> Vec<AutomationTarget> {
    app.state.arrange_content(track).map_or_else(Vec::new, |c| {
        c.automation.iter().map(|lane| lane.target).collect()
    })
}

fn add_lane(app: &mut App, track_id: TrackId, target: AutomationTarget) {
    let _ = app.update(Message::Automation(AutomationMsg::AddLane {
        track_id,
        target,
    }));
}

fn rack_of(effect_type: EffectType, params: Vec<f32>) -> RackState {
    let mut rack = RackState::default();
    rack.chains[0].devices.push(RackDevice {
        effect_type,
        params,
        bypass: false,
    });
    rack
}

fn rack_file(folder: &std::path::Path, rack: RackState) -> std::path::PathBuf {
    let path = folder.join("Test.foniqrack");
    rack_presets::write(
        &path,
        &RackPreset {
            name: "Test".into(),
            rack,
            params: Vec::new(),
        },
    )
    .unwrap();
    path
}

#[test]
fn a_rack_file_cannot_hold_a_value_its_devices_cannot_reach() {
    let folder = tempfile::tempdir().unwrap();
    let mut rack = rack_of(EffectType::Delay, vec![1.0e30; 4]);
    rack.mappings.push(foniq_core::rack::MacroMapping {
        macro_index: 0,
        chain: 0,
        device: 0,
        param: 0,
        min: -1.0e30,
        max: 1.0e30,
    });
    let read = rack_presets::read(&rack_file(folder.path(), rack)).unwrap();

    let descriptors = crate::domains::rack::descriptors(EffectType::Delay);
    for (value, d) in read.rack.chains[0].devices[0]
        .params
        .iter()
        .zip(descriptors)
    {
        assert!((d.min..=d.max).contains(value), "{}: {value}", d.name);
    }
    let mapping = read.rack.mappings[0];
    assert_eq!(
        (mapping.min, mapping.max),
        (descriptors[0].min, descriptors[0].max)
    );
}

#[test]
fn loading_another_rack_drops_the_lanes_of_the_devices_that_left() {
    let mut app = app();
    let track = midi_track(&mut app, InstrumentKind::SubtractiveSynth);
    let _ = app.update(Message::add_effect(track, EffectType::Rack));
    let effect_id = app.state.find_track(track).unwrap().effects[0].id;
    let folder = tempfile::tempdir().unwrap();
    let load = |app: &mut App, path| {
        let _ = app.update(Message::LoadRackPreset {
            track_id: track,
            effect_id,
            path,
        });
    };
    load(
        &mut app,
        rack_file(folder.path(), rack_of(EffectType::Delay, Vec::new())),
    );
    let inner = AutomationTarget::EffectParam {
        effect_id,
        param_index: inner_param(0, 0, 0),
    };
    let macro_knob = AutomationTarget::EffectParam {
        effect_id,
        param_index: 0,
    };
    add_lane(&mut app, track, inner);
    add_lane(&mut app, track, macro_knob);

    load(
        &mut app,
        rack_file(folder.path(), rack_of(EffectType::Delay, Vec::new())),
    );
    assert_eq!(lane_targets(&app, track), [inner, macro_knob]);
    load(
        &mut app,
        rack_file(folder.path(), rack_of(EffectType::Reverb, Vec::new())),
    );
    assert_eq!(lane_targets(&app, track), [macro_knob]);
}

#[test]
fn another_instrument_takes_the_old_ones_lanes_away_and_undo_brings_them_back() {
    let mut app = app();
    let track = midi_track(&mut app, InstrumentKind::SubtractiveSynth);
    let target = AutomationTarget::InstrumentParam { param_index: 2 };
    add_lane(&mut app, track, target);
    add_lane(&mut app, track, AutomationTarget::TrackPan);

    let _ = app.update(Message::set_track_instrument(
        track,
        InstrumentKind::SubtractiveSynth,
    ));
    assert_eq!(lane_targets(&app, track).len(), 2, "the same instrument");

    let _ = app.update(Message::set_track_instrument(
        track,
        InstrumentKind::FmSynth,
    ));
    assert_eq!(lane_targets(&app, track), [AutomationTarget::TrackPan]);

    let _ = app.update(Message::Project(ProjectMsg::Undo));
    assert_eq!(lane_targets(&app, track).len(), 2);
}

#[test]
fn a_frozen_track_takes_no_sample_and_no_midi_effect() {
    let mut app = app();
    let track = midi_track(&mut app, InstrumentKind::Sampler);
    freeze(&mut app, track);
    with_a_redo(&mut app, track);
    let audio = Arc::new(DecodedAudio {
        sample_rate: 48_000,
        channels: vec![vec![0.1; 16]],
    });
    let source = MediaSourceRef::LocalFile {
        path: "kick.wav".into(),
    };

    let _ = app.update(Message::SamplerSampleDecoded(
        track,
        Arc::clone(&audio),
        "kick.wav".into(),
        source.clone(),
    ));
    let _ = app.update(Message::DrumRackPadSampleDecoded(
        track,
        0,
        audio,
        "kick.wav".into(),
        source,
    ));
    let mut effects = app.state.find_track(track).unwrap().midi_effects;
    effects.chord = ChordKind::ALL[1];
    let _ = app.update(Message::Arrangement(ArrangementMsg::SetMidiEffects(
        track, effects,
    )));

    let kept = app.state.find_track(track).unwrap();
    assert!(kept.sample_name.is_none());
    assert!(kept.drum_rack_pads[0].name.is_none());
    assert_eq!(kept.midi_effects.chord, ChordKind::default());
    assert!(app.state.project.history.can_redo());
}

#[test]
fn a_refused_rack_or_preset_leaves_its_name_off_the_card() {
    let mut app = app();
    let track = midi_track(&mut app, InstrumentKind::SubtractiveSynth);
    let _ = app.update(Message::add_effect(track, EffectType::Rack));
    let effect_id = app.state.find_track(track).unwrap().effects[0].id;
    let folder = tempfile::tempdir().unwrap();
    let path = rack_file(folder.path(), rack_of(EffectType::Delay, Vec::new()));
    freeze(&mut app, track);

    let _ = app.update(Message::LoadRackPreset {
        track_id: track,
        effect_id,
        path: path.clone(),
    });
    let _ = app.update(Message::InsertRackPreset {
        track_id: track,
        path,
    });
    assert!(app.state.rack_preset_names.is_empty());

    let preset = crate::domains::device_presets::presets_for(
        foniq_core::device_preset::DevicePresetKind::Instrument(InstrumentKind::SubtractiveSynth),
    )[1]
    .clone();
    let slot = crate::domains::device_params::DeviceSlot::Instrument;
    let _ = app.update(Message::ApplyDevicePreset(track, slot, preset.clone()));
    let _ = app.apply_device_preset(track, slot, preset);
    assert!(!app.device_presets.selection.contains_key(&(track, slot)));
}

#[test]
fn the_tempo_holds_while_a_track_is_frozen() {
    let mut app = app();
    let track = midi_track(&mut app, InstrumentKind::SubtractiveSynth);
    freeze(&mut app, track);
    with_a_redo(&mut app, track);
    let before = app.state.transport.bpm;

    let _ = app.update(Message::Transport(TransportMsg::BpmChanged("174".into())));
    let _ = app.update(Message::Transport(TransportMsg::BpmSubmit));
    let _ = app.update(Message::Transport(TransportMsg::NudgeBpm(5.0)));

    assert_eq!(app.state.transport.bpm, before);
    assert!(app.state.project.history.can_redo());
}

#[test]
fn entering_the_tempo_or_menu_value_already_there_keeps_the_redo() {
    let mut app = app();
    let track = midi_track(&mut app, InstrumentKind::DrumRack);
    with_a_redo(&mut app, track);
    let effects = app.state.find_track(track).unwrap().midi_effects;
    let choke_group = app.state.find_track(track).unwrap().drum_rack_pads[0].choke_group;

    for message in [
        Message::Transport(TransportMsg::BpmSubmit),
        Message::Arrangement(ArrangementMsg::SetMidiEffects(track, effects)),
        Message::Devices(DevicesMsg::SetDrumPadChokeGroup {
            track_id: track,
            pad_index: 0,
            choke_group,
        }),
    ] {
        let name = format!("{message:?}");
        let _ = app.update(message);
        assert!(app.state.project.history.can_redo(), "{name}");
        assert!(!app.state.project.dirty, "{name}");
    }
}

#[test]
fn a_theme_is_not_saved_under_a_built_in_name() {
    let mut app = app();
    let name = crate::themes::builtins()[0].name.clone();
    app.state.theme_save_name = name.clone();
    let _ = app.update(Message::SaveCurrentTheme);
    assert_eq!(app.state.theme_save_name, name);
    assert!(
        app.state.status_text.contains("built-in"),
        "{}",
        app.state.status_text
    );
}
