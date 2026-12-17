//! Clip lane canvas tests: trimming and fades.

use super::*;

#[test]
fn a_clip_move_step_reports_the_clip_edge_it_locked_onto() {
    let (canvas, clip_id) = canvas_beside_an_off_grid_clip();

    let step = drag_step(title_drag_message(&canvas, 4.15, Modifiers::empty())).expect("a step");

    assert_eq!(step.kind, crate::state::ClipDragKind::Move);
    assert_eq!((step.anchor, step.origin_track), (clip_id, canvas.track_id));
    assert!((step.origin.start_beats - 1.1).abs() < 1e-4);
    let guide = step.guide.expect("a snapped move locks onto a line");
    assert_eq!(guide.kind, crate::timeline_snap::SnapTargetKind::ClipEdge);
    assert!((guide.beat - 9.3).abs() < 1e-9, "guide at {}", guide.beat);
}

#[test]
fn an_alt_clip_move_step_shows_no_guide() {
    let (canvas, _) = canvas_beside_an_off_grid_clip();

    let step = drag_step(title_drag_message(&canvas, 4.15, Modifiers::ALT)).expect("a step");

    assert_eq!(step.guide, None);
}

#[test]
fn a_clip_end_step_reports_the_grid_line_it_locked_onto() {
    let (canvas, _) = canvas_with_off_grid_audio_clip();

    let step = drag_step(end_drag_message(&canvas, 7.05, Modifiers::empty())).expect("a step");

    assert_eq!(
        step.kind,
        crate::state::ClipDragKind::Resize(crate::state::ClipEdge::End)
    );
    assert_eq!(
        step.guide,
        Some(crate::timeline_snap::SnapTarget {
            beat: 7.0,
            kind: crate::timeline_snap::SnapTargetKind::Grid,
        })
    );
}

#[test]
fn dragging_a_clip_locks_its_end_onto_another_lanes_off_grid_clip_start() {
    let (canvas, _) = canvas_beside_an_off_grid_clip();

    // 4.15 beats of travel ends the 4 beat Clip at 9.25, just short of the
    // other Clip's start, where the grid alone would end it at 9.1.
    let start = moved_start_after_drag(&canvas, 4.15, Modifiers::empty()).expect("a move");

    assert!((start + 4.0 - 9.3).abs() < 1e-4, "ended at {}", start + 4.0);
}

#[test]
fn resizing_a_clip_locks_its_end_onto_another_lanes_off_grid_clip_start() {
    let (canvas, _) = canvas_beside_an_off_grid_clip();

    let length = resize_length_after_drag(&canvas, 9.2).expect("a resize");

    assert!(
        (1.1 + length - 9.3).abs() < 1e-4,
        "ended at {}",
        1.1 + length
    );
}

#[test]
fn clicking_near_another_lanes_clip_start_seeks_onto_it() {
    let (canvas, _) = canvas_beside_an_off_grid_clip();

    let beat =
        seek_beat_after_click(&canvas, 9.2, CLIP_BODY_Y, Modifiers::empty()).expect("a seek");

    assert!((beat - 9.3).abs() < 1e-9, "seeked to {beat}");
}

#[test]
fn an_alt_drag_moves_a_clip_exactly_with_the_pointer() {
    let (canvas, _) = canvas_beside_an_off_grid_clip();

    let start = moved_start_after_drag(&canvas, 4.15, Modifiers::ALT).expect("a move");

    assert!((start - 5.25).abs() < 1e-3, "moved to {start}");
}

#[test]
fn an_alt_resize_ends_a_clip_exactly_under_the_pointer() {
    let (canvas, _) = canvas_beside_an_off_grid_clip();

    let length = resize_length_after_modified_drag(&canvas, 9.2, Modifiers::ALT).expect("a resize");

    assert!(
        (1.1 + length - 9.2).abs() < 1e-3,
        "ended at {}",
        1.1 + length
    );
}

#[test]
fn trimming_an_off_grid_clip_starts_it_on_the_grid_line_under_the_pointer() {
    let (canvas, _) = canvas_with_off_grid_audio_clip();

    let start =
        trimmed_start_after_drag(&canvas, CLIP_Y + 4.0, 2.05, Modifiers::empty()).expect("a trim");

    assert!((start - 2.0).abs() < 1e-9, "started at {start}");
}

#[test]
fn a_clip_start_trims_from_anywhere_down_its_edge() {
    let (canvas, _) = canvas_with_off_grid_audio_clip();

    let start =
        trimmed_start_after_drag(&canvas, CLIP_FOOT_Y, 0.5, Modifiers::empty()).expect("a trim");

    assert!((start - 0.5).abs() < 1e-9, "started at {start}");
}

#[test]
fn a_clip_end_resizes_from_anywhere_down_its_edge() {
    let (canvas, _) = canvas_with_off_grid_audio_clip();
    let end = Point::new(canvas.beat_to_x(5.1) - 2.0, CLIP_FOOT_Y);
    let mut state = ClipInteractionState::default();

    left_event(
        &canvas,
        &mut state,
        iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left),
        end,
    );
    let target = Point::new(canvas.beat_to_x(6.0), end.y);
    let moved = left_event(
        &canvas,
        &mut state,
        iced::mouse::Event::CursorMoved { position: target },
        target,
    );

    assert!(
        matches!(
            drag_edit(moved.as_ref()),
            Some(ArrangementMsg::ResizeSelectedClips { .. })
        ),
        "{moved:?}"
    );
}

#[test]
fn an_alt_trim_starts_a_clip_exactly_under_the_pointer() {
    let (canvas, _) = canvas_with_off_grid_audio_clip();

    let start =
        trimmed_start_after_drag(&canvas, CLIP_Y + 4.0, 2.05, Modifiers::ALT).expect("a trim");

    assert!((start - 2.05).abs() < 1e-3, "started at {start}");
}

#[test]
fn a_trim_past_a_clips_end_leaves_its_shortest_length() {
    let (canvas, _) = canvas_with_off_grid_audio_clip();
    let shortest = crate::state::SHORTEST_LENGTH_BEATS;

    let start =
        trimmed_start_after_drag(&canvas, CLIP_Y + 4.0, 7.0, Modifiers::empty()).expect("a trim");

    assert!(
        (start - (5.1 - shortest)).abs() < 1e-6,
        "started at {start}"
    );
}

#[test]
fn a_shaky_click_on_a_clip_start_never_trims_it() {
    let (canvas, _) = canvas_with_off_grid_audio_clip();
    let start = Point::new(canvas.beat_to_x(1.1) + 2.0, CLIP_Y + 4.0);
    let jitter = Point::new(start.x + 3.0, start.y + 1.0);
    let mut state = ClipInteractionState::default();

    left_event(
        &canvas,
        &mut state,
        iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left),
        start,
    );
    let moved = left_event(
        &canvas,
        &mut state,
        iced::mouse::Event::CursorMoved { position: jitter },
        jitter,
    );

    assert!(
        !matches!(
            drag_edit(moved.as_ref()),
            Some(ArrangementMsg::TrimSelectedClipsStart { .. })
        ),
        "3 px of travel is a click: {moved:?}"
    );
}

#[test]
fn the_pointer_shows_a_resize_cursor_on_either_clip_edge() {
    let (canvas, _) = canvas_with_off_grid_audio_clip();
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0));
    let cursor_at = |beat: f64, dx: f32| {
        <TrackClipCanvas as canvas::Program<Message>>::mouse_interaction(
            &canvas,
            &ClipInteractionState::default(),
            bounds,
            mouse::Cursor::Available(Point::new(canvas.beat_to_x(beat) + dx, CLIP_FOOT_Y)),
        )
    };

    assert_eq!(
        cursor_at(1.1, 2.0),
        mouse::Interaction::ResizingHorizontally
    );
    assert_eq!(
        cursor_at(5.1, -2.0),
        mouse::Interaction::ResizingHorizontally
    );
    assert_eq!(cursor_at(3.0, 0.0), mouse::Interaction::Text);
}

#[test]
fn the_pointer_is_an_i_beam_wherever_a_click_seeks_and_a_drag_selects_time() {
    let (canvas, _) = canvas_with_off_grid_audio_clip();
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0));
    let cursor_at = |beat: f64, y: f32| {
        <TrackClipCanvas as canvas::Program<Message>>::mouse_interaction(
            &canvas,
            &ClipInteractionState::default(),
            bounds,
            mouse::Cursor::Available(Point::new(canvas.beat_to_x(beat), y)),
        )
    };

    assert_eq!(cursor_at(3.0, CLIP_BODY_Y), mouse::Interaction::Text);
    assert_eq!(cursor_at(3.0, CLIP_Y + 4.0), mouse::Interaction::Grab);
    assert_eq!(cursor_at(8.0, CLIP_BODY_Y), mouse::Interaction::Text);
}

#[test]
fn a_short_clip_at_fit_zoom_moves_when_dragged_near_its_start() {
    let canvas = canvas_with_a_short_clip_at_fit_zoom();
    let start = Point::new(canvas.beat_to_x(4.0) + 5.0, CLIP_Y + 4.0);
    let target = Point::new(start.x + 20.0, start.y);
    let mut state = ClipInteractionState::default();

    left_event(
        &canvas,
        &mut state,
        iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left),
        start,
    );
    let dragged = left_event(
        &canvas,
        &mut state,
        iced::mouse::Event::CursorMoved { position: target },
        target,
    );

    assert!(
        matches!(
            drag_edit(dragged.as_ref()),
            Some(ArrangementMsg::MoveSelectedClips { .. })
        ),
        "{dragged:?}"
    );
}

#[test]
fn a_short_clip_at_fit_zoom_shows_the_grab_cursor_near_its_start() {
    let canvas = canvas_with_a_short_clip_at_fit_zoom();

    let cursor = <TrackClipCanvas as canvas::Program<Message>>::mouse_interaction(
        &canvas,
        &ClipInteractionState::default(),
        Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0)),
        mouse::Cursor::Available(Point::new(canvas.beat_to_x(4.0) + 5.0, CLIP_Y + 4.0)),
    );

    assert_eq!(cursor, mouse::Interaction::Grab);
}

#[test]
fn a_clips_end_zone_stops_at_its_drawn_right_edge() {
    let (canvas, clip_id) = canvas_with_selected_audio_clip();
    let end_x = canvas.beat_to_x(canvas.clips[0].duration as f64 / canvas.spb());

    let inside = canvas.hit_test(end_x - 1.5).expect("the clip");

    assert_eq!(
        (inside.clip_id, inside.edge),
        (clip_id, Some(crate::state::ClipEdge::End))
    );
    assert!(
        canvas.hit_test(end_x - 0.5).is_none(),
        "the gap after the clip is lane"
    );
}

#[test]
fn pressing_where_clips_overlap_picks_the_one_drawn_on_top() {
    let (mut canvas, under_id) = canvas_with_selected_audio_clip();
    canvas.selected_clips.clear();
    canvas.clips[0].duration = (8.0 * canvas.spb()) as u64;
    let (other, on_top_id) = canvas_with_selected_audio_clip();
    let mut on_top = other.clips.into_iter().next().expect("a clip");
    on_top.position = (4.0 * canvas.spb()) as u64;
    canvas.clips.push(on_top);
    let press = Point::new(canvas.beat_to_x(6.0), CLIP_Y + 4.0);

    let pressed = left_event(
        &canvas,
        &mut ClipInteractionState::default(),
        iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left),
        press,
    );

    match pressed {
        Some(Message::Arrangement(ArrangementMsg::SelectArrangementClip {
            selection: crate::state::ArrangementSelection::AudioClip { clip_id, .. },
            ..
        })) => assert_eq!(
            clip_id, on_top_id,
            "picked the clip underneath, {under_id:?}"
        ),
        other => panic!("expected a clip selection, got {other:?}"),
    }
}

#[test]
fn a_clip_dragged_down_a_tall_lane_changes_track_only_past_its_bottom_edge() {
    let (mut canvas, clip_id) = canvas_with_selected_audio_clip();
    let below = TrackId::new();
    canvas.track_ids = vec![canvas.track_id, below];
    canvas.row_spans = crate::widgets::timeline::build_row_spans([
        (canvas.track_id, 210.0, 0.0),
        (below, 52.0, 0.0),
    ]);
    let x = canvas.beat_to_x(1.0);
    let mut state = ClipInteractionState::default();
    left_event(
        &canvas,
        &mut state,
        iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left),
        Point::new(x, CLIP_Y + 4.0),
    );

    let target_at = |state: &mut ClipInteractionState, y: f32| {
        let point = Point::new(x, y);
        let message = left_event(
            &canvas,
            state,
            iced::mouse::Event::CursorMoved { position: point },
            point,
        );
        match drag_edit(message.as_ref()) {
            Some(ArrangementMsg::MoveSelectedClips {
                anchor,
                target_track,
                ..
            }) if *anchor == clip_id => *target_track,
            other => panic!("expected a clip move, got {other:?}"),
        }
    };

    assert_eq!(target_at(&mut state, 209.0), canvas.track_id);
    assert_eq!(target_at(&mut state, 210.0), below);
}

#[test]
fn a_lanes_cached_layer_outlasts_playback_and_the_steps_of_a_drag() {
    let mut content = TrackTimelineContent::default();
    content.note_clips.push(note_clip(0.0));
    content.note_clips.push(note_clip(32.0));
    let dragged = content.note_clips[0].id;

    let resting = cached_layer_key(&content, |_| {});
    let playing = cached_layer_key(&content, |canvas| {
        canvas.playhead_beats = 9.0;
    });
    content.note_clips[0].position_beats = 2.0;
    let first_step = cached_layer_key(&content, |canvas| dragging(canvas, dragged));
    content.note_clips[0].position_beats = 6.0;
    content.note_clips[0].duration_beats = 12.0;
    let later_step = cached_layer_key(&content, |canvas| dragging(canvas, dragged));

    assert_eq!(playing, resting);
    assert_eq!(later_step, first_step);
}

#[test]
fn a_lanes_cached_layer_is_redrawn_when_a_resting_clip_or_the_view_changes() {
    let mut content = TrackTimelineContent::default();
    content.note_clips.push(note_clip(0.0));
    content.note_clips.push(note_clip(32.0));
    let first = content.note_clips[0].id;
    let resting = cached_layer_key(&content, |_| {});

    let selected = cached_layer_key(&content, |canvas| {
        canvas.selected_clips.insert(first);
    });
    let scrolled = cached_layer_key(&content, |canvas| canvas.scroll_offset_beats = 1.0);
    let muted = cached_layer_key(&content, |canvas| canvas.muted = true);
    let looped = cached_layer_key(&content, |canvas| {
        canvas.loop_enabled = true;
        canvas.loop_start_beats = 4.0;
        canvas.loop_end_beats = 8.0;
    });
    let loop_moved = cached_layer_key(&content, |canvas| {
        canvas.loop_enabled = true;
        canvas.loop_start_beats = 4.0;
        canvas.loop_end_beats = 12.0;
    });
    let taller = track_canvas(&content, 1.0).static_layer_key(Rectangle {
        height: 2.0 * LANE.height,
        ..LANE
    });
    let mut moved = content.clone();
    moved.note_clips[1].position_beats = 36.0;
    let mut edited = content.clone();
    edited.note_clips[1].notes[0].pitch += 1;
    let mut renamed = content.clone();
    renamed.note_clips[1].name = "Verse".into();

    for changed in [
        selected,
        scrolled,
        muted,
        looped,
        taller,
        cached_layer_key(&moved, |_| {}),
        cached_layer_key(&edited, |_| {}),
        cached_layer_key(&renamed, |_| {}),
    ] {
        assert_ne!(changed, resting);
    }
    assert_ne!(loop_moved, looped);
}

#[test]
fn an_unselected_clip_s_title_bar_keeps_its_clicks_over_the_gain_handle() {
    let (mut canvas, clip_id) = canvas_with_selected_audio_clip();
    let width = canvas.geometry().width_for_beats(4.0);
    let handle = fade_drag::gain_handle(0.0, width).expect("a wide clip has a gain handle");
    // Just above the body, then just inside it.
    let on_title = Point::new(handle.x, CLIP_Y + CLIP_TITLE_HEIGHT - 1.0);
    let in_body = Point::new(handle.x, handle.y);
    assert!(canvas.gain_handle_hit(on_title).is_some());
    assert!(canvas.gain_handle_hit(in_body).is_some());
    canvas.selected_clips.remove(&clip_id);
    assert!(canvas.gain_handle_hit(on_title).is_none());
    assert!(canvas.gain_handle_hit(in_body).is_some());
}

#[test]
fn a_double_click_on_a_clip_selects_it_and_opens_its_editor() {
    let mut canvas = empty_track_canvas();
    let clip_id = ClipId::new();
    canvas.clips.push(TimelineClip {
        gain_envelope: Default::default(),
        muted: false,
        stretch: Default::default(),
        color: None,
        clip_id,
        position: 0,
        duration: 44_100,
        name: "Clip".into(),
        peaks: Arc::new(Vec::new()),
        peak_span_frames: None,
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
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0));
    let at = mouse::Cursor::Available(Point::new(10.0, 40.0));
    let mut state = ClipInteractionState::default();
    let click = |state: &mut ClipInteractionState| {
        let press = <TrackClipCanvas as canvas::Program<Message>>::update(
            &canvas,
            state,
            canvas::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
            bounds,
            at,
        );
        let _ = <TrackClipCanvas as canvas::Program<Message>>::update(
            &canvas,
            state,
            canvas::Event::Mouse(iced::mouse::Event::ButtonReleased(
                iced::mouse::Button::Left,
            )),
            bounds,
            at,
        );
        press.1
    };
    let first = click(&mut state);
    assert!(!matches!(first, Some(Message::Batch(_))));
    let second = click(&mut state);
    let Some(Message::Batch(messages)) = second else {
        panic!("{second:?}");
    };
    assert!(messages
        .iter()
        .any(|message| matches!(message, Message::View(ViewMsg::ShowClipEditor))));
    assert!(state.drag.is_none());
}

#[test]
fn muting_one_clip_redraws_the_cached_layer_so_it_is_darkened() {
    let mut content = TrackTimelineContent::default();
    content.note_clips.push(note_clip(0.0));
    content.note_clips.push(note_clip(32.0));
    let resting = cached_layer_key(&content, |_| {});

    let mut muted = content.clone();
    muted.note_clips[1].muted = true;
    assert_ne!(cached_layer_key(&muted, |_| {}), resting);
    muted.note_clips[1].muted = false;
    assert_eq!(cached_layer_key(&muted, |_| {}), resting);
}

#[test]
fn a_right_click_in_a_scrolled_lane_asks_for_the_menu_at_the_pointer() {
    let (canvas, _) = canvas_with_selected_audio_clip();
    let mut state = ClipInteractionState::default();
    // In a scrolled list the lane's bounds sit far down the content.
    let bounds = Rectangle::new(Point::new(0.0, 900.0), Size::new(800.0, 80.0));
    let position = Point::new(canvas.beat_to_x(6.8), 900.0 + CLIP_BODY_Y);
    let message = <TrackClipCanvas as canvas::Program<Message>>::update(
        &canvas,
        &mut state,
        canvas::Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Right,
        )),
        bounds,
        mouse::Cursor::Available(position),
    )
    .1;
    match message {
        Some(Message::View(ViewMsg::ShowContextMenu { x, y, .. })) => {
            assert!(x.is_nan() && y.is_nan(), "({x}, {y})");
        }
        other => panic!("no menu asked: {other:?}"),
    }
}

#[test]
fn a_lanes_cached_layer_is_redrawn_when_a_clip_is_given_another_colour() {
    let mut content = TrackTimelineContent::default();
    content.note_clips.push(note_clip(0.0));
    let resting = cached_layer_key(&content, |_| {});

    content.note_clips[0].color_index = Some(2);
    let first = cached_layer_key(&content, |_| {});
    content.note_clips[0].color_index = Some(5);
    let second = cached_layer_key(&content, |_| {});

    assert_ne!(first, resting);
    assert_ne!(second, first);
}
