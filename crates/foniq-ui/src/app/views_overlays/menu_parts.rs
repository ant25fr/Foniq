//! Pieces shared by the context menus and dialogs.

use foniq_core::id::TrackId;
use iced::widget::{
    button, column, container, horizontal_space, row, text,
};
use iced::{Element, Length, Theme};

use crate::domains::arrangement::{ArrangementMsg, AudioSliceMarkers};

use crate::icons;
use crate::message::{MenuOverlay, Message};
use crate::state::ContextMenuTarget;
use crate::theme as th;



pub(super) fn project_track_deletion_list_height(location_count: usize) -> f32 {
    match location_count {
        0 | 1 => 28.0,
        count => (count as f32 * 28.0 + (count - 1) as f32 * 4.0).min(120.0),
    }
}

pub(super) const CONTEXT_MENU_CARD_PADDING: f32 = 8.0;
pub(super) const CONTEXT_MENU_CLIP_WIDTH: f32 = 220.0 + CONTEXT_MENU_CARD_PADDING;

pub(super) fn context_menu_width(target: &ContextMenuTarget) -> f32 {
    match target {
        ContextMenuTarget::Clip { .. } => CONTEXT_MENU_CLIP_WIDTH,
        ContextMenuTarget::TimeSelection { .. }
        | ContextMenuTarget::ArrangementEmpty
        | ContextMenuTarget::ArrangementLane { .. } => {
            crate::app::views_grid_menu::TIMELINE_MENU_WIDTH + CONTEXT_MENU_CARD_PADDING
        }
        ContextMenuTarget::GridChoice { .. }
        | ContextMenuTarget::GridFamily { .. }
        | ContextMenuTarget::AudioClipDetail { .. }
        | ContextMenuTarget::TrackHeader { .. }
        | ContextMenuTarget::LauncherScene { .. }
        | ContextMenuTarget::AutomationClip { .. }
        | ContextMenuTarget::Metronome => 200.0 + CONTEXT_MENU_CARD_PADDING,
        ContextMenuTarget::BrowserEntry { .. }
        | ContextMenuTarget::BrowserTag { .. }
        | ContextMenuTarget::BrowserTagFolder { .. }
        | ContextMenuTarget::BrowserTaggable { .. }
        | ContextMenuTarget::AutomationParam { .. } => 200.0 + CONTEXT_MENU_CARD_PADDING,
    }
}

/// A context-menu row that runs `msg` as-is, leaving the menu open (unlike
/// [`menu_ctx_item`], which dismisses the menu after running).
pub(super) fn menu_raw_button<'a>(content: Element<'a, Message>, msg: Message) -> Element<'a, Message> {
    button(content)
        .on_press(msg)
        .padding([6, 12])
        .width(Length::Fill)
        .style(|_theme: &Theme, status| {
            let bg = match status {
                button::Status::Hovered | button::Status::Pressed => th::bg_hover(),
                _ => th::bg_surface(),
            };
            button::Style {
                background: Some(bg.into()),
                text_color: th::text(),
                border: iced::Border::default(),
                ..Default::default()
            }
        })
        .into()
}

/// A context-menu row that runs `msg` then dismisses the menu.
pub(super) fn menu_ctx_item(icon_char: char, label_text: String, msg: Message) -> Element<'static, Message> {
    menu_raw_button(
        row![
            icons::icon(icon_char).size(13).color(th::text()),
            text(label_text).size(13).color(th::text())
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .into(),
        Message::menu_item(MenuOverlay::ArrangementContext, msg),
    )
}

/// The rows adding a track, below `after` or at the bottom of the list.
pub(super) fn add_track_rows(after: Option<TrackId>) -> [Element<'static, Message>; 2] {
    let message = |midi| {
        Message::Arrangement(match after {
            Some(after) => ArrangementMsg::InsertTrack { after, midi },
            None if midi => ArrangementMsg::AddInstrumentTrack,
            None => ArrangementMsg::AddTrack,
        })
    };
    [
        menu_ctx_item(
            icons::AUDIO_WAVEFORM,
            "Add Audio Track".into(),
            message(false),
        ),
        menu_ctx_item(icons::MUSIC, "Add MIDI Track".into(), message(true)),
    ]
}

/// A "Color" caption plus one swatch per palette entry (rows of 8), each
/// running `make_msg(index)` through the context menu's dismissal wrapper.
/// `current` highlights the active swatch.
pub(super) fn color_swatch_grid(
    current: Option<u8>,
    palette_count: u8,
    color_at: impl Fn(u8) -> iced::Color,
    make_msg: impl Fn(u8) -> Message,
) -> Element<'static, Message> {
    let mut swatch_rows = column![].spacing(4);
    let mut row = row![].spacing(4);
    for index in 0..palette_count {
        let swatch_color = color_at(index);
        let active = current == Some(index);
        let swatch = button(
            container(
                horizontal_space()
                    .width(Length::Fixed(14.0))
                    .height(Length::Fixed(14.0)),
            )
            .style(move |_theme: &Theme| container::Style {
                background: Some(swatch_color.into()),
                border: iced::Border {
                    color: if active { th::text() } else { th::bg_hover() },
                    width: if active { 2.0 } else { 1.0 },
                    radius: 3.0.into(),
                },
                ..Default::default()
            }),
        )
        .on_press(Message::menu_item(
            MenuOverlay::ArrangementContext,
            make_msg(index),
        ))
        .padding(2)
        .style(|_theme: &Theme, status| {
            let bg = match status {
                button::Status::Hovered | button::Status::Pressed => th::bg_hover(),
                _ => iced::Color::TRANSPARENT,
            };
            button::Style {
                background: Some(bg.into()),
                text_color: th::text(),
                border: iced::Border::default(),
                ..Default::default()
            }
        });
        row = row.push(swatch);
        if (index + 1) % 8 == 0 || index + 1 == palette_count {
            swatch_rows = swatch_rows.push(row);
            row = row![].spacing(4);
        }
    }
    column![
        container(text("Color").size(11).color(th::text_dim())).padding([4, 12]),
        swatch_rows,
    ]
    .spacing(4)
    .padding(iced::Padding {
        top: 0.0,
        right: 12.0,
        bottom: 6.0,
        left: 12.0,
    })
    .into()
}

/// A small muted caption row inside a context menu.
pub(super) fn menu_caption(label: String) -> Element<'static, Message> {
    container(
        text(label)
            .size(9.5)
            .font(iced::Font {
                weight: iced::font::Weight::Bold,
                ..iced::Font::DEFAULT
            })
            .color(th::text_muted()),
    )
    .padding([6, 12])
    .width(Length::Fill)
    .into()
}

/// One colour swatch of the tag recolour row; `active` rings it.
pub(super) fn tag_swatch_button(color: iced::Color, active: bool, msg: Message) -> Element<'static, Message> {
    button(
        container(iced::widget::Space::with_width(12.0).height(12.0)).style(
            move |_theme: &Theme| container::Style {
                background: Some(color.into()),
                border: iced::Border {
                    radius: 6.0.into(),
                    color: if active {
                        th::text()
                    } else {
                        iced::Color::TRANSPARENT
                    },
                    width: if active { 2.0 } else { 0.0 },
                },
                ..Default::default()
            },
        ),
    )
    .on_press(msg)
    .padding(2)
    .style(|_theme: &Theme, status| {
        let bg: iced::Background = match status {
            button::Status::Hovered | button::Status::Pressed => th::bg_hover().into(),
            _ => iced::Color::TRANSPARENT.into(),
        };
        button::Style {
            background: Some(bg),
            text_color: th::text(),
            border: iced::Border::default(),
            ..Default::default()
        }
    })
    .into()
}

/// A tag toggle row inside the entry context menu: colour dot, name, and a
/// check when every target item already carries the tag. Raw message, so
/// the menu stays open for several toggles.
pub(super) fn tag_toggle_menu_button(
    name: String,
    color: iced::Color,
    carried: bool,
    msg: Message,
) -> Element<'static, Message> {
    let mut content = row![
        container(iced::widget::Space::with_width(9.0).height(9.0)).style(move |_theme: &Theme| {
            container::Style {
                background: Some(color.into()),
                border: iced::Border {
                    radius: 4.5.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        },),
        text(name).size(13).color(th::text()),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center);
    if carried {
        content = content.push(icons::icon(icons::CHECK).size(12).color(th::accent()));
    }
    menu_raw_button(content.into(), msg)
}

/// The "Convert to MIDI" and "Separate Stems" rows of an audio clip, the
/// same in Arrange and in the clip editor.
pub(super) fn convert_to_midi_entries(
    track_id: TrackId,
    clip_id: foniq_core::id::ClipId,
) -> [(&'static str, Message); 3] {
    use foniq_core::audio_to_midi::Reading;
    let [drums, melody] = [
        ("Convert Drums to MIDI", Reading::Drums),
        ("Convert Melody to MIDI", Reading::Melody),
    ]
    .map(|(label, reading)| {
        let message = Message::ConvertAudioToMidi {
            track_id,
            clip_id,
            reading,
        };
        (label, message)
    });
    [
        drums,
        melody,
        (
            "Separate Stems to New Tracks",
            Message::SeparateStems { track_id, clip_id },
        ),
    ]
}

pub(super) fn track_header_menu(track_id: foniq_core::id::TrackId) -> [(char, &'static str, Message); 1] {
    [(
        icons::TRASH_2,
        "Delete Track",
        Message::remove_track(track_id),
    )]
}

/// Renders a track to audio in its place. Groups, returns and the master
/// have no clips to render, and a frozen track is unfrozen first.
pub(super) fn bounce_menu(
    project: &crate::state::ProjectTracksState,
    track_id: foniq_core::id::TrackId,
) -> Option<(char, &'static str, Message)> {
    project
        .tracks
        .iter()
        .any(|track| track.id == track_id && track.frozen_clip.is_none())
        .then(|| {
            (
                icons::AUDIO_LINES,
                "Bounce In Place",
                Message::BounceTrackInPlace(track_id),
            )
        })
}

/// An Audio track's take lane entries.
pub(super) fn take_menu(
    arrangement: &crate::state::ArrangementState,
    project: &crate::state::ProjectTracksState,
    track_id: foniq_core::id::TrackId,
) -> Vec<(char, &'static str, Message)> {
    use crate::domains::arrangement::ArrangementMsg;
    if !project
        .tracks
        .iter()
        .any(|track| track.id == track_id && !track.kind.is_midi())
    {
        return Vec::new();
    }
    let mut entries = Vec::new();
    let has_takes = arrangement
        .timeline
        .get(track_id)
        .is_some_and(|content| !content.take_lanes.is_empty());
    if has_takes {
        let label = if arrangement.open_take_lanes.contains(&track_id) {
            "Hide Take Lanes"
        } else {
            "Show Take Lanes"
        };
        entries.push((
            icons::AUDIO_WAVEFORM,
            label,
            Message::Arrangement(ArrangementMsg::ToggleTakeLanes(track_id)),
        ));
    }
    let has_selection = arrangement.selected_clips.iter().any(|selected| {
        matches!(selected, crate::state::ArrangementSelection::AudioClip { track_id: of, .. }
            if *of == track_id)
    });
    if has_selection {
        entries.push((
            icons::PLUS,
            "Selection to Take Lane",
            Message::Arrangement(ArrangementMsg::SelectionToTakeLane(track_id)),
        ));
    }
    entries
}

/// The grouping entries of a track or group header's menu: group the
/// selection, move it into this group, move out, or ungroup.
pub(super) fn group_menu(
    project: &crate::state::ProjectTracksState,
    arrangement: &crate::state::ArrangementState,
    track_id: foniq_core::id::TrackId,
) -> Vec<(char, &'static str, Message)> {
    use crate::domains::arrangement::ArrangementMsg;
    let Some(channel) = project.sender(track_id) else {
        return Vec::new();
    };
    let is_track = project.tracks.iter().any(|track| track.id == track_id);
    // Returns take no part in groups.
    if !is_track && !channel.is_group {
        return Vec::new();
    }
    let mut entries = vec![(
        icons::PLUS,
        "Group Tracks",
        Message::Arrangement(ArrangementMsg::GroupSelectedTracks),
    )];
    if channel.is_group {
        if arrangement
            .selected_channels
            .iter()
            .any(|id| *id != track_id)
        {
            entries.push((
                icons::PLUS,
                "Move Selection into Group",
                Message::Arrangement(ArrangementMsg::AddSelectionToGroup(track_id)),
            ));
        }
        entries.push((icons::X, "Ungroup", Message::remove_bus(track_id)));
    }
    if let Some(parent) = channel.output {
        entries.push((
            icons::CHEVRON_UP,
            "Remove from Group",
            Message::Arrangement(ArrangementMsg::RemoveSelectionFromGroup),
        ));
        if !channel.is_group {
            entries.push((icons::X, "Ungroup", Message::remove_bus(parent)));
        }
    }
    entries
}

pub(super) fn drum_rack_slice_choice(
    label: &'static str,
    count: usize,
    selected: bool,
    markers: AudioSliceMarkers,
) -> Element<'static, Message> {
    crate::app::views_dialog::dialog_choice(
        label.into(),
        if count == 0 {
            "No interior slices".into()
        } else {
            format!("{count} slices")
        },
        selected,
        Message::SetDrumRackSliceMarkers(markers),
    )
}

pub(super) fn drum_rack_slice_can_create(slice_count: usize) -> bool {
    slice_count > 0 && slice_count <= foniq_core::track::DRUM_RACK_PAD_COUNT
}

type ControllerKind = std::mem::Discriminant<foniq_core::midi_expression::MidiExpression>;

/// The clip menu's rows clearing `events`: all of them, and each kind on its
/// own when the clip holds more than one.
pub(super) fn clear_controller_entries(
    events: &[foniq_core::midi_expression::ControllerEvent],
) -> Vec<(&'static str, Option<ControllerKind>)> {
    use foniq_core::midi_expression::MidiExpression;
    let kinds: Vec<_> = [
        ("Clear Pitch Bend", MidiExpression::PitchBend(0)),
        ("Clear Mod Wheel", MidiExpression::ModWheel(0)),
        ("Clear Aftertouch", MidiExpression::Pressure(0)),
    ]
    .into_iter()
    .map(|(label, sample)| (label, std::mem::discriminant(&sample)))
    .filter(|(_, kind)| {
        events
            .iter()
            .any(|event| std::mem::discriminant(&event.expression) == *kind)
    })
    .map(|(label, kind)| (label, Some(kind)))
    .collect();
    if kinds.len() < 2 {
        return kinds;
    }
    std::iter::once(("Clear Wheel and Aftertouch", None))
        .chain(kinds)
        .collect()
}

