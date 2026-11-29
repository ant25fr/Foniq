//! Undoing a key, re-enabling automation and the modulator plot's rate.

use std::sync::Arc;

use vibez_core::automation::AutomationTarget;
use vibez_core::id::TrackId;
use vibez_core::modulation::{Modulator, ModulatorSettings};
use vibez_core::scale::{Scale, ScaleKind};
use vibez_engine::commands::EngineCommand;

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
        vibez_engine::transport_ring::transport_ring().0,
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
    app.state.perform.selected_section = Some(vibez_core::id::SectionId::new());
    app.state.perform.timeline_editor_mut().selected_track = Some(keys);
    app.state.arrangement.selected_track = None;
    assert_eq!(
        app.state.active_timeline_editor().selected_track,
        Some(keys)
    );

    assert!(app.lfo_plot_shown());
}
