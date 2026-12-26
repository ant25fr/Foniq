//! The Edit menu, the device menu, rename and add-track menus.

use foniq_core::id::TrackId;
use iced::widget::{
    button, center, column, container, horizontal_space, mouse_area, row, text, text_input,
    vertical_space,
};
use iced::{Element, Length, Theme};

use crate::domains::arrangement::ArrangementMsg;
use crate::domains::project::ProjectMsg;
use crate::domains::view::ViewMsg;
use foniq_core::effect::EffectType;
use foniq_core::midi::InstrumentKind;
use foniq_plugin_host::{PluginCategory, PluginFormat};

use crate::i18n::tr;
use crate::icons;
use crate::message::{MenuOverlay, Message};
use crate::theme as th;
use crate::widgets::quiet_scroll;

use super::*;

impl App {
    pub(in crate::app) fn view_edit_menu_overlay(&self) -> Element<'_, Message> {
        let item = |icon: char, label: String, shortcut: &str, message: Message| {
            button(
                row![
                    icons::icon(icon).size(12).color(th::text()),
                    text(label).size(12).color(th::text()),
                    horizontal_space(),
                    text(shortcut.to_string()).size(10).color(th::text_dim()),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
            )
            .on_press(Message::menu_item(MenuOverlay::Edit, message))
            .padding([7, 12])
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
            })
        };

        let on_macos = cfg!(target_os = "macos");
        let shortcut_of = |action: crate::shortcuts::ShortcutAction| {
            self.shortcuts
                .combos_for(action)
                .iter()
                .map(|combo| combo.label(on_macos))
                .collect::<Vec<_>>()
                .join(" / ")
        };
        let undo_shortcut = shortcut_of(crate::shortcuts::ShortcutAction::Undo);
        let redo_shortcut = shortcut_of(crate::shortcuts::ShortcutAction::Redo);

        let menu = column![
            item(
                icons::UNDO,
                tr("edit-undo"),
                &undo_shortcut,
                Message::Project(ProjectMsg::Undo),
            ),
            item(
                icons::REDO,
                tr("edit-redo"),
                &redo_shortcut,
                Message::Project(ProjectMsg::Redo),
            ),
            item(
                icons::COPY,
                tr("edit-copy"),
                &shortcut_of(crate::shortcuts::ShortcutAction::Copy),
                Message::Arrangement(ArrangementMsg::CopySelectedClips),
            ),
            item(
                icons::SCISSORS,
                tr("edit-cut"),
                &shortcut_of(crate::shortcuts::ShortcutAction::Cut),
                Message::Arrangement(ArrangementMsg::CutSelectedClips),
            ),
            item(
                icons::COPY,
                tr("edit-paste"),
                &shortcut_of(crate::shortcuts::ShortcutAction::Paste),
                Message::Arrangement(ArrangementMsg::PasteClips),
            ),
            item(
                icons::COPY,
                tr("edit-duplicate"),
                &shortcut_of(crate::shortcuts::ShortcutAction::Duplicate),
                Message::Arrangement(ArrangementMsg::DuplicateSelectedClip),
            ),
            item(
                icons::REPEAT,
                tr("edit-toggle-clip-loop"),
                &shortcut_of(crate::shortcuts::ShortcutAction::ToggleClipLoop),
                Message::Arrangement(ArrangementMsg::ToggleSelectedClipLoop),
            ),
            item(
                icons::SCISSORS,
                tr("edit-split-selection"),
                &shortcut_of(crate::shortcuts::ShortcutAction::SplitAtPlayhead),
                Message::split_selected_at_playhead(),
            ),
            item(
                icons::COPY,
                tr("edit-join-clips"),
                &shortcut_of(crate::shortcuts::ShortcutAction::JoinClips),
                Message::join_selected_clips(),
            ),
            item(
                icons::SCISSORS,
                tr("edit-trim-track-mutes"),
                "",
                Message::Arrangement(ArrangementMsg::TrimSelectedByTrackMutes),
            ),
        ]
        .spacing(1)
        .padding(4)
        .width(Length::Fixed(260.0));

        let card = container(menu).style(|_theme: &Theme| container::Style {
            background: Some(th::bg_surface().into()),
            border: iced::Border {
                color: th::border(),
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        });
        let positioned = column![
            vertical_space().height(Length::Fixed(crate::app::views_control_bar::MENU_TOP)),
            row![
                horizontal_space().width(Length::Fixed(
                    crate::app::views_control_bar::edit_menu_left()
                )),
                card
            ]
        ];
        mouse_area(
            container(positioned)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_press(Message::dismiss_menu(MenuOverlay::Edit))
        .into()
    }

    pub(in crate::app) fn view_device_context_menu_overlay(&self) -> Element<'_, Message> {
        use crate::state::DeviceMenuCategory;

        let Some(menu) = self.state.devices.context_menu.as_ref() else {
            return iced::widget::Space::new(Length::Shrink, Length::Shrink).into();
        };
        let track_id = menu.track_id;
        let is_midi = self
            .state
            .find_track(track_id)
            .is_some_and(|t| t.kind.is_midi());

        // Category tabs
        let mut tabs_row = row![].spacing(2);
        if is_midi {
            let inst_active = menu.category == Some(DeviceMenuCategory::Instruments);
            let (bg, tc) = if inst_active {
                (th::accent_dim(), th::accent())
            } else {
                (th::bg_elevated(), th::text_dim())
            };
            let inst_tab = button(text("Instruments").size(11).color(tc))
                .on_press(Message::set_device_menu_category(
                    DeviceMenuCategory::Instruments,
                ))
                .padding([4, 10])
                .style(move |_theme: &Theme, _status| button::Style {
                    background: Some(bg.into()),
                    text_color: tc,
                    border: iced::Border {
                        color: if inst_active {
                            th::accent_dim()
                        } else {
                            th::border()
                        },
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                });
            tabs_row = tabs_row.push(inst_tab);
        }
        let fx_active = menu.category == Some(DeviceMenuCategory::Effects);
        let (bg, tc) = if fx_active {
            (th::accent_dim(), th::accent())
        } else {
            (th::bg_elevated(), th::text_dim())
        };
        let fx_tab = button(text("Effects").size(11).color(tc))
            .on_press(Message::set_device_menu_category(
                DeviceMenuCategory::Effects,
            ))
            .padding([4, 10])
            .style(move |_theme: &Theme, _status| button::Style {
                background: Some(bg.into()),
                text_color: tc,
                border: iced::Border {
                    color: if fx_active {
                        th::accent_dim()
                    } else {
                        th::border()
                    },
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            });
        tabs_row = tabs_row.push(fx_tab);

        // Plugins tab
        let plugins_active = menu.category == Some(DeviceMenuCategory::Plugins);
        let (bg, tc) = if plugins_active {
            (th::accent_dim(), th::accent())
        } else {
            (th::bg_elevated(), th::text_dim())
        };
        let plugins_tab = button(text("Plugins").size(11).color(tc))
            .on_press(Message::set_device_menu_category(
                DeviceMenuCategory::Plugins,
            ))
            .padding([4, 10])
            .style(move |_theme: &Theme, _status| button::Style {
                background: Some(bg.into()),
                text_color: tc,
                border: iced::Border {
                    color: if plugins_active {
                        th::accent_dim()
                    } else {
                        th::border()
                    },
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            });
        tabs_row = tabs_row.push(plugins_tab);

        // Search input
        let search_input = text_input("Search...", &menu.search)
            .on_input(Message::device_menu_search)
            .size(12)
            .width(Length::Fill);

        // Items list
        const PLUGIN_GRID_COLS: usize = 4;
        const PLUGIN_GRID_COL_W: f32 = 150.0;
        let mut items_col = column![].spacing(2);
        let search_lower = menu.search.to_lowercase();
        let mut is_grid = false;

        match menu.category {
            Some(DeviceMenuCategory::Instruments) => {
                for &kind in InstrumentKind::all() {
                    let name = kind.name();
                    if !search_lower.is_empty() && !name.to_lowercase().contains(&search_lower) {
                        continue;
                    }
                    let btn = button(text(name).size(12).color(th::text()))
                        .on_press(Message::set_track_instrument(track_id, kind))
                        .padding([6, 10])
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
                        });
                    items_col = items_col.push(btn);
                }
            }
            Some(DeviceMenuCategory::Plugins) => {
                is_grid = true;
                if self.state.plugin_settings.cache.is_empty() {
                    items_col = items_col.push(
                        text("No plugins scanned yet.\nUse File → Settings to scan.")
                            .size(11)
                            .color(th::text_dim()),
                    );
                } else {
                    let mut filtered: Vec<&foniq_plugin_host::PluginInfo> = self
                        .state
                        .plugin_settings
                        .cache
                        .iter()
                        .filter(|p| {
                            search_lower.is_empty()
                                || p.name.to_lowercase().contains(&search_lower)
                                || p.vendor.to_lowercase().contains(&search_lower)
                        })
                        .collect();
                    filtered.sort_by_key(|a| a.name.to_lowercase());
                    for chunk in filtered.chunks(PLUGIN_GRID_COLS) {
                        let mut grid_row = row![].spacing(2);
                        for plugin in chunk {
                            let format_badge = match plugin.format {
                                PluginFormat::Clap => "CLAP",
                                PluginFormat::Vst3 => "VST3",
                            };
                            let cat_label = match plugin.category {
                                PluginCategory::Effect => "fx",
                                PluginCategory::Instrument => "inst",
                                PluginCategory::Both => "fx+inst",
                            };
                            let plugin_id = plugin.id.clone();
                            // Full name, wrapping inside the fixed
                            // cell width: truncated names made the
                            // LSP suite indistinguishable.
                            let cell = column![
                                text(plugin.name.clone()).size(11).color(th::text()),
                                text(format!("{format_badge} {cat_label}"))
                                    .size(9)
                                    .color(th::text_dim()),
                            ]
                            .spacing(1);
                            let btn = button(cell)
                                .on_press(Message::AddPluginToTrack(track_id, plugin_id))
                                .padding([4, 8])
                                .width(Length::Fixed(PLUGIN_GRID_COL_W))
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
                                });
                            grid_row = grid_row.push(btn);
                        }
                        items_col = items_col.push(grid_row);
                    }
                }
            }
            Some(DeviceMenuCategory::Effects) | None => {
                for &et in EffectType::all() {
                    let name = et.name();
                    if !search_lower.is_empty() && !name.to_lowercase().contains(&search_lower) {
                        continue;
                    }
                    let btn = button(text(name).size(12).color(th::text()))
                        .on_press(Message::add_effect(track_id, et))
                        .padding([6, 10])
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
                        });
                    items_col = items_col.push(btn);
                }
            }
        }

        // Cap the list height and scroll it: a full plugin library is
        // hundreds of entries, which would otherwise render past the
        // bottom of the window and look like an empty menu. The
        // plugins tab uses a 4-column grid to spend the space on
        // breadth instead of one skinny endless column.
        const MENU_LIST_MAX_H: f32 = 380.0;
        let menu_w = if is_grid {
            PLUGIN_GRID_COL_W * PLUGIN_GRID_COLS as f32 + 30.0
        } else {
            220.0
        };
        let items_scroll = container(quiet_scroll::vertical(items_col).width(Length::Fill))
            .max_height(MENU_LIST_MAX_H);

        let menu_content = column![tabs_row, search_input, items_scroll]
            .spacing(6)
            .padding(8)
            .width(Length::Fixed(menu_w));

        let menu_card = container(menu_content).style(|_theme: &Theme| container::Style {
            background: Some(th::bg_surface().into()),
            border: iced::Border {
                color: th::border(),
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        });

        // Below the pointer, or above it when there is no room below (the
        // devices panel lives at the bottom of the window).
        let padded =
            crate::widgets::anchored::anchored(menu_card, iced::Point::new(menu.x, menu.y), menu_w);

        mouse_area(container(padded).width(Length::Fill).height(Length::Fill))
            .on_press(Message::dismiss_device_menu())
            .into()
    }

    pub(in crate::app) fn view_rename_overlay(&self) -> Element<'_, Message> {
        let input = text_input("Name", &self.state.view.edit_name_text)
            .on_input(|t| Message::View(ViewMsg::EditNameText(t)))
            .on_submit(Message::View(ViewMsg::FinishEditing))
            .size(14)
            .width(Length::Fixed(250.0));

        let title = if self.state.view.editing_take_lane.is_some() {
            "Rename Take"
        } else {
            "Rename Clip"
        };
        let label = text(title).size(14).color(th::text());

        let dialog = container(
            column![label, input]
                .spacing(8)
                .padding(16)
                .width(Length::Fixed(280.0)),
        )
        .style(|_theme: &Theme| container::Style {
            background: Some(th::bg_surface().into()),
            border: iced::Border {
                color: th::border(),
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        });

        let centered = center(dialog).width(Length::Fill).height(Length::Fill);

        mouse_area(centered)
            .on_press(Message::View(ViewMsg::CancelEditing))
            .into()
    }

    /// The menu of Arrange's free space.
    pub(in crate::app) fn view_add_track_menu(
        &self,
        after: Option<TrackId>,
    ) -> Element<'_, Message> {
        iced::widget::Column::with_children(add_track_rows(after))
            .push_maybe(self.timeline_on_screen().then(|| self.view_grid_menu()))
            .spacing(0)
            .width(Length::Fixed(
                crate::app::views_grid_menu::TIMELINE_MENU_WIDTH,
            ))
            .into()
    }
}
