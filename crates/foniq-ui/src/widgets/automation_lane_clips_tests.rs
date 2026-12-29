//! Making, moving and repeating automation Clips with the pointer.

use iced::widget::canvas::{self, Program};
use iced::{mouse, Point, Rectangle, Size};

use super::*;

/// One beat per 20 pixels, from the song's start.
fn widget(clips: Vec<AutomationClip>) -> AutomationLaneWidget {
    let mut widget = AutomationLaneWidget {
        track_id: TrackId::new(),
        lane_id: LaneId::new(),
        points: Vec::new(),
        color: iced::Color::WHITE,
        zoom_level: 1.0,
        scroll_offset_beats: 0.0,
        grid: GridConfig::default(),
        selected: None,
        reference: None,
        min_label: String::new(),
        max_label: String::new(),
        ref_label: String::new(),
        stepped: false,
        height: LANE_HEIGHT,
        pencil: false,
        shape: Default::default(),
        clips,
        clip_title: "Volume".into(),
    };
    widget.grid.snap_enabled = false;
    widget
}

/// Presses at `from`, drags to `to` and lets go, as the canvas sees it.
fn drag(
    widget: &AutomationLaneWidget,
    state: &mut LaneInteraction,
    from: Point,
    to: Point,
) -> Option<Message> {
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(800.0, LANE_HEIGHT));
    let mut send = |event, at| {
        widget
            .update(
                state,
                canvas::Event::Mouse(event),
                bounds,
                mouse::Cursor::Available(at),
            )
            .1
    };
    send(mouse::Event::ButtonPressed(mouse::Button::Left), from);
    send(mouse::Event::CursorMoved { position: to }, to);
    send(mouse::Event::ButtonReleased(mouse::Button::Left), to)
}

fn edit(message: Option<Message>) -> ClipEdit {
    match message {
        Some(Message::Automation(AutomationMsg::Clip { edit, .. })) => edit,
        other => panic!("{other:?}"),
    }
}

fn near(left: f64, right: f64) {
    assert!((left - right).abs() < 1e-3, "{left} {right}");
}

#[test]
fn shift_dragging_along_the_top_makes_a_clip() {
    let widget = widget(Vec::new());
    let mut state = LaneInteraction {
        shift: true,
        ..Default::default()
    };
    let at = |beat: f64| Point::new(widget.beat_to_x(beat), 4.0);

    let ClipEdit::Make {
        start_beat,
        end_beat,
    } = edit(drag(&widget, &mut state, at(6.0), at(2.0)))
    else {
        panic!("a Clip is made");
    };
    near(start_beat, 2.0);
    near(end_beat, 6.0);
}

#[test]
fn a_point_at_the_top_of_a_clip_sits_below_its_title_bar() {
    let mut widget = widget(vec![AutomationClip {
        start_beat: 0.0,
        cycle_beats: 4.0,
        length_beats: 4.0,
    }]);
    widget.points = vec![AutomationPoint {
        beat: 2.0,
        value: 1.0,
        curve: 0.0,
    }];
    let point = Point::new(widget.beat_to_x(2.0), widget.value_to_y(1.0, LANE_HEIGHT));

    let taken = widget.clip_event(
        &mut LaneInteraction::default(),
        &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        point,
    );

    // The highest value is drawn under the bar, not across it, so the bar
    // and the point are each seen and taken.
    assert!(point.y > BAR_H, "{} under {BAR_H}", point.y);
    assert!(taken.is_none());
    let bar = Point::new(widget.beat_to_x(2.0), BAR_H / 2.0);
    assert!(widget.y_to_value(bar.y, LANE_HEIGHT) >= 1.0);
}

#[test]
fn a_bar_moves_its_clip_and_its_end_repeats_it() {
    let clip = AutomationClip {
        start_beat: 2.0,
        cycle_beats: 2.0,
        length_beats: 2.0,
    };
    let widget = widget(vec![clip]);
    let at = |beat: f64| Point::new(widget.beat_to_x(beat), 4.0);
    let mut state = LaneInteraction {
        command: true,
        ..Default::default()
    };

    let ClipEdit::Move {
        start_beat, copy, ..
    } = edit(drag(&widget, &mut state, at(2.5), at(8.5)))
    else {
        panic!("the Clip moves");
    };
    near(start_beat, 8.0);
    assert!(copy);

    let end = Point::new(widget.beat_to_x(4.0) - 2.0, 4.0);
    let ClipEdit::Resize { length_beats, .. } = edit(drag(
        &widget,
        &mut LaneInteraction::default(),
        end,
        at(10.0),
    )) else {
        panic!("the Clip lengthens");
    };
    near(length_beats, 8.0);
}

#[test]
fn a_right_click_on_a_bar_opens_its_menu_and_deletes_nothing() {
    let clip = AutomationClip {
        start_beat: 2.0,
        cycle_beats: 2.0,
        length_beats: 2.0,
    };
    let widget = widget(vec![clip]);
    let on_bar = Point::new(widget.beat_to_x(3.0), 4.0);
    let taken = widget
        .clip_event(
            &mut LaneInteraction::default(),
            &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
            on_bar,
        )
        .and_then(|(_, message)| message);
    match taken {
        Some(Message::View(crate::domains::view::ViewMsg::ShowContextMenu {
            target: crate::state::ContextMenuTarget::AutomationClip { index, .. },
            ..
        })) => assert_eq!(index, 0),
        other => panic!("{other:?}"),
    }
    // Off the bar the right click is the points'.
    let off = Point::new(widget.beat_to_x(3.0), BAR_H + 10.0);
    assert!(widget
        .clip_event(
            &mut LaneInteraction::default(),
            &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
            off,
        )
        .is_none());
}

#[test]
fn pressing_a_bar_picks_its_clip() {
    let clip = AutomationClip {
        start_beat: 2.0,
        cycle_beats: 2.0,
        length_beats: 2.0,
    };
    let widget = widget(vec![clip]);
    let on_bar = Point::new(widget.beat_to_x(3.0), 4.0);
    let taken = widget
        .clip_event(
            &mut LaneInteraction::default(),
            &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            on_bar,
        )
        .and_then(|(_, message)| message);
    assert!(matches!(
        taken,
        Some(Message::Automation(AutomationMsg::PickClip {
            index: 0,
            ..
        }))
    ));
}

#[test]
fn a_line_dragged_out_of_the_lane_follows_to_its_edge() {
    let mut widget = widget(Vec::new());
    widget.pencil = true;
    widget.shape = DrawShape::Line;
    let from = Point::new(widget.beat_to_x(1.0), LANE_HEIGHT / 2.0);
    let above = Point::new(widget.beat_to_x(3.0), -30.0);

    let message = drag(&widget, &mut LaneInteraction::default(), from, above);

    let Some(Message::Automation(AutomationMsg::ShapeDraw { points, .. })) = message else {
        panic!("{message:?}");
    };
    let end = points.last().copied().unwrap_or_default();
    near(end.0, 3.0);
    near(f64::from(end.1), 1.0);
}
