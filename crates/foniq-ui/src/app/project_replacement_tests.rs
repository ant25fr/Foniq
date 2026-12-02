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
