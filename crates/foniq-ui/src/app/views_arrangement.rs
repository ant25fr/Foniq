//! Arrangement workspace view: track lanes, clip canvases, per-track
//! automation lanes, and the minimap.
//! Split from views_shell.rs; inherent methods on [`super::App`].

use std::collections::HashSet;

use iced::widget::{
    button, canvas, center, column, container, horizontal_space, mouse_area, row, text,
};
use iced::{Element, Length, Theme};

use crate::domains::browser::BrowserMsg;
use crate::domains::timeline_editor::TimelineEditorAdapter;
use crate::domains::view::ViewMsg;
use foniq_core::id::{ClipId, TrackId};

use crate::icons;
use crate::message::Message;
use crate::state::{ArrangementSelection, ContextMenuTarget, TrackTimelineContent, UiNoteClip};
use crate::theme as th;
use crate::timeline_geometry::TimelineGeometry;
use crate::timeline_snap::SnapTargets;
use crate::widgets::arrange_corner::{arrange_corner, arrangement_size_labels, song_length_label};
use crate::widgets::group_frame::GroupFrame;
use crate::widgets::quiet_scroll;
use crate::widgets::timeline::{
    build_row_spans, ArrangementMinimap, LaneGhost, MinimapTrack, RulerWidget, TimeRulerWidget,
    TimelineClip, TrackClipCanvas, ARRANGE_RULER_HEIGHT, MARKER_LANE_HEIGHT, OVERVIEW_HEIGHT,
    TIME_RULER_HEIGHT,
};
use crate::widgets::track_header::{
    view_editable_channel_name, view_track_header, with_resize_edge, ChannelNameStyle,
    TrackHeaderFlags, TrackHeaderRecordingView, TRACK_HEADER_TOTAL_WIDTH,
};

use super::header_drag::track_row_target;
use super::*;
use crate::domains::browser::DragMedia;
use crate::domains::drop_ghost::DropGhost;

/// Thickness of the line marking where a dragged header would land.
const DROP_LINE_HEIGHT: f32 = 2.0;

/// The height of the row where a drop adds a track.
const NEW_TRACK_ROW_HEIGHT: f32 = 54.0;

/// Expanded return or master automation scrolls inside this cap so the
/// pinned footer can never squeeze the track list out of the window.
const CHANNEL_FOOTER_MAX_HEIGHT: f32 = 240.0;

/// The height of one return or master channel row in the pinned footer.
const CHANNEL_ROW_HEIGHT: f32 = 26.0;

/// The least height the Arrange workspace card keeps when the detail panel
/// below it is dragged tall: the overview, the ruler, one minimum-height
/// track lane, the master channel row, the time ruler and the scrollbar, so one track
/// stays visible however tall the rack grows.
pub(super) const ARRANGE_ONE_TRACK_VISIBLE_HEIGHT: f32 = OVERVIEW_HEIGHT
    + ARRANGE_RULER_HEIGHT
    + MARKER_LANE_HEIGHT
    + foniq_project::TrackHeight::MIN.pixels()
    + CHANNEL_ROW_HEIGHT
    + TIME_RULER_HEIGHT
    + crate::widgets::horizontal_bar::BAR_HEIGHT;

impl App {
    /// A header fader's gain: what is heard at the playhead.
    fn heard_gain(&self, track: &crate::state::ProjectTrack) -> f32 {
        let lanes = self
            .state
            .arrange_content(track.id)
            .map_or(&[][..], |content| content.automation.as_slice());
        self.state
            .automation_ui
            .heard_gain(track, lanes, self.state.transport.position_beats())
    }

    /// Width of the clip lanes, right of the track headers.
    pub(super) fn arrange_lane_width(&self) -> f32 {
        (self.browser_workspace_width() - crate::widgets::track_header::TRACK_HEADER_TOTAL_WIDTH)
            .max(1.0)
    }

    pub(super) fn view_arrangement(&self) -> Element<'_, Message> {
        let timeline = self.state.arrangement.resolve_timeline().editor;
        if self.state.project_tracks.tracks.is_empty() {
            let browser_drag_active = self.state.browser.drag_source.is_some();
            let ghost = self
                .state
                .browser
                .new_track_drop_ghost(self.state.transport.bpm);
            // The ghost says where the drop lands, so the zone would only
            // repeat it.
            let zone = match self.state.browser.drag_target {
                Some(crate::state::BrowserDropTarget::EmptyArrangement { .. })
                    if ghost.is_none() =>
                {
                    self.state.browser.drop_zone()
                }
                _ => None,
            };
            let prompt_text = if zone.is_some() || ghost.is_some() {
                ""
            } else if self.state.browser.drag_media() == Some(DragMedia::Midi) {
                "Drop for a new MIDI track"
            } else if browser_drag_active {
                "Drop for a new audio track"
            } else {
                "Right-click or Ctrl+T to add a track"
            };
            let prompt = text(prompt_text).size(16).color(th::text_dim());

            let centered = center(prompt).width(Length::Fill).height(Length::Fill);

            use crate::widgets::drop_highlight::{
                drop_highlight, CARD_ZONE_INSET, CARD_ZONE_RADIUS,
            };
            let geometry = self.state.view.viewport.geometry();
            // The new track takes the top row; its lane starts at the area's
            // left edge, where the hover measures beats from.
            let content: Element<'_, Message> = match ghost {
                Some(ghost) => column![
                    container(
                        text(ghost.media.new_track().label())
                            .size(11)
                            .color(th::text())
                    )
                    .padding([6, 8]),
                    new_track_lane(&ghost, geometry),
                ]
                .into(),
                None => centered.into(),
            };
            let surface = container(content)
                .width(Length::Fill)
                .height(Length::FillPortion(5))
                .style(|_theme: &Theme| container::Style {
                    background: Some(th::bg_dark().into()),
                    ..Default::default()
                })
                .into();
            let mut area = mouse_area(drop_highlight(
                surface,
                zone,
                CARD_ZONE_RADIUS,
                CARD_ZONE_INSET,
            ))
            .on_right_press(Message::View(ViewMsg::ShowContextMenu {
                x: crate::domains::view::AT_POINTER,
                y: crate::domains::view::AT_POINTER,
                target: ContextMenuTarget::ArrangementEmpty,
            }));
            if browser_drag_active {
                let grid = self.state.view.arrange_grid;
                area = area
                    .on_move(move |point| {
                        let beat =
                            grid.snap_beat(geometry.x_to_beat(point.x), geometry.pixels_per_beat());
                        Message::Browser(BrowserMsg::DragHoverEmptyArrangement {
                            beat: beat.max(0.0),
                        })
                    })
                    .on_exit(Message::Browser(BrowserMsg::LeaveDragTarget(
                        crate::state::BrowserDropTarget::EmptyArrangement { beat: 0.0 },
                    )))
                    .on_release(Message::DropSampleOnEmptyArrangement);
            }
            return super::desktop_pointer::drop_target(
                area,
                crate::domains::desktop_pointer::PointerTarget::NewTrackRow,
            );
        }

        let playhead_beats = self.state.transport.position_beats();
        let sample_rate = self.state.transport.sample_rate;
        let bpm = self.state.transport.bpm;
        let zoom_level = self.state.view.viewport.zoom_level;
        let scroll_offset = self.state.view.viewport.scroll_offset_beats;
        let geometry = TimelineGeometry::from_zoom(zoom_level, scroll_offset);
        let total_beats = self.state.total_beats();

        let play_start_beats = self.state.transport.play_start_beats;
        let snap_targets = std::sync::Arc::new(SnapTargets::for_arrangement(
            timeline,
            &self.state.transport,
        ));

        // Beat-based ruler, offset by track header width
        let ruler = RulerWidget {
            meter: self.state.transport.meter,
            wheel_zoom: self.wheel_zoom(),
            playhead_beats,
            play_start_beats: Some(play_start_beats),
            zoom_level,
            grid: self.state.view.arrange_grid,
            scroll_offset_beats: scroll_offset,
            loop_brace: true,
            loop_enabled: self.state.transport.loop_enabled,
            loop_start_beats: self.state.transport.loop_start_beats,
            loop_end_beats: self.state.transport.loop_end_beats,
            time_selection_active: timeline.time_selection_active,
            selection_start_beats: timeline.selection_start_beats,
            selection_end_beats: timeline.selection_end_beats,
            snap_targets: snap_targets.clone(),
        };
        let ruler_canvas: Element<'_, Message> = canvas(ruler)
            .width(Length::Fill)
            .height(Length::Fixed(ARRANGE_RULER_HEIGHT))
            .into();
        let ruler_canvas =
            crate::widgets::help::help(ruler_canvas, crate::i18n::tr(super::area_help::BEAT_RULER));

        let (tracks_label, clips_label) = arrangement_size_labels(
            self.state.project_tracks.tracks.len(),
            timeline.timeline.clip_count(
                self.state
                    .project_tracks
                    .tracks
                    .iter()
                    .map(|track| track.id),
            ),
        );
        let ruler_spacer = arrange_corner(
            tracks_label,
            clips_label,
            TRACK_HEADER_TOTAL_WIDTH,
            ARRANGE_RULER_HEIGHT,
        );

        let ruler_row = row![ruler_spacer, ruler_canvas];

        // Arrangement overview minimap
        let spb = if bpm > 0.0 {
            60.0 * sample_rate as f64 / bpm
        } else {
            1.0
        };
        let minimap = ArrangementMinimap {
            total_beats,
            scroll_offset_beats: scroll_offset,
            zoom_level,
            playhead_beats,
            bpm,
            loop_enabled: self.state.transport.loop_enabled,
            loop_start_beats: self.state.transport.loop_start_beats,
            loop_end_beats: self.state.transport.loop_end_beats,
            wheel_zoom: self.wheel_zoom(),
            tracks: self
                .state
                .project_tracks
                .tracks
                .iter()
                .map(|t| {
                    let color = th::track_color(t.color_index);
                    let content = timeline.timeline.get(t.id);
                    let mut clips: Vec<(f64, f64)> = content
                        .into_iter()
                        .flat_map(|content| {
                            content
                                .clips
                                .iter()
                                .map(|c| (c.position as f64 / spb, c.duration as f64 / spb))
                        })
                        .collect();
                    clips.extend(content.into_iter().flat_map(|content| {
                        content
                            .note_clips
                            .iter()
                            .map(|c| (c.position_beats, c.duration_beats))
                    }));
                    MinimapTrack { color, clips }
                })
                .collect(),
        };
        let minimap_spacer = arrange_corner(
            "Overview".into(),
            song_length_label(
                self.state.song_beats(),
                self.state.song_seconds(),
                &self.state.transport.meter,
            ),
            TRACK_HEADER_TOTAL_WIDTH,
            OVERVIEW_HEIGHT,
        );
        let minimap_canvas: Element<'_, Message> = canvas(minimap)
            .width(Length::Fill)
            .height(Length::Fixed(OVERVIEW_HEIGHT))
            .into();
        let minimap_canvas =
            crate::widgets::help::help(minimap_canvas, crate::i18n::tr(super::area_help::OVERVIEW));
        let minimap_row = row![minimap_spacer, minimap_canvas];

        // Collect track IDs and kinds for cross-track drag
        // Tracks inside a folded group take no row.
        let project = &self.state.project_tracks;
        let shown: Vec<&crate::state::ProjectTrack> = project
            .tracks
            .iter()
            .filter(|track| !project.is_folded_away(track.id))
            .collect();
        let track_ids: Vec<TrackId> = shown.iter().map(|t| t.id).collect();
        // The group rows above each shown track. A folded group's row waits
        // for the next shown track, or the end of the list.
        let mut listed = Vec::new();
        let mut waiting: Vec<TrackId> = Vec::new();
        let mut headers: Vec<Vec<TrackId>> = Vec::with_capacity(shown.len());
        for track in &project.tracks {
            let mut above: Vec<TrackId> = project.ancestors(track.id);
            above.reverse();
            above.retain(|group| !listed.contains(group) && !project.is_folded_away(*group));
            listed.extend(above.iter().copied());
            waiting.extend(above);
            if !project.is_folded_away(track.id) {
                headers.push(std::mem::take(&mut waiting));
            }
        }

        // Track rows: header widgets + clip canvas
        // Real vertical layout of the column, so a rubber-band drag can map
        // a y offset back to a track even with automation lanes expanded.
        let mut row_spans = build_row_spans(shown.iter().map(|track| {
            let automation = if self.state.automation_ui.expanded.contains(&track.id) {
                self.automation_rows_height(timeline, track.id)
            } else {
                0.0
            };
            let extra_height = automation + self.take_rows_height(timeline, track);
            (
                track.id,
                self.state.track_heights.height(track.id).pixels(),
                extra_height,
            )
        }));

        // Lanes sit lower by the group rows above them.
        let mut lowered = 0.0;
        for (span, above) in row_spans.iter_mut().zip(&headers) {
            lowered += above
                .iter()
                .map(|&group| self.group_row_height(timeline, group))
                .sum::<f32>();
            span.top += lowered;
        }

        let mut track_rows = column![].spacing(0);
        let empty_content = TrackTimelineContent::default();
        let browser_drag_active = self.state.browser.drag_source.is_some();

        for ((track, span), above) in shown.iter().copied().zip(&row_spans).zip(&headers) {
            for &group in above {
                track_rows = self.push_group_row(track_rows, timeline, group);
            }
            let content = timeline.timeline.get(track.id).unwrap_or(&empty_content);
            // A frozen track shows the audio it plays; its clips are set
            // aside.
            let frozen_content = track.frozen_clip.map(|frozen| TrackTimelineContent {
                clips: content
                    .clips
                    .iter()
                    .filter(|clip| clip.id == frozen)
                    .cloned()
                    .collect(),
                automation: content.automation.clone(),
                ..TrackTimelineContent::default()
            });
            let content = frozen_content.as_ref().unwrap_or(content);
            let selected = timeline.selected_track == Some(track.id)
                || self.state.arrangement.selected_channels.contains(&track.id);
            let track_color = th::track_color(track.color_index);

            // Collect selected clip IDs for this track
            let selected_clips: HashSet<ClipId> = timeline
                .selected_clips
                .iter()
                .filter_map(|sel| match sel {
                    ArrangementSelection::AudioClip { track_id, clip_id }
                        if *track_id == track.id =>
                    {
                        Some(*clip_id)
                    }
                    ArrangementSelection::NoteClip { track_id, clip_id }
                        if *track_id == track.id =>
                    {
                        Some(*clip_id)
                    }
                    _ => None,
                })
                .collect();

            // Track header (iced widgets)
            let editing = self.state.view.editing_track_name == Some(track.id);
            let automation_open = self.state.automation_ui.expanded.contains(&track.id);
            let input_channels = self.state.audio_settings.input_channel_count();
            let input_target = self.state.audio_recording.armed_track == Some(track.id)
                || self.state.audio_recording.monitor_track == Some(track.id);
            // The band closes under the track's last row.
            let frame = self.group_frame(track.id);
            let takes_below = self.take_rows_height(timeline, track) > 0.0;
            let header_frame = if takes_below || automation_open {
                frame.open()
            } else {
                frame.clone()
            };
            let takes_frame = if automation_open {
                frame.open()
            } else {
                frame.clone()
            };
            let header = with_resize_edge(
                view_track_header(
                    track,
                    TrackHeaderFlags {
                        selected,
                        editing_name: editing,
                        automation_open,
                        hovered: self.state.view.hovered_track_header == Some(track.id),
                        indent: frame.indent(),
                        heard_gain: Some(self.heard_gain(track)),
                    },
                    &self.state.view.edit_name_text,
                    TrackHeaderRecordingView {
                        output_peaks: self
                            .track_meter_peaks
                            .get(&track.id)
                            .copied()
                            .unwrap_or_default(),
                        input_channels,
                        armed: self.state.audio_recording.armed_track == Some(track.id),
                        midi_armed: self.state.midi_recording.armed == Some(track.id),
                        clipped: if input_target {
                            self.state
                                .audio_recording
                                .input_clipped(std::time::Instant::now())
                        } else {
                            self.track_clipped(track.id, std::time::Instant::now())
                        },
                        input_peaks: input_target.then_some((
                            self.state.audio_recording.input_peak_l,
                            self.state.audio_recording.input_peak_r,
                        )),
                        source_tracks: &self.state.project_tracks.tracks,
                    },
                ),
                track.id,
                self.state.track_heights.resizing() == Some(track.id),
            );

            // Clip canvas for this track
            let refusal = self.state.browser.lane_refusal(track.kind);
            let mut clip_canvas_widget = {
                let mut canvas = TrackClipCanvas::from_track(
                    track,
                    content,
                    playhead_beats,
                    zoom_level,
                    self.state.view.arrange_grid,
                    scroll_offset,
                    (self.state.view.window_width
                        - crate::widgets::track_header::TRACK_HEADER_TOTAL_WIDTH)
                        .max(1.0),
                    total_beats,
                    sample_rate,
                    selected,
                    track_color,
                    bpm,
                    track.id,
                    track_ids.clone(),
                    selected_clips,
                    self.state.transport.loop_enabled,
                    self.state.transport.loop_start_beats,
                    self.state.transport.loop_end_beats,
                    timeline.time_selection_active,
                    timeline.selection_start_beats,
                    timeline.selection_end_beats,
                    timeline.time_selection_track,
                    browser_drag_active,
                )
                .with_marquee(
                    row_spans.clone(),
                    timeline.marquee.as_ref().map(|marquee| marquee.rect),
                )
                .with_snap_targets(snap_targets.clone())
                .with_clip_drag(timeline.clip_drag.as_ref().map(|drag| drag.preview.clone()))
                .with_drop_zone(self.state.browser.lane_drop_zone(track.id))
                .with_drop_ghost(
                    self.state
                        .browser
                        .lane_drop_ghost(track.id, bpm)
                        .map(|ghost| LaneGhost::new(&ghost, geometry.pixels_per_beat())),
                )
                .with_drop_refusal(refusal.clone());
                canvas.wheel_zoom = self.wheel_zoom();
                canvas.copy_gestures = self.copy_gestures();
                canvas
            };
            if let Some(preview) = self
                .state
                .audio_recording
                .arrange_preview_for_track(track.id)
            {
                let name = match preview.source {
                    crate::domains::audio_recording::AudioRecordingSource::HardwareInput => {
                        "RECORDING INPUT".into()
                    }
                    crate::domains::audio_recording::AudioRecordingSource::TrackOutput(source) => {
                        let source_name = self
                            .state
                            .find_track(source)
                            .map_or("MIDI TRACK", |track| track.name.as_str());
                        format!("RESAMPLING {source_name}")
                    }
                };
                clip_canvas_widget =
                    clip_canvas_widget.with_audio_recording_preview(TimelineClip {
                        gain_envelope: Default::default(),
                        muted: false,
                        stretch: Default::default(),
                        color: None,
                        clip_id: preview.clip_id,
                        position: preview.position,
                        duration: preview.duration,
                        name,
                        peaks: preview.peaks,
                        peak_span_frames: Some(preview.frames_per_peak),
                        loop_enabled: false,
                        loop_start: 0,
                        loop_end: 0,
                        gain_db: 0.0,
                        fade_in_frames: 0,
                        fade_out_frames: 0,
                        fade_in_curve: Default::default(),
                        fade_out_curve: Default::default(),
                        crossfade_in_from: None,
                        crossfade_out_to: None,
                        warp_stale: false,
                    });
            }
            if let Some(take) = self
                .state
                .midi_recording
                .preview(self.state.transport.position_beats())
                .filter(|take| take.track == track.id)
            {
                let clip = UiNoteClip {
                    controllers: Default::default(),
                    muted: false,
                    id: self.state.midi_recording.preview_id,
                    name: "RECORDING MIDI".into(),
                    position_beats: take.position_beats,
                    duration_beats: take.duration_beats,
                    notes: take.notes,
                    selected_notes: Default::default(),
                    start_marker_beats: 0.0,
                    loop_enabled: false,
                    loop_start_beats: 0.0,
                    loop_end_beats: take.duration_beats,
                    groove_grid: Default::default(),
                    scale: None,
                    color_index: None,
                };
                clip_canvas_widget = clip_canvas_widget.with_note_take_preview(&clip);
            }
            let track_id = track.id;
            let compatible = refusal.is_none();
            let grid = self.state.view.arrange_grid;
            let track_geometry = geometry;
            let mut clip_canvas_area = mouse_area(crate::widgets::help::help(
                canvas(clip_canvas_widget)
                    .width(Length::Fill)
                    .height(Length::Fixed(span.lane_height)),
                crate::i18n::tr(super::area_help::CLIP_LANE),
            ));
            if browser_drag_active {
                clip_canvas_area = clip_canvas_area
                    .on_move(move |point| {
                        let beat = grid.snap_beat(
                            track_geometry.x_to_beat(point.x),
                            track_geometry.pixels_per_beat(),
                        );
                        Message::Browser(BrowserMsg::DragHoverTrack {
                            track_id,
                            beat: beat.max(0.0),
                            compatible,
                        })
                    })
                    .on_exit(Message::Browser(BrowserMsg::ClearDragTarget));
            }
            let clip_canvas_area: Element<'_, Message> = if track.frozen_clip.is_some() {
                iced::widget::stack![
                    clip_canvas_area,
                    iced::widget::opaque(
                        container(text("Frozen").size(10).color(th::text_dim()))
                            .padding([2, 6])
                            .width(Length::Fill)
                            .height(Length::Fixed(span.lane_height))
                            .style(|_theme: &Theme| container::Style {
                                background: Some(th::with_alpha(th::bg_dark(), 0.25).into()),
                                ..Default::default()
                            })
                    )
                ]
                .into()
            } else {
                clip_canvas_area.into()
            };
            let clip_canvas = super::desktop_pointer::drop_target(
                clip_canvas_area,
                crate::domains::desktop_pointer::PointerTarget::Lane(track_id),
            );

            let header = mouse_area(header_frame.around(header)).on_right_press(Message::View(
                ViewMsg::ShowContextMenu {
                    x: crate::domains::view::AT_POINTER,
                    y: crate::domains::view::AT_POINTER,
                    target: ContextMenuTarget::TrackHeader { track_id: track.id },
                },
            ));
            let track_row = row![header, clip_canvas].height(Length::Fixed(span.lane_height));

            let mut block = column![track_row];
            block = self.push_take_lanes(block, timeline, track, geometry, &takes_frame);

            if automation_open {
                block = self.push_automation_lanes(block, timeline, track, track_color, &frame);
            }
            track_rows = track_rows.push(
                self.header_drag_row(block, track.id, span.height, track_row_target)
                    .on_right_press(Message::View(ViewMsg::ShowContextMenu {
                        x: crate::domains::view::AT_POINTER,
                        y: crate::domains::view::AT_POINTER,
                        target: ContextMenuTarget::ArrangementLane { track_id: track.id },
                    })),
            );
        }

        // Folded groups after the last shown track, then empty ones.
        for &group in &waiting {
            track_rows = self.push_group_row(track_rows, timeline, group);
        }
        for bus in &self.state.project_tracks.buses {
            if bus.is_group
                && !listed.contains(&bus.id)
                && !self.state.project_tracks.is_folded_away(bus.id)
            {
                track_rows = self.push_group_row(track_rows, timeline, bus.id);
            }
        }

        if self.state.browser.drag_source.is_some() {
            track_rows =
                track_rows.push(self.view_new_track_row(TRACK_HEADER_TOTAL_WIDTH, geometry));
        }

        // ── Returns + master: automation-only channels ──
        // Clipless lanes at the bottom, Ableton-style: a slim header
        // (select, expand, delete for returns) and their automation
        // lanes when expanded.
        let mut channel_rows = column![].spacing(0);
        let master_ref = &self.state.project_tracks.master;
        let channel_refs: Vec<&crate::state::ProjectTrack> = self
            .state
            .project_tracks
            .buses
            .iter()
            // A group has its row among the tracks.
            .filter(|bus| !bus.is_group)
            .chain(std::iter::once(master_ref))
            .collect();
        for channel in channel_refs {
            let is_master = channel.id.is_master();
            let chan_color = if is_master {
                th::accent()
            } else {
                th::track_color(channel.color_index)
            };
            let selected = timeline.selected_track == Some(channel.id);
            let expanded = self.state.automation_ui.expanded.contains(&channel.id);

            let toggle = button(
                icons::icon(icons::SLIDERS_VERTICAL)
                    .size(10)
                    .color(if expanded {
                        th::accent()
                    } else {
                        th::text_dim()
                    }),
            )
            .on_press(Message::Automation(
                crate::domains::automation::AutomationMsg::ToggleTrackLanes(channel.id),
            ))
            .padding([2, 4])
            .style(|_theme: &Theme, _status| button::Style {
                background: None,
                text_color: th::text_dim(),
                border: iced::Border::default(),
                ..Default::default()
            });

            let dot = text("\u{25CF}").size(9).color(chan_color);
            let name_color = if selected { th::text() } else { th::text_dim() };
            let name: Element<'_, Message> = if is_master {
                text(&channel.name)
                    .shaping(crate::typography::USER_TEXT_SHAPING)
                    .size(11)
                    .color(name_color)
                    .into()
            } else {
                view_editable_channel_name(
                    channel,
                    (self.state.view.editing_track_name == Some(channel.id))
                        .then_some(self.state.view.edit_name_text.as_str()),
                    ChannelNameStyle {
                        size: 11,
                        font: iced::Font::DEFAULT,
                        color: name_color,
                    },
                )
            };

            let remove_el: Element<'_, Message> = if is_master {
                text("").size(9).into()
            } else {
                button(icons::icon(icons::TRASH_2).size(9).color(th::text_dim()))
                    .on_press(Message::remove_bus(channel.id))
                    .padding([1, 4])
                    .style(|_theme: &Theme, status| {
                        let tc = match status {
                            button::Status::Hovered | button::Status::Pressed => th::danger(),
                            _ => th::text_dim(),
                        };
                        button::Style {
                            background: None,
                            text_color: tc,
                            border: iced::Border::default(),
                            ..Default::default()
                        }
                    })
                    .into()
            };
            let header_row = row![toggle, dot, name, horizontal_space(), remove_el]
                .spacing(6)
                .align_y(iced::Alignment::Center);

            let header: Element<'_, Message> = mouse_area(
                container(header_row)
                    .padding([0, 8])
                    .width(Length::Fixed(
                        crate::widgets::track_header::TRACK_HEADER_TOTAL_WIDTH,
                    ))
                    .height(Length::Fixed(CHANNEL_ROW_HEIGHT))
                    .align_y(iced::alignment::Vertical::Center)
                    .style(move |_theme: &Theme| container::Style {
                        background: Some(if selected {
                            th::track_bg_selected().into()
                        } else {
                            th::bg_surface().into()
                        }),
                        border: iced::Border {
                            color: th::groove(),
                            width: 1.0,
                            radius: 0.0.into(),
                        },
                        ..Default::default()
                    }),
            )
            .on_press(Message::select_track(channel.id))
            .into();

            let filler = container(column![])
                .width(Length::Fill)
                .height(Length::Fixed(CHANNEL_ROW_HEIGHT))
                .style(|_theme: &Theme| container::Style {
                    background: Some(th::bg_dark().into()),
                    border: iced::Border {
                        color: th::groove(),
                        width: 1.0,
                        radius: 0.0.into(),
                    },
                    ..Default::default()
                });

            channel_rows =
                channel_rows.push(row![header, filler].height(Length::Fixed(CHANNEL_ROW_HEIGHT)));
            if expanded {
                channel_rows = self.push_automation_lanes(
                    channel_rows,
                    timeline,
                    channel,
                    chan_color,
                    &GroupFrame::default(),
                );
            }
        }

        let track_list = quiet_scroll::vertical(track_rows)
            .id(super::header_drag::track_list_scroll_id())
            .width(Length::Fill);
        let track_body = iced::widget::column![
            self.with_list_edges(track_list.into(), false),
            self.header_drag_end(self.view_new_track_space(TRACK_HEADER_TOTAL_WIDTH, geometry)),
        ]
        .width(Length::Fill)
        .height(Length::Fill);
        let channel_list =
            quiet_scroll::vertical(channel_rows).id(super::header_drag::channel_footer_scroll_id());
        let channel_footer = container(self.with_list_edges(channel_list.into(), true))
            .max_height(CHANNEL_FOOTER_MAX_HEIGHT);

        let time_ruler: Element<'_, Message> = canvas(TimeRulerWidget {
            bpm,
            tempo: self.state.tempo_lane().cloned(),
            zoom_level,
            scroll_offset_beats: scroll_offset,
        })
        .width(Length::Fill)
        .height(Length::Fixed(TIME_RULER_HEIGHT))
        .into();
        let time_ruler =
            crate::widgets::help::help(time_ruler, crate::i18n::tr(super::area_help::TIME_RULER));
        let time_row = row![
            arrange_corner(
                "Time".into(),
                String::new(),
                TRACK_HEADER_TOTAL_WIDTH,
                TIME_RULER_HEIGHT
            ),
            time_ruler
        ];

        // Under everything: the whole song's scrollbar, which keeps its
        // height when there is nothing to scroll so the lanes do not move.
        let scrollbar: Element<'_, Message> = canvas(crate::widgets::timeline::ArrangeScrollbar {
            total_beats,
            scroll_offset_beats: scroll_offset,
            zoom_level,
        })
        .width(Length::Fill)
        .height(Length::Fixed(crate::widgets::horizontal_bar::BAR_HEIGHT))
        .into();
        let scrollbar_row = row![
            iced::widget::Space::with_width(Length::Fixed(TRACK_HEADER_TOTAL_WIDTH)),
            scrollbar
        ];

        let marker_row = self.view_marker_row(zoom_level, scroll_offset);
        let content = column![
            minimap_row,
            ruler_row,
            marker_row,
            track_body,
            channel_footer,
            time_row,
            scrollbar_row
        ];

        // mouse_area only provides on_right_press (no cursor position),
        // so use the globally tracked cursor for the scrollable background.
        // Track canvas right-clicks still supply their precise event position.
        mouse_area(
            container(content)
                .width(Length::Fill)
                .height(Length::FillPortion(5))
                .style(|_theme: &Theme| container::Style {
                    background: Some(th::bg_dark().into()),
                    ..Default::default()
                }),
        )
        .on_right_press(Message::View(ViewMsg::ShowContextMenu {
            x: crate::domains::view::AT_POINTER,
            y: crate::domains::view::AT_POINTER,
            target: ContextMenuTarget::ArrangementEmpty,
        }))
        .into()
    }
}

mod track_rows;
use track_rows::*;
