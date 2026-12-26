//! The control bar across the top of the window: in one row when the window
//! is wide enough, one row with a compact transport a little narrower (as
//! Live's bar leaves out what it can when it shrinks), and two below that.

use iced::widget::{button, column, container, horizontal_space, row, text};
use iced::{Alignment, Element, Length, Size};

use crate::domains::browser::BrowserMsg;
use crate::domains::project::ProjectMsg;
use crate::domains::view::ViewMsg;

use crate::icons;
use crate::message::Message;
use crate::state::Workspace;
use crate::theme as th;
use crate::typography;
use crate::widgets::segment_group;

use super::views_control_bar_style as style;
use super::*;

/// The narrowest window, in interface pixels, that holds the whole bar in
/// one row without its groups touching.
const ONE_ROW_MIN_WIDTH: f32 = 1726.0;
/// The narrowest window that holds the bar in one row with the compact
/// transport: the elapsed time left out (the position stays), the Click and
/// Map buttons and the record grid narrower, the groups closer.
const COMPACT_ROW_MIN_WIDTH: f32 = 1590.0;
const BAR_PADDING: f32 = 10.0;

/// Where the File and Edit menus open, under their buttons.
pub(super) const MENU_TOP: f32 = 42.0;
pub(super) const FILE_MENU_LEFT: f32 = 100.0;
pub(super) const EDIT_MENU_LEFT: f32 = 142.0;

/// The Edit menu's left edge under its button, which a File label longer
/// than the English one pushes along.
pub(super) fn edit_menu_left() -> f32 {
    let extra = crate::i18n::tr("menu-file")
        .chars()
        .count()
        .saturating_sub(4);
    EDIT_MENU_LEFT + extra as f32 * 6.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ControlBarRows {
    One,
    Two,
}

pub(super) fn control_bar_rows(window_width: f32) -> ControlBarRows {
    if window_width >= COMPACT_ROW_MIN_WIDTH {
        ControlBarRows::One
    } else {
        ControlBarRows::Two
    }
}

/// Whether the bar's one row shows the compact transport.
pub(super) fn compact_transport(window_width: f32) -> bool {
    (COMPACT_ROW_MIN_WIDTH..ONE_ROW_MIN_WIDTH).contains(&window_width)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct WorkspaceSegment {
    pub workspace: Workspace,
    pub label: &'static str,
    pub selected: bool,
}

pub(super) fn workspace_segments(current: Workspace) -> [WorkspaceSegment; 3] {
    [
        (Workspace::Perform, "Perform"),
        (Workspace::Arrange, "Arrange"),
        (Workspace::Mix, "Mix"),
    ]
    .map(|(workspace, label)| WorkspaceSegment {
        workspace,
        label,
        selected: workspace == current,
    })
}

fn bar_row<'a>(content: iced::widget::Row<'a, Message>, spacing: f32) -> Element<'a, Message> {
    container(content.spacing(spacing).align_y(Alignment::Center))
        .padding([0.0, BAR_PADDING])
        .center_y(Length::Fixed(style::BAR_HEIGHT))
        .into()
}

impl App {
    pub(super) fn view_control_bar(&self) -> Element<'_, Message> {
        let width = self.state.view.window_width;
        let compact = compact_transport(width);
        let rows: Element<'_, Message> = match control_bar_rows(width) {
            ControlBarRows::One => bar_row(
                row![
                    self.view_control_bar_menus(),
                    horizontal_space(),
                    self.view_transport(compact),
                    horizontal_space(),
                    self.view_control_status(),
                    self.view_fullscreen_button(),
                ],
                if compact { 6.0 } else { 10.0 },
            ),
            ControlBarRows::Two => column![
                bar_row(
                    row![
                        self.view_control_bar_menus(),
                        horizontal_space(),
                        self.view_control_status(),
                        self.view_fullscreen_button(),
                    ],
                    10.0,
                ),
                bar_row(
                    row![
                        horizontal_space(),
                        self.view_transport(false),
                        horizontal_space()
                    ],
                    10.0,
                ),
            ]
            .into(),
        };
        container(rows).width(Length::Fill).style(style::bar).into()
    }

    /// The bar's last control, at the top right: full screen, lit while on.
    fn view_fullscreen_button(&self) -> Element<'_, Message> {
        let on = self.state.view.fullscreen;
        let button = container(style::segment_button(
            icons::icon(if on { icons::MINIMIZE } else { icons::MAXIMIZE }).size(14),
            Size::new(28.0, 24.0),
            on.then(th::accent),
            Message::View(ViewMsg::ToggleFullscreen),
        ))
        .padding(style::GROUP_INSET)
        .style(style::group);
        let says = if on {
            "Leave full screen (F11)"
        } else {
            "Full screen (F11)"
        };
        crate::widgets::help::help(button, says)
    }

    fn view_control_bar_menus(&self) -> Element<'_, Message> {
        let logo = crate::widgets::foniq_logo::bar_logo();
        // Every text of the bar names a bundled face: its width must not
        // follow the machine's own font.
        let menu = |label: String, message: Message, says: String| {
            let button = button(text(label).font(typography::PERFORM_DISPLAY).size(12))
                .on_press(message)
                .padding([5, 8])
                .style(style::segment(None));
            crate::widgets::help::help(button, says)
        };
        let browser = container(style::segment_button(
            icons::icon(icons::PANEL_LEFT).size(14),
            Size::new(28.0, 24.0),
            self.state.browser.open.then(th::accent),
            Message::Browser(BrowserMsg::ToggleSampleBrowser),
        ))
        .padding(style::GROUP_INSET)
        .style(style::group);

        row![
            logo,
            row![
                menu(
                    crate::i18n::tr("menu-file"),
                    Message::Project(ProjectMsg::ToggleFileMenu),
                    crate::i18n::tr("menu-file-hint")
                ),
                menu(
                    crate::i18n::tr("menu-edit"),
                    Message::View(ViewMsg::ToggleEditMenu),
                    crate::i18n::tr("menu-edit-hint")
                ),
            ]
            .spacing(2),
            crate::widgets::help::help(browser, "Show or hide the Browser"),
            crate::widgets::help::help(
                self.view_workspace_switch(),
                "Perform to play live, Arrange to build the song, Mix to balance it"
            ),
            crate::widgets::help::help(self.view_undo_redo(), "Undo and redo"),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
    }

    /// Undo/redo icon buttons, between the Perform/Arrange/Mix workspace
    /// switch and the transport bar. Disabled (no on_press) when the
    /// corresponding history stack is empty.
    fn view_undo_redo(&self) -> Element<'_, Message> {
        let can_undo = self.state.project.history.can_undo();
        let can_redo = self.state.project.history.can_redo();
        let undo_redo_button =
            |icon: char, enabled: bool, message: Message| -> Element<'_, Message> {
                let icon = icons::icon(icon).size(14).color(if enabled {
                    th::text()
                } else {
                    th::with_alpha(th::text_dim(), 0.4)
                });
                let btn = button(
                    container(icon)
                        .center_x(Length::Fill)
                        .center_y(Length::Fill),
                )
                .width(Length::Fixed(28.0))
                .height(Length::Fixed(24.0))
                .padding(0)
                .style(style::segment(None));
                if enabled {
                    btn.on_press(message).into()
                } else {
                    btn.into()
                }
            };
        let buttons = row![
            undo_redo_button(icons::UNDO, can_undo, Message::Project(ProjectMsg::Undo)),
            undo_redo_button(icons::REDO, can_redo, Message::Project(ProjectMsg::Redo)),
        ]
        .spacing(2);
        container(buttons)
            .padding(style::GROUP_INSET)
            .style(style::group)
            .into()
    }

    fn view_workspace_switch(&self) -> Element<'_, Message> {
        segment_group::switch(
            workspace_segments(self.state.view.workspace).map(|segment| segment_group::Choice {
                label: segment.label,
                shortcut: None,
                selected: segment.selected,
                on_press: Message::View(ViewMsg::SwitchWorkspace(segment.workspace)),
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{compact_transport, control_bar_rows, workspace_segments, ControlBarRows};
    use crate::state::Workspace;

    #[test]
    fn the_workspace_switch_marks_only_the_current_workspace() {
        for current in [Workspace::Perform, Workspace::Arrange, Workspace::Mix] {
            let selected: Vec<Workspace> = workspace_segments(current)
                .iter()
                .filter(|segment| segment.selected)
                .map(|segment| segment.workspace)
                .collect();
            assert_eq!(selected, vec![current]);
        }
        assert_eq!(
            workspace_segments(Workspace::Mix).map(|segment| segment.label),
            ["Perform", "Arrange", "Mix"]
        );
    }

    #[test]
    fn the_control_bar_is_one_row_when_it_fits_and_two_when_it_does_not() {
        assert_eq!(control_bar_rows(1726.0), ControlBarRows::One);
        assert!(!compact_transport(1726.0));
        // A little narrower, still one row, with the compact transport.
        assert_eq!(control_bar_rows(1725.0), ControlBarRows::One);
        assert!(compact_transport(1650.0));
        assert_eq!(control_bar_rows(1590.0), ControlBarRows::One);
        assert_eq!(control_bar_rows(1589.0), ControlBarRows::Two);
        assert!(!compact_transport(1589.0), "two rows have room for it all");
        assert_eq!(control_bar_rows(960.0), ControlBarRows::Two);
    }
}
