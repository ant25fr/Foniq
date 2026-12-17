//! Audio clip editor tests: markers and warp.

use super::*;

#[test]
fn dragging_a_transient_handle_promotes_and_warps_in_one_gesture() {
    let mut widget = widget();
    widget.grid.snap_enabled = false;
    widget.transient_markers.replace_suggestions([300]);
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let handle = Point::new(widget.source_to_x(300, &bounds), AUDIO_RULER_HEIGHT + 3.0);
    let target = Point::new(400.0, AUDIO_RULER_HEIGHT + 3.0);
    let mut state = AudioClipDetailState::default();

    widget.update(
        &mut state,
        canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(handle),
    );
    let promoted = widget
        .update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::CursorMoved { position: target }),
            bounds,
            mouse::Cursor::Available(target),
        )
        .1;

    assert!(matches!(
        arrangement_message(promoted),
        Some(ArrangementMsg::AddWarpMarker {
            source_frame: 300,
            timeline_frame: 400,
            ..
        })
    ));
}

#[test]
fn a_warp_drag_whose_add_was_refused_retries_it_instead_of_dying() {
    let mut widget = widget();
    widget.grid.snap_enabled = false;
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let target = Point::new(500.0, AUDIO_RULER_HEIGHT + 3.0);
    let mut state = AudioClipDetailState {
        drag: Some(AudioMarkerDrag::Warp {
            source_frame: 300,
            current_timeline_frame: 400,
            undo_gesture: UndoGestureId::new(),
        }),
        ..Default::default()
    };

    // The transient's promotion was refused (collision, window edge), so no
    // marker exists at its source frame: moving on retries the add rather
    // than moving a marker that was never created.
    let retried = widget
        .update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::CursorMoved { position: target }),
            bounds,
            mouse::Cursor::Available(target),
        )
        .1;
    assert!(matches!(
        arrangement_message(retried),
        Some(ArrangementMsg::AddWarpMarker {
            source_frame: 300,
            timeline_frame: 500,
            ..
        })
    ));

    // Once the marker exists, the same drag moves it.
    assert!(widget.warp_markers.add(300, 200, 100, 900, 800));
    let mut state = AudioClipDetailState {
        drag: Some(AudioMarkerDrag::Warp {
            source_frame: 300,
            current_timeline_frame: 400,
            undo_gesture: UndoGestureId::new(),
        }),
        ..Default::default()
    };
    let moved = widget
        .update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::CursorMoved { position: target }),
            bounds,
            mouse::Cursor::Available(target),
        )
        .1;
    assert!(matches!(
        arrangement_message(moved),
        Some(ArrangementMsg::MoveWarpMarker {
            source_frame: 300,
            timeline_frame: 500,
            ..
        })
    ));
}

#[test]
fn double_clicking_empty_waveform_adds_a_transient_marker() {
    let widget = widget();
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let pointer = Point::new(200.0, 80.0);
    let mut state = AudioClipDetailState::default();

    let first = widget
        .update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(pointer),
        )
        .1;
    assert!(matches!(
        arrangement_message(first),
        Some(ArrangementMsg::SelectTransientMarker {
            source_frame: None,
            ..
        })
    ));
    let second = widget
        .update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(pointer),
        )
        .1;
    assert!(matches!(
        arrangement_message(second),
        Some(ArrangementMsg::AddTransientMarker {
            source_frame: 300,
            ..
        })
    ));
}

#[test]
fn warp_marker_drag_selects_its_source_anchor_and_snaps_timeline_position() {
    let mut widget = widget();
    assert!(widget.warp_markers.add(300, 200, 100, 900, 800));
    starts_at_its_window(&mut widget);
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let marker = Point::new(widget.timeline_to_x(300, &bounds), 25.0);
    let target = Point::new(400.0, 25.0);
    let mut state = AudioClipDetailState::default();

    let selected = widget
        .update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(marker),
        )
        .1;
    assert!(matches!(
        arrangement_message(selected),
        Some(ArrangementMsg::SelectWarpMarker {
            source_frame: Some(300),
            ..
        })
    ));

    let moved = widget
        .update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::CursorMoved { position: target }),
            bounds,
            mouse::Cursor::Available(target),
        )
        .1;
    assert!(matches!(
        arrangement_message(moved),
        Some(ArrangementMsg::MoveWarpMarker {
            source_frame: 300,
            timeline_frame: 500,
            ..
        })
    ));
}

#[test]
fn source_markers_follow_the_piecewise_timeline_map() {
    let mut widget = widget();
    assert!(widget.warp_markers.add(300, 400, 100, 900, 800));
    starts_at_its_window(&mut widget);
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));

    assert_eq!(widget.source_to_x(300, &bounds), 400.0);
    assert_eq!(widget.transient_source_from_x(200.0, &bounds), 200);
}

#[test]
fn audio_loop_drag_skips_an_unchanged_snapped_region() {
    let mut widget = widget();
    widget.loop_end = 600;
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let end = Point::new(widget.timeline_to_x(widget.loop_end, &bounds), 5.0);
    let mut state = AudioClipDetailState::default();

    widget.update(
        &mut state,
        canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(end),
    );
    let message = widget
        .update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::CursorMoved { position: end }),
            bounds,
            mouse::Cursor::Available(end),
        )
        .1;

    assert!(message.is_none());
}

#[test]
fn audio_loop_overshoot_keeps_one_grid_cell_between_the_handles() {
    let mut widget = widget();
    widget.loop_end = 900;
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let start = Point::new(widget.timeline_to_x(widget.loop_start, &bounds), 5.0);
    let past_end = Point::new(1_000.0, 5.0);
    let mut state = AudioClipDetailState::default();

    widget.update(
        &mut state,
        canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(start),
    );
    let message = widget
        .update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::CursorMoved { position: past_end }),
            bounds,
            mouse::Cursor::Available(past_end),
        )
        .1;

    assert!(matches!(
        arrangement_message(message),
        Some(ArrangementMsg::SetClipLoopRegion {
            loop_start: 400,
            loop_end: 900,
            ..
        })
    ));
}

#[test]
fn a_loop_end_past_the_clip_end_is_drawn_and_grabbed_where_it_is() {
    let mut widget = widget();
    widget.grid.snap_enabled = false;
    widget.duration_samples = 400;
    widget.loop_end = 700;
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let end = Point::new(widget.timeline_to_x(widget.loop_end, &bounds), 5.0);
    assert_eq!(end.x, 600.0);
    let target = Point::new(650.0, 5.0);
    let mut state = AudioClipDetailState::default();

    widget.update(
        &mut state,
        canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(end),
    );
    let message = widget
        .update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::CursorMoved { position: target }),
            bounds,
            mouse::Cursor::Available(target),
        )
        .1;

    assert!(matches!(
        arrangement_message(message),
        Some(ArrangementMsg::SetClipLoopRegion { loop_end: 750, .. })
    ));
}

#[test]
fn a_looped_start_marker_drags_past_the_clip_end_inside_its_loop() {
    let mut widget = widget();
    widget.grid.snap_enabled = false;
    widget.duration_samples = 400;
    widget.loop_end = 900;
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let start = Point::new(widget.timeline_to_x(widget.start_marker, &bounds), 15.0);
    let target = Point::new(600.0, 15.0);
    let mut state = AudioClipDetailState::default();

    widget.update(
        &mut state,
        canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(start),
    );
    let message = widget
        .update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::CursorMoved { position: target }),
            bounds,
            mouse::Cursor::Available(target),
        )
        .1;

    assert!(matches!(
        arrangement_message(message),
        Some(ArrangementMsg::SetClipStartMarker {
            start_marker: 700,
            ..
        })
    ));
}

#[test]
fn moving_the_whole_audio_loop_stops_at_the_source_end() {
    let widget = widget();
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let grab = Point::new(200.0, 5.0);
    let past_the_source = Point::new(2_000.0, 5.0);
    let mut state = AudioClipDetailState::default();

    widget.update(
        &mut state,
        canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(grab),
    );
    let message = widget
        .update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::CursorMoved {
                position: past_the_source,
            }),
            bounds,
            mouse::Cursor::Available(past_the_source),
        )
        .1;

    assert!(matches!(
        arrangement_message(message),
        Some(ArrangementMsg::SetClipLoopRegion {
            loop_start: 600,
            loop_end: 1_000,
            ..
        })
    ));
}

#[test]
fn dragging_down_the_audio_ruler_zooms_in_around_the_press() {
    let mut widget = widget();
    widget.bpm = 1_200.0;
    widget.view = stored(TimelineViewport::new(2.0, 0.0));
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let press = Point::new(100.0, 25.0);
    let frame_under_press = widget.x_to_timeline_frame(press.x, &bounds);
    let mut state = AudioClipDetailState::default();

    let pressed = widget.update(
        &mut state,
        canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(press),
    );
    assert_eq!(pressed.0, canvas::event::Status::Captured);
    let below = Point::new(press.x, press.y + 60.0);
    let message = widget
        .update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::CursorMoved { position: below }),
            bounds,
            mouse::Cursor::Available(below),
        )
        .1;
    let Some(Message::View(ViewMsg::SetClipEditorView { viewport, .. })) = message else {
        panic!("expected a clip editor view, got {message:?}");
    };
    widget.view = stored(viewport);

    assert!(viewport.zoom_level > 2.0);
    assert!((widget.x_to_timeline_frame(press.x, &bounds) - frame_under_press).abs() < 1e-3);
}

#[test]
fn pressing_an_audio_loop_handle_pins_the_framing_so_the_drag_does_not_reframe() {
    let mut widget = widget();
    widget.bpm = 1_200.0;
    widget.view = None;
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let end_x = widget.timeline_to_x(widget.loop_end, &bounds);

    let pressed = widget.update(
        &mut AudioClipDetailState::default(),
        canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(Point::new(end_x, 5.0)),
    );
    let Some(Message::View(ViewMsg::SetClipEditorView { viewport, .. })) = pressed.1 else {
        panic!("expected the framing to be pinned, got {:?}", pressed.1);
    };
    widget.view = stored(viewport);
    widget.loop_end = 900;

    assert!((widget.timeline_to_x(500, &bounds) - end_x).abs() < 1e-3);
}
