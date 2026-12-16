//! Effect knob tests.

use super::*;
use crate::domains::arrangement::ArrangementMsg;
use iced::widget::canvas::Program;

#[test]
fn gain_decibel_knob_keeps_unity_centered_and_emits_native_amplitude() {
    let track_id = TrackId::new();
    let effect_id = EffectId::new();
    let mut knob =
        EffectKnobWidget::new(track_id, effect_id, 0, 1.0, 0.0, 2.0, 1.0, Color::WHITE);
    knob.target = KnobTarget::GainDb(effect_id);
    assert_eq!(knob.normalized(), 0.5);
    assert!((knob.denormalize(0.25) - 0.031_622_775).abs() < 1e-6);
    assert!((knob.denormalize(0.75) - 2.0_f32.sqrt()).abs() < 1e-6);
    assert_eq!(knob.denormalize(0.0), 0.0);
    assert_eq!(knob.denormalize(0.5), 1.0);
    assert!((knob.denormalize(1.0) - 2.0).abs() < 1e-6);
    knob.value = 0.031_622_775;
    assert!((knob.normalized() - 0.25).abs() < 1e-6);
    assert!(matches!(
        knob.drag_value_message(knob.denormalize(0.25)),
        Message::Devices(crate::domains::devices::DevicesMsg::SetEffectParam(
            actual_track, actual_effect, 0, value,
        )) if actual_track == track_id && actual_effect == effect_id
            && (value - 0.031_622_775).abs() < 1e-6
    ));
}

#[test]
fn a_bipolar_knob_lights_from_its_centre_toward_its_value() {
    let knob = |value: f32| {
        EffectKnobWidget::new(
            TrackId::new(),
            EffectId::new(),
            0,
            value,
            -12.0,
            12.0,
            0.0,
            Color::WHITE,
        )
    };
    let centre = (ARC_START + ARC_END) / 2.0;
    let quarter = (ARC_END - ARC_START) / 4.0;

    let (from, to) = knob(6.0).bipolar().lit_arc().unwrap();
    assert!((from - centre).abs() < 1e-5 && (to - (centre + quarter)).abs() < 1e-5);
    let (from, to) = knob(-6.0).bipolar().lit_arc().unwrap();
    assert!((from - (centre - quarter)).abs() < 1e-5 && (to - centre).abs() < 1e-5);
    assert_eq!(knob(0.0).bipolar().lit_arc(), None, "flat lights nothing");
    assert_eq!(knob(6.0).lit_arc().unwrap().0, ARC_START);
}

fn clip_knob(field: AudioClipRotaryField) -> EffectKnobWidget {
    EffectKnobWidget::for_audio_clip(
        TrackId::new(),
        ClipId::new(),
        field,
        0.0,
        -48.0,
        48.0,
        0.0,
        Color::WHITE,
    )
}

#[test]
fn gain_knob_drag_commits_realtime_clip_values() {
    let knob = clip_knob(AudioClipRotaryField::Gain);
    assert!(matches!(
        knob.drag_value_message(-6.0),
        Message::Arrangement(ArrangementMsg::SetAudioClipRotaryValue {
            field: AudioClipRotaryField::Gain,
            value,
            ..
        }) if value == -6.0
    ));
    assert!(knob.release_message().is_none());
}

#[test]
fn transpose_knob_previews_during_drag_and_renders_once_on_release() {
    let knob = clip_knob(AudioClipRotaryField::Transpose);
    assert!(matches!(
        knob.drag_value_message(7.6),
        Message::Arrangement(ArrangementMsg::AudioClipInspectorInputChanged {
            field: AudioClipInspectorField::Transpose,
            ref text,
            ..
        }) if text == "8"
    ));
    assert!(matches!(
        knob.release_message(),
        Some(Message::Arrangement(
            ArrangementMsg::SubmitAudioClipInspectorField {
                field: AudioClipInspectorField::Transpose,
                ..
            }
        ))
    ));
    assert!(matches!(
        knob.immediate_value_message(-12.0),
        Message::Arrangement(ArrangementMsg::SetAudioClipRotaryValue {
            field: AudioClipRotaryField::Transpose,
            value,
            ..
        }) if value == -12.0
    ));
    assert!(matches!(
        knob.wheel_value_message(5.0),
        Message::Arrangement(ArrangementMsg::PreviewAudioClipRotaryValue {
            field: AudioClipRotaryField::Transpose,
            value,
            ..
        }) if value == 5.0
    ));
}

#[test]
fn wheel_notches_share_one_undo_gesture_until_a_click_ends_it() {
    let knob = EffectKnobWidget::new(
        TrackId::new(),
        EffectId::new(),
        0,
        0.5,
        0.0,
        1.0,
        0.5,
        Color::WHITE,
    );
    let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(40.0, 40.0));
    let cursor = mouse::Cursor::Available(iced::Point::new(20.0, 20.0));
    let scroll = || {
        canvas::Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
        })
    };
    let gesture_of = |message: Option<Message>| match message {
        Some(Message::UndoGesture { id, .. }) => id,
        other => panic!("a wheel notch must carry an undo gesture, got {other:?}"),
    };

    let mut state = EffectKnobState::default();
    let first = gesture_of(knob.update(&mut state, scroll(), bounds, cursor).1);
    let second = gesture_of(knob.update(&mut state, scroll(), bounds, cursor).1);
    assert_eq!(
        first, second,
        "successive wheel notches merge into one undo step"
    );

    let pressed = knob.update(
        &mut state,
        canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        cursor,
    );
    assert_eq!(pressed.0, canvas::event::Status::Captured);

    let after_click = gesture_of(knob.update(&mut state, scroll(), bounds, cursor).1);
    assert_ne!(first, after_click, "a click ends the wheel adjustment");
}

#[test]
fn the_wheel_starts_from_a_value_changed_between_two_notches() {
    // An undo right after a notch: the next one must not bring back what
    // was undone.
    let (track, effect) = (TrackId::new(), EffectId::new());
    let knob =
        |value| EffectKnobWidget::new(track, effect, 0, value, 0.0, 1.0, 0.5, Color::WHITE);
    let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(40.0, 40.0));
    let cursor = mouse::Cursor::Available(iced::Point::new(20.0, 20.0));
    let mut state = EffectKnobState::default();
    let mut turn = |shown: f32| {
        let message = knob(shown)
            .update(
                &mut state,
                canvas::Event::Mouse(mouse::Event::WheelScrolled {
                    delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
                }),
                bounds,
                cursor,
            )
            .1;
        let Some(Message::UndoGesture { edit, .. }) = message else {
            panic!("a notch carries an undo gesture");
        };
        match *edit {
            Message::Devices(crate::domains::devices::DevicesMsg::SetEffectParam(
                _,
                _,
                _,
                value,
            )) => value,
            other => panic!("unexpected {other:?}"),
        }
    };
    turn(0.5);
    let after = turn(0.2);
    assert!((after - (0.2 + SCROLL_STEP)).abs() < 1e-5, "{after}");
}

#[test]
fn wheel_notches_before_the_view_catches_up_add_up() {
    // The knob is drawn from the value the app last sent back; notches
    // that arrive before the redraw must not start over from it.
    let knob = EffectKnobWidget::new(
        TrackId::new(),
        EffectId::new(),
        0,
        0.5,
        0.0,
        1.0,
        0.5,
        Color::WHITE,
    );
    let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(40.0, 40.0));
    let cursor = mouse::Cursor::Available(iced::Point::new(20.0, 20.0));
    let mut state = EffectKnobState::default();
    let mut last = 0.0;
    for _ in 0..3 {
        let message = knob
            .update(
                &mut state,
                canvas::Event::Mouse(mouse::Event::WheelScrolled {
                    delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
                }),
                bounds,
                cursor,
            )
            .1;
        let Some(Message::UndoGesture { edit, .. }) = message else {
            panic!("a notch carries an undo gesture");
        };
        last = match *edit {
            Message::Devices(crate::domains::devices::DevicesMsg::SetEffectParam(
                _,
                _,
                _,
                value,
            )) => value,
            other => panic!("unexpected {other:?}"),
        };
    }
    assert!(
        (last - (0.5 + 3.0 * SCROLL_STEP)).abs() < 1e-5,
        "three notches reach {last}"
    );
}
