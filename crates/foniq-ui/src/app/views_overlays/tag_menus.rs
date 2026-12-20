//! Context menus of the browser tags and tag folders.

use iced::widget::{column, row, text, text_input};
use iced::{Element, Length};

use crate::icons;
use crate::message::{MenuOverlay, Message};
use crate::theme as th;

use super::*;

impl App {
    /// The context menu of a TAGS-section tag row: rename (inline), the
    /// seven-colour swatch row, new tag / new folder, and a two-step
    /// remove.
    pub(in crate::app) fn view_tag_context_menu(
        &self,
        id: u32,
        tag: crate::state::TagDef,
    ) -> Element<'_, Message> {
        let carriers = self.state.browser.tag_carrier_count(id);
        let confirming = self.state.browser.confirm_remove_tag == Some(id);
        let renaming = self.state.browser.renaming_tag == Some(id);
        let mut col = column![].spacing(0).width(Length::Fixed(200.0));
        if confirming {
            col = col.push(menu_caption(format!(
                "Remove “{}”? {} item{} carr{}",
                tag.name,
                carriers,
                if carriers == 1 { "y" } else { "ies" },
                if carriers == 1 { "ies it" } else { "y it" }
            )));
            col = col.push(menu_ctx_item(
                icons::TRASH_2,
                "Remove tag".into(),
                Message::Browser(BrowserMsg::RemoveTag(id)),
            ));
            col = col.push(menu_raw_button(
                row![
                    icons::icon(icons::X).size(13).color(th::text()),
                    text("Cancel").size(13).color(th::text())
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center)
                .into(),
                // Second press of the same request clears the confirm.
                Message::Browser(BrowserMsg::RequestRemoveTag(id)),
            ));
        } else if renaming {
            col = col.push(menu_caption("RENAME TAG".into()));
            col = col.push(
                text_input("Tag name", &self.state.browser.rename_text)
                    .on_input(|value| Message::Browser(BrowserMsg::RenameTextChanged(value)))
                    .on_submit(Message::menu_item(
                        MenuOverlay::ArrangementContext,
                        Message::Browser(BrowserMsg::CommitRename),
                    ))
                    .padding([4, 8])
                    .size(13)
                    .width(Length::Fill),
            );
        } else {
            col = col.push(menu_raw_button(
                row![
                    icons::icon(icons::PENCIL).size(13).color(th::text()),
                    text("Rename").size(13).color(th::text())
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center)
                .into(),
                Message::Browser(BrowserMsg::StartRenameTag(id)),
            ));
            col = col.push(menu_caption("COLOUR".into()));
            let mut swatches = row![].spacing(5).padding([2, 12]);
            for (index, swatch) in crate::state::TAG_COLORS.iter().enumerate() {
                swatches = swatches.push(tag_swatch_button(
                    *swatch,
                    tag.color as usize == index,
                    Message::Browser(BrowserMsg::RecolorTag {
                        id,
                        color: index as u8,
                    }),
                ));
            }
            col = col.push(swatches);
            col = col.push(menu_ctx_item(
                icons::PLUS,
                "New tag".into(),
                Message::Browser(BrowserMsg::NewTag {
                    apply_to: Vec::new(),
                    folder: None,
                }),
            ));
            col = col.push(menu_ctx_item(
                icons::FOLDER_PLUS,
                "New folder".into(),
                Message::Browser(BrowserMsg::NewTagFolder { parent: None }),
            ));
            col = col.push(menu_raw_button(
                row![
                    icons::icon(icons::TRASH_2).size(13).color(th::danger()),
                    text("Remove tag").size(13).color(th::text())
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center)
                .into(),
                Message::Browser(BrowserMsg::RequestRemoveTag(id)),
            ));
        }
        col.into()
    }

    /// The context menu of a tag folder row: rename (inline), a new tag or
    /// subfolder inside it, and a two-step remove that lifts the children.
    pub(in crate::app) fn view_tag_folder_context_menu(&self, id: u32) -> Element<'_, Message> {
        fn find_node(
            nodes: &[crate::state::TagFolderNode],
            id: u32,
        ) -> Option<crate::state::TagFolderNode> {
            for node in nodes {
                if node.id == id {
                    return Some(node.clone());
                }
                if let Some(found) = find_node(&node.folders, id) {
                    return Some(found);
                }
            }
            None
        }
        fn count_rows(node: &crate::state::TagFolderNode) -> usize {
            node.tags.len() + node.folders.iter().map(count_rows).sum::<usize>()
        }
        let Some(node) = find_node(&self.state.browser.tag_tree, id) else {
            return column![text("That folder is gone").size(12).color(th::text_dim())]
                .padding(8)
                .width(Length::Fixed(200.0))
                .into();
        };
        let rows = count_rows(&node);
        let confirming = self.state.browser.confirm_remove_folder == Some(id);
        let renaming = self.state.browser.renaming_folder == Some(id);
        let mut col = column![].spacing(0).width(Length::Fixed(200.0));
        if confirming {
            col = col.push(menu_caption(format!(
                "Remove “{}”? Its {rows} row{} lift up",
                node.name,
                if rows == 1 { "" } else { "s" }
            )));
            col = col.push(menu_ctx_item(
                icons::TRASH_2,
                "Remove folder".into(),
                Message::Browser(BrowserMsg::RemoveTagFolder(id)),
            ));
            col = col.push(menu_raw_button(
                row![
                    icons::icon(icons::X).size(13).color(th::text()),
                    text("Cancel").size(13).color(th::text())
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center)
                .into(),
                Message::Browser(BrowserMsg::RequestRemoveTagFolder(id)),
            ));
        } else if renaming {
            col = col.push(menu_caption("RENAME FOLDER".into()));
            col = col.push(
                text_input("Folder name", &self.state.browser.rename_text)
                    .on_input(|value| Message::Browser(BrowserMsg::RenameTextChanged(value)))
                    .on_submit(Message::menu_item(
                        MenuOverlay::ArrangementContext,
                        Message::Browser(BrowserMsg::CommitRename),
                    ))
                    .padding([4, 8])
                    .size(13)
                    .width(Length::Fill),
            );
        } else {
            col = col.push(menu_raw_button(
                row![
                    icons::icon(icons::PENCIL).size(13).color(th::text()),
                    text("Rename").size(13).color(th::text())
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center)
                .into(),
                Message::Browser(BrowserMsg::StartRenameFolder(id)),
            ));
            col = col.push(menu_ctx_item(
                icons::TAG,
                "New tag in folder".into(),
                Message::Browser(BrowserMsg::NewTag {
                    apply_to: Vec::new(),
                    folder: Some(id),
                }),
            ));
            col = col.push(menu_ctx_item(
                icons::FOLDER_PLUS,
                "New subfolder".into(),
                Message::Browser(BrowserMsg::NewTagFolder { parent: Some(id) }),
            ));
            col = col.push(menu_raw_button(
                row![
                    icons::icon(icons::TRASH_2).size(13).color(th::danger()),
                    text("Remove folder").size(13).color(th::text())
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center)
                .into(),
                Message::Browser(BrowserMsg::RequestRemoveTagFolder(id)),
            ));
        }
        col.into()
    }
}
