//! Tests for the clip lane canvas.
//!
//! Split out of `clips.rs` to keep that file inside the project's
//! 1,000-line ceiling.

use std::collections::HashSet;

use iced::keyboard::key::{Code, Physical};
use iced::keyboard::{Event, Key, Location, Modifiers};
use iced::widget::canvas;
use iced::{mouse, Color, Point, Rectangle, Size};

use crate::domains::arrangement::ArrangementMsg;
use crate::domains::transport::TransportMsg;
use crate::domains::view::ViewMsg;
use crate::message::Message;
use crate::state::{
    ContextMenuTarget, GridConfig, ProjectTrack, TrackTimelineContent, UndoGestureId,
};
use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::MidiNote;
use foniq_core::perform::GrooveGrid;

use super::*;
use crate::widgets::timeline::fade_drag;

fn track_canvas(content: &TrackTimelineContent, zoom_level: f32) -> TrackClipCanvas {
    track_canvas_at(content, zoom_level, 0.0, 800.0, 16.0)
}

fn track_canvas_at(
    content: &TrackTimelineContent,
    zoom_level: f32,
    scroll_offset_beats: f64,
    viewport_width: f32,
    total_beats: f64,
) -> TrackClipCanvas {
    let track_id = TrackId::new();
    let track = ProjectTrack::new(track_id, "Track 1".into(), 0);
    TrackClipCanvas::from_track(
        &track,
        content,
        0.0,
        zoom_level,
        GridConfig::new(crate::state::SnapGrid::EIGHTH, true, false, 0),
        scroll_offset_beats,
        viewport_width,
        total_beats,
        44_100,
        true,
        Color::BLACK,
        120.0,
        track_id,
        vec![track_id],
        HashSet::new(),
        false,
        0.0,
        0.0,
        false,
        0.0,
        0.0,
        None,
        false,
    )
}

fn empty_track_canvas() -> TrackClipCanvas {
    track_canvas(&TrackTimelineContent::default(), 1.0)
}

fn note_clip(position_beats: f64) -> crate::state::UiNoteClip {
    crate::state::UiNoteClip {
        controllers: Default::default(),
        muted: false,
        id: ClipId::new(),
        name: "Dense capture".into(),
        position_beats,
        duration_beats: 32.0,
        notes: (0..64)
            .map(|index| MidiNote {
                play: Default::default(),
                pitch: 36 + (index % 12) as u8,
                velocity: 100,
                start_beat: index as f64 * 0.25,
                duration_beats: 0.2,
            })
            .collect(),
        selected_notes: HashSet::new(),
        start_marker_beats: 0.0,
        loop_enabled: false,
        loop_start_beats: 0.0,
        loop_end_beats: 0.0,
        groove_grid: GrooveGrid::Off,
        scale: None,
        color_index: None,
    }
}

/// What an Arrange lane does with a wheel turn of `y`, Shift as given.
fn arrange_wheel(shift_held: bool, y: f32) -> (canvas::event::Status, Option<Message>) {
    let mut state = ClipInteractionState {
        shift_held,
        ..ClipInteractionState::default()
    };
    <TrackClipCanvas as canvas::Program<Message>>::update(
        &empty_track_canvas(),
        &mut state,
        canvas::Event::Mouse(iced::mouse::Event::WheelScrolled {
            delta: iced::mouse::ScrollDelta::Pixels { x: 0.0, y },
        }),
        Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0)),
        mouse::Cursor::Available(Point::new(320.0, 20.0)),
    )
}

fn right_click(
    canvas: &TrackClipCanvas,
    position: Point,
) -> (canvas::event::Status, Option<Message>) {
    <TrackClipCanvas as canvas::Program<Message>>::update(
        canvas,
        &mut ClipInteractionState::default(),
        canvas::Event::Mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Right,
        )),
        Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0)),
        mouse::Cursor::Available(position),
    )
}

/// The fade in length after dragging the fade in handle of a fresh 4 beat
/// clip to `to_beat` with `modifiers` held.
fn fade_in_frames_after_drag(to_beat: f64, modifiers: Modifiers) -> Option<u64> {
    let (canvas, _) = canvas_with_selected_audio_clip();
    let handle = Point::new(canvas.beat_to_x(0.0), FADE_HANDLE_Y);
    let target = Point::new(canvas.beat_to_x(to_beat), FADE_HANDLE_Y);
    let mut state = ClipInteractionState::default();
    <TrackClipCanvas as canvas::Program<Message>>::update(
        &canvas,
        &mut state,
        canvas::Event::Keyboard(Event::ModifiersChanged(modifiers)),
        Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0)),
        mouse::Cursor::Available(handle),
    );
    left_event(
        &canvas,
        &mut state,
        iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left),
        handle,
    );
    match left_event(
        &canvas,
        &mut state,
        iced::mouse::Event::CursorMoved { position: target },
        target,
    ) {
        Some(Message::UndoGesture { edit, .. }) => match *edit {
            Message::Arrangement(ArrangementMsg::SetAudioClipFade { frames, .. }) => Some(frames),
            _ => None,
        },
        _ => None,
    }
}

fn canvas_with_selected_audio_clip() -> (TrackClipCanvas, ClipId) {
    let mut canvas = empty_track_canvas();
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

fn left_event(
    canvas: &TrackClipCanvas,
    state: &mut ClipInteractionState,
    event: iced::mouse::Event,
    position: Point,
) -> Option<Message> {
    <TrackClipCanvas as canvas::Program<Message>>::update(
        canvas,
        state,
        canvas::Event::Mouse(event),
        Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0)),
        mouse::Cursor::Available(position),
    )
    .1
}

/// `message` drops `clip_id` as the last step of undo gesture `gesture`.
fn is_drop_of(message: Option<&Message>, clip_id: ClipId, gesture: UndoGestureId) -> bool {
    matches!(
        message,
        Some(Message::UndoGesture { id, edit }) if *id == gesture && matches!(
            **edit,
            Message::Arrangement(ArrangementMsg::DropClips { anchor }) if anchor == clip_id
        )
    )
}

/// The selected audio Clip moved off the grid, starting at beat 1.1.
fn canvas_with_off_grid_audio_clip() -> (TrackClipCanvas, ClipId) {
    let (mut canvas, clip_id) = canvas_with_selected_audio_clip();
    canvas.clips[0].position = (1.1 * canvas.spb()).round() as u64;
    (canvas, clip_id)
}

fn is_clip_edit(message: &Message) -> bool {
    matches!(
        drag_edit(Some(message)),
        Some(ArrangementMsg::MoveSelectedClips { .. } | ArrangementMsg::ResizeSelectedClips { .. })
    )
}

/// The Clip edit a pointer move carries, under its undo gesture and drag
/// preview.
fn drag_edit(message: Option<&Message>) -> Option<&ArrangementMsg> {
    match message? {
        Message::UndoGesture { edit, .. } => drag_edit(Some(edit)),
        Message::Arrangement(ArrangementMsg::DragClips { edit, .. }) => Some(edit),
        Message::Arrangement(edit) => Some(edit),
        _ => None,
    }
}

/// Presses `canvas`'s first Clip on its right edge and drags the pointer to
/// `to_beat`, returning the length the last pointer move asked for.
fn resize_length_after_drag(canvas: &TrackClipCanvas, to_beat: f64) -> Option<f64> {
    resize_length_after_modified_drag(canvas, to_beat, Modifiers::empty())
}

fn resize_length_after_modified_drag(
    canvas: &TrackClipCanvas,
    to_beat: f64,
    modifiers: Modifiers,
) -> Option<f64> {
    match drag_edit(end_drag_message(canvas, to_beat, modifiers).as_ref()) {
        Some(ArrangementMsg::ResizeSelectedClips {
            new_duration_beats, ..
        }) => Some(*new_duration_beats),
        _ => None,
    }
}

/// Presses `canvas`'s first Clip on its right edge with `modifiers` held and
/// drags the pointer to `to_beat`, returning what the pointer move sent.
fn end_drag_message(
    canvas: &TrackClipCanvas,
    to_beat: f64,
    modifiers: Modifiers,
) -> Option<Message> {
    let clip = &canvas.clips[0];
    let end_beat = (clip.position + clip.duration) as f64 / canvas.spb();
    let start = Point::new(canvas.beat_to_x(end_beat) - 2.0, CLIP_Y + 4.0);
    let target = Point::new(canvas.beat_to_x(to_beat), start.y);
    let mut state = ClipInteractionState::default();
    <TrackClipCanvas as canvas::Program<Message>>::update(
        canvas,
        &mut state,
        canvas::Event::Keyboard(Event::ModifiersChanged(modifiers)),
        Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0)),
        mouse::Cursor::Available(start),
    );

    left_event(
        canvas,
        &mut state,
        iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left),
        start,
    );
    left_event(
        canvas,
        &mut state,
        iced::mouse::Event::CursorMoved { position: target },
        target,
    )
}

/// Clicks `canvas` at `beat` and `y` with `modifiers` held, returning the
/// beat the release seeks to.
fn seek_beat_after_click(
    canvas: &TrackClipCanvas,
    beat: f64,
    y: f32,
    modifiers: Modifiers,
) -> Option<f64> {
    let position = Point::new(canvas.beat_to_x(beat), y);
    let mut state = ClipInteractionState::default();
    <TrackClipCanvas as canvas::Program<Message>>::update(
        canvas,
        &mut state,
        canvas::Event::Keyboard(Event::ModifiersChanged(modifiers)),
        Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0)),
        mouse::Cursor::Available(position),
    );
    left_event(
        canvas,
        &mut state,
        iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left),
        position,
    );
    match left_event(
        canvas,
        &mut state,
        iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left),
        position,
    ) {
        Some(Message::Transport(TransportMsg::SeekToBeat(beat))) => Some(beat),
        _ => None,
    }
}

const CLIP_BODY_Y: f32 = CLIP_Y + CLIP_TITLE_HEIGHT + 10.0;

/// The off-grid Clip at 1.1..5.1, with another lane holding a note Clip
/// whose start sits off the grid at beat 9.3.
fn canvas_beside_an_off_grid_clip() -> (TrackClipCanvas, ClipId) {
    let (canvas, clip_id) = canvas_with_off_grid_audio_clip();
    let mut other = note_clip(9.3);
    other.duration_beats = 4.0;
    let mut editor = crate::state::TimelineEditorState::default();
    Arc::make_mut(&mut editor.timeline)
        .ensure(TrackId::new())
        .note_clips
        .push(other);
    let targets = crate::timeline_snap::SnapTargets::for_editor(&editor, canvas.spb());
    (canvas.with_snap_targets(Arc::new(targets)), clip_id)
}

/// Presses `canvas`'s first Clip title at beat 1.5 with `modifiers` held
/// and drags it `travel` beats, returning where the move puts its start.
fn moved_start_after_drag(
    canvas: &TrackClipCanvas,
    travel: f64,
    modifiers: Modifiers,
) -> Option<f64> {
    match drag_edit(title_drag_message(canvas, travel, modifiers).as_ref()) {
        Some(ArrangementMsg::MoveSelectedClips {
            new_position_beats, ..
        }) => Some(*new_position_beats),
        _ => None,
    }
}

/// Presses `canvas`'s first Clip title at beat 1.5 with `modifiers` held
/// and drags it `travel` beats, returning what the pointer move sent.
fn title_drag_message(
    canvas: &TrackClipCanvas,
    travel: f64,
    modifiers: Modifiers,
) -> Option<Message> {
    let start = Point::new(canvas.beat_to_x(1.5), CLIP_Y + 4.0);
    let target = Point::new(canvas.beat_to_x(1.5 + travel), start.y);
    let mut state = ClipInteractionState::default();
    <TrackClipCanvas as canvas::Program<Message>>::update(
        canvas,
        &mut state,
        canvas::Event::Keyboard(Event::ModifiersChanged(modifiers)),
        Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0)),
        mouse::Cursor::Available(start),
    );
    left_event(
        canvas,
        &mut state,
        iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left),
        start,
    );
    left_event(
        canvas,
        &mut state,
        iced::mouse::Event::CursorMoved { position: target },
        target,
    )
}

/// The preview step a drag's pointer move carries.
fn drag_step(message: Option<Message>) -> Option<crate::state::ClipDragStep> {
    match message? {
        Message::UndoGesture { edit, .. } => drag_step(Some(*edit)),
        Message::Arrangement(ArrangementMsg::DragClips { step, .. }) => Some(step),
        _ => None,
    }
}

/// Low in a Clip's body, clear of its fade handles.
const CLIP_FOOT_Y: f32 = 60.0;

/// Presses `canvas`'s first Clip on its start edge at `y`, drags the pointer
/// to `to_beat` and returns the start the last pointer move asked for.
fn trimmed_start_after_drag(
    canvas: &TrackClipCanvas,
    y: f32,
    to_beat: f64,
    modifiers: Modifiers,
) -> Option<f64> {
    let clip = &canvas.clips[0];
    let start = Point::new(
        canvas.beat_to_x(clip.position as f64 / canvas.spb()) + 2.0,
        y,
    );
    let target = Point::new(canvas.beat_to_x(to_beat), start.y);
    let mut state = ClipInteractionState::default();
    <TrackClipCanvas as canvas::Program<Message>>::update(
        canvas,
        &mut state,
        canvas::Event::Keyboard(Event::ModifiersChanged(modifiers)),
        Rectangle::new(Point::ORIGIN, Size::new(800.0, 80.0)),
        mouse::Cursor::Available(start),
    );
    left_event(
        canvas,
        &mut state,
        iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left),
        start,
    );
    let moved = left_event(
        canvas,
        &mut state,
        iced::mouse::Event::CursorMoved { position: target },
        target,
    );
    match drag_edit(moved.as_ref()) {
        Some(ArrangementMsg::TrimSelectedClipsStart {
            new_start_beats, ..
        }) => Some(*new_start_beats),
        _ => None,
    }
}

/// A three bar Clip at beat 4, unselected, at the zoom where it is 16 px
/// wide, as at fit zoom on a real song.
fn canvas_with_a_short_clip_at_fit_zoom() -> TrackClipCanvas {
    let (mut canvas, clip_id) = canvas_with_selected_audio_clip();
    canvas.selected_clips.remove(&clip_id);
    canvas.zoom_level = 1.0 / 15.0;
    canvas.clips[0].position = (4.0 * canvas.spb()) as u64;
    canvas.clips[0].duration = (12.0 * canvas.spb()) as u64;
    canvas
}

const LANE: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 800.0,
    height: 70.0,
};

fn cached_layer_key(content: &TrackTimelineContent, edit: impl Fn(&mut TrackClipCanvas)) -> u64 {
    let mut canvas = track_canvas(content, 1.0);
    edit(&mut canvas);
    canvas.static_layer_key(LANE)
}

fn dragging(canvas: &mut TrackClipCanvas, anchor: ClipId) {
    canvas.selected_clips.insert(anchor);
    canvas.clip_drag = Some(crate::state::ClipDragPreview {
        step: crate::state::ClipDragStep {
            gesture: UndoGestureId::new(),
            kind: crate::state::ClipDragKind::Move,
            anchor,
            origin_track: canvas.track_id,
            origin: crate::state::ClipSpan {
                start_beats: 0.0,
                length_beats: 32.0,
            },
            guide: None,
            pointer: Point::ORIGIN,
        },
        readout: String::new(),
    });
}


#[path = "clips_tests_selection_and_menus.rs"]
mod selection_and_menus;

#[path = "clips_tests_dragging.rs"]
mod dragging;

#[path = "clips_tests_trimming_and_fades.rs"]
mod trimming_and_fades;
