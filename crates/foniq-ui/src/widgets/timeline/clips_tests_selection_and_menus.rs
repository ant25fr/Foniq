//! Clip lane canvas tests: selection and menus.

use super::*;

#[test]
fn note_clips_keep_their_notes_at_one_pixel_per_beat() {
    let mut content = TrackTimelineContent::default();
    content.note_clips.push(note_clip(0.0));

    let canvas = track_canvas(&content, 0.05);

    assert_eq!(canvas.geometry().pixels_per_beat(), 1.0);
    assert_eq!(canvas.note_clips.len(), 1);
    assert_eq!(canvas.note_clips[0].notes.spans().len(), 64);
}

#[test]
fn track_canvas_materialises_only_the_visible_note_clips() {
    let mut content = TrackTimelineContent::default();
    let visible = note_clip(0.0);
    let visible_id = visible.id;
    content.note_clips.push(visible);
    content.note_clips.push(note_clip(128.0));

    let canvas = track_canvas(&content, 1.0);

    assert_eq!(canvas.note_clips.len(), 1);
    assert_eq!(canvas.note_clips[0].clip_id, visible_id);
    assert_eq!(canvas.note_clips[0].notes.spans().len(), 64);
}

#[test]
fn editing_one_clips_notes_rebuilds_only_that_clips_summary() {
    let mut content = TrackTimelineContent::default();
    content.note_clips.push(note_clip(0.0));
    content.note_clips.push(note_clip(32.0));
    let before = track_canvas(&content, 1.0);

    content.note_clips[0].notes[0].pitch += 1;
    let edited = track_canvas(&content, 1.0);
    content.note_clips[0].duration_beats = 16.0;
    let resized = track_canvas(&content, 1.0);

    assert!(!Arc::ptr_eq(
        &before.note_clips[0].notes,
        &edited.note_clips[0].notes
    ));
    assert!(!Arc::ptr_eq(
        &edited.note_clips[0].notes,
        &resized.note_clips[0].notes
    ));
    assert!(Arc::ptr_eq(
        &before.note_clips[1].notes,
        &resized.note_clips[1].notes
    ));
}

#[test]
fn a_note_summary_is_kept_until_the_zoom_leaves_its_bucket() {
    let mut content = TrackTimelineContent::default();
    content.note_clips.push(note_clip(0.0));

    let twenty_pixels_per_beat = track_canvas(&content, 1.0);
    let twenty_four = track_canvas(&content, 1.2);
    let forty = track_canvas(&content, 2.0);

    assert!(Arc::ptr_eq(
        &twenty_pixels_per_beat.note_clips[0].notes,
        &twenty_four.note_clips[0].notes
    ));
    assert!(!Arc::ptr_eq(
        &twenty_four.note_clips[0].notes,
        &forty.note_clips[0].notes
    ));
}

#[test]
fn looped_note_previews_repeat_their_notes_on_every_pass() {
    let mut clip = note_clip(0.0);
    clip.duration_beats = 8.0;
    clip.notes = vec![MidiNote {
        play: Default::default(),
        pitch: 60,
        velocity: 100,
        start_beat: 2.0,
        duration_beats: 0.5,
    }];
    clip.start_marker_beats = 2.0;
    clip.loop_enabled = true;
    clip.loop_start_beats = 1.0;
    clip.loop_end_beats = 3.0;
    let mut content = TrackTimelineContent::default();
    content.note_clips.push(clip);

    let canvas = track_canvas(&content, 1.0);

    let starts: Vec<_> = canvas.note_clips[0]
        .notes
        .spans()
        .iter()
        .map(|span| (span.pitch, span.start, span.end))
        .collect();
    assert_eq!(
        starts,
        vec![
            (60, 0.0, 0.5),
            (60, 2.0, 2.5),
            (60, 4.0, 4.5),
            (60, 6.0, 6.5),
        ]
    );
}

#[test]
fn scrolled_long_section_materializes_visible_split_midi_fragments() {
    let mut content = TrackTimelineContent::default();
    content.note_clips.push(note_clip(0.0));
    let mut left_fragment = note_clip(96.0);
    left_fragment.duration_beats = 4.0;
    let left_id = left_fragment.id;
    let mut right_fragment = note_clip(100.0);
    right_fragment.duration_beats = 4.0;
    let right_id = right_fragment.id;
    content.note_clips.push(left_fragment);
    content.note_clips.push(right_fragment);

    let canvas = track_canvas_at(&content, 2.0, 94.0, 480.0, 128.0);
    let materialized: HashSet<_> = canvas.note_clips.iter().map(|clip| clip.clip_id).collect();

    assert_eq!(materialized, HashSet::from([left_id, right_id]));
}

#[test]
fn independently_constructed_ruler_and_lane_align_from_the_same_viewport() {
    let mut lane = empty_track_canvas();
    lane.zoom_level = 3.0;
    lane.scroll_offset_beats = 9.5;
    let ruler = RulerWidget {
        meter: Default::default(),
        wheel_zoom: Default::default(),
        playhead_beats: -1.0,
        play_start_beats: None,
        zoom_level: 3.0,
        grid: GridConfig::new(crate::state::SnapGrid::EIGHTH, true, false, 0),
        scroll_offset_beats: 9.5,
        loop_brace: false,
        loop_enabled: false,
        loop_start_beats: 0.0,
        loop_end_beats: 64.0,
        time_selection_active: false,
        selection_start_beats: 0.0,
        selection_end_beats: 0.0,
        snap_targets: Default::default(),
    };

    assert_eq!(ruler.geometry().beat_to_x(13.25), lane.beat_to_x(13.25));
}

#[test]
fn arrangement_lane_leaves_the_plain_wheel_to_the_track_list() {
    for y in [-12.0, 12.0] {
        let (status, message) = arrange_wheel(false, y);
        assert_eq!(status, canvas::event::Status::Ignored);
        assert!(message.is_none());
    }
}

/// Down goes later and up earlier, as in Live.
#[test]
fn arrangement_lane_pans_along_the_timeline_with_shift() {
    let (_, up) = arrange_wheel(true, 12.0);
    assert!(matches!(
        up,
        Some(Message::View(ViewMsg::ScrollArrangement(delta))) if delta < 0.0
    ));
    let (status, message) = arrange_wheel(true, -12.0);
    assert_eq!(status, canvas::event::Status::Captured);
    assert!(matches!(
        message,
        Some(Message::View(ViewMsg::ScrollArrangement(delta))) if delta > 0.0
    ));
}

#[test]
fn middle_drag_pans_continuously_without_seeking_or_selecting() {
    let mut canvas = empty_track_canvas();
    canvas.scroll_offset_beats = 32.0;
    let mut state = ClipInteractionState::default();
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0));

    let (press_status, press_message) = <TrackClipCanvas as canvas::Program<Message>>::update(
        &canvas,
        &mut state,
        canvas::Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Middle,
        )),
        bounds,
        mouse::Cursor::Available(Point::new(400.0, 20.0)),
    );
    assert_eq!(press_status, canvas::event::Status::Captured);
    assert!(press_message.is_none());

    let (drag_status, drag_message) = <TrackClipCanvas as canvas::Program<Message>>::update(
        &canvas,
        &mut state,
        canvas::Event::Mouse(iced::mouse::Event::CursorMoved {
            position: Point::new(420.0, 20.0),
        }),
        bounds,
        mouse::Cursor::Available(Point::new(420.0, 20.0)),
    );
    assert_eq!(drag_status, canvas::event::Status::Captured);
    assert!(matches!(
        drag_message,
        Some(Message::View(ViewMsg::ScrollArrangement(delta)))
            if (delta + 1.0).abs() < f64::EPSILON
    ));

    let (release_status, release_message) = <TrackClipCanvas as canvas::Program<Message>>::update(
        &canvas,
        &mut state,
        canvas::Event::Mouse(iced::mouse::Event::ButtonReleased(
            iced::mouse::Button::Middle,
        )),
        bounds,
        mouse::Cursor::Available(Point::new(420.0, 20.0)),
    );
    assert_eq!(release_status, canvas::event::Status::Captured);
    assert!(release_message.is_none());
    assert!(state.drag.is_none());
}

#[test]
fn physical_right_click_opens_clip_and_empty_arrange_context_menus() {
    let mut canvas = empty_track_canvas();
    let (status, message) = right_click(&canvas, Point::new(300.0, 20.0));
    assert_eq!(status, canvas::event::Status::Captured);
    assert!(matches!(
        message,
        Some(Message::View(ViewMsg::ShowContextMenu {
            target: ContextMenuTarget::ArrangementLane { .. },
            ..
        }))
    ));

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
    let (status, message) = right_click(&canvas, Point::new(10.0, 10.0));
    assert_eq!(status, canvas::event::Status::Captured);
    assert!(matches!(
        message,
        Some(Message::View(ViewMsg::ShowContextMenu {
            target: ContextMenuTarget::Clip {
                clip_id: id,
                is_note_clip: false,
                ..
            },
            ..
        })) if id == clip_id
    ));
}

#[test]
fn per_track_canvas_ignores_global_track_creation_shortcuts() {
    let canvas = empty_track_canvas();
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0));

    for modifiers in [Modifiers::CTRL, Modifiers::CTRL | Modifiers::SHIFT] {
        let event = canvas::Event::Keyboard(Event::KeyPressed {
            key: Key::Character("t".into()),
            modified_key: Key::Character("t".into()),
            physical_key: Physical::Code(Code::KeyT),
            location: Location::Standard,
            modifiers,
            text: None,
        });
        let mut state = ClipInteractionState::default();

        let (status, message) = <TrackClipCanvas as canvas::Program<Message>>::update(
            &canvas,
            &mut state,
            event,
            bounds,
            mouse::Cursor::Unavailable,
        );

        assert_eq!(status, canvas::event::Status::Ignored);
        assert!(message.is_none());
    }
}

#[test]
fn recording_preview_is_visible_but_not_hit_testable() {
    let preview_id = ClipId::new();
    let canvas = empty_track_canvas().with_recording_preview(TimelineNoteClip {
        muted: false,
        clip_id: preview_id,
        position_beats: 0.0,
        duration_beats: 4.0,
        name: "RECORDING LIVE".into(),
        notes: Arc::new(NoteSummary::new([(60, 0.0, 0.5)], 1.0)),
        start_marker_beats: 0.0,
        loop_enabled: false,
        loop_start_beats: 0.0,
        loop_end_beats: 0.0,
        color: None,
    });

    assert_eq!(
        canvas.recording_preview.as_ref().unwrap().clip_id,
        preview_id
    );
    assert!(canvas.hit_test(10.0).is_none());
}

#[test]
fn audio_recording_waveform_is_visible_but_not_hit_testable() {
    let preview_id = ClipId::new();
    let canvas = empty_track_canvas().with_audio_recording_preview(TimelineClip {
        gain_envelope: Default::default(),
        muted: false,
        stretch: Default::default(),
        color: None,
        clip_id: preview_id,
        position: 0,
        duration: 44_100,
        name: "RECORDING INPUT".into(),
        peaks: Arc::new(vec![(-0.8, 0.6); 32]),
        peak_span_frames: Some(64),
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

    assert_eq!(
        canvas.audio_recording_preview.as_ref().unwrap().clip_id,
        preview_id
    );
    assert!(canvas.hit_test(10.0).is_none());
}

#[test]
fn selected_audio_fade_handle_drag_emits_realtime_edits_in_one_undo_gesture() {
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
        loop_end: 44_100,
        gain_db: 0.0,
        fade_in_frames: 11_025,
        fade_out_frames: 0,
        fade_in_curve: Default::default(),
        fade_out_curve: Default::default(),
        crossfade_in_from: None,
        crossfade_out_to: None,
        warp_stale: false,
    });
    canvas.selected_clips.insert(clip_id);
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0));
    let mut state = ClipInteractionState::default();
    let handle = Point::new(10.0, FADE_HANDLE_Y);

    let (status, message) = <TrackClipCanvas as canvas::Program<Message>>::update(
        &canvas,
        &mut state,
        canvas::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(handle),
    );
    assert_eq!(status, canvas::event::Status::Captured);
    assert!(message.is_none());

    let drag = |state: &mut ClipInteractionState, x: f32| {
        <TrackClipCanvas as canvas::Program<Message>>::update(
            &canvas,
            state,
            canvas::Event::Mouse(iced::mouse::Event::CursorMoved {
                position: Point::new(x, FADE_HANDLE_Y),
            }),
            bounds,
            mouse::Cursor::Available(Point::new(x, FADE_HANDLE_Y)),
        )
        .1
    };
    let first = drag(&mut state, 20.0);
    let second = drag(&mut state, 30.0);

    let extract = |message: Option<Message>| match message {
        Some(Message::UndoGesture { id, edit }) => match *edit {
            Message::Arrangement(ArrangementMsg::SetAudioClipFade {
                clip_id: edited,
                edge: crate::state::AudioClipFadeEdge::In,
                frames,
                ..
            }) => Some((id, edited, frames)),
            _ => None,
        },
        _ => None,
    };
    let (first_gesture, first_clip, first_frames) = extract(first).expect("first fade edit");
    let (second_gesture, second_clip, second_frames) = extract(second).expect("second fade edit");
    assert_eq!(first_gesture, second_gesture);
    assert_eq!((first_clip, second_clip), (clip_id, clip_id));
    assert_eq!((first_frames, second_frames), (22_050, 33_075));
}

#[test]
fn fade_drag_snaps_to_an_overlapping_neighbour_across_pointer_moves() {
    let mut canvas = empty_track_canvas();
    let outgoing_id = ClipId::new();
    let incoming_id = ClipId::new();
    let timeline_clip = |clip_id, position, name: &str| TimelineClip {
        gain_envelope: Default::default(),
        muted: false,
        stretch: Default::default(),
        color: None,
        clip_id,
        position,
        duration: 44_100,
        name: name.into(),
        peaks: Arc::new(Vec::new()),
        peak_span_frames: None,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 44_100,
        gain_db: 0.0,
        fade_in_frames: 0,
        fade_out_frames: 0,
        fade_in_curve: Default::default(),
        fade_out_curve: Default::default(),
        crossfade_in_from: None,
        crossfade_out_to: None,
        warp_stale: false,
    };
    canvas.clips.push(timeline_clip(outgoing_id, 0, "Outgoing"));
    canvas
        .clips
        .push(timeline_clip(incoming_id, 33_075, "Incoming"));
    canvas.selected_clips.insert(outgoing_id);
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0));
    let outgoing_end_x = canvas.beat_to_x(2.0);
    let neighbour_x = canvas.beat_to_x(1.5);
    let mut state = ClipInteractionState::default();

    let pressed = <TrackClipCanvas as canvas::Program<Message>>::update(
        &canvas,
        &mut state,
        canvas::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(Point::new(outgoing_end_x, FADE_HANDLE_Y)),
    )
    .0;
    assert_eq!(pressed, canvas::event::Status::Captured);

    for x in [
        neighbour_x - FADE_HANDLE_HIT_RADIUS,
        neighbour_x + FADE_HANDLE_HIT_RADIUS,
    ] {
        let message = <TrackClipCanvas as canvas::Program<Message>>::update(
            &canvas,
            &mut state,
            canvas::Event::Mouse(iced::mouse::Event::CursorMoved {
                position: Point::new(x, FADE_HANDLE_Y),
            }),
            bounds,
            mouse::Cursor::Available(Point::new(x, FADE_HANDLE_Y)),
        )
        .1;
        assert!(matches!(
            message,
            Some(Message::UndoGesture { edit, .. }) if matches!(
                *edit,
                Message::Arrangement(ArrangementMsg::SetAudioClipFade {
                    clip_id,
                    edge: crate::state::AudioClipFadeEdge::Out,
                    frames: 11_025,
                    ..
                }) if clip_id == outgoing_id
            )
        ));
    }
}

#[test]
fn a_fade_drag_ends_the_fade_on_the_grid_line_under_the_pointer() {
    let frames = fade_in_frames_after_drag(1.1, Modifiers::empty()).expect("a fade edit");

    assert_eq!(frames, 22_050);
}

#[test]
fn an_alt_fade_drag_follows_the_pointer_off_the_grid() {
    let frames = fade_in_frames_after_drag(1.1, Modifiers::ALT).expect("a fade edit");

    assert!(frames.abs_diff(24_255) <= 1, "the fade is {frames} frames");
}

#[test]
fn selected_audio_fade_curve_handle_drag_emits_vertical_curve_edits() {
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
        loop_end: 44_100,
        gain_db: 0.0,
        fade_in_frames: 22_050,
        fade_out_frames: 0,
        fade_in_curve: Default::default(),
        fade_out_curve: Default::default(),
        crossfade_in_from: None,
        crossfade_out_to: None,
        warp_stale: false,
    });
    canvas.selected_clips.insert(clip_id);
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0));
    let clip_width = canvas.geometry().width_for_beats(2.0);
    let handle = fade_drag::fade_curve_handle(
        0.0,
        clip_width,
        bounds.height,
        &canvas.clips[0],
        crate::state::AudioClipFadeEdge::In,
    )
    .unwrap();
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
            Message::Arrangement(ArrangementMsg::SetAudioClipFadeCurve {
                clip_id: edited,
                edge: crate::state::AudioClipFadeEdge::In,
                curve,
                ..
            }) if edited == clip_id && curve.percent() == 100
        )
    ));
}
