//! The Grid editor, laid over the Arrange or Session view.

use foniq_core::grid::{GridPatch, ModuleKind};
use iced::widget::{button, canvas, column, container, opaque, row, scrollable, text};
use iced::{Alignment, Element, Length};

use crate::domains::grid::{patch_of, GridEdit, GridMsg, GridTarget};
use crate::message::Message;
use crate::theme as th;
use crate::widgets::control_style;
use crate::widgets::grid_art::module_color;
use crate::widgets::grid_editor::GridCanvas;
use crate::widgets::help::help;

use super::*;
use crate::widgets::shell_card::shell_card;

fn chip<'a>(label: &'a str, message: Message) -> button::Button<'a, Message> {
    button(text(label).size(11))
        .on_press(message)
        .padding([3, 8])
        .style(control_style::style(None))
}

impl App {
    /// A Grid instrument's card in the chain.
    pub(super) fn grid_instrument_card<'a>(
        &'a self,
        track_id: foniq_core::id::TrackId,
        track: &'a crate::state::ProjectTrack,
        accent: iced::Color,
        width: f32,
    ) -> Element<'a, Message> {
        let Some(patch) = track.grid.as_ref() else {
            return iced::widget::Space::new(0, 0).into();
        };
        self.tabbed_instrument_card(
            "Grid",
            track_id,
            track,
            accent,
            width,
            move |device, panel, entry, size| {
                crate::widgets::grid_card::GridView {
                    track_id,
                    device,
                    patch,
                    accent,
                    panel,
                    entry,
                }
                .view(size)
            },
        )
    }

    /// The editor, while a Grid is open and still there.
    pub(super) fn view_grid(&self) -> Option<Element<'_, Message>> {
        let target = self.state.grid.open?;
        let project = &self.state.project_tracks;
        let patch = patch_of(project, target)?;
        let track = project.find(target.track_id)?;
        let kind = if target.effect_id.is_some() {
            "Grid FX"
        } else {
            "Grid"
        };
        let title = text(format!("{kind} · {}", track.name))
            .size(13)
            .color(th::text());

        let mut header = row![title].spacing(6).align_y(Alignment::Center);
        for (index, (name, _)) in GridPatch::examples(target.effect_id.is_none())
            .into_iter()
            .enumerate()
        {
            header = header.push(help(
                chip(name, load(target, index)),
                "Replace the patch with this starting point (undo brings yours back)",
            ));
        }
        header = header
            .push(iced::widget::horizontal_space())
            .push(help(
                chip("Save Patch", Message::Grid(GridMsg::SavePatch(target))),
                "Save this patch to a file, to load it on another Grid",
            ))
            .push(help(
                chip("Load Patch", Message::Grid(GridMsg::LoadPatch(target))),
                "Replace the patch with a saved one (undo brings yours back)",
            ));
        header = header.push(help(
            chip("Fit", Message::Grid(GridMsg::Fit(target))),
            "See the whole patch",
        ));
        header = header.push(help(
            chip("Close", Message::Grid(GridMsg::Close)),
            "Close the Grid editor (Escape)",
        ));

        let mut palette = row![text("Add").size(11).color(th::text_dim())]
            .spacing(4)
            .align_y(Alignment::Center);
        for kind in ModuleKind::ADDABLE {
            // An instrument hears nothing coming in, an effect no key.
            let useless = match kind {
                ModuleKind::AudioIn => target.effect_id.is_none(),
                ModuleKind::NoteIn => target.effect_id.is_some(),
                _ => false,
            };
            if useless {
                continue;
            }
            let add = Message::Grid(GridMsg::Edit(target, GridEdit::Add(kind)));
            // Marked with the colour its module will have.
            let color = module_color(kind);
            let marked = button(text(kind.name()).size(11))
                .on_press(add)
                .padding([3, 10])
                .style(move |_theme: &iced::Theme, status| {
                    let lit = matches!(status, button::Status::Hovered | button::Status::Pressed);
                    button::Style {
                        background: Some(
                            th::with_alpha(color, if lit { 0.35 } else { 0.16 }).into(),
                        ),
                        text_color: th::text(),
                        border: iced::Border {
                            color: th::with_alpha(color, 0.7),
                            width: 1.0,
                            radius: 10.0.into(),
                        },
                        ..Default::default()
                    }
                });
            palette = palette.push(help(marked, "Add this module to the patch"));
        }

        let gestures =
            crate::shortcuts::grid_gestures(&self.shortcuts, self.state.view.held_modifiers);
        let surface = canvas(GridCanvas {
            patch,
            target,
            gestures,
            seen: Some(self.state.grid.seen.clone()),
        })
        .width(Length::Fill)
        .height(Length::Fill);
        let surface = help(
            surface,
            "Cable: output to input · knob: drag, double-click resets · wheel zooms, wheel \
             button or two fingers move · double-click the background to see everything",
        );

        let editor = column![
            header,
            scrollable(palette).direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(2).scroller_width(2),
            )),
            surface,
        ]
        .spacing(6);
        // Opaque, so the view under it takes no press or scroll.
        Some(opaque(shell_card(
            container(editor)
                .padding(8)
                .width(Length::Fill)
                .height(Length::Fill),
        )))
    }
}

fn load(target: GridTarget, index: usize) -> Message {
    Message::Grid(GridMsg::Edit(target, GridEdit::Load(index)))
}
