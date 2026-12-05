//! Settings > Stems: the ONNX model Separate Stems may use.

use iced::widget::row;
use iced::{Element, Task};

use crate::domains::stem_model::{self, StemModelMsg};
use crate::message::Message;

use super::views_settings_rows::{action, group, hint, setting_row, status};
use super::App;

impl App {
    /// Reads the chosen model, if any, away from the interface.
    pub(super) fn read_stem_model(&mut self) -> Task<Message> {
        let Some(path) = self.state.stem_model.path.clone() else {
            return Task::none();
        };
        self.state.stem_model.reading = true;
        Task::perform(stem_model::read(path), |(path, read)| {
            Message::StemModel(StemModelMsg::Read(path, read))
        })
    }

    pub(super) fn route_stem_model(&mut self, message: StemModelMsg) -> Task<Message> {
        match message {
            StemModelMsg::Choose => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Choose a Stem Separation Model")
                            .add_filter("ONNX model", &["onnx"])
                            .pick_file()
                            .await
                            .map(|file| file.path().to_path_buf())
                    },
                    |path| Message::StemModel(StemModelMsg::Chosen(path)),
                );
            }
            StemModelMsg::Chosen(Some(path)) => {
                let model = &mut self.state.stem_model;
                model.path = Some(path);
                model.read = None;
                self.persist_ui_settings();
                return self.read_stem_model();
            }
            StemModelMsg::Chosen(None) => {}
            StemModelMsg::Read(path, read) => {
                let model = &mut self.state.stem_model;
                // A model chosen since is read on its own.
                if model.path.as_deref() == Some(path.as_path()) {
                    model.reading = false;
                    model.read = Some(*read);
                }
            }
            StemModelMsg::Clear => {
                self.state.stem_model = Default::default();
                self.persist_ui_settings();
            }
        }
        Task::none()
    }

    pub(super) fn view_settings_stems_tab(&self) -> Element<'_, Message> {
        let model = &self.state.stem_model;
        let problem =
            matches!(model.read, Some(Err(_))) || (model.read.is_some() && !model.usable());
        let mut actions = row![action(
            "Choose…",
            Some(Message::StemModel(StemModelMsg::Choose)),
            false
        )]
        .spacing(6);
        if model.path.is_some() {
            actions = actions.push(action(
                "Clear",
                Some(Message::StemModel(StemModelMsg::Clear)),
                false,
            ));
        }
        group([
            setting_row(
                "Separation model",
                Some(
                    hint(
                        "Separate Stems splits a clip with FONIQ's own method, without AI. \
                         An ONNX model (a Demucs-style export, a waveform in and one per \
                         stem out) can be chosen here; check its licence before using it.",
                    )
                    .into(),
                ),
                actions,
            ),
            setting_row(
                model
                    .name()
                    .unwrap_or_else(|| "Built-in separation".to_string()),
                Some(status(model.summary(), problem)),
                iced::widget::Space::with_width(0),
            ),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::app;

    #[tokio::test]
    async fn a_chosen_file_that_is_not_a_model_is_kept_and_reported() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("not-a-model.onnx");
        std::fs::write(&path, b"RIFF....WAVE").unwrap();
        let mut app = app();

        crate::app::test_support::run_until_idle(
            &mut app,
            Message::StemModel(StemModelMsg::Chosen(Some(path.clone()))),
        )
        .await;

        let model = &app.state.stem_model;
        assert_eq!(model.path.as_deref(), Some(path.as_path()));
        assert!(!model.reading);
        assert!(matches!(model.read, Some(Err(_))));
        assert!(!model.usable());
        assert_eq!(app.ui_settings().stem_model, Some(path));

        let _ = app.update(Message::StemModel(StemModelMsg::Clear));
        assert!(app.state.stem_model.path.is_none());
        assert!(app.state.stem_model.summary().contains("built-in"));
        assert_eq!(app.ui_settings().stem_model, None);
    }
}
