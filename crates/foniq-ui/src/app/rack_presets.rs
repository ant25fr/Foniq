//! Saving an Effect Rack as a preset, and bringing one onto a track.

use std::path::{Path, PathBuf};

use foniq_core::id::{EffectId, TrackId};
use iced::widget::row;
use iced::{Color, Element, Task};

use crate::domains::devices::DevicesMsg;
use crate::domains::rack_presets::{self, RackPreset, EXTENSION};
use crate::message::Message;

use super::App;

impl App {
    /// Asks where to keep the rack, in the racks folder by default.
    pub(super) fn save_rack_preset(
        &mut self,
        track_id: TrackId,
        effect_id: EffectId,
    ) -> Task<Message> {
        let Some(effect) = self
            .state
            .find_track(track_id)
            .and_then(|track| track.effects.iter().find(|effect| effect.id == effect_id))
        else {
            return Task::none();
        };
        let Some(rack) = effect.rack.clone() else {
            return Task::none();
        };
        let preset = RackPreset {
            name: "Rack".into(),
            rack,
            params: effect.params.clone(),
        };
        let folder = rack_presets::racks_dir();
        Task::perform(
            async move {
                let _ = std::fs::create_dir_all(&folder);
                let Some(file) = rfd::AsyncFileDialog::new()
                    .set_title("Save Rack Preset")
                    .set_directory(&folder)
                    .set_file_name(format!("Rack.{EXTENSION}"))
                    .add_filter("FONIQ Rack", &[EXTENSION])
                    .save_file()
                    .await
                else {
                    return Err(String::new());
                };
                let path = foniq_core::saved_file::with_file_extension(
                    file.path().to_path_buf(),
                    EXTENSION,
                    &[],
                );
                rack_presets::write(&path, &preset).map(|()| path)
            },
            move |result| Message::RackPresetSaved(effect_id, result),
        )
    }

    pub(super) fn rack_preset_saved(
        &mut self,
        effect_id: EffectId,
        result: Result<PathBuf, String>,
    ) {
        self.state.rack_presets = rack_presets::list(&rack_presets::racks_dir());
        match result {
            Ok(path) => {
                let name = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                self.state.status_text = format!("Saved the rack {name}");
                self.state.rack_preset_names.insert(effect_id, name);
            }
            // Backing out of the dialog says nothing.
            Err(error) if error.is_empty() => {}
            Err(error) => self.state.status_text = format!("Rack not saved: {error}"),
        }
    }

    /// Adds the rack in `path` to the end of `track_id`'s chain, as one step
    /// of Undo.
    pub(super) fn insert_rack_preset(&mut self, track_id: TrackId, path: &Path) -> Task<Message> {
        match rack_presets::read(path) {
            Ok(preset) => {
                let name = preset.name.clone();
                let last = |app: &App| {
                    let track = app.state.find_track(track_id)?;
                    track.effects.last().map(|effect| effect.id)
                };
                let before = last(self);
                let task = self.update(Message::Devices(DevicesMsg::AddRackPreset(
                    track_id,
                    Box::new(preset),
                )));
                // The new rack's header shows where it came from.
                if let Some(added) = self
                    .state
                    .find_track(track_id)
                    .and_then(|track| track.effects.last())
                    .filter(|effect| effect.rack.is_some() && Some(effect.id) != before)
                {
                    self.state.rack_preset_names.insert(added.id, name);
                }
                task
            }
            Err(error) => {
                self.state.status_text = format!("Could not open the rack: {error}");
                Task::none()
            }
        }
    }

    /// Asks for a rack preset file to load into the rack `effect_id`.
    pub(super) fn open_rack_preset(
        &mut self,
        track_id: TrackId,
        effect_id: EffectId,
    ) -> Task<Message> {
        let folder = rack_presets::racks_dir();
        Task::perform(
            async move {
                rfd::AsyncFileDialog::new()
                    .set_title("Load a Rack Preset")
                    .set_directory(&folder)
                    .add_filter("FONIQ Rack", &[EXTENSION])
                    .pick_file()
                    .await
                    .map(|file| file.path().to_path_buf())
            },
            move |path| match path {
                Some(path) => Message::LoadRackPreset {
                    track_id,
                    effect_id,
                    path,
                },
                None => Message::Tick,
            },
        )
    }

    /// Puts the rack saved in `path` in place of `effect_id`'s contents, as
    /// one step of Undo.
    pub(super) fn load_rack_preset(
        &mut self,
        track_id: TrackId,
        effect_id: EffectId,
        path: &Path,
    ) -> Task<Message> {
        match rack_presets::read(path) {
            Ok(preset) => {
                let (name, rack) = (preset.name.clone(), preset.rack.clone());
                let task = self.update(Message::Devices(DevicesMsg::ReplaceRack(
                    track_id,
                    effect_id,
                    Box::new(preset),
                )));
                let loaded = self.state.find_track(track_id).is_some_and(|track| {
                    track
                        .effects
                        .iter()
                        .any(|effect| effect.id == effect_id && effect.rack.as_ref() == Some(&rack))
                });
                if loaded {
                    self.state.rack_preset_names.insert(effect_id, name);
                }
                task
            }
            Err(error) => {
                self.state.status_text = format!("Could not open the rack: {error}");
                Task::none()
            }
        }
    }

    /// The rack card's header, as every device has it: the saved racks in a
    /// list, the previous and next one, a file to open and one to save.
    pub(super) fn view_rack_preset_bar(
        &self,
        track_id: TrackId,
        effect_id: EffectId,
        accent: Color,
        selector_width: f32,
    ) -> Element<'_, Message> {
        let names: Vec<String> = self
            .state
            .rack_presets
            .iter()
            .map(|(name, _)| name.clone())
            .collect();
        let current = self.state.rack_preset_names.get(&effect_id).cloned();
        let at = current
            .as_ref()
            .and_then(|name| names.iter().position(|other| other == name));
        let load = |index: usize| {
            self.state
                .rack_presets
                .get(index)
                .map(|(_, path)| Message::LoadRackPreset {
                    track_id,
                    effect_id,
                    path: path.clone(),
                })
        };
        let previous = match at {
            Some(index) if index > 0 => load(index - 1),
            Some(_) => None,
            None => names.len().checked_sub(1).and_then(load),
        };
        let next = match at {
            Some(index) => load(index + 1),
            None => load(0),
        };
        let paths: Vec<(String, PathBuf)> = self.state.rack_presets.clone();
        let selector = iced::widget::pick_list(names, current, move |name: String| {
            let path = paths
                .iter()
                .find(|(other, _)| *other == name)
                .map(|(_, path)| path.clone())
                .unwrap_or_default();
            Message::LoadRackPreset {
                track_id,
                effect_id,
                path,
            }
        })
        .placeholder("Custom")
        .width(iced::Length::Fixed(selector_width))
        .padding([4, 8])
        .text_size(11)
        .style(crate::widgets::control_style::list(accent));
        let button = |icon: char, hint: &'static str, message: Option<Message>| {
            crate::widgets::device_chrome::tiny_button(icon, hint, message, None, accent)
        };
        row![
            selector,
            button(crate::icons::CHEVRON_LEFT, "Previous rack", previous),
            button(crate::icons::CHEVRON_RIGHT, "Next rack", next),
            button(
                crate::icons::FOLDER_OPEN,
                "Load a rack file",
                Some(Message::OpenRackPreset {
                    track_id,
                    effect_id
                })
            ),
            button(
                crate::icons::SAVE,
                "Save this rack, listed in Browser > FX",
                Some(Message::SaveRackPreset {
                    track_id,
                    effect_id
                })
            ),
        ]
        .spacing(2)
        .align_y(iced::Alignment::Center)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::app;
    use foniq_core::effect::EffectType;

    #[test]
    fn a_saved_rack_comes_back_on_another_track_with_its_devices() {
        let mut app = app();
        for _ in 0..2 {
            let _ = app.update(Message::Arrangement(
                crate::domains::arrangement::ArrangementMsg::AddTrack,
            ));
        }
        let (first, second) = (
            app.state.project_tracks.tracks[0].id,
            app.state.project_tracks.tracks[1].id,
        );
        let _ = app.update(Message::add_effect(first, EffectType::Rack));
        let rack_id = app
            .state
            .find_track(first)
            .unwrap()
            .effects
            .last()
            .unwrap()
            .id;
        let _ = app.update(Message::Rack(crate::domains::rack::RackMsg {
            track_id: first,
            effect_id: rack_id,
            edit: crate::domains::rack::RackEdit::AddDevice {
                chain: 0,
                effect_type: EffectType::Drive,
            },
        }));
        let effect = app
            .state
            .find_track(first)
            .unwrap()
            .effects
            .last()
            .unwrap()
            .clone();
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("Grit.foniqrack");
        rack_presets::write(
            &path,
            &RackPreset {
                name: "Grit".into(),
                rack: effect.rack.clone().unwrap(),
                params: effect.params.clone(),
            },
        )
        .unwrap();

        let _ = app.update(Message::InsertRackPreset {
            track_id: second,
            path,
        });

        let added = app
            .state
            .find_track(second)
            .unwrap()
            .effects
            .last()
            .unwrap()
            .clone();
        assert_eq!(added.effect_type, EffectType::Rack);
        assert_eq!(added.rack, effect.rack);
        assert_eq!(added.params, effect.params);
        assert!(app.state.project.dirty);

        let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
        assert!(app
            .state
            .find_track(second)
            .unwrap()
            .effects
            .iter()
            .all(|effect| effect.effect_type != EffectType::Rack));
    }

    #[test]
    fn a_saved_rack_loads_into_a_rack_and_undo_brings_the_old_one_back() {
        let mut app = app();
        let _ = app.update(Message::Arrangement(
            crate::domains::arrangement::ArrangementMsg::AddTrack,
        ));
        let track = app.state.project_tracks.tracks[0].id;
        let _ = app.update(Message::add_effect(track, EffectType::Rack));
        let rack = app
            .state
            .find_track(track)
            .unwrap()
            .effects
            .last()
            .unwrap()
            .clone();
        let mut saved = rack.rack.clone().unwrap();
        saved.chains[0].devices.push(foniq_core::rack::RackDevice {
            effect_type: EffectType::Reverb,
            params: Vec::new(),
            bypass: false,
        });
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("Space.foniqrack");
        rack_presets::write(
            &path,
            &RackPreset {
                name: "Space".into(),
                rack: saved.clone(),
                params: rack.params.clone(),
            },
        )
        .unwrap();

        let _ = app.update(Message::LoadRackPreset {
            track_id: track,
            effect_id: rack.id,
            path,
        });

        let loaded = app
            .state
            .find_track(track)
            .unwrap()
            .effects
            .last()
            .unwrap()
            .clone();
        assert_eq!(loaded.id, rack.id, "the same rack, with other contents");
        assert_eq!(loaded.rack.as_ref().unwrap().chains[0].devices.len(), 1);
        assert_eq!(
            app.state
                .rack_preset_names
                .get(&rack.id)
                .map(String::as_str),
            Some("Space")
        );

        let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
        let back = app
            .state
            .find_track(track)
            .unwrap()
            .effects
            .last()
            .unwrap()
            .clone();
        assert_eq!(back.rack, rack.rack);
    }
}
