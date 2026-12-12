use super::*;
use iced::widget::canvas::Program;

/// From the narrowest, shortest scope to the widest overview.
const SIZES: [Size; 6] = [
    // A Grid Wavetable module's screen.
    Size::new(132.0, 73.0),
    Size::new(120.0, 40.0),
    Size::new(180.0, 110.0),
    Size::new(260.0, 70.0),
    Size::new(320.0, 260.0),
    Size::new(900.0, 120.0),
];

fn plot(position: f32) -> WavetablePlot {
    WavetablePlot {
        edit: Some((
            foniq_core::id::TrackId::new(),
            DeviceSlot::Effect(foniq_core::id::EffectId::new()),
            1,
        )),
        table: 0,
        position,
        warp: 0.0,
        accent: Color::WHITE,
    }
}

#[test]
fn every_frame_is_the_front_one_moved_without_shrinking() {
    for size in SIZES {
        let view = Projection::of(size);
        let front = view.at(0.0, 1.0, 1.0) - view.at(0.0, 0.0, -1.0);
        for through in [0.25, 0.5, 1.0] {
            let behind = view.at(through, 1.0, 1.0) - view.at(through, 0.0, -1.0);
            assert!((behind.x - front.x).abs() < 1e-3, "{size:?}");
            assert!((behind.y - front.y).abs() < 1e-3, "{size:?}");
        }
    }
}

#[test]
fn the_stack_stays_inside_the_scope_with_room_round_it() {
    for size in SIZES {
        let view = Projection::of(size);
        for through in [0.0, 1.0] {
            for across in [0.0, 1.0] {
                // An overshooting sample is held inside too.
                for sample in [-1.5, 1.5] {
                    let at = view.at(through, across, sample);
                    assert!(at.x >= 6.0 && at.x <= size.width - 6.0, "{size:?} {at:?}");
                    assert!(at.y >= 6.0 && at.y <= size.height - 6.0, "{size:?} {at:?}");
                }
            }
        }
    }
}

/// Presses at `from`, moves to `to`, and gives the Position the drag sends.
fn drag(plot: &WavetablePlot, size: Size, from: Point, to: Point) -> f32 {
    let bounds = Rectangle::new(Point::new(10.0, 20.0), size);
    let on_screen = |at: Point| Point::new(at.x + bounds.x, at.y + bounds.y);
    let mut state = ScopeDrag::default();
    let (status, _) = plot.update(
        &mut state,
        canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(on_screen(from)),
    );
    assert_eq!(status, canvas::event::Status::Captured);
    let (_, message) = plot.update(
        &mut state,
        canvas::Event::Mouse(mouse::Event::CursorMoved {
            position: on_screen(to),
        }),
        bounds,
        mouse::Cursor::Available(on_screen(to)),
    );
    let Some(Message::UndoGesture { edit, .. }) = message else {
        panic!("expected one undo step, got {message:?}");
    };
    let Message::Devices(crate::domains::devices::DevicesMsg::SetEffectParams(.., changes)) = *edit
    else {
        panic!("expected the parameter to be set");
    };
    let release = plot.update(
        &mut state,
        canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(on_screen(to)),
    );
    assert_eq!(release.0, canvas::event::Status::Captured);
    changes[0].1
}

#[test]
fn dragging_up_the_depth_moves_position_without_jumping() {
    for size in SIZES {
        let plot = plot(0.5);
        let middle = Point::new(size.width / 2.0, size.height / 2.0);
        assert!((drag(&plot, size, middle, middle) - 0.5).abs() < 1e-6);
        let depth = Projection::of(size).depth;
        let quarter = middle + depth * 0.25;
        assert!(
            (drag(&plot, size, middle, quarter) - 0.75).abs() < 1e-3,
            "{size:?}"
        );
        assert_eq!(drag(&plot, size, middle, middle + depth * 40.0), 1.0);
        assert_eq!(drag(&plot, size, middle, middle - depth * 40.0), 0.0);
    }
}

#[test]
fn a_scope_without_room_or_position_stays_finite() {
    for size in [Size::new(0.0, 0.0), Size::new(300.0, 1.0)] {
        let view = Projection::of(size);
        let at = view.at(plot(f32::NAN).played(), 1.0, 1.0);
        assert!(at.x.is_finite() && at.y.is_finite());
        assert!(view.crossed(Vector::new(50.0, -50.0)).is_finite());
    }
}
