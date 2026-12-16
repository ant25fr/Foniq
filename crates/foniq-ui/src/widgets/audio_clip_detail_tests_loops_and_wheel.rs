//! Audio clip editor tests: loops and wheel.

use super::*;

#[test]
fn right_clicking_waveform_opens_transient_context_at_source_frame() {
    let widget = widget();
    let bounds = Rectangle::new(Point::new(20.0, 40.0), iced::Size::new(800.0, 200.0));
    let cursor = Point::new(420.0, 120.0);
    let message = widget
        .update(
            &mut AudioClipDetailState::default(),
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
            bounds,
            mouse::Cursor::Available(cursor),
        )
        .1;

    assert!(matches!(
        message,
        Some(Message::View(ViewMsg::ShowContextMenu {
            x,
            y,
            target: ContextMenuTarget::AudioClipDetail {
                location: foniq_project::TimelineLocation::Arrange,
                track_id,
                clip_id,
                source_frame: 500,
                timeline_frame: 400,
                transient_marker: None,
                warp_marker: None,
            },
        })) if x.is_nan() && y.is_nan()
            && track_id == widget.track_id && clip_id == widget.clip_id
    ));
}


#[test]
fn audio_loop_end_marker_drag_edits_source_frames() {
    let widget = widget();
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let end = Point::new(widget.timeline_to_x(widget.loop_end, &bounds), 5.0);
    let target = Point::new(600.0, 5.0);
    let mut state = AudioClipDetailState::default();

    let pressed = widget
        .update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(end),
        )
        .0;
    assert_eq!(pressed, canvas::event::Status::Captured);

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
        Some(ArrangementMsg::SetClipLoopRegion {
            track_id,
            clip_id,
            loop_start: 100,
            loop_end: 600,
        }) if track_id == widget.track_id && clip_id == widget.clip_id
    ));
}

#[test]
fn audio_loop_end_drags_past_the_clip_end_up_to_the_source_end() {
    let widget = widget();
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let end = Point::new(widget.timeline_to_x(widget.loop_end, &bounds), 5.0);
    let mut state = AudioClipDetailState::default();
    widget.update(
        &mut state,
        canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(end),
    );

    let mut drag_to = |x: f32| {
        let target = Point::new(x, 5.0);
        arrangement_message(
            widget
                .update(
                    &mut state,
                    canvas::Event::Mouse(mouse::Event::CursorMoved { position: target }),
                    bounds,
                    mouse::Cursor::Available(target),
                )
                .1,
        )
    };
    assert!(matches!(
        drag_to(850.0),
        Some(ArrangementMsg::SetClipLoopRegion {
            loop_start: 100,
            loop_end: 1_000,
            ..
        })
    ));
    assert!(matches!(
        drag_to(2_000.0),
        Some(ArrangementMsg::SetClipLoopRegion {
            loop_end: 1_000,
            ..
        })
    ));
}

#[test]
fn overlapping_start_and_loop_start_have_separate_hit_rows() {
    let mut widget = widget();
    widget.grid.snap_enabled = false;
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let overlap_x = widget.timeline_to_x(widget.start_marker, &bounds);
    let target = Point::new(300.0, 15.0);
    let mut state = AudioClipDetailState::default();

    let pressed = widget
        .update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(Point::new(overlap_x, 15.0)),
        )
        .0;
    assert_eq!(pressed, canvas::event::Status::Captured);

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
            track_id,
            clip_id,
            start_marker: 400,
        }) if track_id == widget.track_id && clip_id == widget.clip_id
    ));
}

#[test]
fn an_audio_clip_opens_on_its_whole_sample_from_before_its_offset() {
    let mut widget = widget();
    widget.bpm = 1_200.0;
    widget.view = None;
    widget.loop_start = 300;
    widget.loop_end = 700;
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));

    assert_eq!(widget.timeline_to_x(0, &bounds), 0.0);
    assert!(
        (widget.timeline_to_x(1_000, &bounds) - (800.0 - 2.0 * FRAME_MARGIN_PIXELS)).abs() < 1e-3
    );
}


#[test]
fn shift_wheel_zooms_the_audio_editor_around_the_pointer() {
    let mut widget = widget();
    widget.bpm = 1_200.0;
    widget.view = stored(TimelineViewport::new(2.0, 0.0));
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let pointer = Point::new(100.0, 100.0);
    let frame_under_pointer = widget.x_to_timeline_frame(pointer.x, &bounds);

    widget.view = wheel(&widget, 1.0, Modifiers::SHIFT, pointer, bounds);

    assert!(matches!(widget.view, Some(StoredClipView::Viewport(view)) if view.zoom_level > 2.0));
    assert!((widget.x_to_timeline_frame(pointer.x, &bounds) - frame_under_pointer).abs() < 1e-3);
}

#[test]
fn a_plain_wheel_scrolls_the_audio_editor_in_time() {
    let mut widget = widget();
    widget.bpm = 1_200.0;
    widget.view = stored(TimelineViewport::new(2.0, 0.0));
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(400.0, 200.0));
    let first_frame = widget.x_to_timeline_frame(0.0, &bounds);

    widget.view = wheel(
        &widget,
        -1.0,
        Modifiers::empty(),
        Point::new(200.0, 100.0),
        bounds,
    );

    assert!(widget.x_to_timeline_frame(0.0, &bounds) > first_frame);
}

#[test]
fn the_audio_editor_scrolls_no_further_than_the_source() {
    let mut widget = widget();
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(400.0, 200.0));

    for _ in 0..50 {
        widget.view = wheel(
            &widget,
            -1.0,
            Modifiers::empty(),
            Point::new(200.0, 100.0),
            bounds,
        );
    }

    let right_edge = widget.x_to_timeline_frame(400.0 - FRAME_MARGIN_PIXELS, &bounds);
    assert!((right_edge - 1_000.0).abs() < 1e-3);
}

#[test]
fn a_looped_clip_longer_than_its_source_scrolls_only_to_the_source_end() {
    let mut widget = widget();
    widget.duration_samples = 5_000;
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(400.0, 200.0));

    for _ in 0..50 {
        widget.view = wheel(
            &widget,
            -1.0,
            Modifiers::empty(),
            Point::new(200.0, 100.0),
            bounds,
        );
    }

    let right_edge = widget.x_to_timeline_frame(400.0 - FRAME_MARGIN_PIXELS, &bounds);
    assert!((right_edge - 1_000.0).abs() < 1e-3);
}

#[test]
fn the_playhead_follows_the_loop_through_the_source() {
    let mut widget = widget();
    widget.playhead_frame = Some(450);
    assert_eq!(widget.playhead_timeline_frame(), Some(150));

    widget.playback_direction = ClipPlaybackDirection::Reverse;
    widget.playhead_frame = Some(0);
    assert_eq!(widget.playhead_timeline_frame(), Some(499));
}

#[test]
fn transient_marker_press_selects_and_drag_authors_a_new_source_position() {
    let mut widget = widget();
    widget.transient_markers.replace_suggestions([300]);
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let marker = Point::new(widget.source_to_x(300, &bounds), 80.0);
    let target = Point::new(widget.source_to_x(450, &bounds), 80.0);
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
        Some(ArrangementMsg::SelectTransientMarker {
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
        Some(ArrangementMsg::MoveTransientMarker {
            from: 300,
            to: 450,
            ..
        })
    ));
}

#[test]
fn double_clicking_a_transient_promotes_it_to_a_warp_marker() {
    let mut widget = widget();
    widget.transient_markers.replace_suggestions([300]);
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let marker = Point::new(widget.source_to_x(300, &bounds), 80.0);
    let mut state = AudioClipDetailState::default();

    widget.update(
        &mut state,
        canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(marker),
    );
    widget.update(
        &mut state,
        canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(marker),
    );
    let promoted = widget
        .update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(marker),
        )
        .1;

    assert!(matches!(
        arrangement_message(promoted),
        Some(ArrangementMsg::AddWarpMarker {
            source_frame: 300,
            timeline_frame: 200,
            ..
        })
    ));
}
