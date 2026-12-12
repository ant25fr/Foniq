use foniq_core::automation::AutomationTarget;
use foniq_core::effect::EffectType;
use foniq_core::midi_map::MidiMapping;
use foniq_core::modulation::{ModulationLink, Modulator, ModulatorSettings};
use foniq_core::rack::{inner_param, RackChain, RackState, CHAIN_VOLUME, RACK_PARAMS};

use super::*;
use crate::domains::rack::{RackEdit, RackMsg};
use crate::state::{ProjectTrack, UiEffect};

#[test]
fn removing_a_chain_moves_what_pointed_at_the_later_ones() {
    let mut app = super::super::test_support::app();
    let mut track = ProjectTrack::new(TrackId::new(), "Bus".into(), 0);
    let (track_id, effect_id) = (track.id, EffectId::new());
    let volume = |chain: usize| AutomationTarget::EffectParam {
        effect_id,
        param_index: CHAIN_VOLUME + chain,
    };
    track.effects.push(UiEffect {
        grid: None,
        reconfiguration_failed: false,
        latency_samples: Some(0),
        inactive_sidechains: Default::default(),
        sidechains: Default::default(),
        external_inputs: Default::default(),
        id: effect_id,
        effect_type: EffectType::Rack,
        bypass: false,
        params: RACK_PARAMS.iter().map(|d| d.default).collect(),
        descriptors: RACK_PARAMS,
        plugin_name: None,
        has_plugin_gui: false,
        plugin_ref: None,
        rack: Some(RackState {
            chains: vec![RackChain::default(); 3],
            mappings: Vec::new(),
        }),
    });
    track.modulators.push(Modulator {
        settings: ModulatorSettings::default(),
        links: [1, 2]
            .map(|chain| ModulationLink {
                target: volume(chain),
                amount: chain as f32 / 4.0,
            })
            .to_vec(),
    });
    let project = Arc::make_mut(&mut app.state.project_tracks);
    project.tracks.push(track);
    for (cc, chain) in [(1, 1), (2, 2)] {
        project.midi_mappings.push(MidiMapping {
            cc,
            track_id,
            target: volume(chain),
        });
    }
    let removed = AutomationLane::new(volume(1));
    let kept = AutomationLane::new(volume(2));
    app.state.arrange_content_mut(track_id).automation = vec![removed, kept.clone()];

    let _ = app.update(Message::Rack(RackMsg {
        track_id,
        effect_id,
        edit: RackEdit::RemoveChain(1),
    }));

    let lanes = &app.state.arrange_content(track_id).unwrap().automation;
    assert_eq!(lanes.len(), 1);
    assert_eq!((lanes[0].id, lanes[0].target), (kept.id, volume(1)));
    let links = &app.state.project_tracks.tracks[0].modulators[0].links;
    assert_eq!(links.len(), 1);
    assert_eq!((links[0].target, links[0].amount), (volume(1), 0.5));
    let mappings = &app.state.project_tracks.midi_mappings;
    assert_eq!(mappings.len(), 1);
    assert_eq!((mappings[0].cc, mappings[0].target), (2, volume(1)));

    let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
    assert_eq!(
        app.state
            .arrange_content(track_id)
            .unwrap()
            .automation
            .len(),
        2
    );
    assert_eq!(app.state.project_tracks.midi_mappings.len(), 2);
}

#[test]
fn removing_a_chain_moves_manual_automation_overrides_too() {
    let mut app = super::super::test_support::app();
    let mut track = ProjectTrack::new(TrackId::new(), "Bus".into(), 0);
    let (track_id, effect_id) = (track.id, EffectId::new());
    let volume = |chain: usize| AutomationTarget::EffectParam {
        effect_id,
        param_index: CHAIN_VOLUME + chain,
    };
    track.effects.push(UiEffect {
        grid: None,
        reconfiguration_failed: false,
        latency_samples: Some(0),
        inactive_sidechains: Default::default(),
        sidechains: Default::default(),
        external_inputs: Default::default(),
        id: effect_id,
        effect_type: EffectType::Rack,
        bypass: false,
        params: RACK_PARAMS.iter().map(|d| d.default).collect(),
        descriptors: RACK_PARAMS,
        plugin_name: None,
        has_plugin_gui: false,
        plugin_ref: None,
        rack: Some(RackState {
            chains: vec![RackChain::default(); 3],
            mappings: Vec::new(),
        }),
    });
    let other_track_id = TrackId::new();
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    for chain in [0, 1, 2] {
        app.state
            .automation_ui
            .set_override(track_id, volume(chain), true);
    }
    app.state
        .automation_ui
        .set_override(other_track_id, AutomationTarget::TrackGain, true);

    let _ = app.update(Message::Rack(RackMsg {
        track_id,
        effect_id,
        edit: RackEdit::RemoveChain(1),
    }));

    // The removed chain's override is gone, later chains shifted down, and
    // other tracks keep their overrides untouched.
    assert_eq!(
        app.state.automation_ui.overridden,
        std::collections::HashSet::from([
            (track_id, volume(0)),
            (track_id, volume(1)),
            (other_track_id, AutomationTarget::TrackGain),
        ])
    );
}

/// A launcher clip playing through a chain lane is re-prepared with the
/// retargeted automation, not left replaying the stale param slot.
#[test]
fn removing_a_chain_refreshes_the_playing_launcher_clips_automation() {
    use crate::domains::perform::LauncherClip;
    use foniq_engine::playback_source::PreparedClipPlayback;

    let mut app = super::super::test_support::app();
    let (commands, mut sent) = rtrb::RingBuffer::new(64);
    app.cmd_tx = crate::domains::EngineCommandQueue::new(
        commands,
        foniq_engine::transport_ring::transport_ring().0,
    );
    app.state.perform.layout = foniq_project::PerformLayout::Clips;
    let mut track = ProjectTrack::new(TrackId::new(), "Bus".into(), 0);
    let (track_id, effect_id) = (track.id, EffectId::new());
    let volume = |chain: usize| AutomationTarget::EffectParam {
        effect_id,
        param_index: CHAIN_VOLUME + chain,
    };
    track.effects.push(UiEffect {
        grid: None,
        reconfiguration_failed: false,
        latency_samples: Some(0),
        inactive_sidechains: Default::default(),
        sidechains: Default::default(),
        external_inputs: Default::default(),
        id: effect_id,
        effect_type: EffectType::Rack,
        bypass: false,
        params: RACK_PARAMS.iter().map(|d| d.default).collect(),
        descriptors: RACK_PARAMS,
        plugin_name: None,
        has_plugin_gui: false,
        plugin_ref: None,
        rack: Some(RackState {
            chains: vec![RackChain::default(); 3],
            mappings: Vec::new(),
        }),
    });
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);

    let dropped = AutomationLane::new(volume(1));
    let shifted = AutomationLane::new(volume(2));
    let mut timeline = crate::state::ArrangementTimeline::default();
    timeline.ensure(track_id).automation = vec![dropped, shifted];
    let clip = LauncherClip {
        id: foniq_core::id::ClipId::new(),
        track_id,
        row: 0,
        timeline: Arc::new(timeline),
        launch: Default::default(),
    };
    Arc::make_mut(&mut app.state.perform.clips)
        .clips
        .push(clip.clone());
    app.state.perform.clip_editor.running = true;
    app.state.perform.clip_editor.playing.insert(track_id, clip);

    let _ = app.update_and_refresh_clips(Message::Rack(RackMsg {
        track_id,
        effect_id,
        edit: RackEdit::RemoveChain(1),
    }));

    let edit: Option<Box<PreparedClipPlayback>> =
        std::iter::from_fn(|| sent.pop().ok()).find_map(|command| match command {
            EngineCommand::EditClip { active, .. } => Some(active),
            _ => None,
        });
    let active = edit.expect("the playing clip must be re-prepared");
    assert_eq!(active.track_id, track_id);
    let targets: Vec<_> = active
        .source
        .automation
        .iter()
        .map(|lane| lane.target)
        .collect();
    // The removed chain's lane is gone, the shifted chain follows it down.
    assert_eq!(targets, vec![volume(1)]);
}

#[test]
fn a_playing_clip_hears_its_lanes_moved_when_a_chain_goes() {
    use foniq_core::id::ClipId;
    use foniq_engine::commands::EngineCommand;

    let mut app = super::super::test_support::app();
    let (commands, mut sent) = rtrb::RingBuffer::new(64);
    app.cmd_tx = crate::domains::EngineCommandQueue::new(
        commands,
        foniq_engine::transport_ring::transport_ring().0,
    );
    app.state.view.workspace = crate::state::Workspace::Perform;
    app.state.perform.layout = foniq_project::PerformLayout::Clips;
    let mut track = ProjectTrack::new(TrackId::new(), "Bus".into(), 0);
    let (track_id, effect_id) = (track.id, EffectId::new());
    let volume = |chain: usize| AutomationTarget::EffectParam {
        effect_id,
        param_index: CHAIN_VOLUME + chain,
    };
    let mut rack = UiEffect::unavailable_plugin(&foniq_core::effect::EffectInfo {
        grid: None,
        id: effect_id,
        effect_type: EffectType::Rack,
        bypass: false,
        params: Vec::new(),
        plugin: None,
        sidechains: Vec::new(),
        inactive_sidechains: Vec::new(),
        rack: None,
    });
    rack.params = RACK_PARAMS.iter().map(|d| d.default).collect();
    rack.descriptors = RACK_PARAMS;
    rack.rack = Some(RackState {
        chains: vec![RackChain::default(); 3],
        mappings: Vec::new(),
    });
    track.effects.push(rack);
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    let mut clip = crate::domains::perform::clip_record::empty_midi_clip(
        ClipId::new(),
        track_id,
        0,
        "Part".into(),
        4.0,
    );
    Arc::make_mut(&mut clip.timeline)
        .ensure(track_id)
        .automation = vec![AutomationLane::new(volume(2))];
    Arc::make_mut(&mut app.state.perform.clips)
        .clips
        .push(clip.clone());
    app.state.perform.clip_editor.running = true;
    app.state.perform.clip_editor.playing.insert(track_id, clip);

    let _ = app.update_and_refresh_clips(Message::Rack(RackMsg {
        track_id,
        effect_id,
        edit: RackEdit::RemoveChain(1),
    }));

    let heard = std::iter::from_fn(|| sent.pop().ok()).find_map(|command| match command {
        EngineCommand::EditClip { active, .. } => Some(
            active
                .source
                .automation
                .iter()
                .map(|lane| lane.target)
                .collect::<Vec<_>>(),
        ),
        _ => None,
    });
    assert_eq!(heard, Some(vec![volume(1)]));
}

#[test]
fn automation_follows_a_rack_device_that_is_moved_or_loses_its_neighbour() {
    use crate::domains::rack::target_after_rack_edit;

    let effect_id = EffectId::new();
    let at = |chain, device| AutomationTarget::EffectParam {
        effect_id,
        param_index: inner_param(chain, device, 2),
    };
    let after = |target, edit| target_after_rack_edit(target, effect_id, edit);

    let removed = RackEdit::RemoveDevice {
        chain: 0,
        device: 1,
    };
    assert_eq!(after(at(0, 0), removed), Some(at(0, 0)));
    assert_eq!(after(at(0, 1), removed), None);
    assert_eq!(after(at(0, 2), removed), Some(at(0, 1)));
    assert_eq!(after(at(1, 2), removed), Some(at(1, 2)));

    let moved = RackEdit::MoveDevice {
        chain: 0,
        from: 0,
        to: 2,
    };
    assert_eq!(after(at(0, 0), moved), Some(at(0, 2)));
    assert_eq!(after(at(0, 2), moved), Some(at(0, 1)));

    assert_eq!(after(at(1, 0), RackEdit::RemoveChain(1)), None);
    assert_eq!(after(at(2, 0), RackEdit::RemoveChain(1)), Some(at(1, 0)));
}
