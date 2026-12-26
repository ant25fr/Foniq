//! Routes Project state and project-file messages.

use crate::domains::project::{ProjectCtx, ProjectMsg};
use crate::message::ProjectSaveCompleted;
use crate::state::ProjectReplacement;
use std::path::Path;

use super::window_policy::{close_request_decision, CloseRequest};
use super::*;

/// Quits the application. iced 0.13 has no "quit" task; the run loop ends when
/// the last window closes, and the window has to be looked up because the
/// close request carries no id through our message type.
fn exit_application() -> Task<Message> {
    // The preferences are written on their own thread: on disk before the
    // application goes.
    crate::background_save::flush(std::time::Duration::from_secs(5));
    iced::window::get_latest().and_then(iced::window::close)
}

impl App {
    fn start_project_save(
        &mut self,
        path: PathBuf,
        source_path: Option<PathBuf>,
        project: foniq_project::Project,
        automatic: bool,
    ) -> Task<Message> {
        let Some(token) = self.save_runtime.begin_save(automatic) else {
            if !automatic {
                self.state.status_text = "Save queued behind the current save".into();
            }
            return Task::none();
        };
        self.state.status_text = if automatic {
            "Auto-saving project...".into()
        } else {
            "Saving project...".into()
        };
        let save = async move {
            // A save the user asks for keeps the version it writes over;
            // automatic ones would push those out within minutes. A project
            // that cannot be backed up is still saved.
            if !automatic {
                let kept = path.clone();
                let backup = tokio::task::spawn_blocking(move || {
                    foniq_project_file::backup::back_up(&kept, std::time::SystemTime::now())
                });
                if let Ok(Err(error)) = backup.await {
                    eprintln!("could not back up {}: {error}", path.display());
                }
            }
            save_project_async(path, source_path, project).await
        };
        Task::perform(save, move |result| {
            Message::ProjectSaved(Box::new(ProjectSaveCompleted { token, result }))
        })
    }

    pub(super) fn route_project_message(&mut self, msg: ProjectMsg) -> Task<Message> {
        if matches!(&msg, ProjectMsg::ToggleFileMenu) {
            self.state.view.edit_menu_open = false;
        }
        // Capturing plugin state is real work, so only the messages that
        // push this snapshot pay for it.
        let snapshot_now = if matches!(&msg, ProjectMsg::Undo | ProjectMsg::Redo) {
            self.snapshot_with_live_plugin_states()
        } else {
            self.take_snapshot()
        };
        let ctx = ProjectCtx { snapshot_now };
        let action = self.state.project.update(msg, ctx);
        if let Some(status) = action.status {
            self.state.status_text = status;
        }
        if let Some(snapshot) = action.apply_snapshot {
            self.apply_snapshot(snapshot);
            self.mark_project_dirty();
        }
        if action.persist_ui_settings {
            self.persist_ui_settings();
        }
        Task::none()
    }

    /// The open dialog, started in the current project's backup folder.
    pub(super) fn route_open_backup(&mut self) -> Task<Message> {
        let folder = self
            .state
            .project
            .current_path
            .as_deref()
            .filter(|path| !foniq_project_file::backup::is_backup(path))
            .and_then(foniq_project_file::backup::backup_folder)
            .filter(|folder| folder.is_dir());
        if self.state.project.current_path.is_some() && folder.is_none() {
            self.state.status_text =
                "No backup yet · one is kept each time the project is saved over".into();
        }
        Task::perform(
            async move {
                let mut dialog = rfd::AsyncFileDialog::new()
                    .set_title("Open a FONIQ Backup")
                    .add_filter(
                        "FONIQ Project",
                        &foniq_project_file::OPENABLE_PROJECT_EXTENSIONS,
                    );
                if let Some(folder) = folder {
                    dialog = dialog.set_directory(folder);
                }
                dialog
                    .pick_file()
                    .await
                    .map(|handle| handle.path().to_path_buf())
            },
            Message::ProjectOpenPathSelected,
        )
    }

    pub(super) fn route_open_project(&mut self) -> Task<Message> {
        Task::perform(
            async {
                let handle = rfd::AsyncFileDialog::new()
                    .set_title("Open FONIQ Project")
                    .add_filter(
                        "FONIQ Project",
                        &foniq_project_file::OPENABLE_PROJECT_EXTENSIONS,
                    )
                    .add_filter("DAWproject", &["dawproject"])
                    .add_filter("Ableton Live Set", &["als"])
                    .add_filter("MIDI file", &["mid", "midi"])
                    .pick_file()
                    .await;
                handle.map(|file| file.path().to_path_buf())
            },
            Message::ProjectOpenPathSelected,
        )
    }

    /// Whether a Clip's new length is still rendering somewhere.
    fn stretch_rendering(&self) -> bool {
        self.state.arrangement.editor.renders_stretch()
            || self.state.perform.timeline_editor().renders_stretch()
    }

    /// The save held while a stretch rendered, once none still does.
    pub(super) fn save_held_for_stretch(&mut self) -> Task<Message> {
        if !self.state.project.save_after_stretch || self.stretch_rendering() {
            return Task::none();
        }
        self.state.project.save_after_stretch = false;
        self.route_save_project()
    }

    pub(super) fn route_save_project(&mut self) -> Task<Message> {
        if self.stretch_rendering() && self.state.project.current_path.is_some() {
            self.state.project.save_after_stretch = true;
            self.state.status_text = "Saving once the Clip's new length is ready...".into();
            return Task::none();
        }
        if let Some(task) =
            self.refresh_remote_states_first(crate::message::AfterRemoteStates::Save)
        {
            return task;
        }
        let project = self.project_for_save();
        // A previous version opened from the backup folder is saved under a
        // new name, so that it stays as it was.
        if let Some(path) = self.state.project.current_path.clone() {
            if !foniq_project_file::backup::is_backup(&path) {
                return self.start_project_save(path.clone(), Some(path), project, false);
            }
        }
        self.update(Message::SaveProjectAs)
    }

    pub(super) fn route_auto_save_project(&mut self) -> Task<Message> {
        if self.state.perform.clip_record.is_active() {
            return Task::none();
        }
        if !self.state.auto_save_enabled || !self.state.project.dirty {
            self.save_runtime.cancel_pending_auto_save();
            return Task::none();
        }
        let Some(path) = self.state.project.current_path.clone() else {
            return Task::none();
        };
        if foniq_project_file::backup::is_backup(&path) {
            return Task::none();
        }
        // The next tick saves it, once the Clip has its new length.
        if self.stretch_rendering() {
            return Task::none();
        }
        if let Some(task) =
            self.refresh_remote_states_first(crate::message::AfterRemoteStates::AutoSave)
        {
            return task;
        }
        let project = self.project_for_save();
        self.start_project_save(path.clone(), Some(path), project, true)
    }

    pub(super) fn route_save_project_as(&mut self) -> Task<Message> {
        if self.save_runtime.is_saving() {
            self.state.status_text = "Wait for the current save before using Save As".into();
            return Task::none();
        }
        Task::perform(
            async {
                let handle = rfd::AsyncFileDialog::new()
                    .set_title("Save FONIQ Project")
                    .set_file_name(format!(
                        "Untitled.{}",
                        foniq_project_file::PROJECT_EXTENSION
                    ))
                    .add_filter("FONIQ Project", &[foniq_project_file::PROJECT_EXTENSION])
                    .save_file()
                    .await;
                handle.map(|file| file.path().to_path_buf())
            },
            Message::ProjectSavePathSelected,
        )
    }

    pub(super) fn route_project_open_path_selected(
        &mut self,
        path: Option<PathBuf>,
    ) -> Task<Message> {
        match path {
            Some(path) => self.request_replacement(ProjectReplacement::Open(path)),
            None => Task::none(),
        }
    }

    /// Replaces the project at once when nothing would be lost, and asks
    /// about its unsaved edits otherwise.
    pub(super) fn request_replacement(&mut self, replacement: ProjectReplacement) -> Task<Message> {
        if !self.state.project.dirty {
            return self.replace_project(replacement);
        }
        self.state.project.exit_after_save = false;
        self.state.project.pending_replacement = Some(replacement);
        self.state.project.close_confirm_open = true;
        Task::none()
    }

    fn replace_project(&mut self, replacement: ProjectReplacement) -> Task<Message> {
        self.state.project.pending_replacement = None;
        // The last project asked for wins over one still loading.
        self.drop_pending_load();
        match replacement {
            ProjectReplacement::Template(template) => {
                // The last project's missing files are not this one's.
                self.state.missing_files = Default::default();
                self.start_from_template(template);
                Task::none()
            }
            ProjectReplacement::Open(path) => {
                self.state.status_text = format!("Opening {}...", path.display());
                self.state.project.loading =
                    Some((path.clone(), self.save_runtime.project_revision()));
                let completed_path = path.clone();
                let sample_rate = self.state.transport.sample_rate;
                let (load, handle) =
                    Task::perform(load_project_async(path, sample_rate), move |result| {
                        Message::ProjectLoaded {
                            path: completed_path.clone(),
                            result: Box::new(result),
                        }
                    })
                    .abortable();
                self.load_abort = Some(handle);
                load
            }
        }
    }

    pub(super) fn route_project_save_path_selected(
        &mut self,
        path: Option<PathBuf>,
    ) -> Task<Message> {
        if let Some(path) = path {
            let path = foniq_core::saved_file::with_file_extension(
                path,
                foniq_project_file::PROJECT_EXTENSION,
                &foniq_project_file::OPENABLE_PROJECT_EXTENSIONS,
            );
            if let Some(task) = self.refresh_remote_states_first(
                crate::message::AfterRemoteStates::SaveTo(Some(path.clone())),
            ) {
                return task;
            }
            let project = self.project_for_save();
            return self.start_project_save(
                path,
                self.state.project.current_path.clone(),
                project,
                false,
            );
        }
        // Backing out of save-as also backs out of what asked for the save.
        self.state.project.exit_after_save = false;
        self.install_after_save = false;
        self.state.project.pending_replacement = None;
        Task::none()
    }

    pub(super) fn route_project_loaded(
        &mut self,
        attempted_path: PathBuf,
        result: Result<ProjectLoadResult, crate::message::ProjectLoadError>,
    ) -> Task<Message> {
        match result {
            Ok(loaded) => {
                if !self.may_take_loaded_project(&attempted_path) {
                    return Task::none();
                }
                let path = loaded.path.clone();
                self.rebuild_from_loaded_project(loaded);
                // The whole project shows in Arrange as it opens.
                self.frame_whole_song();
                // A template is something to start from, listed on its own.
                if !crate::domains::welcome::is_template(&path) {
                    self.remember_recent_project(path);
                }
                return self.find_missing_files();
            }
            Err(err) => {
                if err.is_missing_project() {
                    self.forget_recent_project(&attempted_path);
                }
                self.state.status_text = format!("Project load error: {err}");
            }
        }
        Task::none()
    }

    /// Whether the project just loaded from `path` may replace the one open.
    /// Edits made while it loaded are asked about again, and a load the user
    /// has since left for a new project is dropped.
    fn may_take_loaded_project(&mut self, path: &Path) -> bool {
        let Some((_, asked_at)) = self
            .state
            .project
            .loading
            .take_if(|(asked, _)| asked == path)
        else {
            return true;
        };
        let now = self.save_runtime.project_revision();
        if now == asked_at {
            return true;
        }
        if self.state.project.dirty {
            self.state.status_text =
                format!("The project changed while {} was loading", path.display());
            self.state.project.exit_after_save = false;
            self.state.project.pending_replacement =
                Some(ProjectReplacement::Open(path.to_path_buf()));
            self.state.project.close_confirm_open = true;
            return false;
        }
        // Nothing unsaved: only another project having taken this one's place
        // makes the load outdated.
        let same_document = now.0 == asked_at.0;
        if !same_document {
            self.state.status_text = format!(
                "Left {} unopened: another project took its place",
                path.display()
            );
        }
        same_document
    }

    pub(super) fn route_project_saved(&mut self, completed: ProjectSaveCompleted) -> Task<Message> {
        let ProjectSaveCompleted { token, result } = completed;
        if !self.save_runtime.finish_save(token) {
            return Task::none();
        }
        let completion_is_current = self.save_runtime.completion_is_current(token);
        let manual_save_queued = self.save_runtime.take_manual_save_queued();

        match result {
            Ok(saved) => {
                self.apply_saved_project_sources(&saved.project);
                self.state.project.current_path = Some(saved.path.clone());
                self.remember_recent_project(saved.path.clone());
                self.state.project.dirty = !completion_is_current;
                if !completion_is_current {
                    // An Untitled project can receive another edit while its
                    // first Save As is writing. It has a path now, so make
                    // that newer revision eligible for the normal debounce.
                    self.save_runtime.set_auto_save_enabled(
                        self.state.auto_save_enabled,
                        true,
                        std::time::Instant::now(),
                    );
                }
                let saved_status = if token.automatic {
                    format!(
                        "Auto-saved {}",
                        saved
                            .path
                            .file_name()
                            .unwrap_or(saved.path.as_os_str())
                            .to_string_lossy()
                    )
                } else {
                    format!("Saved {}", saved.path.display())
                };
                self.state.status_text = if completion_is_current {
                    saved_status
                } else {
                    format!("{saved_status}; newer edits are still unsaved")
                };
                if completion_is_current && std::mem::take(&mut self.state.project.exit_after_save)
                {
                    return exit_application();
                }
                if completion_is_current && std::mem::take(&mut self.install_after_save) {
                    return self.update(Message::InstallUpdate);
                }
                // The dialog's Save is done: go where it was headed. Edits
                // made meanwhile keep this project open instead.
                if !self.state.project.close_confirm_open && !manual_save_queued {
                    if let Some(replacement) = self.state.project.pending_replacement.take() {
                        if completion_is_current {
                            return self.replace_project(replacement);
                        }
                    }
                }
            }
            Err(err) => {
                self.state.status_text = format!("Project save error: {err}");
                // A failed write must not take the project down with it; the
                // error stays on screen with the edits intact.
                self.state.project.exit_after_save = false;
                self.state.project.pending_replacement = None;
                self.install_after_save = false;
                self.save_runtime.save_failed(
                    self.state.auto_save_enabled,
                    self.state.project.current_path.is_some(),
                    std::time::Instant::now(),
                );
            }
        }

        if manual_save_queued {
            return self.route_save_project();
        }
        Task::none()
    }

    pub(super) fn route_window_close_requested(&mut self) -> Task<Message> {
        match close_request_decision(self.state.project.dirty) {
            CloseRequest::Exit => exit_application(),
            CloseRequest::Confirm => {
                // The question is now about quitting.
                self.state.project.pending_replacement = None;
                self.state.project.close_confirm_open = true;
                Task::none()
            }
        }
    }

    pub(super) fn route_close_confirm_save(&mut self) -> Task<Message> {
        self.state.project.close_confirm_open = false;
        self.state.project.exit_after_save = self.state.project.pending_replacement.is_none();
        self.update(Message::SaveProject)
    }

    pub(super) fn route_close_confirm_discard(&mut self) -> Task<Message> {
        self.state.project.close_confirm_open = false;
        match self.state.project.pending_replacement.take() {
            Some(replacement) => self.replace_project(replacement),
            None => exit_application(),
        }
    }

    pub(super) fn route_close_confirm_cancel(&mut self) -> Task<Message> {
        self.state.project.close_confirm_open = false;
        self.state.project.exit_after_save = false;
        self.state.project.pending_replacement = None;
        Task::none()
    }
}

#[cfg(test)]
mod recent_project_load_error_tests {
    #[test]
    fn transient_load_errors_keep_the_recent_project_path() {
        let error = crate::message::ProjectLoadError::other("permission temporarily denied");

        assert!(!error.is_missing_project());
    }

    #[test]
    fn a_confirmed_missing_project_prunes_the_recent_project_path() {
        let error =
            crate::message::ProjectLoadError::MissingProject("project file was not found".into());

        assert!(error.is_missing_project());
    }
}
