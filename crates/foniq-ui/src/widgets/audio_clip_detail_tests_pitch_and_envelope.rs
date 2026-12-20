//! Audio clip editor tests: pitch and envelope.

use super::*;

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
