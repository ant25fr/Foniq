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
    let _ = app.update(Message::NewProject);
    let _ = app.update(Message::ConfirmNewProject);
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
    let other = PathBuf::from("other.fon");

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
