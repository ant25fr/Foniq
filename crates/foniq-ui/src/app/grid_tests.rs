use super::*;
use crate::domains::grid::{patch_of, GridEdit, GridMsg, GridTarget};
use foniq_core::grid::ModuleKind;
use foniq_core::id::TrackId;
use foniq_core::midi::{InstrumentKind, TrackKind};

fn grid_app() -> (App, GridTarget) {
    let mut app = test_support::app();
    let mut track = crate::state::ProjectTrack::new(TrackId::new(), "Keys".into(), 2);
    track.kind = TrackKind::Midi;
    let id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    let _ = app.update(Message::set_track_instrument(id, InstrumentKind::Grid));
    let target = GridTarget {
        track_id: id,
        effect_id: None,
    };
    let _ = app.update(Message::Grid(GridMsg::Open(target)));
    (app, target)
}

fn modules(app: &App, target: GridTarget) -> usize {
    patch_of(&app.state.project_tracks, target).map_or(0, |patch| patch.modules.len())
}

#[test]
fn an_added_module_is_undone_and_saved() {
    let (mut app, target) = grid_app();
    assert_eq!(app.state.grid.open, Some(target));
    let before = modules(&app, target);
    let _ = app.update(Message::Grid(GridMsg::Edit(
        target,
        GridEdit::Add(ModuleKind::Noise),
    )));
    assert_eq!(modules(&app, target), before + 1);

    let track = app.state.project_tracks.find(target.track_id).unwrap();
    let saved = app.track_info_from_ui(track);
    assert!(matches!(
        saved.native_instrument,
        Some(foniq_core::track::InstrumentStateInfo::Grid { ref patch, .. })
            if patch.modules.len() == before + 1
    ));

    let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
    assert_eq!(modules(&app, target), before);
}

#[test]
fn restarting_spyglass_is_no_edit_to_save() {
    let (mut app, target) = grid_app();
    let _ = app.update(Message::add_effect(
        target.track_id,
        foniq_core::effect::EffectType::Spyglass,
    ));
    let track = app.state.project_tracks.find(target.track_id).unwrap();
    let spyglass = track.effects[0].id;
    let reset = crate::domains::devices::DevicesMsg::SetEffectParam(
        target.track_id,
        spyglass,
        foniq_dsp::spyglass::param::RESET,
        1.0,
    );
    assert!(crate::domains::devices::restarts_a_measure(
        &app.state.project_tracks,
        &reset
    ));
    let speed =
        crate::domains::devices::DevicesMsg::SetEffectParam(target.track_id, spyglass, 0, 1.0);
    assert!(!crate::domains::devices::restarts_a_measure(
        &app.state.project_tracks,
        &speed
    ));
}

#[test]
fn escape_closes_the_editor_and_a_new_project_forgets_it() {
    let (mut app, target) = grid_app();
    let _ = app.update(Message::EscapePressed);
    assert_eq!(app.state.grid.open, None);

    let _ = app.update(Message::Grid(GridMsg::Open(target)));
    app.state
        .arrangement
        .selected_channels
        .push(target.track_id);
    app.clear_project_runtime();
    assert_eq!(app.state.grid.open, None);
    assert!(app.state.arrangement.selected_channels.is_empty());
}

#[test]
fn a_frozen_track_takes_no_grid_edit() {
    let (mut app, target) = grid_app();
    app.state.view.workspace = crate::state::Workspace::Arrange;
    Arc::make_mut(&mut app.state.project_tracks)
        .find_mut(target.track_id)
        .unwrap()
        .frozen_clip = Some(foniq_core::id::ClipId::new());
    let before = modules(&app, target);
    let _ = app.update(Message::Grid(GridMsg::Edit(
        target,
        GridEdit::Add(ModuleKind::Noise),
    )));
    assert_eq!(modules(&app, target), before);
}

#[test]
fn panic_and_the_computer_keyboard_shortcuts_reach_past_the_editor() {
    use crate::shortcuts::ShortcutAction as A;
    for action in [A::Panic, A::ComputerKeyboard, A::Undo] {
        assert!(super::keyboard::reaches_past_the_grid(Some(action)));
    }
    assert!(!super::keyboard::reaches_past_the_grid(Some(A::Delete)));
}

#[test]
fn escape_closes_a_modules_list_before_the_editor() {
    let (mut app, target) = grid_app();
    let _ = app.update(Message::View(
        crate::domains::view::ViewMsg::ShowContextMenu {
            x: crate::domains::view::AT_POINTER,
            y: crate::domains::view::AT_POINTER,
            target: crate::state::ContextMenuTarget::GridChoice {
                target,
                module: 1,
                param: 0,
            },
        },
    ));
    let menu = app.state.view.context_menu.as_ref().unwrap();
    assert!(menu.x.is_finite() && menu.y.is_finite());
    // Built without panicking, then left by Escape.
    let _ = app.view_context_menu_overlay();
    let _ = app.update(Message::EscapePressed);
    assert!(app.state.view.context_menu.is_none());
    assert_eq!(app.state.grid.open, Some(target));
}
