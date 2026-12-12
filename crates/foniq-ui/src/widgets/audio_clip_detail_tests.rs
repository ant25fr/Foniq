use super::*;
use crate::timeline_geometry::{TimelineViewport, FRAME_MARGIN_PIXELS};
use iced::keyboard::{Event, Modifiers};
use iced::widget::canvas::Program;

/// At 120 BPM and 1 kHz a beat is 500 frames, so zoom 25 draws one frame
/// per pixel, from the clip's source offset 0.2 beats into the sample.
fn one_frame_per_pixel() -> Option<StoredClipView> {
    stored(TimelineViewport::new(25.0, 0.2))
}

fn stored(viewport: TimelineViewport) -> Option<StoredClipView> {
    Some(StoredClipView::Viewport(viewport))
}

/// A warped clip's editor starts at its window, which its Warp Markers
/// map, still one frame per pixel.
fn starts_at_its_window(widget: &mut AudioClipDetailWidget) {
    widget.editor_frames = (widget.source_offset, widget.loop_content_end);
}

fn widget() -> AudioClipDetailWidget {
    AudioClipDetailWidget {
        stretch: None,
        pitch: crate::state::PitchShown::Off,
        gain_envelope: Default::default(),
        envelope_gesture: crate::shortcuts::envelope_gesture(
            &crate::shortcuts::Shortcuts::default(),
        ),
        wheel_zoom: Default::default(),
        location: foniq_project::TimelineLocation::Arrange,
        track_id: TrackId::new(),
        clip_id: ClipId::new(),
        audio: Arc::new(DecodedAudio {
            channels: vec![vec![0.0; 1_000]],
            sample_rate: 1_000,
        }),
        duration_samples: 800,
        source_offset: 100,
        start_marker: 100,
        sample_rate: 1_000,
        bpm: 120.0,
        grid: GridConfig::new(crate::state::SnapGrid::QUARTER, true, false, 0),
        track_color: Color::WHITE,
        playhead_frame: None,
        loop_enabled: true,
        loop_start: 100,
        loop_end: 500,
        loop_content_end: 1_000,
        editor_frames: (0, 1_000),
        playback_direction: ClipPlaybackDirection::Forward,
        transient_markers: Default::default(),
        selected_transient_marker: None,
        warp_markers: Default::default(),
        selected_warp_marker: None,
        view: one_frame_per_pixel(),
    }
}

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

fn arrangement_message(message: Option<Message>) -> Option<ArrangementMsg> {
    match message {
        Some(Message::UndoGesture { edit, .. }) => arrangement_message(Some(*edit)),
        Some(Message::Arrangement(message)) => Some(message),
        _ => None,
    }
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

/// Turns the wheel by `lines`, up being positive.
fn wheel(
    widget: &AudioClipDetailWidget,
    lines: f32,
    modifiers: Modifiers,
    pointer: Point,
    bounds: Rectangle,
) -> Option<StoredClipView> {
    let mut state = AudioClipDetailState::default();
    widget.update(
        &mut state,
        canvas::Event::Keyboard(Event::ModifiersChanged(modifiers)),
        bounds,
        mouse::Cursor::Available(pointer),
    );
    match widget
        .update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Lines { x: 0.0, y: lines },
            }),
            bounds,
            mouse::Cursor::Available(pointer),
        )
        .1
    {
        Some(Message::View(ViewMsg::SetClipEditorView { clip_id, viewport }))
            if clip_id == widget.clip_id =>
        {
            stored(viewport)
        }
        _ => None,
    }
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

fn drag_with_alt(widget: &AudioClipDetailWidget, from: Point, to: Point) -> Option<ArrangementMsg> {
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let mut state = AudioClipDetailState::default();
    widget.update(
        &mut state,
        canvas::Event::Keyboard(Event::ModifiersChanged(Modifiers::ALT)),
        bounds,
        mouse::Cursor::Available(from),
    );
    widget.update(
        &mut state,
        canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(from),
    );
    arrangement_message(
        widget
            .update(
                &mut state,
                canvas::Event::Mouse(mouse::Event::CursorMoved { position: to }),
                bounds,
                mouse::Cursor::Available(to),
            )
            .1,
    )
}

#[test]
fn alt_drags_an_audio_loop_handle_off_the_grid() {
    let widget = widget();
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let end = Point::new(widget.timeline_to_x(widget.loop_end, &bounds), 5.0);

    let message = drag_with_alt(&widget, end, Point::new(613.0, 5.0));

    assert!(
        matches!(
            message,
            Some(ArrangementMsg::SetClipLoopRegion {
                loop_start: 100,
                loop_end: 713,
                ..
            })
        ),
        "{message:?}"
    );
}

#[test]
fn alt_drags_the_audio_start_marker_off_the_grid() {
    let widget = widget();
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let start = Point::new(widget.timeline_to_x(widget.start_marker, &bounds), 15.0);

    let message = drag_with_alt(&widget, start, Point::new(213.0, 15.0));

    assert!(
        matches!(
            message,
            Some(ArrangementMsg::SetClipStartMarker {
                start_marker: 313,
                ..
            })
        ),
        "{message:?}"
    );
}

#[test]
fn a_zoomed_audio_editor_holds_its_frames_when_a_first_warp_marker_moves_its_start() {
    let mut widget = widget();
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let shown = widget.x_to_timeline_frame(0.0, &bounds);

    widget.editor_frames = (widget.source_offset, widget.loop_content_end);

    assert!((widget.x_to_timeline_frame(0.0, &bounds) - shown).abs() < 1e-3);
}

#[test]
fn a_reversed_clip_turns_the_stretch_it_plays_round() {
    let mut widget = widget();
    assert_eq!(widget.mirrored(150.0), 150.0);

    widget.playback_direction = ClipPlaybackDirection::Reverse;
    // The loop runs from 100 to 500: its ends swap, the rest stays.
    assert_eq!(widget.mirrored(100.0), 500.0);
    assert_eq!(widget.mirrored(150.0), 450.0);
    assert_eq!(widget.mirrored(700.0), 700.0);
    // The playhead enters at the loop's left end and moves right.
    let shown = |widget: &AudioClipDetailWidget| {
        widget.mirrored(widget.playhead_timeline_frame().unwrap() as f64)
    };
    widget.playhead_frame = Some(0);
    let first = shown(&widget);
    widget.playhead_frame = Some(100);
    assert!(shown(&widget) > first, "{first}");

    widget.loop_enabled = false;
    widget.playhead_frame = Some(0);
    assert_eq!(shown(&widget), 101.0);
}

#[test]
fn a_reversed_loop_turns_its_lead_in_round_too() {
    let mut widget = widget();
    widget.playback_direction = ClipPlaybackDirection::Reverse;
    widget.start_marker = 20;
    assert_eq!(widget.mirrored(30.0), 90.0);
    assert_eq!(widget.mirrored(90.0), 30.0);
    assert_eq!(widget.mirrored(10.0), 10.0);
    // The lead-in is heard last, and the playhead still runs left to right.
    let shown = |widget: &AudioClipDetailWidget| {
        widget.mirrored(widget.playhead_timeline_frame().unwrap() as f64)
    };
    widget.playhead_frame = Some(widget.duration_samples - 40);
    let first = shown(&widget);
    widget.playhead_frame = Some(widget.duration_samples - 10);
    assert!(first < 100.0, "{first}");
    assert!(shown(&widget) > first, "{first}");
}

#[test]
fn a_transient_of_a_reversed_clip_is_drawn_and_picked_where_it_sounds() {
    let mut widget = widget();
    widget.playback_direction = ClipPlaybackDirection::Reverse;
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let x = widget.source_to_x(150, &bounds);
    assert_eq!(x, widget.timeline_to_x(450, &bounds));
    assert_eq!(widget.transient_source_from_x(x, &bounds), 150);
}

#[test]
fn dragging_the_stretch_marker_stretches_the_clip_on_release() {
    let mut widget = widget();
    widget.stretch = Some(Default::default());
    // One frame per pixel, from 100 frames in. The loop ends at frame 500,
    // and the marker snaps to the beats, 500 frames apart.
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let mut state = AudioClipDetailState::default();
    let start = Point::new(widget.timeline_to_x(500, &bounds), 120.0);
    let end = Point::new(widget.timeline_to_x(1_000, &bounds), 120.0);
    let mut send = |event, at| {
        widget
            .update(
                &mut state,
                canvas::Event::Mouse(event),
                bounds,
                mouse::Cursor::Available(at),
            )
            .1
    };

    let pressed = send(mouse::Event::ButtonPressed(mouse::Button::Left), start);
    let dragged = send(mouse::Event::CursorMoved { position: end }, end);
    let released = send(mouse::Event::ButtonReleased(mouse::Button::Left), end);

    assert!(pressed.is_none() && dragged.is_none());
    assert!(matches!(
        released,
        Some(Message::Arrangement(ArrangementMsg::SetClipStretch { stretch, .. }))
            if (stretch.ratio() - 2.0).abs() < 0.01
    ));
}

#[test]
fn without_timestretch_there_is_no_marker_to_grab() {
    let widget = widget();
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let at = Point::new(widget.timeline_to_x(500, &bounds), 120.0);

    assert!(widget.grab_stretch_marker(at, &bounds).is_none());
}

/// A widget in the Pitch view, with one note of pitch 60 from frame 100 to
/// 600, and where its bar is drawn in an 800 by 200 editor.
fn pitch_widget() -> (AudioClipDetailWidget, Rectangle, Point, f32) {
    let mut widget = widget();
    widget.pitch =
        crate::state::PitchShown::Notes(Arc::new(vec![foniq_core::pitch_correction::PitchNote {
            start: 100,
            end: 600,
            hop: 10,
            curve: vec![Some(60.0); 50],
            center: 60.0,
        }]));
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    // The lane spans 54 to 66, from under the ruler to above the scrollbar.
    let top = AUDIO_RULER_HEIGHT + 8.0;
    let row = (200.0 - 8.0 - crate::widgets::horizontal_bar::BAR_HEIGHT - top) / 12.0;
    let bottom = 200.0 - 8.0 - crate::widgets::horizontal_bar::BAR_HEIGHT;
    let bar = Point::new(widget.source_to_x(300, &bounds), bottom - 6.0 * row);
    (widget, bounds, bar, row)
}

fn mouse_event(
    widget: &AudioClipDetailWidget,
    state: &mut AudioClipDetailState,
    event: mouse::Event,
    bounds: Rectangle,
    at: Point,
) -> Option<Message> {
    widget
        .update(
            state,
            canvas::Event::Mouse(event),
            bounds,
            mouse::Cursor::Available(at),
        )
        .1
}

#[test]
fn dragging_a_note_bar_up_asks_for_the_note_moved_by_semitones() {
    let (widget, bounds, bar, row) = pitch_widget();
    let mut state = AudioClipDetailState::default();
    let press = mouse::Event::ButtonPressed(mouse::Button::Left);
    assert!(mouse_event(&widget, &mut state, press, bounds, bar).is_none());
    let up = Point::new(bar.x + 30.0, bar.y - 2.0 * row);
    mouse_event(
        &widget,
        &mut state,
        mouse::Event::CursorMoved { position: up },
        bounds,
        up,
    );
    let message = mouse_event(
        &widget,
        &mut state,
        mouse::Event::ButtonReleased(mouse::Button::Left),
        bounds,
        up,
    );
    assert!(
        matches!(
            message,
            Some(Message::EditPitchNote {
                note: 0,
                edit: crate::state::PitchEdit::MoveTo(target),
                ..
            }) if target == 62.0
        ),
        "{message:?}"
    );
}

#[test]
fn a_click_on_a_note_bar_without_a_move_changes_nothing() {
    let (widget, bounds, bar, _) = pitch_widget();
    let mut state = AudioClipDetailState::default();
    mouse_event(
        &widget,
        &mut state,
        mouse::Event::ButtonPressed(mouse::Button::Left),
        bounds,
        bar,
    );
    let message = mouse_event(
        &widget,
        &mut state,
        mouse::Event::ButtonReleased(mouse::Button::Left),
        bounds,
        bar,
    );
    assert!(message.is_none(), "{message:?}");
}

#[test]
fn shift_straightens_and_a_double_click_snaps() {
    let (widget, bounds, bar, _) = pitch_widget();
    let press = mouse::Event::ButtonPressed(mouse::Button::Left);

    let mut state = AudioClipDetailState::default();
    let held = canvas::Event::Keyboard(Event::ModifiersChanged(Modifiers::SHIFT));
    let _ = widget.update(&mut state, held, bounds, mouse::Cursor::Available(bar));
    let message = mouse_event(&widget, &mut state, press, bounds, bar);
    assert!(matches!(
        message,
        Some(Message::EditPitchNote {
            edit: crate::state::PitchEdit::Straighten,
            ..
        })
    ));

    let mut state = AudioClipDetailState::default();
    assert!(mouse_event(&widget, &mut state, press, bounds, bar).is_none());
    let message = mouse_event(&widget, &mut state, press, bounds, bar);
    assert!(matches!(
        message,
        Some(Message::EditPitchNote {
            edit: crate::state::PitchEdit::Snap,
            ..
        })
    ));
}

#[test]
fn without_the_pitch_view_a_click_in_the_lane_edits_no_note() {
    let (mut widget, bounds, bar, _) = pitch_widget();
    widget.pitch = crate::state::PitchShown::Off;
    let mut state = AudioClipDetailState::default();
    let message = mouse_event(
        &widget,
        &mut state,
        mouse::Event::ButtonPressed(mouse::Button::Left),
        bounds,
        bar,
    );
    assert!(!matches!(message, Some(Message::EditPitchNote { .. })));
}

#[test]
fn an_alt_click_on_the_waveform_adds_an_envelope_point_and_a_plain_click_does_not() {
    let widget = AudioClipDetailWidget {
        loop_enabled: false,
        ..widget()
    };
    let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 200.0));
    let middle = widget.timeline_to_x(widget.start_marker + widget.duration_samples / 2, &bounds);
    let at = Point::new(middle, 100.0);
    let press = |alt: bool| {
        let mut state = AudioClipDetailState::default();
        let modifiers = if alt {
            iced::keyboard::Modifiers::ALT
        } else {
            iced::keyboard::Modifiers::empty()
        };
        widget.update(
            &mut state,
            canvas::Event::Keyboard(iced::keyboard::Event::ModifiersChanged(modifiers)),
            bounds,
            mouse::Cursor::Available(at),
        );
        widget
            .update(
                &mut state,
                canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                bounds,
                mouse::Cursor::Available(at),
            )
            .1
    };
    let envelope_of = |message: Option<Message>| match message {
        Some(Message::UndoGesture { edit, .. }) => match *edit {
            Message::Arrangement(ArrangementMsg::SetClipGainEnvelope { envelope, .. }) => {
                Some(envelope)
            }
            _ => None,
        },
        _ => None,
    };
    let added = envelope_of(press(true)).expect("a point added");
    assert_eq!(added.points().len(), 1);
    assert!((added.points()[0].at - 0.5).abs() < 0.02);
    assert!(envelope_of(press(false)).is_none());
}
