//! View domain tests: framing, zoom, scrolling, menus and grids.

use super::*;
use crate::state::{GridChoice, SnapGrid};
use crate::timeline_geometry::TimelineGeometry;

#[test]
fn a_clip_editor_view_belongs_to_the_clip_it_was_set_for() {
    let mut view = ViewState::default();
    let zoomed = ClipId::new();
    let viewport = TimelineViewport::new(4.0, 12.0);

    view.update(
        ViewMsg::SetClipEditorView {
            clip_id: zoomed,
            viewport,
        },
        &TimelineEditorState::default(),
        ViewCtx::default(),
    );

    assert_eq!(
        view.clip_editor_view(zoomed),
        Some(StoredClipView::Viewport(viewport))
    );
    assert_eq!(view.clip_editor_view(ClipId::new()), None);
}

#[test]
fn zoom_in_keeps_the_lane_centre_on_the_same_beat() {
    let mut view = ViewState {
        viewport: TimelineViewport::new(1.0, 100.0),
        window_width: 1_000.0,
        ..ViewState::default()
    };
    let centre_x: f32 = 400.0;
    let before = view.viewport.scroll_offset_beats
        + centre_x as f64
            / TimelineGeometry::from_zoom(view.viewport.zoom_level, 0.0).pixels_per_beat()
                as f64;

    view.update(
        ViewMsg::ZoomIn,
        &TimelineEditorState::default(),
        ViewCtx {
            total_beats: 1_000.0,
            lane_width: 800.0,
            ..ViewCtx::default()
        },
    );

    let after = view.viewport.scroll_offset_beats
        + centre_x as f64
            / TimelineGeometry::from_zoom(view.viewport.zoom_level, 0.0).pixels_per_beat()
                as f64;
    assert!((after - before).abs() < 1.0e-9);
}

#[test]
fn fit_shows_the_whole_song_inside_the_lane_area_not_the_window() {
    let mut view = ViewState {
        viewport: TimelineViewport::new(3.0, 40.0),
        window_width: 1920.0,
        ..ViewState::default()
    };
    let lane_width = 1697.0;
    let song_beats = 1120.0;

    view.update(
        ViewMsg::ZoomToFit,
        &TimelineEditorState::default(),
        ViewCtx {
            total_beats: 1400.0,
            song_beats,
            lane_width,
            ..ViewCtx::default()
        },
    );

    let song_end_x = view.viewport.geometry().beat_to_x(song_beats);
    assert_eq!(view.viewport.scroll_offset_beats, 0.0);
    assert!(
        song_end_x <= lane_width - 2.0 * crate::timeline_geometry::FRAME_MARGIN_PIXELS + 0.01,
        "the last bar ends inside the lanes, at {song_end_x}"
    );
    assert!(
        song_end_x > lane_width - 4.0 * crate::timeline_geometry::FRAME_MARGIN_PIXELS,
        "the song fills the lanes rather than the padded timeline, ends at {song_end_x}"
    );
}

const LANE_WIDTH: f32 = 1600.0;
const SAMPLES_PER_BEAT: f64 = 100.0;

fn selection_ctx() -> ViewCtx {
    ViewCtx {
        total_beats: 400.0,
        song_beats: 320.0,
        lane_width: LANE_WIDTH,
        samples_per_beat: SAMPLES_PER_BEAT,
    }
}

fn zoomed_out_view() -> ViewState {
    ViewState {
        viewport: TimelineViewport::new(0.25, 8.0),
        ..ViewState::default()
    }
}

fn assert_framed(view: &ViewState, start: f64, end: f64) {
    let margin = crate::timeline_geometry::FRAME_MARGIN_PIXELS;
    let geometry = view.viewport.geometry();
    let (start_x, end_x) = (geometry.beat_to_x(start), geometry.beat_to_x(end));
    assert!(
        (start_x - margin).abs() < 0.01,
        "selection starts at {start_x}"
    );
    assert!(
        (end_x - (LANE_WIDTH - margin)).abs() < 0.01,
        "selection ends at {end_x}"
    );
}

fn note_clip(position_beats: f64, duration_beats: f64) -> crate::state::UiNoteClip {
    crate::state::UiNoteClip {
        controllers: Default::default(),
        muted: false,
        id: ClipId::new(),
        name: "MIDI".into(),
        position_beats,
        duration_beats,
        notes: Vec::new(),
        selected_notes: Default::default(),
        start_marker_beats: 0.0,
        loop_enabled: false,
        loop_start_beats: 0.0,
        loop_end_beats: 0.0,
        groove_grid: Default::default(),
        scale: None,
        color_index: None,
    }
}

#[test]
fn zoom_to_selection_frames_the_time_selection_and_zoom_back_restores_the_view() {
    let mut view = zoomed_out_view();
    let timeline = TimelineEditorState {
        time_selection_active: true,
        selection_start_beats: 64.0,
        selection_end_beats: 80.0,
        ..TimelineEditorState::default()
    };

    view.update(ViewMsg::ZoomToSelection, &timeline, selection_ctx());
    assert_framed(&view, 64.0, 80.0);

    view.update(ViewMsg::ZoomBack, &timeline, selection_ctx());
    assert_eq!(view.viewport.zoom_level, 0.25);
    assert_eq!(view.viewport.scroll_offset_beats, 8.0);
}

#[test]
fn zoom_to_selection_frames_every_selected_clip_without_a_time_range() {
    let mut view = zoomed_out_view();
    let (audio_track, midi_track) = (TrackId::new(), TrackId::new());
    let audio = crate::state::UiClip::test_clip(3_200, 800);
    let notes = note_clip(44.0, 4.0);
    let unselected = note_clip(200.0, 4.0);
    let mut content = crate::state::TimelineContent::default();
    content.ensure(audio_track).clips.push(audio.clone());
    content
        .ensure(midi_track)
        .note_clips
        .extend([notes.clone(), unselected]);
    let timeline = TimelineEditorState {
        timeline: std::sync::Arc::new(content),
        selected_clips: [
            crate::state::ArrangementSelection::AudioClip {
                track_id: audio_track,
                clip_id: audio.id,
            },
            crate::state::ArrangementSelection::NoteClip {
                track_id: midi_track,
                clip_id: notes.id,
            },
        ]
        .into_iter()
        .collect(),
        ..TimelineEditorState::default()
    };

    view.update(ViewMsg::ZoomToSelection, &timeline, selection_ctx());

    assert_framed(&view, 32.0, 48.0);
}

#[test]
fn zoom_to_selection_without_a_selection_leaves_the_view_alone() {
    let mut view = zoomed_out_view();
    let timeline = TimelineEditorState::default();

    view.update(ViewMsg::ZoomToSelection, &timeline, selection_ctx());
    view.update(ViewMsg::ZoomBack, &timeline, selection_ctx());

    assert_eq!(view.viewport.zoom_level, 0.25);
    assert_eq!(view.viewport.scroll_offset_beats, 8.0);
}

#[test]
fn zoom_back_stays_inside_a_song_that_has_since_shrunk() {
    let mut view = ViewState {
        viewport: TimelineViewport::new(2.0, 300.0),
        ..ViewState::default()
    };
    let timeline = TimelineEditorState {
        time_selection_active: true,
        selection_start_beats: 64.0,
        selection_end_beats: 80.0,
        ..TimelineEditorState::default()
    };
    view.update(ViewMsg::ZoomToSelection, &timeline, selection_ctx());
    let shrunk = ViewCtx {
        total_beats: 100.0,
        ..selection_ctx()
    };

    view.update(ViewMsg::ZoomBack, &timeline, shrunk);

    assert_eq!(view.viewport.zoom_level, 2.0);
    assert_eq!(
        view.viewport.scroll_offset_beats,
        view.viewport.max_scroll(100.0, LANE_WIDTH)
    );
}

#[test]
fn zoom_back_remembers_one_level_only() {
    let mut view = zoomed_out_view();
    let timeline = TimelineEditorState {
        time_selection_active: true,
        selection_start_beats: 64.0,
        selection_end_beats: 80.0,
        ..TimelineEditorState::default()
    };

    view.update(ViewMsg::ZoomToSelection, &timeline, selection_ctx());
    view.update(ViewMsg::ZoomBack, &timeline, selection_ctx());
    view.update(ViewMsg::ZoomIn, &timeline, selection_ctx());
    let zoomed_in = (view.viewport.zoom_level, view.viewport.scroll_offset_beats);
    view.update(ViewMsg::ZoomBack, &timeline, selection_ctx());

    assert_eq!(
        (view.viewport.zoom_level, view.viewport.scroll_offset_beats),
        zoomed_in
    );
}

#[test]
fn all_workspaces_are_reachable_without_resetting_view_state() {
    let mut view = ViewState {
        viewport: TimelineViewport::new(2.5, 12.0),
        ..ViewState::default()
    };
    let timeline = TimelineEditorState::default();

    for workspace in [Workspace::Perform, Workspace::Mix, Workspace::Arrange] {
        view.update(
            ViewMsg::SwitchWorkspace(workspace),
            &timeline,
            ViewCtx::default(),
        );
        assert_eq!(view.workspace, workspace);
        assert_eq!(view.viewport.zoom_level, 2.5);
        assert_eq!(view.viewport.scroll_offset_beats, 12.0);
    }
}

#[test]
fn scroll_clamps_to_content() {
    let mut v = ViewState::default();
    let ctx = ViewCtx {
        total_beats: 32.0,
        ..ViewCtx::default()
    };
    v.update(
        ViewMsg::ScrollArrangement(100.0),
        &TimelineEditorState::default(),
        ctx,
    );
    assert_eq!(v.viewport.scroll_offset_beats, 32.0);
    v.update(
        ViewMsg::ScrollArrangement(-100.0),
        &TimelineEditorState::default(),
        ctx,
    );
    assert_eq!(v.viewport.scroll_offset_beats, 0.0);
}

#[test]
fn scroll_stops_at_the_last_full_view_of_the_lanes() {
    let mut v = ViewState::default();
    let ctx = ViewCtx {
        total_beats: 320.0,
        lane_width: 800.0,
        ..ViewCtx::default()
    };
    let visible = v.viewport.geometry().visible_beats(800.0);

    v.update(
        ViewMsg::ScrollArrangement(1_000.0),
        &TimelineEditorState::default(),
        ctx,
    );

    assert_eq!(v.viewport.scroll_offset_beats, 320.0 - visible);
}

#[test]
fn setting_the_viewport_keeps_the_scroll_inside_the_song() {
    let mut v = ViewState::default();
    let ctx = ViewCtx {
        total_beats: 32.0,
        ..ViewCtx::default()
    };

    v.update(
        ViewMsg::SetViewport(TimelineViewport::new(3.0, 12.0)),
        &TimelineEditorState::default(),
        ctx,
    );
    assert_eq!(
        (v.viewport.zoom_level, v.viewport.scroll_offset_beats),
        (3.0, 12.0)
    );

    v.update(
        ViewMsg::SetViewport(TimelineViewport::new(0.5, -4.0)),
        &TimelineEditorState::default(),
        ctx,
    );
    assert_eq!(
        (v.viewport.zoom_level, v.viewport.scroll_offset_beats),
        (0.5, 0.0)
    );
}

#[test]
fn context_menu_on_clip_requests_selection() {
    let mut v = ViewState::default();
    let tid = TrackId::new();
    let cid = ClipId::new();
    let action = v.update(
        ViewMsg::ShowContextMenu {
            x: 10.0,
            y: 20.0,
            target: ContextMenuTarget::Clip {
                track_id: tid,
                clip_id: cid,
                is_note_clip: false,
            },
        },
        &TimelineEditorState::default(),
        ViewCtx::default(),
    );
    assert!(v.context_menu.is_some());
    assert_eq!(action.select_clip, Some((tid, cid, false)));
}

#[test]
fn arrangement_empty_context_menu_uses_the_click_position() {
    let mut view = ViewState {
        cursor_x: 900.0,
        cursor_y: 700.0,
        ..ViewState::default()
    };
    view.update(
        ViewMsg::ShowContextMenu {
            x: 240.0,
            y: 180.0,
            target: ContextMenuTarget::ArrangementEmpty,
        },
        &TimelineEditorState::default(),
        ViewCtx::default(),
    );

    let menu = view.context_menu.expect("context menu");
    assert_eq!((menu.x, menu.y), (240.0, 180.0));
}

#[test]
fn passive_view_updates_do_not_dismiss_an_arrange_context_menu() {
    let mut view = ViewState::default();
    let timeline = TimelineEditorState::default();
    view.update(
        ViewMsg::ShowContextMenu {
            x: 240.0,
            y: 180.0,
            target: ContextMenuTarget::ArrangementEmpty,
        },
        &timeline,
        ViewCtx::default(),
    );

    for message in [
        ViewMsg::CursorMoved(10.0, 20.0),
        ViewMsg::WindowResized(1400.0, 900.0),
        ViewMsg::MouseReleased,
    ] {
        view.update(message, &timeline, ViewCtx::default());
        assert!(view.context_menu.is_some());
    }
}

#[test]
fn a_track_header_stays_hovered_whichever_order_enter_and_leave_arrive() {
    let mut view = ViewState::default();
    let timeline = TimelineEditorState::default();
    let (upper, lower) = (TrackId::new(), TrackId::new());
    let hover = |view: &mut ViewState, track_id, hovered| {
        view.update(
            ViewMsg::TrackHeaderHovered { track_id, hovered },
            &timeline,
            ViewCtx::default(),
        );
    };

    hover(&mut view, lower, true);
    hover(&mut view, upper, true);
    hover(&mut view, lower, false);
    assert_eq!(view.hovered_track_header, Some(upper));

    hover(&mut view, upper, false);
    assert_eq!(view.hovered_track_header, None);
}

#[test]
fn finish_editing_track_name_emits_rename() {
    let mut v = ViewState::default();
    let tid = TrackId::new();
    let timeline = TimelineEditorState::default();
    v.update(
        ViewMsg::StartEditingTrackName {
            track_id: tid,
            name: "Old".to_string(),
        },
        &timeline,
        ViewCtx::default(),
    );
    assert_eq!(v.edit_name_text, "Old");
    v.update(
        ViewMsg::EditNameText("New".to_string()),
        &timeline,
        ViewCtx::default(),
    );
    let action = v.update(ViewMsg::FinishEditing, &timeline, ViewCtx::default());
    assert_eq!(
        action.rename,
        Some(RenameRequest::Track(tid, "New".to_string()))
    );
    assert_eq!(v.editing_track_name, None);
}

#[test]
fn one_name_is_typed_at_a_time_and_spaces_alone_are_no_name() {
    let mut v = ViewState::default();
    let timeline = TimelineEditorState::default();
    let track_id = TrackId::new();
    v.update(
        ViewMsg::StartEditingTakeLane {
            track_id,
            lane: 1,
            name: "Take 1".to_string(),
        },
        &timeline,
        ViewCtx::default(),
    );
    v.update(
        ViewMsg::StartEditingTrackName {
            track_id,
            name: "Bass".to_string(),
        },
        &timeline,
        ViewCtx::default(),
    );
    v.update(
        ViewMsg::EditNameText("  Sub  ".to_string()),
        &timeline,
        ViewCtx::default(),
    );
    let action = v.update(ViewMsg::FinishEditing, &timeline, ViewCtx::default());
    assert_eq!(
        action.rename,
        Some(RenameRequest::Track(track_id, "Sub".to_string()))
    );
    v.update(
        ViewMsg::StartEditingTrackName {
            track_id,
            name: "Bass".to_string(),
        },
        &timeline,
        ViewCtx::default(),
    );
    v.update(
        ViewMsg::EditNameText("   ".to_string()),
        &timeline,
        ViewCtx::default(),
    );
    let action = v.update(ViewMsg::FinishEditing, &timeline, ViewCtx::default());
    assert_eq!(action.rename, None);
}

#[test]
fn starts_editing_a_channel_name_without_a_regular_track_lookup() {
    let mut v = ViewState::default();
    let bus_id = TrackId::new();

    v.update(
        ViewMsg::StartEditingTrackName {
            track_id: bus_id,
            name: "A Return".to_string(),
        },
        &TimelineEditorState::default(),
        ViewCtx::default(),
    );

    assert_eq!(v.editing_track_name, Some(bus_id));
    assert_eq!(v.edit_name_text, "A Return");
}

#[test]
fn the_default_grid_follows_zoom_so_a_fit_zoom_drag_lands_on_a_bar() {
    let grid = ViewState::default().arrange_grid;
    let fit_zoom_pixels_per_beat = 1.375;

    assert_eq!(grid.snap_beat(116.5, fit_zoom_pixels_per_beat), 112.0);
    assert_eq!(grid.effective_grid(80.0), SnapGrid::SIXTEENTH);
}

#[test]
fn every_grid_change_is_saved_as_a_preference() {
    let timeline = TimelineEditorState::default();
    let auto = GridChoice::Auto(SnapGrid::QUARTER);
    for msg in [
        ViewMsg::Grid(GridTarget::Arrange, GridCommand::Choose(auto)),
        ViewMsg::Grid(GridTarget::Clip, GridCommand::Choose(auto)),
        ViewMsg::Grid(GridTarget::Arrange, GridCommand::Narrow),
        ViewMsg::Grid(GridTarget::Arrange, GridCommand::Widen),
        ViewMsg::Grid(GridTarget::Arrange, GridCommand::ToggleTriplet),
        ViewMsg::Grid(GridTarget::Arrange, GridCommand::ToggleSnap),
        ViewMsg::Grid(GridTarget::Arrange, GridCommand::ToggleAdaptive),
    ] {
        let action = ViewState::default().update(msg.clone(), &timeline, ViewCtx::default());
        assert!(action.persist_settings, "{msg:?} was not saved");
    }
}

#[test]
fn the_clip_editor_grid_and_the_arrange_grid_change_independently() {
    let mut v = ViewState::default();
    let timeline = TimelineEditorState::default();

    v.update(
        ViewMsg::Grid(
            GridTarget::Clip,
            GridCommand::Choose(GridChoice::Fixed(SnapGrid::THIRTY_SECOND)),
        ),
        &timeline,
        ViewCtx::default(),
    );
    assert_eq!(v.clip_grid.effective_grid(1.375), SnapGrid::THIRTY_SECOND);
    assert_eq!(v.arrange_grid.effective_grid(1.375), SnapGrid::FOUR_BARS);

    v.update(
        ViewMsg::Grid(
            GridTarget::Arrange,
            GridCommand::Choose(GridChoice::Fixed(SnapGrid::BAR)),
        ),
        &timeline,
        ViewCtx::default(),
    );
    v.update(
        ViewMsg::Grid(GridTarget::Arrange, GridCommand::Narrow),
        &timeline,
        ViewCtx::default(),
    );
    v.update(
        ViewMsg::Grid(GridTarget::Arrange, GridCommand::ToggleSnap),
        &timeline,
        ViewCtx::default(),
    );
    assert_eq!(v.arrange_grid.selected, SnapGrid::QUARTER);
    assert!(!v.arrange_grid.snap_enabled);
    assert_eq!(v.clip_grid.effective_grid(1.375), SnapGrid::THIRTY_SECOND);
    assert!(v.clip_grid.snap_enabled);
}

#[test]
fn grid_commands_update_the_arrange_grid() {
    let mut v = ViewState::default();
    v.update(
        ViewMsg::Grid(
            GridTarget::Arrange,
            GridCommand::Choose(GridChoice::Fixed(SnapGrid::EIGHTH)),
        ),
        &TimelineEditorState::default(),
        ViewCtx::default(),
    );
    assert!(v.arrange_grid.snap_enabled);
    assert!(!v.arrange_grid.adaptive);

    v.update(
        ViewMsg::Grid(GridTarget::Arrange, GridCommand::Narrow),
        &TimelineEditorState::default(),
        ViewCtx::default(),
    );
    assert_eq!(v.arrange_grid.selected, SnapGrid::SIXTEENTH);
    v.update(
        ViewMsg::Grid(GridTarget::Arrange, GridCommand::Widen),
        &TimelineEditorState::default(),
        ViewCtx::default(),
    );
    assert_eq!(v.arrange_grid.selected, SnapGrid::EIGHTH);
    v.update(
        ViewMsg::Grid(GridTarget::Arrange, GridCommand::ToggleTriplet),
        &TimelineEditorState::default(),
        ViewCtx::default(),
    );
    assert_eq!(v.arrange_grid.selected, SnapGrid::EIGHTH.triplet());
    v.update(
        ViewMsg::Grid(GridTarget::Arrange, GridCommand::ToggleSnap),
        &TimelineEditorState::default(),
        ViewCtx::default(),
    );
    assert!(!v.arrange_grid.snap_enabled);
    v.update(
        ViewMsg::Grid(GridTarget::Arrange, GridCommand::ToggleAdaptive),
        &TimelineEditorState::default(),
        ViewCtx::default(),
    );
    assert!(v.arrange_grid.adaptive);
    assert_eq!(
        v.arrange_grid.effective_grid(20.0),
        SnapGrid::QUARTER.triplet()
    );
    v.update(
        ViewMsg::Grid(GridTarget::Arrange, GridCommand::Narrow),
        &TimelineEditorState::default(),
        ViewCtx::default(),
    );
    assert_eq!(
        v.arrange_grid.effective_grid(20.0),
        SnapGrid::EIGHTH.triplet()
    );
    v.update(
        ViewMsg::Grid(GridTarget::Arrange, GridCommand::Widen),
        &TimelineEditorState::default(),
        ViewCtx::default(),
    );
    assert_eq!(
        v.arrange_grid.effective_grid(20.0),
        SnapGrid::QUARTER.triplet()
    );
}

#[test]
fn cancel_editing_clears_all_edit_state() {
    let mut v = ViewState {
        editing_track_name: Some(TrackId::new()),
        edit_name_text: "x".to_string(),
        ..ViewState::default()
    };
    let action = v.update(
        ViewMsg::CancelEditing,
        &TimelineEditorState::default(),
        ViewCtx::default(),
    );
    assert_eq!(v.editing_track_name, None);
    assert!(v.edit_name_text.is_empty());
    assert!(action.close_device_menu);
}

#[test]
fn detail_panel_resize_works_in_device_mode_too() {
    let mut view = ViewState {
        detail_panel_tab: DetailPanelTab::Devices,
        ..ViewState::default()
    };
    let timeline = TimelineEditorState::default();

    view.update(
        ViewMsg::BeginDetailPanelResize,
        &timeline,
        ViewCtx::default(),
    );
    assert!(
        view.detail_panel_resize_active,
        "the rack resizes on the device tab as well"
    );
    view.update(
        ViewMsg::ResizeDetailPanel(420.0),
        &timeline,
        ViewCtx::default(),
    );
    assert_eq!(view.detail_panel_height, Some(420.0));
}

#[test]
fn detail_panel_resize_commits_one_global_view_preference() {
    let mut view = ViewState::default();
    let timeline = TimelineEditorState::default();

    view.update(
        ViewMsg::ResizeDetailPanel(420.0),
        &timeline,
        ViewCtx::default(),
    );
    assert_eq!(view.detail_panel_height, None);

    view.update(
        ViewMsg::BeginDetailPanelResize,
        &timeline,
        ViewCtx::default(),
    );
    view.update(
        ViewMsg::ResizeDetailPanel(420.0),
        &timeline,
        ViewCtx::default(),
    );
    let action = view.update(ViewMsg::EndDetailPanelResize, &timeline, ViewCtx::default());

    assert_eq!(view.detail_panel_height, Some(420.0));
    assert!(!view.detail_panel_resize_active);
    assert!(action.persist_settings);
}

#[test]
fn dragging_the_divider_in_mix_leaves_the_arrange_split_alone() {
    let mut view = ViewState {
        workspace: Workspace::Mix,
        ..ViewState::default()
    };
    let timeline = TimelineEditorState::default();

    for msg in [
        ViewMsg::BeginDetailPanelResize,
        ViewMsg::ResizeDetailPanel(420.0),
    ] {
        view.update(msg, &timeline, ViewCtx::default());
    }
    let action = view.update(ViewMsg::EndDetailPanelResize, &timeline, ViewCtx::default());

    assert_eq!(view.detail_panel_height, None);
    assert!(action.persist_settings);
}
