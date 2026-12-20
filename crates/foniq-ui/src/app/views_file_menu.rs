//! File menu overlay and its Recent Projects submenu.
//!
//! Split out of views_overlays.rs; inherent methods on [`super::App`]. The
//! submenu is aligned to its parent row by arithmetic over fixed row heights,
//! so every row in the menu column MUST carry
//! `.height(Length::Fixed(FILE_MENU_ITEM_HEIGHT))`.

use iced::widget::{
    button, column, container, horizontal_space, mouse_area, row, text, vertical_space,
};
use iced::{Element, Length, Theme};

use crate::domains::project::ProjectMsg;
use crate::domains::welcome::WelcomeMsg;

use crate::i18n::tr;
use crate::icons;
use crate::message::{MenuOverlay, Message};
use crate::theme as th;
use crate::widgets::device_controls::toggle;
use foniq_core::wav_depth::{Dither, ExportFormat, Mp3Rate, WavBitDepth};

use super::*;

const FILE_MENU_ITEM_HEIGHT: f32 = 32.0;
const FILE_MENU_ITEM_SPACING: f32 = 2.0;
const FILE_MENU_CONTENT_PADDING: f32 = 4.0;
const RECENT_PROJECTS_MENU_ITEM_INDEX: usize = 2;

fn file_menu_item_top(item_index: usize) -> f32 {
    FILE_MENU_CONTENT_PADDING + item_index as f32 * (FILE_MENU_ITEM_HEIGHT + FILE_MENU_ITEM_SPACING)
}

impl App {
    pub(super) fn view_file_menu_overlay(&self) -> Element<'_, Message> {
        let make_menu_btn = |label: String, icon: char, msg: Message| {
            button(
                row![
                    icons::icon(icon).size(12).color(th::text()),
                    text(label).size(12).color(th::text())
                ]
                .spacing(6)
                .align_y(iced::Alignment::Center),
            )
            .on_press(Message::menu_item(MenuOverlay::File, msg))
            .padding([8, 16])
            .height(Length::Fixed(FILE_MENU_ITEM_HEIGHT))
            .width(Length::Fill)
            .style(|_theme: &Theme, status| {
                let bg = match status {
                    button::Status::Hovered | button::Status::Pressed => {
                        Some(th::bg_hover().into())
                    }
                    _ => None,
                };
                button::Style {
                    background: bg,
                    text_color: th::text(),
                    border: iced::Border::default(),
                    ..Default::default()
                }
            })
        };

        // New projects start from the welcome screen's templates.
        let new_btn = make_menu_btn(
            tr("menu-new-project"),
            icons::PLUS,
            Message::Welcome(WelcomeMsg::Open),
        );
        let export_btn = make_menu_btn(
            tr("menu-export-audio"),
            icons::AUDIO_WAVEFORM,
            Message::ExportProject,
        );

        // The file type of both audio exports, picked with the menu open.
        let mut formats = row![
            text(tr("menu-export-format"))
                .size(11)
                .color(th::text_dim()),
            horizontal_space(),
        ]
        .spacing(2)
        .align_y(iced::Alignment::Center);
        for format in ExportFormat::ALL {
            formats = formats.push(toggle(
                text(format.label()).size(10).into(),
                format == self.state.export_format,
                Message::SetExportFormat(format),
                th::accent(),
            ));
        }
        let format_row = container(formats)
            .padding([0, 16])
            .height(Length::Fixed(FILE_MENU_ITEM_HEIGHT))
            .align_y(iced::Alignment::Center)
            .width(Length::Fill);

        // And the sample format of WAV and FLAC files; MP3 has none.
        let mut depths = row![
            text(tr("menu-export-bits")).size(11).color(th::text_dim()),
            horizontal_space(),
        ]
        .spacing(2)
        .align_y(iced::Alignment::Center);
        // FLAC holds no float samples: it offers the integer ones, and the
        // float choice, kept for WAV, shows there as the 24 bits it writes.
        let flac = self.state.export_format == ExportFormat::Flac;
        let shown = match self.state.export_bit_depth {
            WavBitDepth::Float32 if flac => WavBitDepth::Int24,
            depth => depth,
        };
        for depth in WavBitDepth::ALL {
            if flac && depth == WavBitDepth::Float32 {
                continue;
            }
            depths = depths.push(toggle(
                text(depth.label()).size(10).into(),
                depth == shown,
                Message::SetExportBitDepth(depth),
                th::accent(),
            ));
        }
        let depth_row = container(depths)
            .padding([0, 16])
            .height(Length::Fixed(FILE_MENU_ITEM_HEIGHT))
            .align_y(iced::Alignment::Center)
            .width(Length::Fill);

        // MP3 has a bit rate in their place.
        let mut rates = row![
            text("kbit/s").size(11).color(th::text_dim()),
            horizontal_space(),
        ]
        .spacing(2)
        .align_y(iced::Alignment::Center);
        for rate in Mp3Rate::ALL {
            rates = rates.push(toggle(
                text(rate.label()).size(10).into(),
                rate == self.state.export_mp3_rate,
                Message::SetExportMp3Rate(rate),
                th::accent(),
            ));
        }
        let rate_row = container(rates)
            .padding([0, 16])
            .height(Length::Fixed(FILE_MENU_ITEM_HEIGHT))
            .align_y(iced::Alignment::Center)
            .width(Length::Fill);

        // The variable rates have their own line: one would not hold both.
        let mut variable = row![
            text("VBR").size(11).color(th::text_dim()),
            horizontal_space(),
        ]
        .spacing(2)
        .align_y(iced::Alignment::Center);
        for rate in Mp3Rate::VARIABLE {
            variable = variable.push(toggle(
                text(rate.label()).size(10).into(),
                rate == self.state.export_mp3_rate,
                Message::SetExportMp3Rate(rate),
                th::accent(),
            ));
        }
        let variable_row = container(variable)
            .padding([0, 16])
            .height(Length::Fixed(FILE_MENU_ITEM_HEIGHT))
            .align_y(iced::Alignment::Center)
            .width(Length::Fill);

        // Integer samples are dithered; float ones need none.
        let mut dithers = row![
            text(tr("menu-export-dither"))
                .size(11)
                .color(th::text_dim()),
            horizontal_space(),
        ]
        .spacing(2)
        .align_y(iced::Alignment::Center);
        for dither in Dither::ALL {
            dithers = dithers.push(toggle(
                text(dither.label()).size(10).into(),
                dither == self.state.export_dither,
                Message::SetExportDither(dither),
                th::accent(),
            ));
        }
        let dither_row = container(dithers)
            .padding([0, 16])
            .height(Length::Fixed(FILE_MENU_ITEM_HEIGHT))
            .align_y(iced::Alignment::Center)
            .width(Length::Fill);
        let integers = match self.state.export_format {
            ExportFormat::Wav => self.state.export_bit_depth != WavBitDepth::Float32,
            ExportFormat::Flac => true,
            ExportFormat::Mp3 => false,
        };

        let export_stems_btn = make_menu_btn(
            tr("menu-export-stems"),
            icons::AUDIO_WAVEFORM,
            Message::ExportStems,
        );
        let export_midi_btn =
            make_menu_btn(tr("menu-export-midi"), icons::MUSIC, Message::ExportMidi);
        let export_scene_midi_btn = make_menu_btn(
            tr("menu-export-scenes-midi"),
            icons::MUSIC,
            Message::ExportSceneMidi,
        );

        let export_daw_btn = make_menu_btn(
            tr("menu-export-dawproject"),
            icons::AUDIO_WAVEFORM,
            Message::ExportDawProject,
        );

        let open_btn = make_menu_btn(tr("menu-open"), icons::MUSIC, Message::OpenProject);
        let backup_btn = make_menu_btn(tr("menu-open-backup"), icons::MUSIC, Message::OpenBackup);
        let recent_btn = button(
            row![
                icons::icon(icons::MUSIC).size(12).color(th::text()),
                text(tr("menu-recent-projects")).size(12).color(th::text()),
                horizontal_space(),
                text("›")
                    .size(16)
                    .color(if self.state.project.recent_projects_open {
                        th::accent()
                    } else {
                        th::text_dim()
                    }),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center),
        )
        .on_press(Message::Project(ProjectMsg::ToggleRecentProjects))
        .padding([8, 16])
        .height(Length::Fixed(FILE_MENU_ITEM_HEIGHT))
        .width(Length::Fill)
        .style(|_theme: &Theme, status| button::Style {
            background: match status {
                button::Status::Hovered | button::Status::Pressed => Some(th::bg_hover().into()),
                _ => None,
            },
            text_color: th::text(),
            border: iced::Border::default(),
            ..Default::default()
        });
        let save_label = if self.state.project.dirty {
            tr("menu-save-dirty")
        } else {
            tr("menu-save")
        };
        let save_btn = make_menu_btn(save_label, icons::COPY, Message::SaveProject);
        let save_as_btn = make_menu_btn(tr("menu-save-as"), icons::COPY, Message::SaveProjectAs);
        let template_btn = make_menu_btn(
            tr("menu-save-as-template"),
            icons::COPY,
            Message::SaveAsTemplate,
        );
        let settings_btn = button(
            row![
                icons::icon(icons::SLIDERS_VERTICAL)
                    .size(12)
                    .color(th::text()),
                text(tr("menu-settings")).size(12).color(th::text())
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center),
        )
        .on_press(Message::menu_item(MenuOverlay::File, Message::OpenSettings))
        .padding([8, 16])
        .height(Length::Fixed(FILE_MENU_ITEM_HEIGHT))
        .width(Length::Fill)
        .style(|_theme: &Theme, status| {
            let bg = match status {
                button::Status::Hovered | button::Status::Pressed => Some(th::bg_hover().into()),
                _ => None,
            };
            button::Style {
                background: bg,
                text_color: th::text(),
                border: iced::Border::default(),
                ..Default::default()
            }
        });

        let about_btn = make_menu_btn(tr("menu-about"), icons::CIRCLE_DOT, Message::OpenAbout);
        // Only while a project has files it could not find.
        let missing_btn = (!self.state.missing_files.entries.is_empty()).then(|| {
            make_menu_btn(
                tr("menu-missing-files"),
                icons::FOLDER_OPEN,
                Message::MissingFiles(crate::domains::missing_files::MissingFilesMsg::Open),
            )
        });

        let menu_content = column![new_btn]
            .spacing(FILE_MENU_ITEM_SPACING)
            .push(open_btn)
            .push(recent_btn)
            .push(backup_btn)
            .push(save_btn)
            .push(save_as_btn)
            .push(template_btn)
            .push(format_row)
            .push(if self.state.export_format == ExportFormat::Mp3 {
                rate_row
            } else {
                depth_row
            })
            .push_maybe((self.state.export_format == ExportFormat::Mp3).then_some(variable_row))
            .push_maybe(integers.then_some(dither_row))
            .push(export_btn)
            .push(export_stems_btn)
            .push(export_midi_btn)
            .push(export_scene_midi_btn)
            .push(export_daw_btn)
            .push(settings_btn)
            .push_maybe(missing_btn)
            .push(about_btn)
            .padding(FILE_MENU_CONTENT_PADDING)
            .width(Length::Fixed(220.0));

        let menu_card = container(menu_content).style(|_theme: &Theme| container::Style {
            background: Some(th::bg_surface().into()),
            border: iced::Border {
                color: th::border(),
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        });

        let recent_card = self.state.project.recent_projects_open.then(|| {
            let mut items = column![text(tr("welcome-recent-projects"))
                .size(9)
                .color(th::text_muted())]
            .spacing(2)
            .padding(4)
            .width(Length::Fixed(320.0));
            if self.state.project.recent_project_paths.is_empty() {
                items = items.push(
                    container(
                        text(tr("welcome-recent-empty"))
                            .size(11)
                            .color(th::text_dim()),
                    )
                    .padding([10, 12]),
                );
            } else {
                for path in &self.state.project.recent_project_paths {
                    let name = path
                        .file_name()
                        .unwrap_or(path.as_os_str())
                        .to_string_lossy()
                        .into_owned();
                    let parent = path
                        .parent()
                        .map(|parent| parent.display().to_string())
                        .unwrap_or_default();
                    let open_path = path.clone();
                    items = items.push(
                        button(
                            column![
                                text(name).size(11).color(th::text()),
                                text(parent).size(9).color(th::text_muted()),
                            ]
                            .spacing(1),
                        )
                        .on_press(Message::menu_item(
                            MenuOverlay::File,
                            Message::ProjectOpenPathSelected(Some(open_path)),
                        ))
                        .padding([6, 10])
                        .width(Length::Fill)
                        .style(|_theme: &Theme, status| button::Style {
                            background: match status {
                                button::Status::Hovered | button::Status::Pressed => {
                                    Some(th::bg_hover().into())
                                }
                                _ => None,
                            },
                            text_color: th::text(),
                            border: iced::Border::default(),
                            ..Default::default()
                        }),
                    );
                }
                items = items.push(
                    button(
                        row![
                            icons::icon(icons::TRASH_2).size(11).color(th::text_dim()),
                            text(tr("menu-clear-recent")).size(11).color(th::text_dim()),
                        ]
                        .spacing(6),
                    )
                    .on_press(Message::menu_item(
                        MenuOverlay::File,
                        Message::Project(ProjectMsg::ClearRecentProjects),
                    ))
                    .padding([8, 10])
                    .width(Length::Fill)
                    .style(|_theme: &Theme, status| button::Style {
                        background: match status {
                            button::Status::Hovered | button::Status::Pressed => {
                                Some(th::bg_hover().into())
                            }
                            _ => None,
                        },
                        text_color: th::text_dim(),
                        border: iced::Border::default(),
                        ..Default::default()
                    }),
                );
            }
            container(items).style(|_theme: &Theme| container::Style {
                background: Some(th::bg_surface().into()),
                border: iced::Border {
                    color: th::border(),
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..Default::default()
            })
        });

        // Position below the header, near the File button.
        let menus = if let Some(recent_card) = recent_card {
            let aligned_recent_card = column![
                vertical_space().height(Length::Fixed(file_menu_item_top(
                    RECENT_PROJECTS_MENU_ITEM_INDEX
                ))),
                recent_card
            ];
            row![menu_card, aligned_recent_card].spacing(4)
        } else {
            row![menu_card]
        };
        let padded = column![
            vertical_space().height(Length::Fixed(super::views_control_bar::MENU_TOP)),
            row![
                horizontal_space().width(Length::Fixed(super::views_control_bar::FILE_MENU_LEFT)),
                menus,
            ]
        ];

        mouse_area(container(padded).width(Length::Fill).height(Length::Fill))
            .on_press(Message::dismiss_menu(MenuOverlay::File))
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::file_menu_item_top;

    #[test]
    fn file_submenu_starts_at_its_parent_row() {
        assert_eq!(file_menu_item_top(0), 4.0);
        assert_eq!(file_menu_item_top(2), 72.0);
    }
}
