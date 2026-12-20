//! Tests that taking another project never drops unsaved edits unasked.

use std::path::PathBuf;

use crate::message::Message;
use crate::state::ProjectReplacement;

use super::*;

fn edited_app() -> App {
    let mut app = test_support::app();
    let _ = app.update(Message::Arrangement(
        crate::domains::arrangement::ArrangementMsg::AddTrack,
    ));
    assert!(app.state.project.dirty);
    app
}

fn new_project(app: &mut App) {
    // New Project asks nothing but whether to keep unsaved edits.
    let _ = app.update(Message::Welcome(crate::domains::welcome::WelcomeMsg::New(
        crate::domains::welcome::ProjectTemplate::Empty,
    )));
}

#[test]
fn a_new_project_over_unsaved_edits_asks_first() {
    let mut app = edited_app();
    let tracks = app.state.project_tracks.tracks.len();

    new_project(&mut app);

    assert!(app.state.project.close_confirm_open);
    assert_eq!(app.state.project_tracks.tracks.len(), tracks);
    let _ = app.update(Message::CloseConfirmCancel);
    assert!(app.state.project.pending_replacement.is_none());
    assert!(app.state.project.dirty);
}

#[test]
fn discarding_goes_on_to_the_new_project() {
    let mut app = edited_app();
    new_project(&mut app);

    let _ = app.update(Message::CloseConfirmDiscard);

    assert!(!app.state.project.dirty);
    assert!(app.state.project_tracks.tracks.is_empty());
    assert!(app.state.project.pending_replacement.is_none());
}

#[test]
fn an_untouched_project_is_replaced_without_a_question() {
    let mut app = test_support::app();

    new_project(&mut app);

    assert!(!app.state.project.close_confirm_open);
}

#[test]
fn opening_over_unsaved_edits_asks_first_and_save_keeps_the_destination() {
    let mut app = edited_app();
    let other = PathBuf::from("other.foniq");

    let _ = app.update(Message::ProjectOpenPathSelected(Some(other.clone())));

    assert!(app.state.project.close_confirm_open);
    let _ = app.update(Message::CloseConfirmSave);
    assert!(!app.state.project.exit_after_save, "saving must not quit");
    assert_eq!(
        app.state.project.pending_replacement,
        Some(ProjectReplacement::Open(other))
    );
}

#[test]
fn backing_out_of_save_as_forgets_the_destination() {
    let mut app = edited_app();
    new_project(&mut app);
    let _ = app.update(Message::CloseConfirmSave);

    let _ = app.update(Message::ProjectSavePathSelected(None));

    assert!(app.state.project.pending_replacement.is_none());
    assert!(app.state.project.dirty);
}

#[tokio::test]
async fn saving_a_saved_project_writes_it_and_then_goes_on() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("kept.foniq");
    let mut app = edited_app();
    app.state.project.current_path = Some(path.clone());
    new_project(&mut app);

    // What Save starts, run here to its end.
    app.state.project.close_confirm_open = false;
    let token = app.save_runtime.begin_save(false).unwrap();
    let project = app.project_for_save();
    let saved = super::save_project_async(path.clone(), Some(path.clone()), project).await;
    let _ = app.update(Message::ProjectSaved(Box::new(
        crate::message::ProjectSaveCompleted {
            token,
            result: saved,
        },
    )));

    assert!(app.state.project_tracks.tracks.is_empty());
    assert!(app.state.project.pending_replacement.is_none());
    assert!(!app.state.project.dirty);
    let loaded = super::load_project_async(path, 48_000).await.unwrap();
    let mut reopened = test_support::app();
    reopened.rebuild_from_loaded_project(loaded);
    assert_eq!(reopened.state.project_tracks.tracks.len(), 1);
}

/// An app that asked to open a project, and that project once loaded.
async fn app_waiting_for_a_load(
    folder: &std::path::Path,
) -> (App, PathBuf, crate::message::ProjectLoadResult) {
    let path = folder.join("other.json");
    foniq_project::Project::default()
        .save_to_file(&path)
        .unwrap();
    let mut app = test_support::app();
    let _ = app.update(Message::ProjectOpenPathSelected(Some(path.clone())));
    let loaded = super::load_project_async(path.clone(), 48_000)
        .await
        .unwrap();
    (app, path, loaded)
}

fn finish_loading(app: &mut App, path: PathBuf, loaded: crate::message::ProjectLoadResult) {
    let _ = app.update(Message::ProjectLoaded {
        path,
        result: Box::new(Ok(loaded)),
    });
}

#[tokio::test]
async fn an_edit_made_during_a_load_is_asked_about() {
    let folder = tempfile::tempdir().unwrap();
    let (mut app, path, loaded) = app_waiting_for_a_load(folder.path()).await;
    let _ = app.update(Message::Arrangement(
        crate::domains::arrangement::ArrangementMsg::AddTrack,
    ));

    finish_loading(&mut app, path.clone(), loaded);

    assert_eq!(app.state.project_tracks.tracks.len(), 1);
    assert!(app.state.project.close_confirm_open);
    assert_eq!(
        app.state.project.pending_replacement,
        Some(ProjectReplacement::Open(path))
    );
}

#[tokio::test]
async fn an_undisturbed_load_takes_the_project_s_place() {
    let folder = tempfile::tempdir().unwrap();
    let (mut app, path, loaded) = app_waiting_for_a_load(folder.path()).await;

    finish_loading(&mut app, path.clone(), loaded);

    assert_eq!(app.state.project.current_path, Some(path));
}

#[tokio::test]
async fn a_load_left_for_a_new_project_is_dropped() {
    let folder = tempfile::tempdir().unwrap();
    let (mut app, path, loaded) = app_waiting_for_a_load(folder.path()).await;
    new_project(&mut app);

    finish_loading(&mut app, path, loaded);

    assert_eq!(app.state.project.current_path, None);
}

#[tokio::test]
async fn a_project_opens_in_the_view_it_was_saved_in() {
    use crate::state::Workspace;
    let folder = tempfile::tempdir().unwrap();
    for view in [Workspace::Arrange, Workspace::Mix, Workspace::Perform] {
        let path = folder.path().join("viewed.foniq");
        let mut app = edited_app();
        app.state.view.workspace = view;
        let project = app.project_for_save();
        super::save_project_async(path.clone(), None, project)
            .await
            .unwrap();

        let mut reopened = test_support::app();
        // Whatever view was showing before the project came.
        reopened.state.view.workspace = Workspace::Perform;
        if view == Workspace::Perform {
            reopened.state.view.workspace = Workspace::Arrange;
        }
        let loaded = super::load_project_async(path, 48_000).await.unwrap();
        reopened.rebuild_from_loaded_project(loaded);
        assert_eq!(reopened.state.view.workspace, view);
    }
}

#[test]
fn an_older_file_opens_in_perform_only_when_its_clips_are_all_in_the_launcher() {
    use crate::state::Workspace;
    let mut project = foniq_project::Project::default();
    assert_eq!(
        super::project_io::opening_view(&project),
        Workspace::Arrange
    );
    project
        .launcher_clips
        .push(foniq_project::LauncherClipInfo {
            id: foniq_core::id::ClipId::new(),
            track_id: foniq_core::id::TrackId::new(),
            row: 0,
            timeline: Default::default(),
            launch: Default::default(),
        });
    assert_eq!(
        super::project_io::opening_view(&project),
        Workspace::Perform
    );
}

/// A bounce still rendering when another project takes its place belongs to
/// neither: placing it would add the old project's audio to the new one.
#[test]
fn a_bounce_of_a_project_since_left_is_not_placed_in_the_new_one() {
    let mut app = test_support::app();
    app.reset_to_new_project();
    let tracks = app.state.project_tracks.tracks.len();
    app.finalize_bounce(crate::message::BounceOutcome {
        audio: std::sync::Arc::new(foniq_core::audio_buffer::DecodedAudio {
            sample_rate: 48_000,
            channels: vec![vec![0.1; 64]; 2],
        }),
        source: foniq_core::track::MediaSourceRef::LocalFile {
            path: "old.wav".into(),
        },
        clip_name: "Old mix".into(),
        path: "old.wav".into(),
        insert_position_samples: 0,
    });
    assert_eq!(app.state.project_tracks.tracks.len(), tracks);
    assert!(app.state.status_text.starts_with("The project changed"));
}

/// The reload that relinks missing files must not take the place of a
/// project opened while it ran.
#[test]
fn a_relink_of_a_project_since_left_does_not_replace_the_new_one() {
    let mut app = edited_app();
    let project = app.project_for_save();
    app.state.missing_files.relinking = Some(app.save_runtime.project_revision());
    app.reset_to_new_project();
    let tracks = app.state.project_tracks.tracks.len();

    let _ = app.update(Message::MissingFiles(
        crate::domains::missing_files::MissingFilesMsg::Applied(Box::new(Ok(
            crate::message::ProjectLoadResult {
                path: "old.foniq".into(),
                project,
                clips: Vec::new(),
                unresolved_clips: Vec::new(),
                sampler_samples: Vec::new(),
                sampler_zones: Vec::new(),
                drum_rack_pad_samples: Vec::new(),
                warnings: Vec::new(),
            },
        ))),
    ));

    assert_eq!(app.state.project_tracks.tracks.len(), tracks);
}

/// A Grid effect's patch is the whole device: reopening a project keeps it,
/// on a track as on the master.
#[test]
fn reopening_a_project_keeps_the_patches_of_its_grid_effects() {
    use foniq_core::effect::EffectType;
    let mut app = test_support::app();
    app.reset_to_new_project();
    let _ = app.update(Message::Arrangement(
        crate::domains::arrangement::ArrangementMsg::AddTrack,
    ));
    let track = app.state.project_tracks.tracks[0].id;
    let mut project = app.project_for_save();
    let patch = foniq_core::grid::GridPatch::instrument();
    let slot = foniq_core::effect::EffectInfo {
        rack: None,
        grid: Some(patch.clone()),
        inactive_sidechains: Default::default(),
        sidechains: Default::default(),
        id: foniq_core::id::EffectId::new(),
        effect_type: EffectType::Grid,
        bypass: false,
        params: Vec::new(),
        plugin: None,
    };
    project.tracks[0].effects.push(slot.clone());
    let mut master = slot;
    master.id = foniq_core::id::EffectId::new();
    project
        .master
        .as_mut()
        .expect("a saved project has its master")
        .effects
        .push(master);
    app.rebuild_from_loaded_project(crate::message::ProjectLoadResult {
        path: "grid.foniq".into(),
        project,
        clips: Vec::new(),
        unresolved_clips: Vec::new(),
        sampler_samples: Vec::new(),
        sampler_zones: Vec::new(),
        drum_rack_pad_samples: Vec::new(),
        warnings: Vec::new(),
    });
    for channel in [track, foniq_core::id::TrackId::MASTER] {
        let held = app
            .state
            .find_track(channel)
            .unwrap()
            .effects
            .iter()
            .find(|effect| effect.effect_type == EffectType::Grid)
            .unwrap();
        assert_eq!(held.grid, Some(patch.sanitized()), "{channel:?}");
    }
}

/// The master's menu offers colour swatches like any channel's: the colour
/// takes, and a reopened project keeps it.
#[test]
fn the_master_takes_a_colour_and_keeps_it() {
    let mut app = test_support::app();
    app.reset_to_new_project();
    let _ = app.update(Message::Arrangement(
        crate::domains::arrangement::ArrangementMsg::SetTrackColor {
            track_id: foniq_core::id::TrackId::MASTER,
            color_index: 5,
        },
    ));
    assert_eq!(app.state.project_tracks.master.color_index, 5);
    let project = app.project_for_save();
    let mut reopened = test_support::app();
    reopened.rebuild_from_loaded_project(crate::message::ProjectLoadResult {
        path: "colour.foniq".into(),
        project,
        clips: Vec::new(),
        unresolved_clips: Vec::new(),
        sampler_samples: Vec::new(),
        sampler_zones: Vec::new(),
        drum_rack_pad_samples: Vec::new(),
        warnings: Vec::new(),
    });
    assert_eq!(reopened.state.project_tracks.master.color_index, 5);
}

/// Undo rebuilds the engine from the model: a return's sends reach it only
/// if they come after the return itself.
#[test]
fn undo_resends_a_returns_sends_after_the_return_exists() {
    use crate::domains::arrangement::ArrangementMsg as A;
    use foniq_engine::commands::EngineCommand as C;
    let mut app = test_support::app();
    app.reset_to_new_project();
    let _ = app.update(Message::Arrangement(A::AddBus));
    let _ = app.update(Message::Arrangement(A::AddBus));
    let from = app.state.project_tracks.buses[0].id;
    let to = app.state.project_tracks.buses[1].id;
    std::sync::Arc::make_mut(&mut app.state.project_tracks).buses[0].sends = vec![(to, 0.5)];
    let _ = app.update(Message::Arrangement(A::AddTrack));
    let (producer, mut consumer) = rtrb::RingBuffer::new(4096);
    app.cmd_tx = crate::domains::EngineCommandQueue::new(
        producer,
        foniq_engine::transport_ring::transport_ring().0,
    );
    let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
    let mut exists = false;
    let mut sent = false;
    while let Ok(command) = consumer.pop() {
        match command {
            C::AddBus(channel) if channel.id == from => exists = true,
            C::SetSend { track_id, .. } if track_id == from => {
                assert!(exists, "the send came before its return");
                sent = true;
            }
            _ => {}
        }
    }
    assert!(sent, "the send was never resent");
}

/// The master channel outlives the project: its automation must be taken out
/// of the engine, or it keeps moving the next project's master.
#[test]
fn a_new_project_takes_the_old_masters_automation_out_of_the_engine() {
    use foniq_core::id::TrackId;
    use foniq_engine::commands::EngineCommand as C;
    let mut app = test_support::app();
    app.reset_to_new_project();
    let lane = foniq_core::automation::AutomationLane::new(
        foniq_core::automation::AutomationTarget::TrackGain,
    );
    let id = lane.id;
    app.state
        .arrange_content_mut(TrackId::MASTER)
        .automation
        .push(lane);
    let (producer, mut consumer) = rtrb::RingBuffer::new(4096);
    app.cmd_tx = crate::domains::EngineCommandQueue::new(
        producer,
        foniq_engine::transport_ring::transport_ring().0,
    );
    app.reset_to_new_project();
    let mut removed = false;
    while let Ok(command) = consumer.pop() {
        removed |= matches!(
            command,
            C::RemoveAutomationLane { track_id, lane_id }
                if track_id == TrackId::MASTER && lane_id == id
        );
    }
    assert!(removed);
}

#[test]
fn a_new_project_stops_the_engine_looping_the_old_ones_region() {
    use foniq_engine::commands::EngineCommand as C;
    let mut app = test_support::app();
    app.state.transport.loop_enabled = true;
    let (producer, _commands) = rtrb::RingBuffer::new(4096);
    let (transport, mut consumer) = foniq_engine::transport_ring::transport_ring();
    app.cmd_tx = crate::domains::EngineCommandQueue::new(producer, transport);
    app.reset_to_new_project();
    let mut stopped = false;
    while let Ok(sent) = consumer.pop() {
        stopped |= matches!(sent.command(), C::SetArrangementLoop(false));
    }
    assert!(stopped);
}

/// A Capture left running ends with the transport's stop, which the engine
/// reports once the next project is in place: it must not be written there.
#[test]
fn a_new_project_drops_the_capture_still_running() {
    let mut app = test_support::app();
    app.state.perform.capture.phase = crate::domains::perform::CapturePhase::Recording;
    assert!(app.state.perform.capture.is_active());
    app.reset_to_new_project();
    assert!(!app.state.perform.capture.is_active());
}

#[test]
fn a_new_project_forgets_the_control_waiting_for_a_midi_controller() {
    let mut app = test_support::app();
    app.midi_learn.active = true;
    app.midi_learn.pending = Some((
        foniq_core::id::TrackId::new(),
        foniq_core::automation::AutomationTarget::TrackGain,
    ));
    app.reset_to_new_project();
    assert!(app.midi_learn.pending.is_none());
}

#[test]
fn a_channel_eq_removed_from_the_master_stays_removed() {
    let mut app = super::test_support::app();
    app.ensure_master_eq();
    assert!(!app.state.project_tracks.master.effects.is_empty());
    let kept = app.project_for_save();
    assert!(kept.removed_channel_eqs.is_empty());
    std::sync::Arc::make_mut(&mut app.state.project_tracks)
        .master
        .effects
        .clear();
    let project = app.project_for_save();
    assert_eq!(
        project.removed_channel_eqs,
        [foniq_core::id::TrackId::MASTER]
    );
    let mut reopened = super::test_support::app();
    reopened.rebuild_from_loaded_project(crate::message::ProjectLoadResult {
        path: "p.foniq".into(),
        project,
        clips: Vec::new(),
        unresolved_clips: Vec::new(),
        sampler_samples: Vec::new(),
        sampler_zones: Vec::new(),
        drum_rack_pad_samples: Vec::new(),
        warnings: Vec::new(),
    });
    assert!(reopened.state.project_tracks.master.effects.is_empty());
}

#[test]
fn a_channel_eq_removed_from_a_track_stays_removed() {
    let mut app = super::test_support::app();
    let _ = app.update(crate::message::Message::Arrangement(
        crate::domains::arrangement::ArrangementMsg::AddTrack,
    ));
    let track = app.state.project_tracks.tracks[0].id;
    std::sync::Arc::make_mut(&mut app.state.project_tracks).tracks[0]
        .effects
        .clear();
    let project = app.project_for_save();
    assert!(project.removed_channel_eqs.contains(&track));
    let mut reopened = super::test_support::app();
    reopened.rebuild_from_loaded_project(crate::message::ProjectLoadResult {
        path: "p.foniq".into(),
        project,
        clips: Vec::new(),
        unresolved_clips: Vec::new(),
        sampler_samples: Vec::new(),
        sampler_zones: Vec::new(),
        drum_rack_pad_samples: Vec::new(),
        warnings: Vec::new(),
    });
    assert!(reopened.state.project_tracks.tracks[0].effects.is_empty());
}
