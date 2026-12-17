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

fn arrangement_message(message: Option<Message>) -> Option<ArrangementMsg> {
    match message {
        Some(Message::UndoGesture { edit, .. }) => arrangement_message(Some(*edit)),
        Some(Message::Arrangement(message)) => Some(message),
        _ => None,
    }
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

#[path = "audio_clip_detail_tests_loops_and_wheel.rs"]
mod loops_and_wheel;

#[path = "audio_clip_detail_tests_markers_and_warp.rs"]
mod markers_and_warp;

#[path = "audio_clip_detail_tests_pitch_and_envelope.rs"]
mod pitch_and_envelope;
