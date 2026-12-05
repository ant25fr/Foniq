//! Undoing a key, re-enabling automation, the modulator plot's rate and
//! the MIDI effects knobs.

use std::sync::Arc;

use foniq_core::automation::AutomationTarget;
use foniq_core::id::TrackId;
use foniq_core::modulation::{Modulator, ModulatorSettings};
use foniq_core::scale::{Scale, ScaleKind};
use foniq_engine::commands::EngineCommand;

use super::test_support::app;
use super::*;
use crate::domains::automation::AutomationMsg;
use crate::domains::project::ProjectMsg;
use crate::state::{DetailPanelTab, ProjectTrack, Workspace};

fn app_with_track() -> (App, rtrb::Consumer<EngineCommand>, TrackId) {
    let mut app = app();
    let (commands, sent) = rtrb::RingBuffer::new(256);
    app.cmd_tx = crate::domains::EngineCommandQueue::new(
        commands,
        foniq_engine::transport_ring::transport_ring().0,
    );
    let mut track = ProjectTrack::new(TrackId::new(), "Keys".into(), 0);
    track.midi_effects.follow_key = true;
    let id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    (app, sent, id)
}

#[test]
fn undoing_a_key_resends_it_without_rebuilding_the_channels() {
    let (mut app, mut sent, keys) = app_with_track();
    let key = Some(Scale {
        root: 2,
        kind: ScaleKind::Minor,
    });
    let _ = app.update(Message::SetProjectKey(key));
    while sent.pop().is_ok() {}

    let _ = app.update(Message::Project(ProjectMsg::Undo));

    assert_eq!(app.state.project_tracks.key, None);
    let commands: Vec<_> = std::iter::from_fn(|| sent.pop().ok()).collect();
    assert!(commands.iter().any(|command| matches!(
        command,
        EngineCommand::SetMidiEffects(id, effects) if *id == keys && effects.scale.is_none()
    )));
    assert!(
        !commands.iter().any(|command| matches!(
            command,
            EngineCommand::RemoveTrack(_) | EngineCommand::AddTrack(_)
        )),
        "the channels must stay"
    );
}

#[test]
fn every_suspended_lane_is_re_enabled_at_once() {
    let (mut app, mut sent, keys) = app_with_track();
    for target in [AutomationTarget::TrackGain, AutomationTarget::TrackPan] {
        app.state.automation_ui.set_override(keys, target, true);
    }

    let _ = app.update(Message::Automation(AutomationMsg::ReenableAll));

    assert!(app.state.automation_ui.overridden.is_empty());
    let enabled = std::iter::from_fn(|| sent.pop().ok())
        .filter(|command| {
            matches!(
                command,
                EngineCommand::SetAutomationOverride {
                    overridden: false,
                    ..
                }
            )
        })
        .count();
    assert_eq!(enabled, 2);
}

#[test]
fn a_perform_track_s_lfo_keeps_the_fast_tick() {
    let (mut app, _sent, keys) = app_with_track();
    Arc::make_mut(&mut app.state.project_tracks)
        .find_mut(keys)
        .unwrap()
        .modulators
        .push(Modulator {
            settings: ModulatorSettings::default(),
            links: Vec::new(),
        });
    app.state.view.detail_panel_tab = DetailPanelTab::Devices;
    // A Section is open in Perform, its own track chosen; Arrange has none.
    app.state.view.workspace = Workspace::Perform;
    app.state.perform.selected_section = Some(foniq_core::id::SectionId::new());
    app.state.perform.timeline_editor_mut().selected_track = Some(keys);
    app.state.arrangement.selected_track = None;
    assert_eq!(
        app.state.active_timeline_editor().selected_track,
        Some(keys)
    );

    assert!(app.lfo_plot_shown());
}

#[test]
fn a_velocity_knob_sets_its_field_in_range_and_undoes() {
    use crate::domains::arrangement::{ArrangementMsg, MidiEffectField};
    let (mut app, mut sent, keys) = app_with_track();
    let set =
        |field, value| Message::Arrangement(ArrangementMsg::SetMidiEffectField(keys, field, value));
    let effects = |app: &App| {
        app.state
            .project_tracks
            .tracks
            .iter()
            .find(|track| track.id == keys)
            .unwrap()
            .midi_effects
    };

    let _ = app.update(set(MidiEffectField::Drive, 37.4));
    let _ = app.update(set(MidiEffectField::Low, f32::NAN));
    let _ = app.update(set(MidiEffectField::Timing, 500.0));

    assert_eq!(effects(&app).velocity.drive, 37);
    assert_eq!(
        effects(&app).humanize.timing_ms,
        60,
        "kept to the effect's 60 ms"
    );
    assert_eq!(
        effects(&app).velocity.low,
        1,
        "not a number changes nothing"
    );
    let commands: Vec<_> = std::iter::from_fn(|| sent.pop().ok()).collect();
    assert!(commands.iter().any(|command| matches!(
        command,
        EngineCommand::SetMidiEffects(id, effects) if *id == keys && effects.velocity.drive == 37
    )));

    let _ = app.update(Message::Project(ProjectMsg::Undo));
    assert_eq!(effects(&app).humanize.timing_ms, 0);
}

#[test]
fn a_take_lane_is_renamed_from_its_name_and_the_rename_undoes() {
    use crate::domains::view::ViewMsg;
    let (mut app, _sent, keys) = app_with_track();
    Arc::make_mut(&mut app.state.arrangement.timeline)
        .ensure(keys)
        .take_lanes
        .push(crate::state::TakeLane {
            id: 1,
            name: "Take 1".into(),
            clips: Vec::new(),
        });
    let name = |app: &App| {
        app.state.arrangement.timeline.get(keys).unwrap().take_lanes[0]
            .name
            .clone()
    };

    let _ = app.update(Message::View(ViewMsg::StartEditingTakeLane {
        track_id: keys,
        lane: 1,
        name: "Take 1".into(),
    }));
    assert!(app.state.view.editing_take_lane.is_some());
    let _ = app.update(Message::View(ViewMsg::EditNameText("  Verse ".into())));
    let _ = app.update(Message::View(ViewMsg::FinishEditing));
    assert_eq!(name(&app), "Verse");
    assert!(app.state.view.editing_take_lane.is_none());

    // An empty name keeps the old one.
    let _ = app.update(Message::View(ViewMsg::StartEditingTakeLane {
        track_id: keys,
        lane: 1,
        name: "Verse".into(),
    }));
    let _ = app.update(Message::View(ViewMsg::EditNameText(String::new())));
    let _ = app.update(Message::View(ViewMsg::FinishEditing));
    assert_eq!(name(&app), "Verse");

    let _ = app.update(Message::Project(ProjectMsg::Undo));
    assert_eq!(name(&app), "Take 1");
}

#[test]
fn the_metronome_menu_sets_the_count_in_and_closes() {
    use crate::domains::view::ViewMsg;
    use crate::message::MenuOverlay;
    use crate::state::ContextMenuTarget;
    let (mut app, _sent, _) = app_with_track();
    let _ = app.update(Message::View(ViewMsg::ShowContextMenu {
        x: 10.0,
        y: 10.0,
        target: ContextMenuTarget::Metronome,
    }));
    assert!(app.state.view.context_menu.is_some());

    let _ = app.update(Message::menu_item(
        MenuOverlay::ArrangementContext,
        Message::SetRecordCountIn(2),
    ));

    assert_eq!(app.state.record_count_in, 2);
    assert!(app.state.view.context_menu.is_none());
}
