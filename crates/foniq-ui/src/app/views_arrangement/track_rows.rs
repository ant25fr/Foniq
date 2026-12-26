//! The new-track row, drop cues and group rows of the Arrange view.

use iced::widget::{canvas, column, container, mouse_area, row, text};
use iced::{Element, Length, Theme};

use crate::domains::browser::BrowserMsg;
use crate::domains::view::ViewMsg;
use foniq_core::id::{ClipId, TrackId};

use crate::message::{HeaderDropTarget, Message};
use crate::state::{ContextMenuTarget, TrackPlace};
use crate::theme as th;
use crate::timeline_geometry::TimelineGeometry;
use crate::widgets::group_frame::GroupFrame;
use crate::widgets::group_lane::{GroupLaneWidget, MiniClip};
use crate::widgets::timeline::{LaneGhost, NewTrackLane};
use crate::widgets::track_header::{
    view_group_header, with_resize_edge, GroupHeaderView, TrackHeaderFlags,
};

use super::header_drag::group_row_target;
use super::*;

impl App {
    /// The row under the last track where a drop adds a track, its header
    /// `header_width` wide and its lane laid out by `geometry`.
    pub(in crate::app) fn view_new_track_row(
        &self,
        header_width: f32,
        geometry: TimelineGeometry,
    ) -> Element<'_, Message> {
        let grid = self.state.view.arrange_grid;
        let bpm = self.state.transport.bpm;
        let zone = match self.state.browser.drag_target {
            Some(crate::state::BrowserDropTarget::EmptyArrangement { .. }) => {
                self.state.browser.drop_zone()
            }
            _ => None,
        };
        // Until the drag reaches it, the lane only hints at what it is;
        // once there, its zone says it.
        let hint = match (zone.is_some(), self.state.browser.new_track_kind()) {
            (false, Some(kind)) => kind.label(),
            _ => "",
        };
        let ghost = self.state.browser.new_track_drop_ghost(bpm);
        let header_text = match &ghost {
            Some(ghost) => text(ghost.media.new_track().label())
                .size(11)
                .color(th::text()),
            None => text("+").size(14).color(th::accent()),
        };
        let header = container(header_text)
            .width(Length::Fixed(header_width))
            .height(Length::Fixed(NEW_TRACK_ROW_HEIGHT))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center)
            .style(|_theme: &Theme| container::Style {
                background: Some(th::bg_surface().into()),
                border: iced::Border {
                    color: th::divider(),
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            });
        use crate::widgets::drop_highlight::{drop_highlight, CARD_ZONE_INSET, CARD_ZONE_RADIUS};
        let lane = container(text(hint).size(12).color(th::text_muted()))
            .width(Length::Fill)
            .height(Length::Fixed(NEW_TRACK_ROW_HEIGHT))
            .center_x(Length::Fill)
            .center_y(Length::Fixed(NEW_TRACK_ROW_HEIGHT));
        let lane: Element<'_, Message> = match ghost {
            Some(ghost) => new_track_lane(&ghost, geometry),
            None => drop_highlight(lane.into(), zone, CARD_ZONE_RADIUS, CARD_ZONE_INSET),
        };
        row![
            new_track_gutter_area(header, grid, geometry),
            new_track_drop_area(lane, grid, geometry),
        ]
        .height(Length::Fixed(NEW_TRACK_ROW_HEIGHT))
        .into()
    }

    /// The space under the new-track row, which takes a drop as the row
    /// does, the lane at the pointer's beat and the gutter `header_width`
    /// wide under the headers at the lane's start.
    pub(in crate::app) fn view_new_track_space(
        &self,
        header_width: f32,
        geometry: TimelineGeometry,
    ) -> Element<'_, Message> {
        let space = iced::widget::Space::new(Length::Fill, Length::Fill);
        if self.state.browser.drag_source.is_none() {
            return space.into();
        }
        let grid = self.state.view.arrange_grid;
        row![
            new_track_gutter_area(
                iced::widget::Space::new(Length::Fixed(header_width), Length::Fill),
                grid,
                geometry,
            ),
            new_track_drop_area(space, grid, geometry),
        ]
        .height(Length::Fill)
        .into()
    }
}

/// `content` taking a drop for a new track at the beat under the pointer,
/// its left edge where `geometry` starts.
pub(super) fn new_track_drop_area<'a>(
    content: impl Into<Element<'a, Message>>,
    grid: crate::state::GridConfig,
    geometry: TimelineGeometry,
) -> Element<'a, Message> {
    new_track_drop(
        content,
        crate::domains::desktop_pointer::PointerTarget::NewTrackRow,
        move |x| grid.snap_beat(geometry.x_to_beat(x), geometry.pixels_per_beat()),
    )
}

/// `content` under the track headers taking a drop for a new track at the
/// beat where the lane starts.
pub(super) fn new_track_gutter_area<'a>(
    content: impl Into<Element<'a, Message>>,
    grid: crate::state::GridConfig,
    geometry: TimelineGeometry,
) -> Element<'a, Message> {
    let beat = grid.snap_beat(geometry.x_to_beat(0.0), geometry.pixels_per_beat());
    new_track_drop(
        content,
        crate::domains::desktop_pointer::PointerTarget::NewTrackGutter,
        move |_| beat,
    )
}

/// `content` tagged `target`, taking a drop for a new track at the beat
/// `beat_at` gives for the pointer's x.
pub(super) fn new_track_drop<'a>(
    content: impl Into<Element<'a, Message>>,
    target: crate::domains::desktop_pointer::PointerTarget,
    beat_at: impl Fn(f32) -> f64 + 'a,
) -> Element<'a, Message> {
    let area = mouse_area(content)
        .on_move(move |point| {
            Message::Browser(BrowserMsg::DragHoverEmptyArrangement {
                beat: beat_at(point.x).max(0.0),
            })
        })
        .on_exit(Message::Browser(BrowserMsg::LeaveDragTarget(
            crate::state::BrowserDropTarget::EmptyArrangement { beat: 0.0 },
        )))
        .on_release(Message::DropSampleOnEmptyArrangement);
    super::desktop_pointer::drop_target(area, target)
}

/// The lane of the track a drop adds, with `ghost` in it.
pub(super) fn new_track_lane<'a>(
    ghost: &DropGhost<'_>,
    geometry: TimelineGeometry,
) -> Element<'a, Message> {
    let lane = canvas(NewTrackLane {
        ghost: LaneGhost::new(ghost, geometry.pixels_per_beat()),
        geometry,
    })
    .width(Length::Fill)
    .height(Length::Fixed(NEW_TRACK_ROW_HEIGHT));
    crate::widgets::help::help(lane, crate::i18n::tr(super::area_help::NEW_TRACK_LANE))
}

/// `row` with a line along `edge` marking where a dragged header would land.
/// The stack stays without a line, so the row keeps its widgets' state.
pub(super) fn drop_line<'a>(
    row: impl Into<Element<'a, Message>>,
    edge: Option<iced::alignment::Vertical>,
    height: Length,
) -> Element<'a, Message> {
    let line: Element<'a, Message> = match edge {
        Some(edge) => container(
            container(iced::widget::Space::new(
                Length::Fill,
                Length::Fixed(DROP_LINE_HEIGHT),
            ))
            .style(|_theme: &Theme| container::Style {
                background: Some(th::accent().into()),
                ..Default::default()
            }),
        )
        .height(height)
        .align_y(edge)
        .into(),
        None => iced::widget::Space::new(Length::Shrink, Length::Shrink).into(),
    };
    iced::widget::stack![row.into(), line].into()
}

/// `header` outlined while a dragged header would land on it.
pub(super) fn drop_cue<'a>(
    header: impl Into<Element<'a, Message>>,
    shown: bool,
) -> Element<'a, Message> {
    let header = header.into();
    if !shown {
        return header;
    }
    container(header)
        .padding(2)
        .style(|_theme: &Theme| container::Style {
            background: Some(th::accent().into()),
            ..Default::default()
        })
        .into()
}

/// The Clips of every track under `group`, one row a track, as the group's
/// lane summarises them.
pub(super) fn group_clip_rows(
    project: &crate::state::ProjectTracksState,
    timeline: &crate::state::TimelineEditorState,
    group: TrackId,
    samples_per_beat: f64,
    recording: impl Fn(TrackId) -> Option<(f64, f64)>,
) -> Vec<Vec<MiniClip>> {
    project
        .tracks
        .iter()
        .filter(|track| project.ancestors(track.id).contains(&group))
        .map(|track| {
            // The take being recorded, in the recording colour.
            let take = recording(track.id).map(|(start_beats, length_beats)| MiniClip {
                start_beats,
                length_beats,
                color: th::danger(),
            });
            let Some(content) = timeline.timeline.get(track.id) else {
                return take.into_iter().collect();
            };
            let color = |own: Option<u8>| {
                let color = th::track_color(own.unwrap_or(track.color_index));
                if track.mute {
                    th::with_alpha(color, 0.35)
                } else {
                    color
                }
            };
            // A frozen track shows the audio it plays alone.
            let shown = |id: ClipId| track.frozen_clip.is_none_or(|frozen| frozen == id);
            let audio = content
                .clips
                .iter()
                .filter(|clip| shown(clip.id) && samples_per_beat > 0.0)
                .map(|clip| MiniClip {
                    start_beats: clip.position as f64 / samples_per_beat,
                    length_beats: clip.duration as f64 / samples_per_beat,
                    color: color(clip.color_index),
                });
            let notes = content
                .note_clips
                .iter()
                .filter(|clip| shown(clip.id))
                .map(|clip| MiniClip {
                    start_beats: clip.position_beats,
                    length_beats: clip.duration_beats,
                    color: color(clip.color_index),
                });
            audio.chain(notes).chain(take).collect()
        })
        .collect()
}

impl App {
    /// Where the take being recorded on `track` sits, in beats.
    pub(in crate::app) fn recording_span(&self, track: TrackId) -> Option<(f64, f64)> {
        let samples_per_beat = self.state.transport.samples_per_beat();
        let audio = self
            .state
            .audio_recording
            .arrange_preview_for_track(track)
            .filter(|_| samples_per_beat > 0.0)
            .map(|preview| {
                (
                    preview.position as f64 / samples_per_beat,
                    preview.duration as f64 / samples_per_beat,
                )
            });
        audio.or_else(|| {
            self.state
                .midi_recording
                .preview(self.state.transport.position_beats())
                .filter(|take| take.track == track)
                .map(|take| (take.position_beats, take.duration_beats))
        })
    }

    /// The bands beside the row of `id`.
    pub(in crate::app) fn group_frame(&self, id: TrackId) -> GroupFrame {
        let project = &self.state.project_tracks;
        let bands = project
            .ancestors(id)
            .iter()
            .rev()
            .filter_map(|&group| project.find(group))
            .map(|group| th::track_color(group.color_index))
            .collect();
        GroupFrame {
            bands,
            closing: project.groups_ending_at(id),
        }
    }

    /// A group's row with its automation lanes under it.
    pub(in crate::app) fn push_group_row<'a>(
        &'a self,
        rows: iced::widget::Column<'a, Message>,
        timeline: &'a crate::state::TimelineEditorState,
        group: TrackId,
    ) -> iced::widget::Column<'a, Message> {
        let mut block = column![self.view_group_row(timeline, group)];
        let bus = self
            .state
            .project_tracks
            .buses
            .iter()
            .find(|b| b.id == group);
        block = match bus {
            Some(bus) if self.state.automation_ui.expanded.contains(&group) => {
                // A group's own lanes carry its band too.
                let color = th::track_color(bus.color_index);
                let mut frame = self.group_frame(group);
                frame.bands.push(color);
                if bus.folded {
                    frame.closing = 0;
                }
                self.push_automation_lanes(block, timeline, bus, color, &frame)
            }
            _ => block,
        };
        let height = self.group_row_height(timeline, group);
        rows.push(self.header_drag_row(block, group, height, group_row_target))
    }

    /// A row of the track list, `height` tall, which a dragged header can be
    /// dropped on; `target` says where from the pointer's height in it.
    pub(in crate::app) fn header_drag_row<'a>(
        &self,
        row: impl Into<Element<'a, Message>>,
        id: TrackId,
        height: f32,
        target: fn(TrackId, f32, f32) -> HeaderDropTarget,
    ) -> iced::widget::MouseArea<'a, Message> {
        let edge = match self.header_drop_on(Some(id)) {
            Some(HeaderDropTarget::Place(TrackPlace::Before(_))) => {
                Some(iced::alignment::Vertical::Top)
            }
            Some(HeaderDropTarget::Place(TrackPlace::After(_))) => {
                Some(iced::alignment::Vertical::Bottom)
            }
            _ => None,
        };
        let mut area = mouse_area(drop_line(row, edge, Length::Fixed(height)));
        if self.dragging_header() {
            area = area
                .on_move(move |point| Message::HeaderDragOver(target(id, point.y, height)))
                .on_exit(Message::HeaderDragLeft(Some(id)));
        }
        if self.header_drag_travelled() {
            area = area.interaction(iced::mouse::Interaction::Grabbing);
        }
        area
    }

    /// `space` under the track list, where a dragged header goes to the end.
    pub(in crate::app) fn header_drag_end<'a>(
        &self,
        space: Element<'a, Message>,
    ) -> Element<'a, Message> {
        let end = HeaderDropTarget::Place(TrackPlace::End);
        let edge =
            (self.header_drop_on(None) == Some(end)).then_some(iced::alignment::Vertical::Top);
        let mut area = mouse_area(drop_line(space, edge, Length::Fill));
        if self.dragging_header() {
            area = area
                .on_move(move |_| Message::HeaderDragOver(end))
                .on_exit(Message::HeaderDragLeft(None));
        }
        area.into()
    }

    /// How much room a group's row takes, open automation lanes included.
    pub(in crate::app) fn group_row_height(
        &self,
        timeline: &crate::state::TimelineEditorState,
        group: TrackId,
    ) -> f32 {
        let lanes = if self.state.automation_ui.expanded.contains(&group) {
            self.automation_rows_height(timeline, group)
        } else {
            0.0
        };
        self.state.track_heights.height(group).pixels() + lanes
    }

    /// A group's row: a header like a track's, beside its tracks' Clips in
    /// miniature.
    pub(in crate::app) fn view_group_row<'a>(
        &'a self,
        timeline: &'a crate::state::TimelineEditorState,
        group: TrackId,
    ) -> Element<'a, Message> {
        let project = &self.state.project_tracks;
        let Some(bus) = project.buses.iter().find(|bus| bus.id == group) else {
            return column![].into();
        };
        let selected = timeline.selected_track == Some(group)
            || self.state.arrangement.selected_channels.contains(&group);
        let height = self.state.track_heights.height(group).pixels();
        let mut frame = self.group_frame(group);
        // An open group's rows go on below it.
        if !bus.folded || self.state.automation_ui.expanded.contains(&group) {
            frame.closing = 0;
        }
        let header = view_group_header(
            bus,
            GroupHeaderView {
                flags: TrackHeaderFlags {
                    selected,
                    editing_name: self.state.view.editing_track_name == Some(group),
                    automation_open: self.state.automation_ui.expanded.contains(&group),
                    hovered: self.state.view.hovered_track_header == Some(group),
                    indent: frame.indent(),
                    heard_gain: Some(self.heard_gain(bus)),
                },
                clipped: self.track_clipped(group, std::time::Instant::now()),
                peaks: self
                    .track_meter_peaks
                    .get(&group)
                    .copied()
                    .unwrap_or_default(),
            },
            &self.state.view.edit_name_text,
        );
        let header = with_resize_edge(
            header,
            group,
            self.state.track_heights.resizing() == Some(group),
        );
        let menu = Message::View(ViewMsg::ShowContextMenu {
            x: crate::domains::view::AT_POINTER,
            y: crate::domains::view::AT_POINTER,
            target: ContextMenuTarget::TrackHeader { track_id: group },
        });
        let joining = self.header_drop_on(Some(group)) == Some(HeaderDropTarget::Into(group));
        let header =
            mouse_area(drop_cue(frame.around(header), joining)).on_right_press(menu.clone());
        let lane = canvas(GroupLaneWidget {
            group,
            rows: group_clip_rows(
                project,
                timeline,
                group,
                self.state.transport.samples_per_beat(),
                |track| self.recording_span(track),
            ),
            geometry: TimelineGeometry::from_zoom(
                self.state.view.viewport.zoom_level,
                self.state.view.viewport.scroll_offset_beats,
            ),
            playhead_beats: self.state.transport.position_beats(),
            selected,
            meter: self.state.transport.meter,
            // A selection drawn on the ruler covers every lane; one drawn on
            // a track shows on the groups holding it.
            time_selection: (timeline.time_selection_active
                && timeline
                    .time_selection_track
                    .is_none_or(|track| project.ancestors(track).contains(&group)))
            .then_some((timeline.selection_start_beats, timeline.selection_end_beats)),
            wheel_zoom: self.wheel_zoom(),
        })
        .width(Length::Fill)
        .height(Length::Fixed(height));
        let lane = crate::widgets::help::help(lane, crate::i18n::tr(super::area_help::GROUP_LANE));
        row![header, mouse_area(lane).on_right_press(menu)]
            .height(Length::Fixed(height))
            .into()
    }
}

#[cfg(test)]
mod group_lane_rows_tests {
    use super::*;
    use crate::state::{ProjectTrack, UiClip};

    #[test]
    pub(in crate::app) fn a_group_closes_under_its_last_track_and_nested_groups_close_together() {
        let mut app = super::super::test_support::app();
        let channel = |name: &str, color| ProjectTrack::new(TrackId::new(), name.into(), color);
        let (mut outer, mut inner) = (channel("Outer", 1), channel("Inner", 2));
        outer.is_group = true;
        inner.is_group = true;
        inner.output = Some(outer.id);
        let (mut first, mut last) = (channel("A", 3), channel("B", 4));
        first.output = Some(outer.id);
        last.output = Some(inner.id);
        let outside = channel("C", 5);
        let ids = [first.id, last.id, outside.id, inner.id];
        let project = std::sync::Arc::make_mut(&mut app.state.project_tracks);
        project.tracks.extend([first, last, outside]);
        project.buses.extend([outer, inner]);

        let frames = ids.map(|id| app.group_frame(id));

        assert_eq!(frames[0].bands, [th::track_color(1)]);
        assert_eq!(frames[0].closing, 0);
        assert_eq!(frames[1].bands, [th::track_color(1), th::track_color(2)]);
        assert_eq!(frames[1].closing, 2);
        assert!(frames[2].bands.is_empty());
        // The inner group, folded, would end the outer one.
        assert_eq!(frames[3].closing, 1);
    }

    #[test]
    pub(in crate::app) fn a_group_lane_shows_one_row_per_track_with_its_clips_in_place() {
        let mut app = super::super::test_support::app();
        let mut group = ProjectTrack::new(TrackId::new(), "Group 1".into(), 0);
        group.is_group = true;
        let group_id = group.id;
        let mut kick = ProjectTrack::new(TrackId::new(), "Kick".into(), 1);
        let mut bass = ProjectTrack::new(TrackId::new(), "Bass".into(), 2);
        let outside = ProjectTrack::new(TrackId::new(), "Vox".into(), 3);
        kick.output = Some(group_id);
        bass.output = Some(group_id);
        let kick_id = kick.id;
        let project = std::sync::Arc::make_mut(&mut app.state.project_tracks);
        project.tracks.extend([kick, bass, outside]);
        project.buses.push(group);
        let mut clip = UiClip::test_clip(2_000, 1_000);
        clip.color_index = Some(5);
        app.state.arrange_content_mut(kick_id).clips.push(clip);

        let rows = group_clip_rows(
            &app.state.project_tracks,
            &app.state.arrangement,
            group_id,
            1_000.0,
            |_| None,
        );

        assert_eq!(
            rows,
            [
                vec![MiniClip {
                    start_beats: 2.0,
                    length_beats: 1.0,
                    color: th::track_color(5),
                }],
                Vec::new(),
            ]
        );
    }
}
