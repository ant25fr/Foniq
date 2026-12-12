//! Tests of the stretch handle and of copying a Clip with Ctrl.

use std::sync::Arc;

use iced::keyboard::Modifiers;
use iced::widget::canvas;
use iced::{mouse, Color, Point, Rectangle, Size};

use foniq_core::id::{ClipId, TrackId};

use super::*;
use crate::domains::arrangement::ArrangementMsg;
use crate::message::Message;
use crate::state::{ClipDragKind, GridConfig, ProjectTrack, TrackTimelineContent};

const LANE: Size = Size::new(800.0, 80.0);

/// A lane holding one selected Clip over beats 0 to 4.
fn canvas_with_clip() -> (TrackClipCanvas, ClipId) {
    let track_id = TrackId::new();
    let track = ProjectTrack::new(track_id, "Track 1".into(), 0);
    let mut canvas = TrackClipCanvas::from_track(
        &track,
        &TrackTimelineContent::default(),
        0.0,
        1.0,
        GridConfig::new(crate::state::SnapGrid::QUARTER, true, false, 0),
        0.0,
        LANE.width,
        64.0,
        44_100,
        true,
        Color::BLACK,
        120.0,
        track_id,
        vec![track_id],
        Default::default(),
        false,
        0.0,
        0.0,
        false,
        0.0,
        0.0,
        None,
        false,
    );
    let clip_id = ClipId::new();
    canvas.clips.push(TimelineClip {
        gain_envelope: Default::default(),
        muted: false,
        stretch: Default::default(),
        color: None,
        clip_id,
        position: 0,
        duration: 88_200,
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
    canvas.selected_clips.insert(clip_id);
    (canvas, clip_id)
}

fn send(
    canvas: &TrackClipCanvas,
    state: &mut ClipInteractionState,
    event: canvas::Event,
    at: Point,
) -> Option<Message> {
    <TrackClipCanvas as canvas::Program<Message>>::update(
        canvas,
        state,
        event,
        Rectangle::new(Point::ORIGIN, LANE),
        mouse::Cursor::Available(at),
    )
    .1
}

fn press(button: mouse::Button) -> canvas::Event {
    canvas::Event::Mouse(mouse::Event::ButtonPressed(button))
}

fn release(button: mouse::Button) -> canvas::Event {
    canvas::Event::Mouse(mouse::Event::ButtonReleased(button))
}

fn moved(position: Point) -> canvas::Event {
    canvas::Event::Mouse(mouse::Event::CursorMoved { position })
}

fn holding_ctrl(canvas: &TrackClipCanvas) -> ClipInteractionState {
    let mut state = ClipInteractionState::default();
    let modifiers = if cfg!(target_os = "macos") {
        Modifiers::LOGO
    } else {
        Modifiers::CTRL
    };
    send(
        canvas,
        &mut state,
        canvas::Event::Keyboard(iced::keyboard::Event::ModifiersChanged(modifiers)),
        Point::ORIGIN,
    );
    state
}

/// Just inside the Clip's lower right corner.
fn handle_of(canvas: &TrackClipCanvas) -> Point {
    Point::new(canvas.beat_to_x(4.0) - 6.0, LANE.height - CLIP_Y - 6.0)
}

fn step_kind(message: Option<Message>) -> ClipDragKind {
    let Some(Message::UndoGesture { edit, .. }) = message else {
        panic!("expected a clip drag step, got {message:?}");
    };
    let Message::Arrangement(ArrangementMsg::DragClips { step, .. }) = *edit else {
        panic!("expected a clip drag step, got {edit:?}");
    };
    step.kind
}

#[test]
fn dragging_the_corner_handle_stretches_the_clip_once_on_release() {
    let (canvas, clip_id) = canvas_with_clip();
    let mut state = ClipInteractionState::default();
    let start = handle_of(&canvas);
    let target = Point::new(start.x + canvas.beat_to_x(2.0), start.y);

    let pressed = send(&canvas, &mut state, press(mouse::Button::Left), start);
    let dragged = send(&canvas, &mut state, moved(target), target);
    let released = send(&canvas, &mut state, release(mouse::Button::Left), target);

    assert!(
        pressed.is_none() && dragged.is_none(),
        "nothing until release"
    );
    assert!(matches!(
        released,
        Some(Message::Arrangement(ArrangementMsg::SetClipStretch {
            clip_id: id,
            stretch,
            ..
        })) if id == clip_id && (stretch.ratio() - 1.5).abs() < 1e-3
    ));
}

#[test]
fn the_handle_stops_at_the_stretch_limits() {
    let (canvas, _) = canvas_with_clip();
    let mut state = ClipInteractionState::default();
    let start = handle_of(&canvas);
    let far_left = Point::new(-500.0, start.y);

    send(&canvas, &mut state, press(mouse::Button::Left), start);
    send(&canvas, &mut state, moved(far_left), far_left);
    let released = send(&canvas, &mut state, release(mouse::Button::Left), far_left);

    assert!(matches!(
        released,
        Some(Message::Arrangement(ArrangementMsg::SetClipStretch { stretch, .. }))
            if stretch.ratio() == foniq_core::clip_stretch::ClipStretch::MIN
    ));
}

#[test]
fn a_click_on_the_handle_changes_nothing() {
    let (canvas, _) = canvas_with_clip();
    let mut state = ClipInteractionState::default();
    let start = handle_of(&canvas);

    send(&canvas, &mut state, press(mouse::Button::Left), start);
    let released = send(&canvas, &mut state, release(mouse::Button::Left), start);

    assert!(released.is_none());
    assert!(state.drag.is_none());
}

#[test]
fn a_ctrl_right_drag_copies_the_clip_and_drops_it_with_the_right_button() {
    let (canvas, clip_id) = canvas_with_clip();
    let mut state = holding_ctrl(&canvas);
    let start = Point::new(canvas.beat_to_x(1.0), 40.0);
    let target = Point::new(canvas.beat_to_x(7.0), 40.0);

    let pressed = send(&canvas, &mut state, press(mouse::Button::Right), start);
    let dragged = send(&canvas, &mut state, moved(target), target);
    let left = send(&canvas, &mut state, release(mouse::Button::Left), target);
    let released = send(&canvas, &mut state, release(mouse::Button::Right), target);

    assert!(pressed.is_none(), "no menu, and the Clip was selected");
    assert_eq!(step_kind(dragged), ClipDragKind::Copy);
    assert!(left.is_none(), "the left button ends nothing here");
    assert!(matches!(
        released,
        Some(Message::UndoGesture { edit, .. }) if matches!(
            *edit,
            Message::Arrangement(ArrangementMsg::DropClips { anchor }) if anchor == clip_id
        )
    ));
}

#[test]
fn a_ctrl_right_click_duplicates_the_clip() {
    let (canvas, _) = canvas_with_clip();
    let mut state = holding_ctrl(&canvas);
    let at = Point::new(canvas.beat_to_x(1.0), 40.0);

    send(&canvas, &mut state, press(mouse::Button::Right), at);
    let released = send(&canvas, &mut state, release(mouse::Button::Right), at);

    assert!(matches!(
        released,
        Some(Message::Arrangement(ArrangementMsg::DuplicateSelectedClip))
    ));
}

#[test]
fn a_ctrl_left_drag_on_the_waveform_copies_the_clip() {
    let (canvas, _) = canvas_with_clip();
    let mut state = holding_ctrl(&canvas);
    let start = Point::new(canvas.beat_to_x(1.0), 40.0);
    let target = Point::new(canvas.beat_to_x(7.0), 40.0);

    send(&canvas, &mut state, press(mouse::Button::Left), start);
    let dragged = send(&canvas, &mut state, moved(target), target);

    assert_eq!(step_kind(dragged), ClipDragKind::Copy);
}

#[test]
fn rebound_gestures_copy_instead_of_the_default_ones() {
    use crate::shortcuts::KeyCombo;

    let (mut canvas, _) = canvas_with_clip();
    let alt_right = KeyCombo::pointer(mouse::Button::Right, Modifiers::ALT, false).unwrap();
    canvas.copy_gestures.drag = vec![alt_right];
    canvas.copy_gestures.duplicate = Vec::new();
    let start = Point::new(canvas.beat_to_x(1.0), 40.0);
    let target = Point::new(canvas.beat_to_x(7.0), 40.0);

    // Ctrl + right is the menu again.
    let mut state = holding_ctrl(&canvas);
    let menu = send(&canvas, &mut state, press(mouse::Button::Right), start);
    assert!(matches!(menu, Some(Message::View(_))));

    let mut state = ClipInteractionState {
        modifiers: Modifiers::ALT,
        ..Default::default()
    };
    send(&canvas, &mut state, press(mouse::Button::Right), start);
    let clicked = send(&canvas, &mut state, release(mouse::Button::Right), start);
    assert!(
        clicked.is_none(),
        "this gesture does not duplicate on a click"
    );

    send(&canvas, &mut state, press(mouse::Button::Right), start);
    let dragged = send(&canvas, &mut state, moved(target), target);
    assert_eq!(step_kind(dragged), ClipDragKind::Copy);
}

#[test]
fn a_second_button_never_takes_over_a_drag_underway() {
    let (canvas, clip_id) = canvas_with_clip();
    let start = Point::new(canvas.beat_to_x(1.0), CLIP_Y + 4.0);
    let target = Point::new(canvas.beat_to_x(7.0), CLIP_Y + 4.0);
    for (first, second) in [
        (mouse::Button::Left, mouse::Button::Right),
        (mouse::Button::Right, mouse::Button::Left),
    ] {
        let mut state = holding_ctrl(&canvas);
        send(&canvas, &mut state, press(first), start);
        send(&canvas, &mut state, moved(target), target);

        let taken = send(&canvas, &mut state, press(second), target);
        send(&canvas, &mut state, release(second), target);
        let dropped = send(&canvas, &mut state, release(first), target);

        assert!(taken.is_none(), "{second:?} during a {first:?} drag");
        assert!(matches!(
            dropped,
            Some(Message::UndoGesture { edit, .. }) if matches!(
                *edit,
                Message::Arrangement(ArrangementMsg::DropClips { anchor }) if anchor == clip_id
            )
        ));
    }
}

#[test]
fn a_copy_gesture_made_with_alt_still_snaps() {
    use crate::shortcuts::KeyCombo;

    let (mut canvas, _) = canvas_with_clip();
    let alt_left = KeyCombo::pointer(mouse::Button::Left, Modifiers::ALT, false).unwrap();
    canvas.copy_gestures.drag = vec![alt_left];
    canvas.copy_gestures.duplicate = Vec::new();
    let start = Point::new(canvas.beat_to_x(1.0), CLIP_Y + 4.0);
    let target = Point::new(canvas.beat_to_x(7.3), CLIP_Y + 4.0);
    let mut state = ClipInteractionState {
        modifiers: Modifiers::ALT,
        alt_held: true,
        ..Default::default()
    };

    send(&canvas, &mut state, press(mouse::Button::Left), start);
    let Some(Message::UndoGesture { edit, .. }) = send(&canvas, &mut state, moved(target), target)
    else {
        panic!("expected a clip drag step");
    };
    let Message::Arrangement(ArrangementMsg::DragClips { edit, .. }) = *edit else {
        panic!("expected a clip drag step, got {edit:?}");
    };
    let ArrangementMsg::MoveSelectedClips {
        new_position_beats, ..
    } = *edit
    else {
        panic!("expected a move, got {edit:?}");
    };
    assert_eq!(new_position_beats, new_position_beats.round());
}
