//! Launcher scenes through the router: saving, undo and tempo.

use super::test_support::app;
use super::*;
use crate::domains::perform::{ClipMsg, PerformMsg};
use crate::domains::project::ProjectMsg;
use crate::state::Workspace;

fn launcher() -> App {
    let mut app = app();
    app.state.view.workspace = Workspace::Perform;
    app
}

fn clips(app: &mut App, message: ClipMsg) {
    let _ = app.update(Message::Perform(PerformMsg::Clips(message)));
}

fn rename(app: &mut App, row: u32, name: &str) {
    clips(
        app,
        ClipMsg::RenameScene {
            row,
            name: name.into(),
        },
    );
}

#[test]
fn a_scene_is_saved_with_the_project_and_undone_as_one_edit() {
    let mut app = launcher();

    rename(&mut app, 2, "Drop 174 BPM");

    let saved = app.project_from_state().launcher_scenes;
    assert_eq!(saved.len(), 1);
    assert_eq!(
        (saved[0].row, saved[0].name.as_str(), saved[0].tempo),
        (2, "Drop 174 BPM", Some(174.0))
    );
    let json = serde_json::to_string(&saved[0]).unwrap();
    assert_eq!(
        serde_json::from_str::<foniq_project::LauncherSceneInfo>(&json).unwrap(),
        saved[0]
    );

    let _ = app.update(Message::Project(ProjectMsg::Undo));
    assert!(app.state.perform.clips.scene(2).is_none());
}

#[test]
fn a_scene_launched_at_rest_sets_its_tempo() {
    let mut app = launcher();
    rename(&mut app, 0, "174 BPM");

    clips(&mut app, ClipMsg::LaunchRow(0));

    assert_eq!(app.state.transport.bpm, 174.0);
}

/// A launcher playing one MIDI track, with a tempo of 174 on its first
/// scene.
fn playing() -> (App, foniq_core::id::TrackId) {
    let mut app = launcher();
    let _ = app.update(Message::Arrangement(
        crate::domains::arrangement::ArrangementMsg::AddMidiTrack,
    ));
    let track = app.state.project_tracks.tracks[0].id;
    clips(
        &mut app,
        ClipMsg::CreateMidi {
            track_id: track,
            row: 0,
        },
    );
    rename(&mut app, 0, "174 BPM");
    app.state.perform.clip_editor.running = true;
    (app, track)
}

fn engine_reports(app: &mut App, track: foniq_core::id::TrackId, bpm: f64) {
    let state = foniq_engine::events::ClipTrackState {
        track_id: track,
        playing: None,
        queued: None,
        through_request: 0,
        effective_at_samples: 0,
        running: true,
        transport_playing: true,
        tempo_bits: bpm.to_bits(),
        meter: Default::default(),
    };
    let perform = &mut app.state.perform;
    perform.clip_editor.resync_track(state, &perform.clips);
    let _ = app.apply_scene_tempo();
}

#[test]
fn a_scene_launched_while_playing_changes_the_tempo_when_the_engine_does() {
    let (mut app, track) = playing();

    clips(&mut app, ClipMsg::LaunchRow(0));
    engine_reports(&mut app, track, 120.0);
    assert_eq!(app.state.transport.bpm, 120.0, "its boundary is ahead");

    engine_reports(&mut app, track, 174.0);

    assert_eq!(app.state.transport.bpm, 174.0);
    assert_eq!(app.state.perform.clip_editor.awaited_tempo, None);
}

/// The signatures of the scenes sent to the engine, in order.
fn scenes_sent(
    commands: &mut rtrb::Consumer<foniq_engine::commands::EngineCommand>,
) -> Vec<Option<foniq_core::meter::TimeSignature>> {
    let mut sent = Vec::new();
    while let Ok(command) = commands.pop() {
        if let foniq_engine::commands::EngineCommand::QueueScene { signature, .. } = command {
            sent.push(signature);
        }
    }
    sent
}

#[test]
fn a_plain_scene_drops_a_signature_still_waiting() {
    let (mut app, _) = playing();
    let (sender, mut commands) = rtrb::RingBuffer::new(1_024);
    app.cmd_tx = crate::domains::EngineCommandQueue::new(
        sender,
        foniq_engine::transport_ring::transport_ring().0,
    );
    // The signature alone: no tempo waits with it.
    clips(
        &mut app,
        ClipMsg::SetSceneTempo {
            row: 0,
            tempo: None,
        },
    );
    rename(&mut app, 0, "Bridge 7/8");

    clips(&mut app, ClipMsg::LaunchRow(0));
    clips(&mut app, ClipMsg::LaunchRow(1));

    assert_eq!(
        scenes_sent(&mut commands),
        [foniq_core::meter::TimeSignature::new(7, 8), None]
    );
}

#[test]
fn submitting_a_scene_name_unchanged_keeps_the_tempo_set_since() {
    let mut app = launcher();
    rename(&mut app, 0, "Drop 174 BPM");
    clips(
        &mut app,
        ClipMsg::SetSceneTempo {
            row: 0,
            tempo: None,
        },
    );

    rename(&mut app, 0, "Drop 174 BPM");

    assert_eq!(app.state.perform.clips.scene(0).unwrap().tempo, None);
}

#[test]
fn undo_after_a_change_of_tempo_leaves_the_clips_playing() {
    let (mut app, _) = playing();
    rename(&mut app, 3, "Outro");
    let _ = app.update(Message::Transport(
        crate::domains::transport::TransportMsg::NudgeBpm(10.0),
    ));

    let _ = app.update(Message::Project(ProjectMsg::Undo));
    let _ = app.update(Message::Project(ProjectMsg::Undo));

    assert!(app.state.perform.clips.scene(3).is_none());
    assert_eq!(app.state.transport.bpm, 120.0);
    assert!(app.state.perform.clip_editor.running, "nothing was rebuilt");
}

#[test]
fn a_nudged_tempo_is_an_edit_to_save_and_undo() {
    let mut app = launcher();
    app.state.project.dirty = false;

    let _ = app.update(Message::Transport(
        crate::domains::transport::TransportMsg::NudgeBpm(5.0),
    ));
    assert!(app.state.project.dirty);

    let _ = app.update(Message::Project(ProjectMsg::Undo));
    assert_eq!(app.state.transport.bpm, 120.0);
}

#[test]
fn a_warped_launcher_clip_follows_a_change_of_tempo() {
    let (mut app, track) = playing();
    let id = foniq_core::id::ClipId::new();
    let mut audio = crate::state::UiClip::test_clip(0, 48_000);
    audio.warped = true;
    audio.original_bpm = Some(120.0);
    let mut timeline = crate::state::ArrangementTimeline::default();
    timeline.ensure(track).clips.push(audio);
    std::sync::Arc::make_mut(&mut app.state.perform.clips)
        .clips
        .push(crate::domains::perform::LauncherClip {
            id,
            track_id: track,
            row: 4,
            timeline: std::sync::Arc::new(timeline),
            launch: Default::default(),
        });

    let _ = app.update(Message::Transport(
        crate::domains::transport::TransportMsg::NudgeBpm(10.0),
    ));

    assert!(
        app.state.status_text.contains("Warping"),
        "{}",
        app.state.status_text
    );
}

#[test]
fn stopping_every_clip_drops_a_scene_tempo_still_waiting() {
    let (mut app, track) = playing();
    clips(&mut app, ClipMsg::LaunchRow(0));

    clips(&mut app, ClipMsg::StopAll);
    engine_reports(&mut app, track, 174.0);

    assert_eq!(app.state.transport.bpm, 120.0);
}

#[test]
fn the_tempo_can_be_typed_while_clips_play() {
    let (mut app, _) = playing();

    let _ = app.update(Message::Transport(
        crate::domains::transport::TransportMsg::NudgeBpm(10.0),
    ));

    assert_eq!(app.state.transport.bpm, 130.0);
}

#[test]
fn a_scene_moves_with_its_clips_and_deleting_it_closes_the_gap() {
    let (mut app, track) = playing();
    let clip = app.state.perform.clips.at(track, 0).unwrap().id;

    clips(&mut app, ClipMsg::MoveScene { from: 0, to: 2 });
    assert_eq!(app.state.perform.clips.at(track, 2).unwrap().id, clip);
    assert!(app.state.perform.clips.scene(2).is_some());

    clips(&mut app, ClipMsg::DuplicateScene(2));
    let copy = app.state.perform.clips.at(track, 3).unwrap().id;
    assert_ne!(copy, clip);

    clips(&mut app, ClipMsg::DeleteScene(2));
    assert_eq!(app.state.perform.clips.at(track, 2).unwrap().id, copy);
    assert_eq!(app.state.perform.clips.clips.len(), 1);

    let _ = app.update(Message::Project(ProjectMsg::Undo));
    assert_eq!(app.state.perform.clips.clips.len(), 2);
}

#[test]
fn a_signature_written_in_a_scene_name_is_saved() {
    let mut app = launcher();

    rename(&mut app, 1, "Bridge 7/8");

    assert_eq!(
        app.project_from_state().launcher_scenes[0].signature,
        foniq_core::meter::TimeSignature::new(7, 8)
    );
}

#[test]
fn the_rows_grow_with_what_the_project_uses() {
    let mut app = launcher();
    assert_eq!(app.launcher_rows(), 12);

    rename(&mut app, 19, "Outro");

    assert_eq!(app.launcher_rows(), 28);
}

#[test]
fn a_scene_colour_is_replaced_by_the_next_one_chosen() {
    let mut app = launcher();

    for index in [2, 5, 9] {
        clips(
            &mut app,
            ClipMsg::SetSceneColor {
                row: 1,
                color_index: Some(index),
            },
        );
        assert_eq!(
            app.state.perform.clips.scene(1).and_then(|s| s.color_index),
            Some(index)
        );
    }
}

#[test]
fn a_scene_colour_survives_the_next_ticks_and_the_menu_closing() {
    let mut app = launcher();
    for index in [2, 5] {
        let _ = app.update(Message::menu_item(
            crate::message::MenuOverlay::ArrangementContext,
            Message::Perform(PerformMsg::Clips(ClipMsg::SetSceneColor {
                row: 0,
                color_index: Some(index),
            })),
        ));
        for _ in 0..3 {
            let _ = app.update(Message::Tick);
        }
        assert_eq!(
            app.state.perform.clips.scene(0).and_then(|s| s.color_index),
            Some(index)
        );
    }
}
