//! Drum Rack slice, bounce and track deletion dialogs.

use iced::widget::{
    button, center, column, container, horizontal_space, row, text,
};
use iced::{Element, Length, Theme};

use crate::domains::arrangement::AudioSliceMarkers;

use crate::message::Message;
use crate::theme as th;
use crate::widgets::quiet_scroll;

use super::*;


impl App {
    pub(in crate::app) fn view_drum_rack_slice_overlay(&self) -> Element<'_, Message> {
        let Some(dialog) = self.state.view.drum_rack_slice_dialog else {
            return iced::widget::Space::new(Length::Shrink, Length::Shrink).into();
        };
        let clip = self
            .timeline_content_at(dialog.location, dialog.track_id)
            .and_then(|content| content.clips.iter().find(|clip| clip.id == dialog.clip_id));
        let transient_count = clip.map_or(0, |clip| {
            crate::domains::arrangement::slice_region_count(clip, AudioSliceMarkers::Transients)
        });
        let warp_count = clip.map_or(0, |clip| {
            crate::domains::arrangement::slice_region_count(clip, AudioSliceMarkers::Warp)
        });
        let selected_count = match dialog.markers {
            AudioSliceMarkers::Transients => transient_count,
            AudioSliceMarkers::Warp => warp_count,
        };
        let pad_count = foniq_core::track::DRUM_RACK_PAD_COUNT;
        let bank_size = foniq_core::track::DRUM_RACK_BANK_SIZE;
        let bank_count = foniq_core::track::DRUM_RACK_BANK_COUNT;
        let can_create = drum_rack_slice_can_create(selected_count);
        let guidance = if selected_count == 0 {
            "This marker type has no interior slices.".to_string()
        } else if selected_count > pad_count {
            format!(
                "{selected_count} slices exceed the {pad_count}-pad rack. Use fewer markers or choose Warp markers."
            )
        } else {
            let used_banks = selected_count.div_ceil(bank_size);
            format!("{selected_count} slices will use {used_banks} of {bank_count} pad banks.")
        };
        let cancel = button(text("Cancel").size(12).color(th::text()))
            .on_press(Message::CancelDrumRackSlice)
            .padding([7, 14]);
        let create = button(text("Create Drum Rack").size(12).color(th::bg_dark()))
            .on_press_maybe(can_create.then_some(Message::ConfirmDrumRackSlice))
            .padding([7, 14])
            .style(move |_theme: &Theme, status| {
                let background = if !can_create {
                    th::text_muted()
                } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    th::accent_dim()
                } else {
                    th::accent()
                };
                button::Style {
                    background: Some(background.into()),
                    text_color: th::bg_dark(),
                    border: iced::Border {
                        radius: 3.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            });
        let card = column![
            text("Slice to Drum Rack").size(18).color(th::text()),
            text("Choose which timing markers become pads.")
                .size(11)
                .color(th::text_dim()),
            row![
                drum_rack_slice_choice(
                    "Transient markers",
                    transient_count,
                    dialog.markers == AudioSliceMarkers::Transients,
                    AudioSliceMarkers::Transients,
                ),
                drum_rack_slice_choice(
                    "Warp markers",
                    warp_count,
                    dialog.markers == AudioSliceMarkers::Warp,
                    AudioSliceMarkers::Warp,
                ),
            ]
            .spacing(8),
            text(guidance).size(11).color(if can_create {
                th::text_dim()
            } else {
                th::danger()
            }),
            text("A MIDI clip will be created to reconstruct the original rhythm.")
                .size(10)
                .color(th::text_muted()),
            row![horizontal_space(), cancel, create]
                .spacing(8)
                .align_y(iced::Alignment::Center),
        ]
        .spacing(12);
        crate::app::views_dialog::dialog_overlay(card, 440.0, Message::CancelDrumRackSlice)
    }

    /// Says what a bounce in place takes away from Perform before it runs.
    pub(in crate::app) fn view_bounce_confirm_overlay(
        &self,
        track_id: foniq_core::id::TrackId,
    ) -> Element<'_, Message> {
        let name = self
            .state
            .project_tracks
            .find(track_id)
            .map_or("Missing Project Track", |track| track.name.as_str());
        let clips = self.perform_clips_of(track_id);
        let cancel = button(text("Cancel").size(12).color(th::text()))
            .on_press(Message::CancelBounceInPlace)
            .padding([7, 14]);
        let bounce = button(text("Bounce In Place").size(12).color(th::bg_dark()))
            .on_press(Message::ConfirmBounceInPlace)
            .padding([7, 14])
            .style(|_theme: &Theme, status| button::Style {
                background: Some(
                    if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                        th::blend(th::danger(), th::text(), 0.18)
                    } else {
                        th::danger()
                    }
                    .into(),
                ),
                text_color: th::bg_dark(),
                border: iced::Border::default(),
                ..Default::default()
            });
        let card = column![
            text(format!("Bounce {name} in place?"))
                .shaping(crate::typography::USER_TEXT_SHAPING)
                .size(18)
                .color(th::text()),
            text("The audio track that replaces it holds the Arrange only. This removes:")
                .size(11)
                .color(th::text_dim()),
            text(format!("Perform Clips: {clips}"))
                .size(12)
                .color(th::text()),
            text("Undo restores them.").size(10).color(th::text_dim()),
            row![horizontal_space(), cancel, bounce].spacing(8),
        ]
        .spacing(12);
        crate::app::views_dialog::dialog_overlay(card, 440.0, Message::CancelBounceInPlace)
    }

    pub(in crate::app) fn view_track_deletion_overlay(&self) -> Element<'_, Message> {
        let Some(track_id) = self.state.arrangement.pending_project_track_deletion else {
            return iced::widget::Space::new(Length::Shrink, Length::Shrink).into();
        };
        let track_name = self
            .state
            .project_tracks
            .find(track_id)
            .map(|track| track.name.as_str())
            .unwrap_or("Missing Project Track");
        let locations = self
            .state
            .perform
            .sections
            .track_content_locations(&self.state.arrangement.timeline, track_id);
        let location_list_height = project_track_deletion_list_height(locations.len());
        let mut location_list = column![].spacing(4);
        if locations.is_empty() {
            location_list = location_list.push(
                text("No authored timeline content")
                    .size(11)
                    .color(th::text_dim()),
            );
        } else {
            for location in locations {
                let label = match location {
                    crate::domains::perform::TimelineContentLocation::Arrange => "Arrange".into(),
                    crate::domains::perform::TimelineContentLocation::Section { slot, name } => {
                        format!("Section {:02} · {name}", slot + 1)
                    }
                };
                location_list = location_list.push(
                    container(
                        row![
                            container(horizontal_space())
                                .width(Length::Fixed(3.0))
                                .height(Length::Fixed(14.0))
                                .style(|_theme: &Theme| container::Style {
                                    background: Some(th::danger().into()),
                                    ..Default::default()
                                }),
                            text(label)
                                .shaping(crate::typography::USER_TEXT_SHAPING)
                                .size(11)
                                .color(th::text())
                        ]
                        .spacing(8)
                        .align_y(iced::Alignment::Center),
                    )
                    .padding([5, 8])
                    .width(Length::Fill)
                    .style(|_theme: &Theme| container::Style {
                        background: Some(th::bg_elevated().into()),
                        border: iced::Border {
                            color: th::border(),
                            width: 1.0,
                            radius: 3.0.into(),
                        },
                        ..Default::default()
                    }),
                );
            }
        }
        let cancel = button(text("Cancel").size(12).color(th::text()))
            .on_press(Message::Arrangement(
                crate::domains::arrangement::ArrangementMsg::CancelRemoveTrack,
            ))
            .padding([7, 14]);
        let remove = button(text("Delete Project Track").size(12).color(th::bg_dark()))
            .on_press(Message::Arrangement(
                crate::domains::arrangement::ArrangementMsg::ConfirmRemoveTrack(track_id),
            ))
            .padding([7, 14])
            .style(|_theme: &Theme, status| button::Style {
                background: Some(
                    if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                        th::blend(th::danger(), th::text(), 0.18)
                    } else {
                        th::danger()
                    }
                    .into(),
                ),
                text_color: th::bg_dark(),
                border: iced::Border::default(),
                ..Default::default()
            });
        let card = container(
            column![
                text(format!("Delete {track_name}?"))
                    .shaping(crate::typography::USER_TEXT_SHAPING)
                    .font(crate::typography::PERFORM_DISPLAY)
                    .size(18)
                    .color(th::text()),
                text("This Project Track is shared. Its channel, devices, and authored content will be removed from:")
                    .size(11)
                    .color(th::text_dim()),
                quiet_scroll::vertical(location_list).height(Length::Fixed(location_list_height)),
                text("One Undo restores the Track and every listed location.")
                    .size(10)
                    .color(th::text_dim()),
                row![horizontal_space(), cancel, remove].spacing(8),
            ]
            .spacing(12),
        )
        .padding(20)
        .width(Length::Fixed(440.0))
        .style(|_theme: &Theme| container::Style {
            background: Some(th::bg_surface().into()),
            border: iced::Border {
                color: th::border_light(),
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        });
        container(center(card))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_theme: &Theme| container::Style {
                background: Some(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.62).into()),
                ..Default::default()
            })
            .into()
    }
}
