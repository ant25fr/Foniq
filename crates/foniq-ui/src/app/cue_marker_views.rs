//! The cue marker row of Arrange and the project key field of the transport.

use foniq_core::scale::{Scale, ScaleKind, ROOT_NAMES};
use iced::widget::{button, canvas, column, container, pick_list, row, text, text_input};
use iced::{Alignment, Element, Length};

use crate::domains::cue_markers::{standing_at, CueMarkerCtx, CueMarkerMsg};
use crate::domains::transport::TransportMsg;
use crate::message::Message;
use crate::theme as th;
use crate::widgets::timeline::{MarkerLaneWidget, MARKER_LANE_HEIGHT};
use crate::widgets::track_header::TRACK_HEADER_TOTAL_WIDTH;

use super::views_control_bar_style as style;
use super::*;

/// Wide enough for the longest scale name, so choosing a key never moves the
/// rest of the control bar.
const KEY_MENU_WIDTH: f32 = 104.0;

/// An entry of the key menu, which sets the root or the scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyChoice {
    /// The key as the closed menu reads it.
    Shown(Option<Scale>),
    NoKey,
    Root(u8),
    Kind(ScaleKind),
}

impl KeyChoice {
    /// The key after choosing this entry.
    fn applied_to(self, key: Option<Scale>) -> Option<Scale> {
        match self {
            Self::Shown(_) => key,
            Self::NoKey => None,
            Self::Root(root) => Some(Scale {
                root,
                kind: key.map(|key| key.kind).unwrap_or_default(),
            }),
            Self::Kind(kind) => key.map(|key| Scale { kind, ..key }),
        }
    }
}

/// A scale name short enough to follow its root.
fn short_kind(kind: ScaleKind) -> &'static str {
    match kind {
        ScaleKind::Major => "Maj",
        ScaleKind::Minor => "Min",
        ScaleKind::HarmonicMinor => "Harm min",
        ScaleKind::MelodicMinor => "Mel min",
        ScaleKind::Dorian => "Dorian",
        ScaleKind::Phrygian => "Phrygian",
        ScaleKind::Lydian => "Lydian",
        ScaleKind::Mixolydian => "Mixolyd",
        ScaleKind::Locrian => "Locrian",
        ScaleKind::MajorPentatonic => "Maj pent",
        ScaleKind::MinorPentatonic => "Min pent",
        ScaleKind::Blues => "Blues",
        ScaleKind::Chromatic => "Chrom.",
    }
}

impl std::fmt::Display for KeyChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let root_name = |root: u8| ROOT_NAMES[usize::from(root % 12)];
        match self {
            Self::Shown(None) => f.write_str("None"),
            Self::Shown(Some(key)) => {
                write!(f, "{} {}", root_name(key.root), short_kind(key.kind))
            }
            Self::NoKey => f.write_str("No key"),
            Self::Root(root) => f.write_str(root_name(*root)),
            Self::Kind(kind) => kind.fmt(f),
        }
    }
}

impl App {
    /// How the playhead gets to a marker: at once when stopped, otherwise on
    /// the boundary chosen for jumps.
    pub(super) fn marker_jump_to(&self, beat: f64) -> TransportMsg {
        let playhead = self.cue_marker_ctx().playhead_beats;
        self.state
            .marker_jump
            .boundary(playhead, &self.state.transport.meter)
            .filter(|_| self.state.transport.is_playing())
            .map_or(TransportMsg::SeekToBeat(beat), |at| {
                TransportMsg::QueueJump { at, to: beat }
            })
    }

    /// What cue marker edits need to know about the playhead.
    pub(super) fn cue_marker_ctx(&self) -> CueMarkerCtx {
        let playhead_beats = self.state.transport.position_beats();
        let pixels_per_beat = self.state.view.viewport.geometry().pixels_per_beat();
        CueMarkerCtx {
            playhead_beats,
            set_beats: self
                .state
                .view
                .arrange_grid
                .snap_beat(playhead_beats, pixels_per_beat)
                .max(0.0),
        }
    }

    pub(super) fn view_marker_row(
        &self,
        zoom_level: f32,
        scroll_offset_beats: f64,
    ) -> Element<'_, Message> {
        let markers = &self.state.project_tracks.cue_markers;
        let small = |label: &'static str, message: CueMarkerMsg, says: &'static str| {
            crate::widgets::help::help(
                button(text(label).size(10))
                    .on_press(Message::CueMarker(message))
                    .padding([1, 5])
                    .style(crate::widgets::control_style::style(None)),
                says,
            )
        };
        let standing = standing_at(markers, self.cue_marker_ctx()).is_some();
        let mut controls = row![
            small("<", CueMarkerMsg::Previous, "Go to the marker before"),
            small(
                if standing { "Del" } else { "Set" },
                CueMarkerMsg::Toggle,
                if standing {
                    "Remove the marker at the playhead"
                } else {
                    "Place a marker at the playhead"
                },
            ),
            small(">", CueMarkerMsg::Next, "Go to the marker after"),
        ]
        .spacing(3)
        .align_y(Alignment::Center);
        let selected = self
            .state
            .cue_marker_selected
            .and_then(|id| markers.get(id));
        if let Some(marker) = selected {
            let shown = self
                .state
                .cue_marker_name
                .as_deref()
                .unwrap_or(&marker.name);
            controls = controls.push(
                text_input("Marker name", shown)
                    .on_input(|value| Message::CueMarker(CueMarkerMsg::NameTyped(value)))
                    .on_submit(Message::CueMarker(CueMarkerMsg::NameEntered))
                    .size(10)
                    .padding([1, 4])
                    .width(Length::Fill),
            );
        }
        let header = container(controls)
            .padding([0, 8])
            .width(Length::Fixed(TRACK_HEADER_TOTAL_WIDTH))
            .height(Length::Fixed(MARKER_LANE_HEIGHT))
            .align_y(iced::alignment::Vertical::Center)
            .style(|_| container::Style {
                background: Some(th::bg_surface().into()),
                ..Default::default()
            });
        let lane = canvas(MarkerLaneWidget {
            markers: markers.as_slice().to_vec(),
            selected: self.state.cue_marker_selected,
            zoom_level,
            scroll_offset_beats,
            grid: self.state.view.arrange_grid,
        })
        .width(Length::Fill)
        .height(Length::Fixed(MARKER_LANE_HEIGHT));
        row![header, lane].into()
    }

    /// The project's key, its root and scale chosen from one menu.
    pub(super) fn view_key_field(&self) -> Element<'_, Message> {
        let key = self.state.project_tracks.key;
        let mut choices: Vec<KeyChoice> = std::iter::once(KeyChoice::NoKey)
            .chain((0..12).map(KeyChoice::Root))
            .collect();
        if key.is_some() {
            choices.extend(ScaleKind::ALL.map(KeyChoice::Kind));
        }
        let menu = pick_list(choices, Some(KeyChoice::Shown(key)), move |choice| {
            Message::SetProjectKey(choice.applied_to(key))
        })
        .text_size(12)
        .padding([1, 4])
        .width(Length::Fixed(KEY_MENU_WIDTH))
        .style(style::group_pick_list)
        .menu_style(style::group_pick_list_menu);
        container(
            column![menu, style::display_label("KEY", th::text_dim())]
                .spacing(1)
                .align_x(Alignment::Center),
        )
        .padding([0, 4])
        .center_y(Length::Fill)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_menu_changes_the_root_or_the_scale_alone() {
        let d_major = KeyChoice::Root(2).applied_to(None);
        assert_eq!(d_major.map(|key| key.root), Some(2));
        let d_minor = KeyChoice::Kind(ScaleKind::Minor).applied_to(d_major);
        assert_eq!(KeyChoice::Shown(d_minor).to_string(), "D Min");
        assert_eq!(
            KeyChoice::Root(7).applied_to(d_minor).map(|key| key.kind),
            Some(ScaleKind::Minor)
        );
        assert_eq!(KeyChoice::NoKey.applied_to(d_minor), None);
        assert_eq!(KeyChoice::Kind(ScaleKind::Blues).applied_to(None), None);
    }
}
