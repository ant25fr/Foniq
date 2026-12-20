//! The welcome screen: templates to start from on the left, recent projects on
//! the right.

use std::path::Path;

use iced::widget::{
    button, center, checkbox, column, container, horizontal_space, mouse_area, row, text,
    text_input, Column,
};
use iced::{Element, Length, Theme};

use crate::domains::welcome::{ProjectTemplate, TemplateRef, WelcomeMsg};
use crate::icons;
use crate::message::{MenuOverlay, Message};
use crate::theme as th;
use crate::typography::{PERFORM_LABEL, PERFORM_TECH, USER_TEXT_SHAPING};
use crate::widgets::control_style;
use crate::widgets::quiet_scroll;

use crate::i18n::tr;

use super::welcome::TEMPLATE_NAME_INPUT_ID;
use super::App;

const DIALOG_WIDTH: f32 = 760.0;
/// The tallest each column grows before it scrolls.
const COLUMN_HEIGHT: f32 = 360.0;
/// The room the preview keeps, so pointing at a row moves nothing.
const PREVIEW_HEIGHT: f32 = 112.0;
/// The picture of the project's Arrange.
const OVERVIEW_HEIGHT: f32 = 44.0;

/// A project's Arrange in small: a row per track, its clips in the track's
/// color, over the length of the longest.
struct Overview<'a> {
    lanes: &'a [crate::domains::welcome::OverviewLane],
    length_beats: f64,
}

impl iced::widget::canvas::Program<Message> for Overview<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry> {
        use iced::widget::canvas::{Frame, Path};
        use iced::{Point, Size};
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 3.0.into()),
            th::bg_dark(),
        );
        let lanes = self.lanes.len().max(1) as f32;
        let row = ((bounds.height - 4.0) / lanes).max(1.0);
        let length = self.length_beats.max(1.0);
        let width = bounds.width - 4.0;
        for (index, lane) in self.lanes.iter().enumerate() {
            let y = 2.0 + index as f32 * row;
            let color = th::track_color(lane.color_index);
            for &(start, beats) in &lane.clips {
                let x = 2.0 + (start / length).clamp(0.0, 1.0) as f32 * width;
                let w = ((beats / length).clamp(0.0, 1.0) as f32 * width).max(1.0);
                frame.fill_rectangle(
                    Point::new(x, y),
                    Size::new(w.min(bounds.width - 2.0 - x), (row - 1.0).max(1.0)),
                    color,
                );
            }
        }
        vec![frame.into_geometry()]
    }
}

fn problem<'a>(reason: &str) -> Element<'a, Message> {
    text(reason.to_string()).size(10).color(th::danger()).into()
}

/// A row of one of the lists: a title over a quieter line. Pointing at it
/// shows what it holds.
fn entry<'a>(
    title: String,
    detail: String,
    message: WelcomeMsg,
    preview: TemplateRef,
) -> Element<'a, Message> {
    let row = button(
        column![
            text(title)
                .shaping(USER_TEXT_SHAPING)
                .size(13)
                .color(th::text()),
            text(detail)
                .shaping(USER_TEXT_SHAPING)
                .size(10)
                .color(th::text_muted()),
        ]
        .spacing(2),
    )
    .on_press(Message::Welcome(message))
    .padding([5, 10])
    .width(Length::Fill)
    .style(|_: &Theme, status| button::Style {
        background: Some(
            if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                th::bg_hover()
            } else {
                th::bg_elevated()
            }
            .into(),
        ),
        text_color: th::text(),
        border: iced::Border {
            radius: 4.0.into(),
            ..Default::default()
        },
        ..Default::default()
    });
    mouse_area(row)
        .on_enter(Message::Welcome(WelcomeMsg::Preview(preview)))
        .into()
}

/// A small button beside a template.
fn tool<'a>(
    content: impl Into<Element<'a, Message>>,
    lit: bool,
    message: WelcomeMsg,
    hint: impl iced::widget::text::IntoFragment<'a>,
) -> Element<'a, Message> {
    crate::widgets::hint::with_hint(
        button(content)
            .on_press(Message::Welcome(message))
            .padding([6, 8])
            .style(control_style::style(lit.then(th::accent))),
        hint,
    )
}

fn heading<'a>(label: impl iced::widget::text::IntoFragment<'a>) -> Element<'a, Message> {
    text(label)
        .font(PERFORM_LABEL)
        .size(10)
        .color(th::text_dim())
        .into()
}

fn note<'a>(label: impl iced::widget::text::IntoFragment<'a>) -> Element<'a, Message> {
    container(text(label).size(11).color(th::text_muted()))
        .padding([7, 10])
        .into()
}

fn scrolled<'a>(list: Column<'a, Message>) -> Element<'a, Message> {
    container(quiet_scroll::vertical(list.spacing(4).width(Length::Fill)))
        .max_height(COLUMN_HEIGHT)
        .into()
}

impl App {
    pub(super) fn view_welcome(&self) -> Element<'_, Message> {
        let close = button(icons::icon(icons::X).size(13).color(th::text_dim()))
            .on_press(Message::dismiss_menu(MenuOverlay::Welcome))
            .padding([4, 8])
            .style(control_style::style(None));
        let header = row![
            text(tr("welcome-title")).size(18).color(th::text()),
            horizontal_space(),
            crate::widgets::hint::with_hint(close, tr("welcome-close-hint"))
        ]
        .align_y(iced::Alignment::Center);

        let welcome = &self.state.welcome;
        // The star starts the application with its template.
        let star = |template: TemplateRef| {
            let lit = welcome.default_template.as_ref() == Some(&template);
            let message = WelcomeMsg::SetDefault((!lit).then_some(template));
            tool(
                text(tr(if lit {
                    "welcome-default"
                } else {
                    "welcome-set-default"
                }))
                .size(10),
                lit,
                message,
                tr("welcome-default-hint"),
            )
        };
        let mut templates = Column::new();
        for template in ProjectTemplate::ALL {
            let of = TemplateRef::BuiltIn(template);
            templates = templates.push(
                row![
                    entry(
                        tr(template.name_key()),
                        tr(template.description_key()),
                        WelcomeMsg::New(template),
                        of.clone(),
                    ),
                    star(of),
                ]
                .spacing(4)
                .align_y(iced::Alignment::Center),
            );
        }
        templates = templates.push(heading(tr("welcome-my-templates")));
        if welcome.templates.is_empty() {
            templates = templates.push(note(tr("welcome-my-templates-empty")));
        }
        for template in &welcome.templates {
            let path = &template.path;
            let renaming = welcome
                .naming
                .as_ref()
                .filter(|naming| naming.renaming.as_ref() == Some(path));
            if let Some(naming) = renaming {
                templates = templates.push(
                    column![row![
                        self.view_template_name_field(&naming.text),
                        tool(
                            text("Rename").size(10),
                            false,
                            WelcomeMsg::CommitName,
                            "Enter"
                        ),
                        tool(
                            text("Cancel").size(10),
                            false,
                            WelcomeMsg::CancelName,
                            "Esc"
                        ),
                    ]
                    .spacing(4)
                    .align_y(iced::Alignment::Center)]
                    .push_maybe(naming.problem.as_deref().map(problem))
                    .spacing(2),
                );
                continue;
            }
            let of = TemplateRef::File(path.clone());
            let asked = welcome.deleting.as_ref() == Some(path);
            let bin = if asked {
                tool(
                    text("Delete?").size(10).color(th::danger()),
                    false,
                    WelcomeMsg::Delete(path.clone()),
                    "Press again to delete the file",
                )
            } else {
                tool(
                    icons::icon(icons::TRASH_2).size(11),
                    false,
                    WelcomeMsg::AskDelete(path.clone()),
                    "Delete the template",
                )
            };
            templates = templates.push(
                row![
                    entry(
                        template.name.clone(),
                        "New project from this template".into(),
                        WelcomeMsg::NewFromFile(path.clone()),
                        of.clone(),
                    ),
                    star(of),
                    tool(
                        icons::icon(icons::PENCIL).size(11),
                        false,
                        WelcomeMsg::StartRename(path.clone()),
                        "Rename the template",
                    ),
                    bin,
                ]
                .spacing(4)
                .align_y(iced::Alignment::Center),
            );
        }

        let mut recent = Column::new();
        if self.state.project.recent_project_paths.is_empty() {
            recent = recent.push(note(tr("welcome-recent-empty")));
        }
        for path in &self.state.project.recent_project_paths {
            let name = path
                .file_stem()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned();
            let folder = path
                .parent()
                .map(Path::display)
                .map_or_else(String::new, |folder| folder.to_string());
            recent = recent.push(entry(
                name,
                folder,
                WelcomeMsg::OpenRecent(path.clone()),
                TemplateRef::File(path.clone()),
            ));
        }
        let browse = button(text(tr("welcome-open-project")).size(12))
            .on_press(Message::Welcome(WelcomeMsg::Browse))
            .padding([7, 12])
            .style(control_style::style(None));

        let columns = row![
            column![heading(tr("welcome-new-project")), scrolled(templates)]
                .spacing(8)
                .width(Length::FillPortion(1)),
            column![
                heading(tr("welcome-recent-projects")),
                scrolled(recent),
                crate::widgets::hint::with_hint(browse, tr("welcome-open-project-hint")),
            ]
            .spacing(8)
            .width(Length::FillPortion(1)),
        ]
        .spacing(16);

        let footer = row![
            checkbox(
                tr("welcome-show-at-startup"),
                self.state.welcome.show_at_startup
            )
            .on_toggle(|show| Message::Welcome(WelcomeMsg::SetShowAtStartup(show)))
            .size(14)
            .text_size(11),
            horizontal_space(),
            text(tr("welcome-esc-closes"))
                .font(PERFORM_TECH)
                .size(9)
                .color(th::text_muted()),
        ]
        .align_y(iced::Alignment::Center);

        let dialog = container(
            column![header, columns, self.view_preview(), footer]
                .spacing(14)
                .padding(18)
                .width(Length::Fixed(DIALOG_WIDTH)),
        )
        .style(card);

        shaded(
            // A press on the card stays on it.
            mouse_area(dialog).on_press(Message::Welcome(WelcomeMsg::Ignore)),
            MenuOverlay::Welcome,
        )
    }
}

impl App {
    /// What the template or project pointed at holds.
    fn view_preview(&self) -> Element<'_, Message> {
        let mut lines = Column::new()
            .spacing(3)
            .push(heading(tr("welcome-preview")));
        match &self.state.welcome.preview {
            None => {
                lines = lines.push(
                    text(tr("welcome-preview-idle"))
                        .size(11)
                        .color(th::text_muted()),
                )
            }
            Some((_, None)) => {
                lines = lines.push(
                    text(tr("welcome-preview-reading"))
                        .size(11)
                        .color(th::text_muted()),
                );
            }
            Some((_, Some(Err(error)))) => {
                lines = lines.push(
                    text(error.clone())
                        .shaping(USER_TEXT_SHAPING)
                        .size(11)
                        .color(th::text_muted())
                        .wrapping(text::Wrapping::None),
                );
            }
            Some((of, Some(Ok(summary)))) => {
                for line in summary.lines() {
                    lines = lines.push(
                        text(line)
                            .shaping(USER_TEXT_SHAPING)
                            .size(11)
                            .color(th::text_dim())
                            .wrapping(text::Wrapping::None),
                    );
                }
                if summary.length_beats > 0.0 {
                    lines = lines.push(
                        row![
                            iced::widget::canvas(Overview {
                                lanes: &summary.lanes,
                                length_beats: summary.length_beats,
                            })
                            .width(Length::Fill)
                            .height(OVERVIEW_HEIGHT),
                            self.view_listen(of),
                        ]
                        .spacing(8)
                        .align_y(iced::Alignment::Center),
                    );
                }
            }
        }
        container(lines)
            .width(Length::Fill)
            .height(PREVIEW_HEIGHT)
            .clip(true)
            .into()
    }

    /// Listen to the start of the Arrange pointed at, or stop it.
    fn view_listen(&self, of: &TemplateRef) -> Element<'_, Message> {
        use crate::domains::welcome::Listening;
        let state = self
            .state
            .welcome
            .listening
            .as_ref()
            .filter(|(heard, _)| heard == of)
            .map(|(_, state)| state);
        let (label, message, note) = match state {
            Some(Listening::Rendering) => ("Rendering...", WelcomeMsg::StopListening, None),
            Some(Listening::Playing(left_out)) => (
                "Stop",
                WelcomeMsg::StopListening,
                (!left_out.is_empty()).then(|| left_out.join(" · ")),
            ),
            Some(Listening::Failed(error)) => (
                "Listen",
                WelcomeMsg::Listen(of.clone()),
                Some(error.clone()),
            ),
            None => ("Listen", WelcomeMsg::Listen(of.clone()), None),
        };
        let lit = matches!(state, Some(Listening::Playing(_) | Listening::Rendering));
        let mut column = Column::new()
            .spacing(2)
            .align_x(iced::Alignment::End)
            .push(tool(
                text(label).size(11),
                lit,
                message,
                "Hear the first seconds of its Arrange",
            ));
        if let Some(note) = note {
            column = column.push(
                text(note)
                    .size(9)
                    .color(th::text_muted())
                    .wrapping(text::Wrapping::None),
            );
        }
        container(column).width(150).into()
    }

    fn view_template_name_field<'a>(&self, typed: &str) -> Element<'a, Message> {
        text_input("Template name", typed)
            .id(text_input::Id::new(TEMPLATE_NAME_INPUT_ID))
            .on_input(|text| Message::Welcome(WelcomeMsg::EditName(text)))
            .on_submit(Message::Welcome(WelcomeMsg::CommitName))
            .size(13)
            .padding([5, 8])
            .width(Length::Fill)
            .into()
    }

    /// The dialog naming the template the open project is saved as.
    pub(super) fn view_template_name(&self) -> Element<'_, Message> {
        let Some(naming) = &self.state.welcome.naming else {
            return iced::widget::Space::new(0, 0).into();
        };
        let save = if naming.replace { "Replace" } else { "Save" };
        let dialog = container(
            column![
                text("Save as Template").size(15).color(th::text()),
                self.view_template_name_field(&naming.text),
            ]
            .push_maybe(naming.problem.as_deref().map(problem))
            .push(
                row![
                    horizontal_space(),
                    tool(
                        text("Cancel").size(11),
                        false,
                        WelcomeMsg::CancelName,
                        "Esc"
                    ),
                    tool(text(save).size(11), true, WelcomeMsg::CommitName, "Enter"),
                ]
                .spacing(8),
            )
            .spacing(10)
            .padding(16)
            .width(Length::Fixed(380.0)),
        )
        .style(card);
        shaded(
            mouse_area(dialog).on_press(Message::Welcome(WelcomeMsg::Ignore)),
            MenuOverlay::TemplateName,
        )
    }
}

/// The surface of a dialog.
pub(super) fn card(_: &Theme) -> container::Style {
    container::Style {
        background: Some(th::bg_surface().into()),
        border: iced::Border {
            color: th::border(),
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

/// `dialog` over the dimmed project; a press beside it dismisses `overlay`.
pub(super) fn shaded<'a>(
    dialog: impl Into<Element<'a, Message>>,
    overlay: MenuOverlay,
) -> Element<'a, Message> {
    mouse_area(
        container(center(dialog).width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_: &Theme| container::Style {
                background: Some(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.5).into()),
                ..Default::default()
            }),
    )
    .on_press(Message::dismiss_menu(overlay))
    .into()
}
