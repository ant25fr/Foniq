//! Clip lane canvas tests: dragging.

use super::*;

#[test]
fn linked_crossfade_has_one_shared_curve_handle_and_edit() {
    let mut canvas = empty_track_canvas();
    let outgoing_id = ClipId::new();
    let incoming_id = ClipId::new();
    canvas.crossfades.push(TimelineCrossfade {
        outgoing_id,
        incoming_id,
        overlap_start: 33_075,
        overlap_end: 44_100,
        curve: Default::default(),
    });
    canvas.selected_clips.insert(outgoing_id);
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0));
    let handles: Vec<_> = canvas.crossfade_curve_handles(bounds.height).collect();
    assert_eq!(handles.len(), 1);
    let handle = handles[0].2;
    let mut state = ClipInteractionState::default();

    let pressed = <TrackClipCanvas as canvas::Program<Message>>::update(
        &canvas,
        &mut state,
        canvas::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(handle),
    )
    .0;
    assert_eq!(pressed, canvas::event::Status::Captured);

    let target = Point::new(handle.x, CLIP_Y + CLIP_TITLE_HEIGHT + 2.0);
    let message = <TrackClipCanvas as canvas::Program<Message>>::update(
        &canvas,
        &mut state,
        canvas::Event::Mouse(iced::mouse::Event::CursorMoved { position: target }),
        bounds,
        mouse::Cursor::Available(target),
    )
    .1;
    assert!(matches!(
        message,
        Some(Message::UndoGesture { edit, .. }) if matches!(
            *edit,
            Message::Arrangement(ArrangementMsg::SetAudioClipCrossfadeCurve {
                outgoing_id: outgoing,
                incoming_id: incoming,
                curve,
                ..
            }) if outgoing == outgoing_id && incoming == incoming_id && curve.percent() == 100
        )
    ));
}

#[test]
fn overlapping_fade_controls_choose_the_handle_nearest_the_pointer() {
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
        name: "Short steep fade".into(),
        peaks: Arc::new(Vec::new()),
        peak_span_frames: None,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 44_100,
        gain_db: 0.0,
        fade_in_frames: 11_025,
        fade_out_frames: 0,
        fade_in_curve: foniq_core::track::FadeCurve::new(100),
        fade_out_curve: Default::default(),
        crossfade_in_from: None,
        crossfade_out_to: None,
        warp_stale: false,
    });
    canvas.selected_clips.insert(clip_id);
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0));
    let clip_width = canvas.geometry().width_for_beats(2.0);
    let (length_x, _) = fade_drag::fade_handle_xs(0.0, clip_width, &canvas.clips[0]);
    let curve = fade_drag::fade_curve_handle(
        0.0,
        clip_width,
        bounds.height,
        &canvas.clips[0],
        crate::state::AudioClipFadeEdge::In,
    )
    .unwrap();
    let length = Point::new(length_x, FADE_HANDLE_Y);

    assert!(matches!(
        canvas.fade_control_hit(length, bounds.height),
        Some(fade_drag::FadeControlDrag::Length(_))
    ));
    assert!(matches!(
        canvas.fade_control_hit(curve, bounds.height),
        Some(fade_drag::FadeControlDrag::Curve(_))
    ));
}

#[test]
fn pressing_a_selected_clip_keeps_the_selection_and_dragging_moves_it_as_a_group() {
    let (canvas, clip_id) = canvas_with_selected_audio_clip();
    let start = Point::new(canvas.beat_to_x(1.0), CLIP_Y + 4.0);
    let mut state = ClipInteractionState::default();

    let pressed = left_event(
        &canvas,
        &mut state,
        iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left),
        start,
    );
    assert!(pressed.is_none(), "the press must not narrow the selection");

    let target = Point::new(canvas.beat_to_x(2.0), start.y);
    let moved = left_event(
        &canvas,
        &mut state,
        iced::mouse::Event::CursorMoved { position: target },
        target,
    );
    let Some(Message::UndoGesture { id: gesture, .. }) = moved else {
        panic!("expected a clip move, got {moved:?}");
    };
    assert!(matches!(
        drag_edit(moved.as_ref()),
        Some(ArrangementMsg::MoveSelectedClips {
            anchor,
            new_position_beats,
            target_track,
        }) if *anchor == clip_id
            && (new_position_beats - 1.0).abs() < 1e-9
            && *target_track == canvas.track_ids[0]
    ));

    let released = left_event(
        &canvas,
        &mut state,
        iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left),
        target,
    );
    assert!(
        is_drop_of(released.as_ref(), clip_id, gesture),
        "a drag keeps the whole selection and drops it: {released:?}"
    );
}

#[test]
fn releasing_a_clip_edge_drag_drops_the_clip_in_the_same_undo_gesture() {
    let (canvas, clip_id) = canvas_with_off_grid_audio_clip();
    for (edge_beat, inset, to_beat) in [(5.1, -2.0, 7.0), (1.1, 2.0, 0.5)] {
        let start = Point::new(canvas.beat_to_x(edge_beat) + inset, CLIP_FOOT_Y);
        let target = Point::new(canvas.beat_to_x(to_beat), start.y);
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
        let Some(Message::UndoGesture { id: gesture, .. }) = dragged else {
            panic!("expected an edge drag, got {dragged:?}");
        };
        let released = left_event(
            &canvas,
            &mut state,
            iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left),
            target,
        );

        assert!(
            is_drop_of(released.as_ref(), clip_id, gesture),
            "edge at beat {edge_beat}: {released:?}"
        );
    }
}

#[test]
fn clicking_a_selected_clip_without_dragging_narrows_the_selection_to_it() {
    let (canvas, clip_id) = canvas_with_selected_audio_clip();
    let start = Point::new(canvas.beat_to_x(1.0), CLIP_Y + 4.0);
    let mut state = ClipInteractionState::default();

    left_event(
        &canvas,
        &mut state,
        iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left),
        start,
    );
    let released = left_event(
        &canvas,
        &mut state,
        iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left),
        start,
    );

    assert!(matches!(
        released,
        Some(Message::Arrangement(ArrangementMsg::SelectArrangementClip {
            selection: crate::state::ArrangementSelection::AudioClip { clip_id: id, .. },
            shift_held: false,
        })) if id == clip_id
    ));
}

#[test]
fn a_click_with_a_shaky_hand_never_moves_an_off_grid_clip() {
    let (canvas, _) = canvas_with_off_grid_audio_clip();
    let start = Point::new(canvas.beat_to_x(1.5), CLIP_Y + 4.0);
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
    let released = left_event(
        &canvas,
        &mut state,
        iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left),
        jitter,
    );

    assert!(
        !moved.as_ref().is_some_and(is_clip_edit),
        "3 px of travel is a click: {moved:?}"
    );
    assert!(!released.as_ref().is_some_and(is_clip_edit), "{released:?}");
}

#[test]
fn dragging_an_off_grid_clip_moves_it_by_whole_grid_steps_keeping_its_offset() {
    let (canvas, clip_id) = canvas_with_off_grid_audio_clip();
    let start = Point::new(canvas.beat_to_x(1.5), CLIP_Y + 4.0);
    let mut state = ClipInteractionState::default();

    left_event(
        &canvas,
        &mut state,
        iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left),
        start,
    );
    // 1.1 beats of travel on the 1/8 grid is two grid steps.
    let target = Point::new(canvas.beat_to_x(2.6), start.y);
    let moved = left_event(
        &canvas,
        &mut state,
        iced::mouse::Event::CursorMoved { position: target },
        target,
    );

    match drag_edit(moved.as_ref()) {
        Some(ArrangementMsg::MoveSelectedClips {
            anchor,
            new_position_beats,
            ..
        }) => {
            assert_eq!(*anchor, clip_id);
            assert!(
                (new_position_beats - 2.1).abs() < 1e-4,
                "moved to {new_position_beats}"
            );
        }
        other => panic!("expected a clip move, got {other:?}"),
    }
}

#[test]
fn resizing_an_off_grid_clip_ends_it_on_the_grid_line_under_the_pointer() {
    let (canvas, _) = canvas_with_off_grid_audio_clip();

    let length = resize_length_after_drag(&canvas, 6.0).expect("a resize");

    assert!(
        (1.1 + length - 6.0).abs() < 1e-4,
        "ended at beat {}",
        1.1 + length
    );
}

#[test]
fn a_clip_resized_at_fit_zoom_can_shrink_below_the_coarse_adaptive_grid() {
    let (mut canvas, _) = canvas_with_off_grid_audio_clip();
    canvas.clips[0].duration = (64.0 * canvas.spb()) as u64;
    canvas.zoom_level = 0.02;
    canvas.grid = GridConfig::new(crate::state::SnapGrid::EIGHTH, true, true, 0);
    assert_eq!(
        canvas.grid.effective_grid(canvas.pixels_per_beat()),
        crate::state::SnapGrid::EIGHT_BARS
    );

    let length = resize_length_after_drag(&canvas, 10.0).expect("a resize");

    assert!(
        (length - crate::state::SHORTEST_LENGTH_BEATS).abs() < 1e-9,
        "shrank to {length} beats"
    );
}

#[test]
fn a_shaky_click_on_an_off_grid_clip_end_never_resizes_it() {
    let (canvas, _) = canvas_with_off_grid_audio_clip();
    let start = Point::new(canvas.beat_to_x(5.1) - 2.0, CLIP_Y + 4.0);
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
    let released = left_event(
        &canvas,
        &mut state,
        iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left),
        jitter,
    );

    assert!(
        !moved.as_ref().is_some_and(is_clip_edit),
        "3 px of travel is a click: {moved:?}"
    );
    assert!(!released.as_ref().is_some_and(is_clip_edit), "{released:?}");
}

#[test]
fn one_clip_edit_key_press_emits_one_message_whatever_the_lane_count() {
    let lanes: Vec<_> = (0..3)
        .map(|_| canvas_with_selected_audio_clip().0)
        .collect();
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0));
    let command = if crate::app::ON_MACOS {
        Modifiers::LOGO
    } else {
        Modifiers::CTRL
    };

    for (letter, code) in [("d", Code::KeyD), ("e", Code::KeyE), ("j", Code::KeyJ)] {
        let event = canvas::Event::Keyboard(Event::KeyPressed {
            key: Key::Character(letter.into()),
            modified_key: Key::Character(letter.into()),
            physical_key: Physical::Code(code),
            location: Location::Standard,
            modifiers: command,
            text: None,
        });
        let from_lanes = lanes
            .iter()
            .filter_map(|lane| {
                <TrackClipCanvas as canvas::Program<Message>>::update(
                    lane,
                    &mut ClipInteractionState::default(),
                    event.clone(),
                    bounds,
                    mouse::Cursor::Unavailable,
                )
                .1
            })
            .count();
        let from_global = crate::app::global_key_handler(
            Key::Character(letter.into()),
            command,
            &crate::shortcuts::Shortcuts::default(),
        )
        .is_some();

        assert_eq!(
            from_lanes + usize::from(from_global),
            1,
            "Command+{letter} must reach the timeline exactly once"
        );
    }
}

#[test]
fn clicking_a_clip_body_seeks_to_the_nearest_grid_line() {
    let (canvas, _) = canvas_with_selected_audio_clip();

    let beat = seek_beat_after_click(&canvas, 1.3, CLIP_BODY_Y, Modifiers::empty());

    assert_eq!(beat, Some(1.5));
}

#[test]
fn clicking_an_empty_lane_seeks_to_the_nearest_grid_line() {
    let canvas = empty_track_canvas();

    let beat = seek_beat_after_click(&canvas, 6.8, CLIP_BODY_Y, Modifiers::empty());

    assert_eq!(beat, Some(7.0));
}

#[test]
fn an_alt_click_on_a_clip_body_seeks_exactly_where_clicked() {
    let (canvas, _) = canvas_with_selected_audio_clip();

    let beat = seek_beat_after_click(&canvas, 1.3, CLIP_BODY_Y, Modifiers::ALT).expect("a seek");

    assert!((beat - 1.3).abs() < 1e-3, "seeked to {beat}");
}
