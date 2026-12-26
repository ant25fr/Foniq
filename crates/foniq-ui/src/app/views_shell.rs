//! Split out of app.rs; inherent methods on [`super::App`].

use iced::widget::{
    button, canvas, column, container, mouse_area, progress_bar, row, stack, text, Space,
};
use iced::{Element, Length, Theme};

use crate::domains::browser::BrowserMsg;
use crate::domains::view::ViewMsg;

use crate::icons;
use crate::message::Message;
use crate::shell_layout::PANE_GAP;
use crate::state::Workspace;
use crate::theme as th;
use crate::widgets::shell_card::shell_card;

use super::*;

const STATUS_TEXT_SIZE: f32 = 11.0;
const STATUS_SPACING: f32 = 20.0;

/// A gap between cards that resizes them, marked by a slim rule while it
/// is being dragged.
fn pane_splitter<'a>(
    active: bool,
    vertical: bool,
    on_press: Message,
    interaction: iced::mouse::Interaction,
) -> Element<'a, Message> {
    let rule = container(Space::new(Length::Fill, Length::Fill)).style(move |_theme: &Theme| {
        container::Style {
            background: active.then(|| th::accent_dim().into()),
            ..Default::default()
        }
    });
    let inset = (PANE_GAP - PANE_RULE) / 2.0;
    let gap = if vertical {
        container(rule)
            .width(Length::Fixed(PANE_GAP))
            .height(Length::Fill)
            .padding([0.0, inset])
    } else {
        container(rule)
            .width(Length::Fill)
            .height(Length::Fixed(PANE_GAP))
            .padding([inset, 0.0])
    };
    mouse_area(gap)
        .on_press(on_press)
        .interaction(interaction)
        .into()
}

const PANE_RULE: f32 = 2.0;

pub(super) fn horizontal_pane_splitter(
    active: bool,
    on_press: Message,
) -> Element<'static, Message> {
    pane_splitter(
        active,
        true,
        on_press,
        iced::mouse::Interaction::ResizingHorizontally,
    )
}

pub(super) fn vertical_pane_splitter(active: bool, on_press: Message) -> Element<'static, Message> {
    pane_splitter(
        active,
        false,
        on_press,
        iced::mouse::Interaction::ResizingVertically,
    )
}

impl App {
    /// Where the Arrange or Perform workspace sits beside the Browser.
    pub(super) fn workspace_span(&self) -> crate::shell_layout::Span {
        let browser_width = self.state.browser.open.then(|| {
            self.state
                .browser
                .effective_dock_width(self.state.view.window_width)
        });
        crate::shell_layout::workspace_span(self.state.view.window_width, browser_width)
    }

    /// Width left for the Arrange or Perform workspace beside the Browser.
    pub(super) fn browser_workspace_width(&self) -> f32 {
        self.workspace_span().width
    }

    /// What the workspace shows under it: Arrange's own choice, the detail
    /// card or nothing in Perform, and the detail card in Mix.
    pub(super) fn arrange_lower_pane(&self) -> crate::state::ArrangeLowerPane {
        use crate::state::ArrangeLowerPane;
        match self.state.view.workspace {
            Workspace::Arrange => self.state.view.arrange_lower,
            Workspace::Perform if self.state.view.perform_rack_hidden => ArrangeLowerPane::Hidden,
            Workspace::Perform | Workspace::Mix => ArrangeLowerPane::Detail,
        }
    }

    /// The console's height under Arrange: the whole desk when it fits in
    /// half the window, else half, the desk scrolling inside.
    pub(super) fn arrange_mixer_height(&self) -> f32 {
        self.mix_desk_height()
            .min(self.state.view.window_height * 0.5)
            .max(crate::shell_layout::DETAIL_PANEL_MIN_HEIGHT)
    }

    /// The buttons beside the help that show the rack or the console under
    /// Arrange, or neither so the sequencer takes the whole height, and the
    /// one that shows or hides the rack under Perform.
    fn view_lower_panes(&self) -> Option<Element<'_, Message>> {
        use crate::state::ArrangeLowerPane;
        if self.state.view.workspace == Workspace::Perform {
            let shown = !self.state.view.perform_rack_hidden;
            return Some(crate::widgets::help::help(
                super::views_control_bar_style::segment_button(
                    icons::icon(icons::LAYOUT_LIST).size(12),
                    iced::Size::new(24.0, 18.0),
                    shown.then(th::accent),
                    Message::View(ViewMsg::TogglePerformRack),
                ),
                "Show or hide the clip editor and rack under Perform",
            ));
        }
        if self.state.view.workspace != Workspace::Arrange {
            return None;
        }
        let shown = self.state.view.arrange_lower;
        let toggle = |glyph: char, pane: ArrangeLowerPane, says: &'static str| {
            crate::widgets::help::help(
                super::views_control_bar_style::segment_button(
                    icons::icon(glyph).size(12),
                    iced::Size::new(24.0, 18.0),
                    (shown == pane).then(th::accent),
                    Message::View(ViewMsg::ToggleArrangeLower(pane)),
                ),
                says,
            )
        };
        Some(
            row![
                toggle(
                    icons::LAYOUT_LIST,
                    ArrangeLowerPane::Detail,
                    "Show or hide the clip editor and rack under Arrange",
                ),
                toggle(
                    icons::SLIDERS_VERTICAL,
                    ArrangeLowerPane::Mixer,
                    "Show or hide the mixer under Arrange",
                ),
            ]
            .spacing(4)
            .align_y(iced::Alignment::Center)
            .into(),
        )
    }

    // ── View ──

    pub(super) fn view(&self) -> Element<'_, Message> {
        let workspace_height = if self.state.view.workspace == Workspace::Mix {
            Length::Fixed(self.mix_workspace_height())
        } else {
            Length::Fill
        };
        let workspace: Element<'_, Message> = match self.state.view.workspace {
            Workspace::Mix => shell_card(self.view_mixer())
                .height(Length::Fixed(self.mix_workspace_height()))
                .into(),
            workspace => container(if workspace == Workspace::Arrange {
                shell_card(self.view_arrangement()).into()
            } else {
                self.view_clip_perform()
            })
            .height(Length::Fill)
            .into(),
        };
        // A Parametric EQ's scope can be sent over the workspace. The
        // workspace stays the first layer whether or not it is there, so
        // nothing below loses its scroll position or editor state.
        let scope = self.view_scope();
        let grid = self.view_grid();
        // What lies under either takes no hover.
        let workspace =
            crate::widgets::covered::covered(workspace, scope.is_some() || grid.is_some());
        let scope = crate::widgets::covered::covered(
            scope.unwrap_or_else(|| Space::new(Length::Shrink, Length::Shrink).into()),
            grid.is_some(),
        );
        let grid = grid.unwrap_or_else(|| Space::new(Length::Shrink, Length::Shrink).into());
        let workspace: Element<'_, Message> = stack![workspace, scope, grid]
            .width(Length::Fill)
            .height(workspace_height)
            .into();
        // The devices keep their height: there is nothing to drag over them.
        let divider: Element<'_, Message> = if self.device_panel_shown() {
            Space::with_height(PANE_GAP).into()
        } else {
            vertical_pane_splitter(
                self.state.view.detail_panel_resize_active,
                Message::View(ViewMsg::BeginDetailPanelResize),
            )
        };
        let work_column = match self.arrange_lower_pane() {
            crate::state::ArrangeLowerPane::Detail => {
                column![workspace, divider, self.view_detail_panel()]
            }
            crate::state::ArrangeLowerPane::Mixer => column![
                workspace,
                Space::with_height(PANE_GAP),
                shell_card(self.view_mixer()).height(Length::Fixed(self.arrange_mixer_height()))
            ],
            crate::state::ArrangeLowerPane::Hidden => column![workspace],
        };
        let browser_workspace = matches!(
            self.state.view.workspace,
            Workspace::Arrange | Workspace::Perform
        );
        let body: Element<'_, Message> = if browser_workspace && self.state.browser.open {
            row![
                self.view_sample_browser_panel(),
                self.view_browser_splitter(),
                work_column
            ]
            .into()
        } else {
            work_column.into()
        };

        let layout = column![
            self.view_control_bar(),
            container(body)
                .padding([0.0, PANE_GAP])
                .height(Length::Fill),
            Space::with_height(PANE_GAP),
            self.view_status()
        ];

        let layout_container = container(layout)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_theme: &Theme| container::Style {
                background: Some(th::display_bg().into()),
                ..Default::default()
            });
        // Outer mouse_area cancels an active sample-drag on any release
        // that wasn't captured by a drop target (clip canvas, drum pad).
        let base_layout: Element<'_, Message> = mouse_area(layout_container)
            .on_release(Message::Browser(BrowserMsg::EndDragSample))
            .into();
        let ghost: Option<Element<'_, Message>> = self
            .state
            .browser
            .drag_detail(self.state.transport.bpm)
            // The pointer belongs to the other app until the drop, so a
            // badge left at its last position here would mislead.
            .filter(|_| !self.state.browser.drags_from_desktop())
            .map(|title| {
                let valid = self.state.browser.drag_accepted();
                canvas(crate::widgets::browser_drag_ghost::BrowserDragGhost {
                    cursor: iced::Point::new(self.state.view.cursor_x, self.state.view.cursor_y),
                    title,
                    valid,
                })
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
            });

        // The layout stays the first layer of the same stack whether or not
        // anything is drawn over it: a different root widget would reset every
        // scroll position and editor state below.
        let none = || Element::from(Space::new(Length::Shrink, Length::Shrink));
        stack![
            base_layout,
            ghost.unwrap_or_else(none),
            self.view_overlay().unwrap_or_else(none)
        ]
        .into()
    }

    /// The dialog or menu drawn over the layout, if any is open.
    fn view_overlay(&self) -> Option<Element<'_, Message>> {
        // Quitting outranks every other overlay: whatever menu was open, the
        // answer to "are you about to lose work" has to be the visible one.
        let overlay: Element<'_, Message> = if self.state.project.close_confirm_open {
            self.view_close_confirm_overlay()
        } else if self
            .state
            .arrangement
            .pending_project_track_deletion
            .is_some()
        {
            self.view_track_deletion_overlay()
        } else if let Some(track) = self.state.view.bounce_confirm {
            self.view_bounce_confirm_overlay(track)
        } else if self.state.view.transient_analysis_dialog.is_some() {
            self.view_transient_analysis_overlay()
        } else if self.state.view.drum_rack_slice_dialog.is_some() {
            self.view_drum_rack_slice_overlay()
        } else if let Some(choice) = &self.state.view.midi_file_layout_choice {
            self.view_midi_file_layout_overlay(choice)
        } else if self.state.settings_open {
            self.view_settings_modal()
        } else if self.state.about_open {
            self.view_about_modal()
        } else if self
            .state
            .welcome
            .naming
            .as_ref()
            .is_some_and(|naming| naming.renaming.is_none())
        {
            self.view_template_name()
        } else if self.state.missing_files.open {
            self.view_missing_files()
        } else if self.state.welcome.open {
            self.view_welcome()
        } else if self.state.project.file_menu_open {
            self.view_file_menu_overlay()
        } else if self.state.view.edit_menu_open {
            self.view_edit_menu_overlay()
        } else if self.wavetable_library.is_some() {
            self.view_wavetable_library()
        } else if self.state.view.quick_add.is_some() {
            self.view_quick_add_overlay()
        } else if self.state.view.context_menu.is_some() {
            self.view_context_menu_overlay()
        } else if self.state.view.editing_take_lane.is_some()
            || (self.state.view.editing_clip_name.is_some()
                && self.state.view.workspace != Workspace::Perform)
        {
            self.view_rename_overlay()
        } else if self.state.devices.context_menu.is_some() {
            self.view_device_context_menu_overlay()
        } else {
            return None;
        };
        // A dialog is opaque: the wheel scrolls nothing behind it.
        let dialog = self.confirmation_open()
            || self.state.settings_open
            || self.state.about_open
            || self.state.missing_files.open
            || self.state.welcome.open
            || self.state.welcome.naming.is_some()
            || self.state.view.quick_add.is_some()
            || self.wavetable_library.is_some()
            // The wheel scrolls or zooms nothing behind a menu either.
            || self.state.view.context_menu.is_some()
            || self.state.devices.context_menu.is_some();
        Some(if dialog {
            iced::widget::opaque(overlay)
        } else {
            overlay
        })
    }

    /// The release notice: a chip in the status bar rather than a
    /// dialog, so learning about a new version never steals focus from
    /// the arrangement or interrupts playback. Both halves are
    /// one-click terminal: open the page, or dismiss.
    fn view_update_notice(&self, version: &str) -> Element<'_, Message> {
        let open = button(
            row![
                icons::icon(icons::CIRCLE_DOT).size(9).color(th::accent()),
                text(format!("Version {version} available"))
                    .size(11)
                    .color(th::accent()),
            ]
            .spacing(5)
            .align_y(iced::Alignment::Center),
        )
        .on_press(Message::OpenReleasesPage)
        .padding([1, 8])
        .style(|_theme: &Theme, status| {
            let bg = match status {
                button::Status::Hovered | button::Status::Pressed => Some(th::bg_hover().into()),
                _ => None,
            };
            button::Style {
                background: bg,
                text_color: th::accent(),
                border: iced::Border {
                    color: th::accent_dim(),
                    width: 1.0,
                    radius: 3.0.into(),
                },
                ..Default::default()
            }
        });

        let dismiss = button(icons::icon(icons::X).size(10).color(th::text_dim()))
            .on_press(Message::DismissUpdateNotice)
            .padding([1, 4])
            .style(|_theme: &Theme, status| {
                let text_color = match status {
                    button::Status::Hovered | button::Status::Pressed => th::text(),
                    _ => th::text_dim(),
                };
                button::Style {
                    background: None,
                    text_color,
                    border: iced::Border::default(),
                    ..Default::default()
                }
            });

        // Install puts the release in place; once it is, Restart starts it.
        let update = &self.state.update_check;
        let (label, message) = if update.installing {
            ("Installing...", None)
        } else if update.installed.is_some() {
            ("Restart now", Some(Message::RestartAfterUpdate))
        } else if self.install_after_save {
            ("Saving...", None)
        } else if self.state.project.dirty {
            ("Save and install", Some(Message::InstallUpdate))
        } else {
            ("Install", Some(Message::InstallUpdate))
        };
        let install = crate::widgets::hint::with_hint(
            button(text(label).size(11).color(th::bg_dark()))
                .on_press_maybe(message)
                .padding([1, 8])
                .style(|_theme: &Theme, _status| button::Style {
                    background: Some(th::accent().into()),
                    text_color: th::bg_dark(),
                    border: iced::Border {
                        radius: 3.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            "Download this version, check it and put it in place of this one",
        );

        row![open, install, dismiss]
            .spacing(4)
            .align_y(iced::Alignment::Center)
            .into()
    }

    /// Persistent project-save state in the bottom bar. Unlike transient
    /// status text, this remains visible after another operation reports
    /// its own result.
    fn view_project_save_status(&self) -> Element<'_, Message> {
        let (icon, label, color) = if self.save_runtime.is_saving() {
            (icons::CIRCLE_DOT, "Saving...", th::accent())
        } else if self.state.project.dirty {
            (icons::CIRCLE, "Unsaved", th::text_dim())
        } else if self.state.project.current_path.is_some() {
            (icons::CIRCLE_DOT, "Saved", th::accent())
        } else {
            (icons::CIRCLE, "Not saved", th::text_dim())
        };

        row![
            icons::icon(icon).size(9).color(color),
            text(label).size(STATUS_TEXT_SIZE).color(th::text_muted())
        ]
        .spacing(5)
        .align_y(iced::Alignment::Center)
        .into()
    }

    /// Live's Re-Enable Automation button, there while any lane is suspended
    /// by a control taken back by hand.
    fn view_reenable_automation(&self) -> Option<Element<'_, Message>> {
        let suspended = self.state.automation_ui.overridden.len();
        (suspended > 0).then(|| {
            let lanes = if suspended == 1 { "lane" } else { "lanes" };
            button(
                text(format!("RE-ENABLE AUTOMATION · {suspended} {lanes}"))
                    .size(9)
                    .wrapping(text::Wrapping::None),
            )
            .on_press(Message::Automation(
                crate::domains::automation::AutomationMsg::ReenableAll,
            ))
            .padding([2, 8])
            .style(crate::widgets::control_style::style(Some(th::accent())))
            .into()
        })
    }

    /// The stem separation's progress and its Cancel button.
    fn view_stem_progress(&self) -> Option<Element<'_, Message>> {
        let job = self.stem_job.as_ref()?;
        let percent = job.percent();
        let cancel = button(text("Cancel").size(STATUS_TEXT_SIZE))
            .padding([1, 8])
            .on_press_maybe((!job.cancelled()).then_some(Message::CancelStems))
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
                    border: iced::Border {
                        color: th::text_dim(),
                        width: 1.0,
                        radius: 3.0.into(),
                    },
                    ..Default::default()
                }
            });
        Some(
            row![
                text("Stems").size(STATUS_TEXT_SIZE).color(th::text()),
                progress_bar(0.0..=100.0, f32::from(percent))
                    .width(140)
                    .height(5),
                text(format!("{percent}%"))
                    .size(STATUS_TEXT_SIZE)
                    .color(th::text()),
                crate::widgets::help::help(cancel, "Stop the separation; nothing is changed"),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center)
            .into(),
        )
    }

    pub(super) fn view_status(&self) -> Element<'_, Message> {
        let quiet = |label: String| -> Element<'_, Message> {
            text(label)
                .size(STATUS_TEXT_SIZE)
                .color(th::text_muted())
                .wrapping(text::Wrapping::None)
                .into()
        };
        // The message takes what the rest leaves, cut off rather than
        // pushing the rest onto a second line.
        // While a control is hovered, what it says takes the message's place.
        // A drag keeps its own message, whatever it passes over.
        let help = self
            .state
            .view
            .help
            .as_ref()
            .filter(|_| !self.state.browser.drag_in_flight());
        let (said, colour) = match help {
            Some(help) => (help, th::text()),
            None => (&self.state.status_text, th::text_dim()),
        };
        let message = container(
            text(said)
                .shaping(crate::typography::USER_TEXT_SHAPING)
                .size(STATUS_TEXT_SIZE)
                .color(colour)
                .wrapping(text::Wrapping::None),
        )
        .width(Length::Fill)
        .height(Length::Fixed(STATUS_TEXT_SIZE * 1.3))
        .clip(true);
        let mut content = row![message]
            .push_maybe(self.view_lower_panes())
            .spacing(STATUS_SPACING)
            .align_y(iced::Alignment::Center);
        content = content.push_maybe(self.view_reenable_automation());
        content = match self.state.export_progress {
            Some(percent) => content.push(
                row![
                    progress_bar(0.0..=100.0, percent as f32)
                        .width(180)
                        .height(5),
                    text(format!("{percent}%"))
                        .size(STATUS_TEXT_SIZE)
                        .color(th::text()),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
            ),
            // A separation in flight shows how far it is, and stops.
            None if self.stem_job.is_some() => content.push_maybe(self.view_stem_progress()),
            // An export in flight owns the bar; a release notice can wait
            // for the next frame that has room.
            None => content.push_maybe(
                self.state
                    .update_check
                    .notice()
                    .map(|version| self.view_update_notice(version)),
            ),
        };
        let project_file = self
            .state
            .project
            .current_path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| quiet(name.to_string_lossy().into_owned()));
        let content = content
            .push(quiet(format!("Theme: {}", self.state.current_theme_name)))
            .push(self.view_project_save_status())
            .push(quiet(format!("FONIQ {}", env!("CARGO_PKG_VERSION"))))
            .push_maybe(project_file);

        container(content)
            .width(Length::Fill)
            .height(Length::Fixed(crate::shell_layout::STATUS_HEIGHT))
            .padding([0, 16])
            .align_y(iced::alignment::Vertical::Center)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use foniq_core::id::TrackId;
    use iced::advanced::widget::Tree;

    use crate::domains::devices::DevicesMsg;
    use crate::message::Message;

    #[test]
    fn opening_the_device_menu_keeps_the_layout_and_its_scroll_positions() {
        let mut app = super::super::test_support::app();
        let before = Tree::new(app.view().as_widget());
        let _ = app.update(Message::Devices(DevicesMsg::ShowContextMenu {
            x: 400.0,
            y: 600.0,
            track_id: TrackId::MASTER,
        }));
        assert!(app.state.devices.context_menu.is_some());
        let after = Tree::new(app.view().as_widget());
        // iced keeps a subtree's state while its widget type stays in place.
        assert!(before.tag == after.tag);
        assert!(before.children[0].tag == after.children[0].tag);
        assert_eq!(before.children.len(), after.children.len());
    }
}
