use super::*;
use foniq_core::id::TrackId;

fn module(patch: &GridPatch, kind: ModuleKind) -> Module {
    *patch.modules.iter().find(|m| m.kind == kind).unwrap()
}

fn canvas_of(patch: &GridPatch) -> GridCanvas<'_> {
    GridCanvas {
        patch,
        target: GridTarget {
            track_id: TrackId::new(),
            effect_id: None,
        },
        gestures: crate::shortcuts::grid_gestures(
            &crate::shortcuts::Shortcuts::default(),
            iced::keyboard::Modifiers::empty(),
        ),
        seen: None,
        selected: None,
    }
}

#[test]
fn every_part_of_a_module_is_found_under_the_pointer() {
    let patch = GridPatch::instrument();
    let filter = module(&patch, ModuleKind::Filter);
    let id = filter.id;
    assert_eq!(
        hit(&patch, output_port(&filter, 0)),
        Some(Hit::Output(id, 0))
    );
    assert_eq!(hit(&patch, input_port(&filter, 1)), Some(Hit::Input(id, 1)));
    assert_eq!(
        hit(&patch, param_rect(&filter, 2).center()),
        Some(Hit::Param(id, 2))
    );
    assert_eq!(
        hit(&patch, close_rect(&filter).center()),
        Some(Hit::Close(id))
    );
    assert_eq!(hit(&patch, Point::new(3_000.0, 3_000.0)), None);
}

#[test]
fn no_two_controls_of_a_module_overlap_or_leave_it() {
    for kind in ModuleKind::ADDABLE {
        let mut patch = GridPatch::default();
        let id = patch.add(kind, 100.0, 100.0).unwrap();
        let module = *patch.module(id).unwrap();
        let body = module_rect(&module);
        for index in 0..kind.params().len() {
            let area = param_rect(&module, index);
            assert!(body.contains(area.position()), "{}", kind.name());
            assert!(area.y + area.height <= body.y + body.height);
            assert!(area.x + area.width <= body.x + body.width);
            assert_eq!(hit(&patch, area.center()), Some(Hit::Param(id, index)));
        }
    }
}

#[test]
fn new_patches_lay_their_modules_apart() {
    for instrument in [true, false] {
        for (name, patch) in GridPatch::examples(instrument) {
            for (index, a) in patch.modules.iter().enumerate() {
                for b in &patch.modules[index + 1..] {
                    let overlap = module_rect(a).intersection(&module_rect(b));
                    assert!(overlap.is_none(), "{name}");
                }
            }
        }
    }
}

#[test]
fn a_cable_pulled_from_an_output_to_an_input_connects_them() {
    let mut patch = GridPatch::instrument();
    let noise = patch.add(ModuleKind::Noise, 20.0, 400.0).unwrap();
    let canvas = canvas_of(&patch);
    let mut state = GridState::default();
    let filter = module(&patch, ModuleKind::Filter);
    let from = output_port(patch.module(noise).unwrap(), 0);

    assert!(canvas.press(&mut state, from).is_none());
    let message = canvas.release(&mut state, Some(input_port(&filter, 0)));

    // Grouped with any unplugging that began the drag.
    let Some(Message::UndoGesture { edit, .. }) = message else {
        panic!("a grouped edit");
    };
    assert!(matches!(
        *edit,
        Message::Grid(GridMsg::Edit(_, GridEdit::Connect(cable)))
            if cable.from == noise && cable.to == filter.id && cable.input == 0
    ));
}

#[test]
fn the_envelope_points_set_its_times_and_sustain() {
    let patch = GridPatch::instrument();
    let envelope = module(&patch, ModuleKind::Envelope);
    let points = envelope_points(&envelope);
    // Dragged to where it already is, a point changes nothing.
    for (which, point) in points.into_iter().enumerate() {
        for (param, value) in envelope_drag(&envelope, which, point) {
            let held = envelope.params[param];
            assert!(
                (value - held).abs() <= held * 0.02 + 0.01,
                "{param}: {value}"
            );
        }
    }
    let low = envelope_drag(&envelope, 1, Point::new(points[1].x, 5_000.0));
    assert_eq!(low[1], (2, 0.0));
}

#[test]
fn a_drag_moves_frequencies_by_ratio() {
    let cutoff = dragged_value(ModuleKind::Filter, 1, 200.0, DRAG_SPAN / 4.0);
    assert!(cutoff > 800.0 && cutoff < 1_300.0, "{cutoff}");
    assert_eq!(dragged_value(ModuleKind::Amp, 0, 1.0, -DRAG_SPAN), 0.0);
    assert_eq!(shown_value(ModuleKind::Filter, 0, 2.0), "High-pass");
}

#[test]
fn a_choice_drops_its_list_down_at_the_pointer_and_a_new_patch_is_not_slid() {
    let patch = GridPatch::instrument();
    let oscillator = module(&patch, ModuleKind::Oscillator);
    let shape = param_rect(&oscillator, 0).center();
    let canvas = canvas_of(&patch);
    let mut state = GridState::default();
    let Some(Message::View(ViewMsg::ShowContextMenu {
        x,
        y,
        target: ContextMenuTarget::GridChoice { module, param, .. },
    })) = canvas.press(&mut state, shape)
    else {
        panic!("no list");
    };
    assert!(x.is_nan() && y.is_nan());
    assert_eq!((module, param), (oscillator.id, 0));
    assert!(canvas.release(&mut state, Some(shape)).is_none());

    state.view.pan = Vector::new(-300.0, -100.0);
    assert_eq!(canvas.view_of(&state), state.view);
    assert_eq!(canvas_of(&patch).view_of(&state), View::default());
}

#[test]
fn the_wheel_zooms_about_the_pointer_and_its_button_slides_the_view() {
    let patch = GridPatch::instrument();
    let canvas = canvas_of(&patch);
    let mut state = GridState {
        size: Size::new(1_200.0, 600.0),
        ..GridState::default()
    };
    let at = Point::new(500.0, 300.0);
    let notch = mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 };

    assert!(canvas.wheel(&mut state, notch, at));
    assert!(state.view.zoom > 1.0);
    let under = state.view.patch_point(at);
    assert!(under.distance(at) < 0.01, "{under:?}");

    for _ in 0..100 {
        canvas.wheel(&mut state, notch, at);
    }
    assert_eq!(state.view.zoom, ZOOM_MAX);

    let before = state.view.pan;
    assert!(canvas.gestures.pans(mouse::Button::Middle, false));
    canvas.start_pan(&mut state, at, mouse::Button::Middle);
    assert!(canvas
        .moved(&mut state, at + Vector::new(-40.0, -30.0))
        .is_none());
    assert_eq!(state.view.pan, before + Vector::new(-40.0, -30.0));
}

#[test]
fn a_zoomed_surface_is_still_pressed_where_it_is_drawn() {
    let patch = GridPatch::instrument();
    let canvas = canvas_of(&patch);
    let mut state = GridState {
        size: Size::new(1_200.0, 600.0),
        ..GridState::default()
    };
    let out = mouse::ScrollDelta::Lines { x: 0.0, y: -3.0 };
    canvas.wheel(&mut state, out, Point::new(200.0, 100.0));
    let filter = module(&patch, ModuleKind::Filter);
    let drawn = close_rect(&filter).center();
    let screen = Point::new(drawn.x * state.view.zoom, drawn.y * state.view.zoom) + state.view.pan;
    assert!(canvas.press(&mut state, screen).is_some());
}

#[test]
fn the_grid_gestures_follow_the_shortcut_settings() {
    use crate::shortcuts::{grid_gestures, KeyCombo, ShortcutAction, Shortcuts, WHEEL_UP};
    use iced::keyboard::Modifiers;

    let mut shortcuts = Shortcuts::default();
    let ctrl_wheel = KeyCombo::new(WHEEL_UP, true, false, false);
    shortcuts.set_binding(ShortcutAction::GridZoomIn, vec![ctrl_wheel.clone()]);
    // The editor covers the arrangement, which keeps the same gesture.
    assert!(shortcuts
        .combos_for(ShortcutAction::OverviewZoomIn)
        .contains(&ctrl_wheel));

    let held = |modifiers| grid_gestures(&shortcuts, modifiers);
    assert_eq!(held(Modifiers::empty()).zoom(true, false), None);
    assert_eq!(held(Modifiers::CTRL).zoom(true, false), Some(true));
    assert_eq!(held(Modifiers::empty()).zoom(false, false), Some(false));
}

#[test]
fn two_clicks_on_the_bare_surface_frame_the_whole_patch() {
    let patch = GridPatch::instrument();
    let canvas = canvas_of(&patch);
    let size = Size::new(1_200.0, 600.0);
    let mut state = GridState {
        size,
        ..GridState::default()
    };
    let bare = Point::new(1_190.0, 590.0);
    assert!(hit(&patch, bare).is_none());
    canvas.press(&mut state, bare);
    canvas.release(&mut state, Some(bare));
    canvas.press(&mut state, bare);

    assert!(state.drag.is_none());
    for module in &patch.modules {
        let area = module_rect(module);
        let corner = area.position() + Vector::new(area.width, area.height);
        for point in [area.position(), corner] {
            let x = point.x * state.view.zoom + state.view.pan.x;
            let y = point.y * state.view.zoom + state.view.pan.y;
            assert!((0.0..=size.width).contains(&x), "{x}");
            assert!((0.0..=size.height).contains(&y), "{y}");
        }
    }
}

#[test]
fn two_fingers_move_the_view_without_zooming_it() {
    let patch = GridPatch::instrument();
    let canvas = canvas_of(&patch);
    let mut state = GridState {
        size: Size::new(1_200.0, 600.0),
        ..GridState::default()
    };
    let delta = mouse::ScrollDelta::Pixels { x: -30.0, y: -20.0 };

    assert!(canvas.wheel(&mut state, delta, Point::new(100.0, 100.0)));
    assert_eq!(state.view.pan, Vector::new(-30.0, -20.0));
    assert_eq!(state.view.zoom, 1.0);
}

#[test]
fn an_editor_reopened_looks_where_the_patch_was_left() {
    let patch = GridPatch::instrument();
    let mut canvas = canvas_of(&patch);
    let area = Rectangle::new(Point::new(100.0, 40.0), Size::new(600.0, 300.0));
    canvas.seen = Some(std::sync::Arc::new(std::sync::Mutex::new(vec![
        crate::domains::grid::Looked {
            target: canvas.target,
            area,
            fits: 0,
        },
    ])));
    let size = Size::new(1_200.0, 600.0);

    let view = canvas.view_in(&GridState::default(), size);
    assert_eq!(view.zoom, 2.0);
    assert_eq!(view.patch_point(Point::ORIGIN), area.position());

    // "Fit" moves a surface already open to the whole patch.
    let mut state = GridState {
        view,
        size,
        shown: Some(canvas.target),
        ..GridState::default()
    };
    assert_eq!(canvas.view_in(&state, size), view);
    canvas.seen.as_ref().unwrap().lock().unwrap()[0].fits = 1;
    let fitted = canvas.view_in(&state, size);
    assert_eq!(fitted, View::fitting(&patch, size));
    canvas.take_view(&mut state);
    assert_eq!((state.view, state.fits), (fitted, 1));
}

#[test]
fn a_sampler_asks_for_its_file_and_its_start_is_dragged_on_its_screen() {
    let mut patch = GridPatch::default();
    let id = patch.add(ModuleKind::Sampler, 100.0, 100.0).unwrap();
    let module = *patch.module(id).unwrap();
    let canvas = canvas_of(&patch);
    let mut state = GridState::default();

    let asked = canvas.press(&mut state, file_rect(&module).center());
    assert!(matches!(
        asked,
        Some(Message::Grid(GridMsg::PickSample(_, asked))) if asked == id
    ));

    let area = screen_rect(&module);
    assert_eq!(hit(&patch, area.center()), Some(Hit::Marker(id)));
    assert!((marker_share(&module, area.center().x) - 0.5).abs() < 0.01);
    assert_eq!(marker_share(&module, -100.0), 0.0);
    assert!(canvas.press(&mut state, area.center()).is_some());
    assert!(canvas.moved(&mut state, area.position()).is_some());
}

#[test]
fn a_cable_dropped_on_a_knob_modulates_it_and_its_dot_sets_the_depth() {
    let mut patch = GridPatch::default();
    let lfo = patch.add(ModuleKind::Lfo, 20.0, 20.0).unwrap();
    let filter = patch.add(ModuleKind::Filter, 250.0, 20.0).unwrap();
    let knob = param_rect(patch.module(filter).unwrap(), 1).center();
    let from = output_port(patch.module(lfo).unwrap(), 0);
    let mut state = GridState::default();
    let canvas = canvas_of(&patch);
    assert!(canvas.press(&mut state, from).is_none());
    assert!(matches!(
        canvas.release(&mut state, Some(knob)),
        Some(Message::UndoGesture { edit, .. }) if matches!(
            *edit,
            Message::Grid(GridMsg::Edit(_, GridEdit::Modulate { from, to, param: 1, .. }))
                if from == lfo && to == filter
        )
    ));

    assert!(patch.modulate(lfo, 0, filter, 1));
    let dot = depth_point(patch.module(filter).unwrap(), 1);
    assert_eq!(hit(&patch, dot), Some(Hit::Depth(filter, 1)));
    assert_eq!(hit(&patch, knob), Some(Hit::Param(filter, 1)));
    let canvas = canvas_of(&patch);
    let mut state = GridState::default();
    assert!(canvas.press(&mut state, dot).is_none());
    assert!(canvas
        .moved(&mut state, Point::new(dot.x, dot.y - 40.0))
        .is_some());
}

#[test]
fn a_cable_is_picked_between_its_ports_and_not_beside_it() {
    let patch = GridPatch::instrument();
    let cable = patch.cables[0];
    let from = patch.module(cable.from).unwrap();
    let to = patch.module(cable.to).unwrap();
    let start = output_port(from, usize::from(cable.output));
    let end = input_port(to, usize::from(cable.input));
    // The cable's middle, clear of every module, unless a module covers it.
    let middle = Point::new((start.x + end.x) / 2.0, (start.y + end.y) / 2.0);
    if hit_module_free(&patch, middle) {
        assert_eq!(
            wire_at(&patch, middle),
            Some(Wire::Cable {
                to: cable.to,
                input: cable.input
            })
        );
    }
    assert_eq!(wire_at(&patch, Point::new(-900.0, -900.0)), None);
}

fn hit_module_free(patch: &GridPatch, at: Point) -> bool {
    patch.modules.iter().all(|m| !module_rect(m).contains(at))
}

#[test]
fn a_selected_cable_is_taken_out_by_its_removal_edit() {
    let patch = GridPatch::instrument();
    let cable = patch.cables[0];
    let wire = Wire::Cable {
        to: cable.to,
        input: cable.input,
    };
    assert!(wire.exists_in(&patch));
    let mut next = patch.clone();
    assert!(next.disconnect(cable.to, cable.input));
    assert!(!wire.exists_in(&next));
    assert_eq!(
        wire.removal(),
        GridEdit::Disconnect {
            to: cable.to,
            input: cable.input
        }
    );
}
