//! Regression tests: scene tempo over frozen audio, what follows a replaced
//! plugin, a removed Return or another instrument, and a relink that finds
//! fewer files than it was asked for.

use std::sync::Arc;

use foniq_core::automation::{AutomationLane, AutomationTarget};
use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::{InstrumentKind, TrackKind};

use super::test_support::app;
use super::App;
use crate::domains::arrangement::ArrangementMsg;
use crate::domains::automation::AutomationMsg;
use crate::domains::perform::ClipLaunchRequest;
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

#[test]
fn a_scene_brings_no_tempo_to_the_engine_while_a_track_is_frozen() {
    let mut app = app();
    let track = midi_track(&mut app, InstrumentKind::SubtractiveSynth);
    app.state
        .perform
        .edit_scene(0, |scene| scene.tempo = Some(174.0));
    app.state.perform.clip_editor.running = true;
    assert_eq!(
        app.scene_change(&ClipLaunchRequest::Row(0)),
        Some((Some(174.0), None))
    );

    Arc::make_mut(&mut app.state.project_tracks)
        .find_mut(track)
        .unwrap()
        .frozen_clip = Some(ClipId::new());

    assert_eq!(app.scene_change(&ClipLaunchRequest::Row(0)), None);
    assert!(app.state.status_text.contains("waits"));
}

#[test]
fn another_plugin_instrument_takes_the_old_ones_parameter_lanes_away() {
    let mut app = app();
    let track = midi_track(&mut app, InstrumentKind::SubtractiveSynth);
    let plugin = |uid: &str| foniq_core::effect::PluginDeviceInfo {
        format: "clap".into(),
        uid: uid.into(),
        path: Default::default(),
        name: uid.into(),
        state_b64: None,
    };
    {
        let held = Arc::make_mut(&mut app.state.project_tracks)
            .find_mut(track)
            .unwrap();
        held.instrument_kind = None;
        held.plugin_instrument_ref = Some(plugin("one"));
    }
    let lane = |param_id| {
        AutomationLane::new(AutomationTarget::PluginParam {
            effect_id: None,
            param_id,
        })
    };
    app.state.arrange_content_mut(track).automation = vec![lane(7)];

    app.release_replaced_instrument(track, &plugin("one"));
    assert_eq!(
        app.state.arrange_content(track).unwrap().automation.len(),
        1
    );
    app.release_replaced_instrument(track, &plugin("two"));
    assert!(app
        .state
        .arrange_content(track)
        .unwrap()
        .automation
        .is_empty());
}

#[test]
fn a_removed_return_leaves_no_send_lane_in_perform() {
    let mut app = app();
    let track = midi_track(&mut app, InstrumentKind::SubtractiveSynth);
    let _ = app.update(Message::Arrangement(ArrangementMsg::AddBus));
    let bus_id = app.state.project_tracks.buses[0].id;
    let mut clip = crate::domains::perform::clip_record::empty_midi_clip(
        ClipId::new(),
        track,
        0,
        "Part".into(),
        4.0,
    );
    Arc::make_mut(&mut clip.timeline).ensure(track).automation = vec![
        AutomationLane::new(AutomationTarget::Send { bus_id }),
        AutomationLane::new(AutomationTarget::TrackPan),
    ];
    Arc::make_mut(&mut app.state.perform.clips).clips.push(clip);

    let _ = app.update(Message::Arrangement(ArrangementMsg::RemoveBus(bus_id)));

    let left: Vec<_> = app.state.perform.clips.clips[0]
        .timeline
        .get(track)
        .unwrap()
        .automation
        .iter()
        .map(|lane| lane.target)
        .collect();
    assert_eq!(left, [AutomationTarget::TrackPan]);
}

#[test]
fn a_preset_of_the_instrument_that_left_is_not_shown_on_the_next() {
    use crate::domains::device_params::{DeviceParams, DeviceSlot};
    use crate::domains::device_presets::{presentation, presets_for};
    use foniq_core::device_preset::DevicePresetKind;

    let mut app = app();
    let track = midi_track(&mut app, InstrumentKind::SubtractiveSynth);
    let preset = presets_for(DevicePresetKind::Instrument(
        InstrumentKind::SubtractiveSynth,
    ))[1]
        .clone();
    let _ = app.update(Message::set_track_instrument(
        track,
        InstrumentKind::FmSynth,
    ));
    let device =
        DeviceParams::find(app.state.find_track(track).unwrap(), DeviceSlot::Instrument).unwrap();

    let shown = presentation(device, Some(&preset)).selected;

    assert_ne!(shown.as_ref().map(|p| p.name()), Some(preset.name()));
}

#[test]
fn an_automation_lane_on_a_built_in_parameter_still_follows_the_same_instrument() {
    let mut app = app();
    let track = midi_track(&mut app, InstrumentKind::SubtractiveSynth);
    let _ = app.update(Message::Automation(AutomationMsg::AddLane {
        track_id: track,
        target: AutomationTarget::InstrumentParam { param_index: 2 },
    }));
    let _ = app.update(Message::set_track_instrument(
        track,
        InstrumentKind::SubtractiveSynth,
    ));
    assert_eq!(
        app.state.arrange_content(track).unwrap().automation.len(),
        1
    );
}
