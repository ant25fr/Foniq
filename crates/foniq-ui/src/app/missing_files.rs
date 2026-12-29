//! The Missing files dialog: finding a project's audio files again and
//! relinking its clips and devices to them.

use std::path::PathBuf;

use iced::widget::{button, column, container, horizontal_space, row, scrollable, text, Column};
use iced::{Element, Length, Task, Theme};

use crate::domains::missing_files::{self, MissingFilesMsg};
use crate::message::{MenuOverlay, Message};
use crate::theme as th;

use super::{hydrate_project_async, App};

impl App {
    /// After a project opens: lists its missing files and, when there are
    /// any, opens the dialog and searches the usual places for them.
    pub(super) fn find_missing_files(&mut self) -> Task<Message> {
        let entries = self.missing_entries();
        let state = &mut self.state.missing_files;
        state.entries = entries;
        state.open = !state.entries.is_empty();
        if !state.open {
            return Task::none();
        }
        // The project's own folder first, then the Browser's folders.
        let folders: Vec<PathBuf> =
            missing_files::project_folder(self.state.project.current_path.as_deref())
                .into_iter()
                .chain(self.state.browser.roots.iter().cloned())
                .collect();
        self.search_missing(folders)
    }

    /// The files the project's clips and devices name and cannot find.
    fn missing_entries(&self) -> Vec<missing_files::MissingEntry> {
        let mut entries = missing_files::missing_of(
            &self.state.project.unresolved_clips,
            self.state.transport.sample_rate,
        );
        missing_files::add_missing_devices(&mut entries, &mut self.project_for_save());
        entries
    }

    fn search_missing(&mut self, folders: Vec<PathBuf>) -> Task<Message> {
        let wanted = self.state.missing_files.unfound();
        if wanted.is_empty() || folders.is_empty() {
            return Task::none();
        }
        let control = self.state.missing_files.begin_search();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let names: Vec<String> = wanted.iter().map(|want| want.name.clone()).collect();
                    let found = missing_files::search(&folders, &names, &control);
                    missing_files::choose(&wanted, &found, foniq_audio_io::file_io::probe_seconds)
                })
                .await
                .unwrap_or_default()
            },
            |found| Message::MissingFiles(MissingFilesMsg::Searched(found)),
        )
    }

    pub(super) fn route_missing_files(&mut self, message: MissingFilesMsg) -> Task<Message> {
        match message {
            MissingFilesMsg::Open => {
                self.state.missing_files.open = !self.state.missing_files.entries.is_empty();
            }
            MissingFilesMsg::Close => self.state.missing_files.open = false,
            MissingFilesMsg::SearchFolder => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Search a Folder for the Missing Files")
                            .pick_folder()
                            .await
                            .map(|folder| folder.path().to_path_buf())
                    },
                    |folder| Message::MissingFiles(MissingFilesMsg::FolderChosen(folder)),
                );
            }
            MissingFilesMsg::FolderChosen(Some(folder)) => {
                return self.search_missing(vec![folder])
            }
            MissingFilesMsg::FolderChosen(None) => {}
            MissingFilesMsg::Locate(index) => {
                let name = self
                    .state
                    .missing_files
                    .entries
                    .get(index)
                    .map(|entry| entry.name.clone())
                    .unwrap_or_default();
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title(format!("Where is {name}?"))
                            .pick_file()
                            .await
                            .map(|file| file.path().to_path_buf())
                    },
                    move |path| Message::MissingFiles(MissingFilesMsg::Located(index, path)),
                );
            }
            MissingFilesMsg::Located(index, Some(path)) => {
                if let Some(entry) = self.state.missing_files.entries.get_mut(index) {
                    entry.found = Some(path.clone());
                }
                // The others are often beside it.
                if let Some(folder) = path.parent() {
                    return self.search_missing(vec![folder.to_path_buf()]);
                }
            }
            MissingFilesMsg::Located(_, None) => {}
            MissingFilesMsg::Searched(found) => self.state.missing_files.take_found(&found),
            MissingFilesMsg::StopSearch => self.state.missing_files.control.stop(),
            MissingFilesMsg::Apply => return self.relink_missing_files(),
            MissingFilesMsg::Applied(result) => return self.missing_files_relinked(*result),
        }
        Task::none()
    }

    /// Points the clips and devices at the files found and opens the project again with
    /// them, in the background.
    fn relink_missing_files(&mut self) -> Task<Message> {
        let moved = missing_files::relinked(
            &mut self.state.project.unresolved_clips,
            &self.state.missing_files.entries,
        );
        let devices = missing_files::relink_devices(
            &mut self.project_for_save(),
            &self.state.missing_files.entries,
        );
        if moved + devices == 0 {
            return Task::none();
        }
        self.state.status_text = format!("Relinking {} files...", self.found_missing_count());
        self.reload_relinked()
    }

    fn found_missing_count(&self) -> usize {
        self.state.missing_files.found_count()
    }

    fn reload_relinked(&mut self) -> Task<Message> {
        self.state.missing_files.relinking = Some(self.save_runtime.project_revision());
        let mut project = self.project_for_save();
        // Devices keep their paths in the document itself.
        missing_files::relink_devices(&mut project, &self.state.missing_files.entries);
        let current = self.state.project.current_path.clone();
        let path = current.clone().unwrap_or_else(|| PathBuf::from("Untitled"));
        // A container keeps the project's own media beside the clips relinked.
        let container = current.filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("foniq"))
        });
        let sample_rate = self.state.transport.sample_rate;
        Task::perform(
            async move { Ok(hydrate_project_async(path, project, container, sample_rate).await) },
            |result| Message::MissingFiles(MissingFilesMsg::Applied(Box::new(result))),
        )
    }

    fn missing_files_relinked(
        &mut self,
        result: Result<crate::message::ProjectLoadResult, String>,
    ) -> Task<Message> {
        if let Some(asked) = self.state.missing_files.relinking.take() {
            let now = self.save_runtime.project_revision();
            // Another project has taken this one's place: leave it alone.
            if now.0 != asked.0 {
                return Task::none();
            }
            // Edited meanwhile: load again, with the edits.
            if now.1 != asked.1 {
                return self.reload_relinked();
            }
        }
        let loaded = match result {
            Ok(loaded) => loaded,
            Err(error) => {
                self.state.status_text = format!("Relinking failed: {error}");
                return Task::none();
            }
        };
        let current = self.state.project.current_path.clone();
        let workspace = self.state.view.workspace;
        self.rebuild_from_loaded_project(loaded);
        // The same project, now with its clips: unsaved until Save.
        self.state.project.current_path = current;
        self.state.view.workspace = workspace;
        self.state.project.dirty = true;
        let left = self.missing_entries();
        // Others may have gone missing meanwhile.
        let relinked = self
            .state
            .missing_files
            .entries
            .iter()
            .filter(|entry| !left.iter().any(|gone| gone.original == entry.original))
            .count();
        self.state.status_text = if left.is_empty() {
            format!("Relinked {relinked} files")
        } else {
            format!("Relinked {relinked} files, {} still missing", left.len())
        };
        self.state.missing_files.open = !left.is_empty();
        self.state.missing_files.entries = left;
        Task::none()
    }

    pub(super) fn view_missing_files(&self) -> Element<'_, Message> {
        let state = &self.state.missing_files;
        let action = |label: &'static str, message: Option<MissingFilesMsg>, lit: bool| {
            button(text(label).size(11))
                .on_press_maybe(message.map(Message::MissingFiles))
                .padding([5, 10])
                .style(crate::widgets::control_style::style(lit.then(th::accent)))
        };
        let header = row![
            text(format!("Missing files ({})", state.entries.len()))
                .size(15)
                .color(th::text()),
            horizontal_space(),
            text(if state.searching > 0 {
                format!("Searching... {} files looked at", state.control.looked())
            } else {
                format!("{} found", state.found_count())
            })
            .size(11)
            .color(th::text_dim()),
        ]
        .push_maybe((state.searching > 0).then(|| {
            action(
                "Stop",
                (!state.control.stopped()).then_some(MissingFilesMsg::StopSearch),
                false,
            )
        }))
        .spacing(10)
        .align_y(iced::Alignment::Center);
        let mut rows = Column::new().spacing(4);
        for (index, entry) in state.entries.iter().enumerate() {
            let place = match &entry.found {
                Some(found) => text(format!("Found: {}", found.display()))
                    .size(10)
                    .color(th::accent()),
                None => text(format!(
                    "Not found · was in {}",
                    entry
                        .original
                        .parent()
                        .map(|folder| folder.display().to_string())
                        .unwrap_or_default()
                ))
                .size(10)
                .color(th::text_muted()),
            };
            rows = rows.push(
                container(
                    row![
                        column![
                            text(entry.name.clone())
                                .shaping(crate::typography::USER_TEXT_SHAPING)
                                .size(12)
                                .color(th::text()),
                            place.shaping(crate::typography::USER_TEXT_SHAPING),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        text(players_label(entry)).size(10).color(th::text_dim()),
                        action("Locate...", Some(MissingFilesMsg::Locate(index)), false),
                    ]
                    .spacing(10)
                    .align_y(iced::Alignment::Center),
                )
                .padding([5, 10])
                .style(|_: &Theme| container::Style {
                    background: Some(th::bg_elevated().into()),
                    border: iced::Border {
                        radius: 4.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            );
        }
        let footer = row![
            action(
                "Search a folder...",
                Some(MissingFilesMsg::SearchFolder),
                false
            ),
            horizontal_space(),
            action("Close", Some(MissingFilesMsg::Close), false),
            action(
                "Apply",
                (state.found_count() > 0).then_some(MissingFilesMsg::Apply),
                true
            ),
        ]
        .spacing(8);
        let dialog = container(
            column![
                header,
                text(
                    "These audio files were not where the project left them; what plays them \
                     stays silent until they are found. Apply relinks it to the files found."
                )
                .size(11)
                .color(th::text_dim()),
                container(scrollable(rows)).max_height(380.0),
                footer,
            ]
            .spacing(12)
            .padding(18)
            .width(Length::Fixed(640.0)),
        )
        .style(super::views_welcome::card);
        super::views_welcome::shaded(
            iced::widget::mouse_area(dialog).on_press(Message::Welcome(
                crate::domains::welcome::WelcomeMsg::Ignore,
            )),
            MenuOverlay::MissingFiles,
        )
    }
}

/// What plays a missing file: "2 clips", "1 device", or both.
fn players_label(entry: &missing_files::MissingEntry) -> String {
    let count = |count: usize, one: &str| match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{count} {one}s")),
    };
    [count(entry.clips, "clip"), count(entry.devices, "device")]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::{app_with_two_break_clips, run_until_idle};
    use crate::domains::missing_files::MissingFilesMsg;
    use foniq_core::track::MediaSourceRef;

    #[tokio::test]
    async fn a_project_with_a_moved_file_finds_it_and_relinks_its_clips() {
        let folder = tempfile::tempdir().unwrap();
        let rate = super::super::test_support::app()
            .state
            .transport
            .sample_rate;
        let audio = foniq_core::audio_buffer::DecodedAudio {
            channels: vec![vec![0.25; 2_000]; 2],
            sample_rate: rate,
        };
        let (app, _) = app_with_two_break_clips(folder.path(), &audio);
        // The clips name a file in a folder that has gone; it lives on, moved.
        let wav = folder.path().join("break.wav");
        foniq_audio_io::file_io::write_wav_file(&wav, &audio).unwrap();
        let gone = folder.path().join("gone").join("break.wav");
        let project_path = folder.path().join("song.foniq");
        let mut project = app.project_for_save();
        for clip in &mut project.arrange.clips {
            clip.source = Some(MediaSourceRef::LocalFile { path: gone.clone() });
            clip.file_path = Some(gone.clone());
        }
        super::super::save_project_async(project_path.clone(), None, project)
            .await
            .unwrap();

        let mut reopened = super::super::test_support::app();
        run_until_idle(
            &mut reopened,
            Message::ProjectOpenPathSelected(Some(project_path.clone())),
        )
        .await;

        let state = &reopened.state.missing_files;
        assert!(state.open);
        assert_eq!(state.entries.len(), 1);
        assert_eq!(state.entries[0].clips, 2);
        assert_eq!(state.entries[0].found.as_deref(), Some(wav.as_path()));

        run_until_idle(&mut reopened, Message::MissingFiles(MissingFilesMsg::Apply)).await;

        assert!(!reopened.state.missing_files.open);
        assert!(reopened.state.project.unresolved_clips.is_empty());
        let track = reopened.state.project_tracks.tracks[0].id;
        assert_eq!(
            reopened.state.arrange_content(track).unwrap().clips.len(),
            2
        );
        assert!(reopened.state.project.dirty);

        // Undo leaves the relinked clips (the relink is not an edit to take
        // back), and Save keeps them: the project opens again whole.
        let _ = reopened.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
        assert_eq!(
            reopened.state.arrange_content(track).unwrap().clips.len(),
            2
        );
        let saved = reopened.project_for_save();
        super::super::save_project_async(project_path.clone(), None, saved)
            .await
            .unwrap();
        let mut again = super::super::test_support::app();
        run_until_idle(
            &mut again,
            Message::ProjectOpenPathSelected(Some(project_path)),
        )
        .await;
        assert!(!again.state.missing_files.open);
        assert!(again.state.project.unresolved_clips.is_empty());
        let track = again.state.project_tracks.tracks[0].id;
        assert_eq!(again.state.arrange_content(track).unwrap().clips.len(), 2);
    }

    #[tokio::test]
    async fn a_moved_instrument_sample_is_found_and_relinked() {
        use foniq_core::track::InstrumentStateInfo;

        let folder = tempfile::tempdir().unwrap();
        let rate = super::super::test_support::app()
            .state
            .transport
            .sample_rate;
        let audio = foniq_core::audio_buffer::DecodedAudio {
            channels: vec![vec![0.25; 2_000]; 2],
            sample_rate: rate,
        };
        let (mut app, track) = app_with_two_break_clips(folder.path(), &audio);
        app.state.arrange_content_mut(track).clips.clear();
        app.state.find_track_mut(track).unwrap().kind = foniq_core::midi::TrackKind::Midi;
        let wav = folder.path().join("kick.wav");
        foniq_audio_io::file_io::write_wav_file(&wav, &audio).unwrap();
        let _ = app.update(Message::Devices(
            crate::domains::devices::DevicesMsg::SetTrackInstrument(
                track,
                foniq_core::midi::InstrumentKind::Sampler,
            ),
        ));
        let mut project = app.project_for_save();
        let gone = folder.path().join("gone").join("kick.wav");
        let Some(InstrumentStateInfo::Sampler { source, .. }) =
            &mut project.tracks[0].native_instrument
        else {
            panic!("a Sampler");
        };
        *source = Some(MediaSourceRef::LocalFile { path: gone });
        let project_path = folder.path().join("song.foniq");
        super::super::save_project_async(project_path.clone(), None, project)
            .await
            .unwrap();

        let mut reopened = super::super::test_support::app();
        run_until_idle(
            &mut reopened,
            Message::ProjectOpenPathSelected(Some(project_path)),
        )
        .await;

        let state = &reopened.state.missing_files;
        assert!(state.open);
        assert_eq!(state.entries.len(), 1);
        assert_eq!(players_label(&state.entries[0]), "1 device");
        assert_eq!(state.entries[0].found.as_deref(), Some(wav.as_path()));

        run_until_idle(&mut reopened, Message::MissingFiles(MissingFilesMsg::Apply)).await;

        assert!(!reopened.state.missing_files.open);
        let sampler = &reopened.state.project_tracks.tracks[0];
        assert!(sampler.sample_audio.is_some());
        assert!(reopened.state.project.dirty);
    }

    #[tokio::test]
    async fn more_files_gone_during_a_relink_are_counted_without_underflow() {
        let folder = tempfile::tempdir().unwrap();
        let audio = foniq_core::audio_buffer::DecodedAudio {
            channels: vec![vec![0.25; 2_000]; 2],
            sample_rate: 48_000,
        };
        let (mut app, _) = app_with_two_break_clips(folder.path(), &audio);
        let mut project = app.project_for_save();
        for (index, clip) in project.arrange.clips.iter_mut().enumerate() {
            let gone = folder.path().join(format!("gone{index}.wav"));
            clip.source = Some(MediaSourceRef::LocalFile { path: gone.clone() });
            clip.file_path = Some(gone);
        }
        let loaded =
            super::super::hydrate_project_async(folder.path().join("s"), project, None, 48_000)
                .await;

        let _ = app.missing_files_relinked(Ok(loaded));

        assert_eq!(app.state.missing_files.entries.len(), 2);
        assert!(
            app.state.status_text.starts_with("Relinked 0 files"),
            "{}",
            app.state.status_text
        );
    }

    #[test]
    fn a_new_project_forgets_the_last_ones_missing_files() {
        let mut app = super::super::test_support::app();
        app.state.missing_files.entries = vec![missing_files::MissingEntry {
            original: PathBuf::from("gone/break.wav"),
            name: "break.wav".into(),
            clips: 2,
            devices: 0,
            needed_seconds: None,
            found: None,
        }];
        app.state.missing_files.open = true;

        let _ = app.update(Message::Welcome(crate::domains::welcome::WelcomeMsg::New(
            crate::domains::welcome::ProjectTemplate::Empty,
        )));

        assert!(app.state.missing_files.entries.is_empty());
        assert!(!app.state.missing_files.open);
    }
}
