//! Routes the welcome screen and saving the project as a template.

use std::path::PathBuf;

use iced::Task;

use crate::domains::welcome::{
    self, Naming, ProjectSummary, ProjectTemplate, TemplateRef, WelcomeMsg,
};
use crate::message::Message;
use crate::state::ProjectReplacement;

use super::{read_project_async, save_project_async, App};

/// The field a template's name is typed in.
pub(super) const TEMPLATE_NAME_INPUT_ID: &str = "template-name";

impl App {
    /// Shows the welcome screen with the templates found now.
    pub(super) fn open_welcome(&mut self) {
        self.state.project.file_menu_open = false;
        self.state.project.recent_projects_open = false;
        self.state.welcome.templates = welcome::list_templates(&welcome::templates_dir());
        self.state.welcome.deleting = None;
        self.state.welcome.naming = None;
        self.state.welcome.preview = None;
        self.state.welcome.open = true;
    }

    /// Loads the template the application starts with, if one is chosen. It
    /// replaces the untouched project the application opens on.
    pub(super) fn start_with_default_template(&mut self) -> Task<Message> {
        match self.state.welcome.default_template.clone() {
            None | Some(TemplateRef::BuiltIn(ProjectTemplate::Empty)) => Task::none(),
            Some(TemplateRef::BuiltIn(template)) => {
                self.start_from_template(template);
                Task::none()
            }
            Some(TemplateRef::File(path)) if path.is_file() => {
                if self.state.welcome.default_print.is_none() {
                    // Chosen before prints were kept: keep one from now on.
                    self.state.welcome.default_print = welcome::TemplatePrint::of(&path);
                    self.persist_ui_settings();
                }
                self.route_project_open_path_selected(Some(path))
            }
            Some(TemplateRef::File(gone)) => {
                // Renamed or moved outside the application: found again by
                // what it holds, in the templates folder or where it was.
                let templates = welcome::templates_dir();
                let mut folders = vec![templates.as_path()];
                if let Some(parent) = gone.parent().filter(|parent| *parent != templates) {
                    folders.push(parent);
                }
                let found = self
                    .state
                    .welcome
                    .default_print
                    .and_then(|print| welcome::find_by_print(print, &folders));
                match found {
                    Some(path) => {
                        self.state.status_text = format!(
                            "The default template is now {}",
                            path.file_stem().unwrap_or_default().to_string_lossy()
                        );
                        self.state.welcome.default_template = Some(TemplateRef::File(path.clone()));
                        self.persist_ui_settings();
                        self.route_project_open_path_selected(Some(path))
                    }
                    None => {
                        self.state.status_text = "The default template is no longer there".into();
                        self.state.welcome.default_template = None;
                        self.state.welcome.default_print = None;
                        self.persist_ui_settings();
                        Task::none()
                    }
                }
            }
        }
    }

    pub(super) fn route_welcome(&mut self, message: WelcomeMsg) -> Task<Message> {
        let task = self.route_welcome_message(message);
        self.stop_preview_unless_welcome_open();
        task
    }

    /// A preview heard stops once the screen it was asked from is gone.
    pub(super) fn stop_preview_unless_welcome_open(&mut self) {
        if !self.state.welcome.open && self.state.welcome.listening.is_some() {
            self.stop_listening();
        }
    }

    fn stop_listening(&mut self) {
        if matches!(
            self.state.welcome.listening.take(),
            Some((_, welcome::Listening::Playing(_)))
        ) {
            self.send_command(foniq_engine::commands::EngineCommand::StopAudition);
        }
    }

    /// Renders the start of `of`'s Arrange in the background, then plays it.
    fn listen(&mut self, of: TemplateRef) -> Task<Message> {
        self.stop_listening();
        self.stop_browser_audition();
        self.state.welcome.listening = Some((of.clone(), welcome::Listening::Rendering));
        let sample_rate = self.state.transport.sample_rate;
        let built_in = match &of {
            TemplateRef::BuiltIn(template) => Some(template.project(sample_rate)),
            TemplateRef::File(_) => None,
        };
        let path = match &of {
            TemplateRef::File(path) => Some(path.clone()),
            TemplateRef::BuiltIn(_) => None,
        };
        Task::perform(
            async move {
                let project = match (built_in, &path) {
                    (Some(project), _) => project,
                    (None, Some(path)) => {
                        if foniq_project::dawproject::is_dawproject(path) {
                            let path = path.clone();
                            tokio::task::spawn_blocking(move || {
                                foniq_project::dawproject::preview(&path, sample_rate)
                            })
                            .await
                            .map_err(|error| error.to_string())?
                            .map_err(|error| error.to_string())?
                            .project
                        } else {
                            read_project_async(path.clone(), sample_rate)
                                .await
                                .map_err(|error| error.to_string())?
                                .0
                        }
                    }
                    (None, None) => return Err("Nothing to play".to_string()),
                };
                tokio::task::spawn_blocking(move || {
                    super::project_preview::render_preview(&project, path.as_deref())
                })
                .await
                .map_err(|error| error.to_string())?
            },
            move |heard| Message::Welcome(WelcomeMsg::Listened(of.clone(), heard)),
        )
    }

    fn route_welcome_message(&mut self, message: WelcomeMsg) -> Task<Message> {
        match message {
            WelcomeMsg::Open => self.open_welcome(),
            WelcomeMsg::Close => self.state.welcome.close(),
            WelcomeMsg::Ignore => {}
            WelcomeMsg::SetShowAtStartup(show) => {
                self.state.welcome.show_at_startup = show;
                self.persist_ui_settings();
            }
            WelcomeMsg::New(template) => {
                self.state.welcome.close();
                // Keys held on the project being left are let go, as for New.
                let release = self.update(Message::Perform(
                    crate::domains::perform::PerformMsg::WindowUnfocused,
                ));
                let replace = self.request_replacement(ProjectReplacement::Template(template));
                return Task::batch([release, replace]);
            }
            WelcomeMsg::NewFromFile(path) | WelcomeMsg::OpenRecent(path) => {
                self.state.welcome.close();
                return self.route_project_open_path_selected(Some(path));
            }
            WelcomeMsg::Browse => {
                self.state.welcome.close();
                return self.route_open_project();
            }
            WelcomeMsg::AskDelete(path) => self.state.welcome.deleting = Some(path),
            WelcomeMsg::Delete(path) => self.delete_template(path),
            WelcomeMsg::NameTemplate => return self.name_template(None),
            WelcomeMsg::StartRename(path) => return self.name_template(Some(path)),
            WelcomeMsg::EditName(text) => {
                if let Some(naming) = &mut self.state.welcome.naming {
                    *naming = Naming::new(naming.renaming.take(), text);
                }
            }
            WelcomeMsg::CommitName => return self.commit_name(),
            WelcomeMsg::CancelName => self.state.welcome.naming = None,
            WelcomeMsg::SetDefault(template) => {
                self.state.welcome.default_print = match &template {
                    Some(TemplateRef::File(path)) => welcome::TemplatePrint::of(path),
                    _ => None,
                };
                self.state.welcome.default_template = template;
                self.persist_ui_settings();
            }
            WelcomeMsg::Preview(of) => return self.preview(of),
            WelcomeMsg::Previewed(of, summary) => {
                // The pointer may have moved on while it was read.
                if let Some((shown, held)) = &mut self.state.welcome.preview {
                    if *shown == of {
                        *held = Some(summary);
                    }
                }
            }
            WelcomeMsg::Listen(of) => return self.listen(of),
            WelcomeMsg::StopListening => self.stop_listening(),
            WelcomeMsg::Listened(of, heard) => {
                // Stopped, or another asked for, while it was rendered.
                if !matches!(
                    &self.state.welcome.listening,
                    Some((asked, welcome::Listening::Rendering)) if *asked == of
                ) || !self.state.welcome.open
                {
                    return Task::none();
                }
                let state = match heard {
                    Ok(preview) => {
                        self.state.browser.audition_pattern.retire();
                        // The interface keeps a clone: the audio thread must
                        // never free the last one.
                        self.state
                            .browser
                            .audition_audio
                            .hand(std::sync::Arc::clone(&preview.audio));
                        self.send_command(foniq_engine::commands::EngineCommand::StartAudition {
                            audio: preview.audio,
                            start: foniq_engine::commands::AuditionStart::Immediate,
                            looped: false,
                        });
                        welcome::Listening::Playing(preview.left_out)
                    }
                    Err(error) => welcome::Listening::Failed(error),
                };
                self.state.welcome.listening = Some((of, state));
            }
        }
        Task::none()
    }

    /// Deletes a template's file, once its bin was pressed twice.
    fn delete_template(&mut self, path: PathBuf) {
        let asked = self.state.welcome.deleting.take() == Some(path.clone());
        if !asked || !welcome::is_template(&path) {
            return;
        }
        match std::fs::remove_file(&path) {
            Ok(()) => self.follow_default(&path, None),
            Err(error) => {
                self.state.status_text = format!("Could not delete the template: {error}");
            }
        }
        self.state.welcome.templates = welcome::list_templates(&welcome::templates_dir());
    }

    /// Keeps the default template on a file that moved to `to`, or went.
    fn follow_default(&mut self, from: &std::path::Path, to: Option<PathBuf>) {
        let default = &mut self.state.welcome.default_template;
        if matches!(default, Some(TemplateRef::File(path)) if path == from) {
            if to.is_none() {
                self.state.welcome.default_print = None;
            }
            *default = to.map(TemplateRef::File);
            self.persist_ui_settings();
        }
    }

    /// Opens the field for a name: another for `renaming`, or the one to save
    /// the open project under.
    fn name_template(&mut self, renaming: Option<PathBuf>) -> Task<Message> {
        self.state.project.file_menu_open = false;
        self.state.welcome.deleting = None;
        let text = renaming
            .as_deref()
            .or(self.state.project.current_path.as_deref())
            .and_then(std::path::Path::file_stem)
            .map_or_else(
                || "My Template".into(),
                |name| name.to_string_lossy().into_owned(),
            );
        self.state.welcome.naming = Some(Naming::new(renaming, text));
        let id = iced::widget::text_input::Id::new(TEMPLATE_NAME_INPUT_ID);
        Task::batch([
            iced::widget::text_input::focus(id.clone()),
            iced::widget::text_input::select_all(id),
        ])
    }

    /// Saves or renames under the name typed, saying why it cannot.
    fn commit_name(&mut self) -> Task<Message> {
        let Some(mut naming) = self.state.welcome.naming.take() else {
            return Task::none();
        };
        let destination = match welcome::template_file(&naming.text) {
            Ok(destination) => destination,
            Err(problem) => {
                naming.problem = Some(problem.into());
                self.state.welcome.naming = Some(naming);
                return Task::none();
            }
        };
        match naming.renaming.clone() {
            Some(from) => {
                // A change of capitals alone names the same file on some
                // systems, and another template on the rest.
                let lower = |path: &std::path::Path| {
                    path.file_name()
                        .map(|name| name.to_string_lossy().to_lowercase())
                };
                let wanted = lower(&destination);
                let taken = welcome::list_templates(&welcome::templates_dir())
                    .iter()
                    .any(|other| other.path != from && lower(&other.path) == wanted);
                if taken || (destination.exists() && lower(&from) != wanted) {
                    naming.problem = Some("Another template has that name".into());
                    self.state.welcome.naming = Some(naming);
                } else if !welcome::is_template(&from) {
                } else if let Err(error) = std::fs::rename(&from, &destination) {
                    self.state.status_text = format!("Could not rename the template: {error}");
                } else {
                    self.follow_default(&from, Some(destination));
                }
                self.state.welcome.templates = welcome::list_templates(&welcome::templates_dir());
                Task::none()
            }
            None if destination.exists() && !naming.replace => {
                naming.replace = true;
                naming.problem = Some("A template has that name: press Replace".into());
                self.state.welcome.naming = Some(naming);
                Task::none()
            }
            None => self.save_template(destination),
        }
    }

    /// Writes the open project to `destination` as a template. The project
    /// itself is not touched.
    fn save_template(&mut self, destination: PathBuf) -> Task<Message> {
        if let Err(error) = std::fs::create_dir_all(welcome::templates_dir()) {
            self.state.status_text = format!("Could not make the templates folder: {error}");
            return Task::none();
        }
        let mut project = self.project_for_save();
        project.demonstration = true;
        let source = self.state.project.current_path.clone();
        self.state.status_text = "Saving template...".into();
        Task::perform(save_project_async(destination, source, project), |result| {
            Message::TemplateSaved(result.map(|saved| saved.path))
        })
    }

    /// Reads what `of` holds, unless it is already shown.
    fn preview(&mut self, of: TemplateRef) -> Task<Message> {
        if matches!(&self.state.welcome.preview, Some((shown, _)) if *shown == of) {
            return Task::none();
        }
        match &of {
            TemplateRef::BuiltIn(template) => {
                let project = template.project(self.state.transport.sample_rate);
                let summary = ProjectSummary::of(&project);
                self.state.welcome.preview = Some((of, Some(Ok(summary))));
                Task::none()
            }
            TemplateRef::File(path) => {
                let path = path.clone();
                let sample_rate = self.state.transport.sample_rate;
                self.state.welcome.preview = Some((of.clone(), None));
                Task::perform(
                    async move {
                        // Its structure only: importing would write its audio out.
                        if foniq_project::dawproject::is_dawproject(&path) {
                            return tokio::task::spawn_blocking(move || {
                                foniq_project::dawproject::preview(&path, sample_rate)
                            })
                            .await
                            .map_err(|error| error.to_string())?
                            .map(|imported| ProjectSummary::of(&imported.project))
                            .map_err(|error| error.to_string());
                        }
                        read_project_async(path, sample_rate)
                            .await
                            .map(|(project, _)| ProjectSummary::of(&project))
                            .map_err(|error| error.to_string())
                    },
                    move |summary| Message::Welcome(WelcomeMsg::Previewed(of.clone(), summary)),
                )
            }
        }
    }

    /// Drops a project still loading: what is asked for now takes its place.
    pub(super) fn drop_pending_load(&mut self) {
        if let Some(handle) = self.load_abort.take() {
            handle.abort();
        }
    }

    /// Starts an untitled project from `template`.
    pub(super) fn start_from_template(&mut self, template: ProjectTemplate) {
        let project = template.project(self.state.transport.sample_rate);
        if template == ProjectTemplate::Empty {
            self.reset_to_new_project();
            self.state.perform.layout = project.perform_layout;
        } else {
            self.rebuild_from_loaded_project(crate::message::ProjectLoadResult {
                // Never written to: the project opens untitled.
                path: PathBuf::from(template.name()),
                project,
                clips: Vec::new(),
                unresolved_clips: Vec::new(),
                sampler_samples: Vec::new(),
                drum_rack_pad_samples: Vec::new(),
                warnings: Vec::new(),
            });
        }
        self.state.perform.mode = crate::domains::perform::PerformMode::Sections;
        self.state.view.workspace = template.workspace();
        self.state.status_text = format!("New project: {}", template.name());
    }

    pub(super) fn route_template_saved(&mut self, result: Result<PathBuf, String>) {
        // The screen, if open, shows it at once.
        self.state.welcome.templates = welcome::list_templates(&welcome::templates_dir());
        self.state.welcome.preview = None;
        if let Ok(path) = &result {
            // A template saved over the default holds something new.
            if self.state.welcome.default_template.as_ref()
                == Some(&TemplateRef::File(path.clone()))
            {
                self.state.welcome.default_print = welcome::TemplatePrint::of(path);
                self.persist_ui_settings();
            }
        }
        self.state.status_text = match result {
            Ok(path) => format!(
                "Saved the template {}",
                path.file_stem().unwrap_or_default().to_string_lossy()
            ),
            Err(error) => format!("Template not saved: {error}"),
        };
    }
}

#[cfg(test)]
#[path = "welcome_tests.rs"]
mod tests;
