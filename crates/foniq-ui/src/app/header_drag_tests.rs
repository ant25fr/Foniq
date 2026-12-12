use foniq_core::id::TrackId;

use super::*;
use crate::message::HeaderDropTarget;
use crate::state::{ProjectTrack, TrackPlace};
use foniq_engine::commands::EngineCommand;

/// An app with the tracks Kick, Bass and Lead, and the empty group Group 1.
fn app() -> (App, [TrackId; 3], TrackId) {
    let mut app = super::super::test_support::app();
    let mut group = ProjectTrack::new(TrackId::new(), "Group 1".into(), 0);
    group.is_group = true;
    let tracks =
        ["Kick", "Bass", "Lead"].map(|name| ProjectTrack::new(TrackId::new(), name.into(), 0));
    let ids = [tracks[0].id, tracks[1].id, tracks[2].id];
    let group_id = group.id;
    let project = Arc::make_mut(&mut app.state.project_tracks);
    project.tracks.extend(tracks);
    project.buses.push(group);
    (app, ids, group_id)
}

fn drag(app: &mut App, source: TrackId, target: HeaderDropTarget) {
    let _ = app.update(Message::HeaderPressed(source));
    let _ = app.update(Message::HeaderDragOver(target));
    let _ = app.update(Message::EndHeaderDrag);
}

fn order(app: &App) -> Vec<TrackId> {
    app.state
        .project_tracks
        .tracks
        .iter()
        .map(|t| t.id)
        .collect()
}

fn output(app: &App, id: TrackId) -> Option<TrackId> {
    app.state.project_tracks.sender(id).unwrap().output
}

#[test]
fn a_header_dropped_between_rows_takes_that_place() {
    let (mut app, [kick, bass, lead], _) = app();

    drag(&mut app, lead, track_row_target(kick, 1.0, 80.0));
    assert_eq!(order(&app), [lead, kick, bass]);
    assert!(app.state.project.dirty);

    drag(&mut app, lead, track_row_target(kick, 60.0, 80.0));
    assert_eq!(order(&app), [kick, lead, bass]);

    drag(&mut app, kick, HeaderDropTarget::Place(TrackPlace::End));
    assert_eq!(order(&app), [lead, bass, kick]);
}

#[test]
fn a_header_dragged_onto_a_group_joins_it_and_off_it_leaves() {
    let (mut app, [kick, bass, lead], group) = app();

    drag(&mut app, bass, group_row_target(group, 40.0, 80.0));
    assert_eq!(output(&app, bass), Some(group));

    // Dropped beside a track of the group, a track joins it there.
    drag(&mut app, lead, track_row_target(bass, 1.0, 80.0));
    assert_eq!(output(&app, lead), Some(group));
    assert_eq!(order(&app), [kick, lead, bass]);

    // Above the group's row, outside it.
    drag(&mut app, lead, group_row_target(group, 1.0, 80.0));
    assert_eq!(output(&app, lead), None);
    assert_eq!(order(&app), [kick, lead, bass]);

    drag(&mut app, bass, track_row_target(kick, 1.0, 80.0));
    assert_eq!(output(&app, bass), None);
    assert_eq!(order(&app), [bass, kick, lead]);
}

#[test]
fn several_selected_headers_move_together() {
    let (mut app, [kick, bass, lead], _) = app();
    app.state.arrangement.selected_channels = vec![kick, bass];

    drag(&mut app, bass, track_row_target(lead, 60.0, 80.0));

    assert_eq!(order(&app), [lead, kick, bass]);
}

#[test]
fn a_click_on_one_of_several_selected_headers_selects_it_alone() {
    let (mut app, [kick, bass, _], _) = app();
    app.state.arrangement.selected_channels = vec![kick, bass];

    let _ = app.update(Message::HeaderPressed(bass));
    let _ = app.update(Message::EndHeaderDrag);

    assert_eq!(app.state.arrangement.selected_channels, [bass]);
}

#[test]
fn a_release_off_the_rows_or_in_place_changes_nothing() {
    let (mut app, [kick, bass, lead], _) = app();

    let _ = app.update(Message::HeaderPressed(lead));
    let _ = app.update(Message::HeaderDragOver(track_row_target(kick, 1.0, 80.0)));
    let _ = app.update(Message::HeaderDragLeft(Some(kick)));
    let _ = app.update(Message::EndHeaderDrag);
    // Just above the next row is where Kick already is.
    drag(&mut app, kick, track_row_target(bass, 1.0, 80.0));
    // A release with nothing dragged.
    let _ = app.update(Message::HeaderDragOver(track_row_target(kick, 1.0, 80.0)));
    let _ = app.update(Message::EndHeaderDrag);

    assert_eq!(order(&app), [kick, bass, lead]);
    assert!(!app.state.project.dirty);
}

#[test]
fn a_channel_name_drags_its_header() {
    let (mut app, [kick, bass, lead], _) = app();

    let _ = app.update(Message::ChannelNamePressed(lead));
    let _ = app.update(Message::HeaderDragOver(track_row_target(kick, 1.0, 80.0)));
    let _ = app.update(Message::EndHeaderDrag);

    assert_eq!(order(&app), [lead, kick, bass]);
}

#[test]
fn a_track_added_from_a_row_goes_just_below_it_in_its_group() {
    let (mut app, [kick, bass, lead], group) = app();
    drag(&mut app, bass, group_row_target(group, 40.0, 80.0));

    let _ = app.update(Message::Arrangement(ArrangementMsg::InsertTrack {
        after: kick,
        midi: false,
    }));
    let first = order(&app)[1];
    assert_eq!(order(&app), [kick, first, bass, lead]);
    assert_eq!(output(&app, first), None);
    assert_eq!(app.state.arrangement.selected_channels, [first]);

    let _ = app.update(Message::Arrangement(ArrangementMsg::InsertTrack {
        after: bass,
        midi: true,
    }));
    let second = order(&app)[3];
    assert_eq!(order(&app), [kick, first, bass, second, lead]);
    assert_eq!(output(&app, second), Some(group));
}

#[test]
fn each_drag_is_one_undo() {
    let (mut app, [kick, bass, lead], group) = app();

    drag(&mut app, lead, track_row_target(kick, 1.0, 80.0));
    drag(&mut app, bass, group_row_target(group, 40.0, 80.0));

    let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
    assert_eq!(order(&app), [lead, kick, bass]);
    assert_eq!(output(&app, bass), None);
    let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
    assert_eq!(order(&app), [kick, bass, lead]);
}

#[test]
fn undoing_a_new_order_or_group_keeps_the_engine_channels() {
    let (mut app, [kick, bass, lead], group) = app();
    let (commands, mut sent) = rtrb::RingBuffer::new(256);
    drag(&mut app, lead, track_row_target(kick, 1.0, 80.0));
    drag(&mut app, bass, group_row_target(group, 40.0, 80.0));
    app.cmd_tx = crate::domains::EngineCommandQueue::new(
        commands,
        foniq_engine::transport_ring::transport_ring().0,
    );

    // Out of the group, then back in the first order.
    for expected in [[lead, kick, bass], [kick, bass, lead]] {
        let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
        app.cmd_tx.flush();
        assert_eq!(order(&app), expected);
    }
    assert_eq!(output(&app, bass), None);

    let commands: Vec<_> = std::iter::from_fn(|| sent.pop().ok()).collect();
    assert!(
        !commands.iter().any(|command| matches!(
            command,
            EngineCommand::AddTrack(..) | EngineCommand::RemoveTrack(_)
        )),
        "no channel is rebuilt, so no plugin is reloaded"
    );
    let last = commands.iter().rev().find_map(|command| match command {
        EngineCommand::ReorderTracks(order) => Some(order.clone()),
        _ => None,
    });
    assert_eq!(last, Some(vec![kick, bass, lead]));
}

#[test]
fn adding_a_return_leaves_no_earlier_channel_selected() {
    let (mut app, [kick, ..], _) = app();
    let _ = app.update(Message::select_track(kick));

    let _ = app.update(Message::Arrangement(ArrangementMsg::AddBus));

    let added = app.state.arrangement.selected_track.unwrap();
    assert_eq!(app.state.arrangement.selected_channels, [added]);
}

#[test]
fn the_add_track_shortcut_goes_below_the_selected_track() {
    let (mut app, [kick, bass, lead], _) = app();
    app.state.view.workspace = crate::state::Workspace::Arrange;
    let _ = app.update(Message::select_track(kick));
    let shortcut = || Message::Arrangement(ArrangementMsg::AddTrack);

    let placed = app.after_selected_track(shortcut());
    let _ = app.update(placed);

    let added = order(&app)[1];
    assert_eq!(order(&app), [kick, added, bass, lead]);

    let midi = app.after_selected_track(Message::Arrangement(ArrangementMsg::AddInstrumentTrack));
    assert!(matches!(
        midi,
        Message::Arrangement(ArrangementMsg::InsertTrack { midi: true, .. })
    ));

    // Perform, and no selected track, keep it at the bottom.
    app.state.view.workspace = crate::state::Workspace::Perform;
    assert!(matches!(
        app.after_selected_track(shortcut()),
        Message::Arrangement(ArrangementMsg::AddTrack)
    ));
}

#[test]
fn arming_a_midi_track_leaves_the_project_to_be_saved() {
    let (mut app, _, _) = app();
    let _ = app.update(Message::Arrangement(ArrangementMsg::AddMidiTrack));
    let midi = app.state.arrangement.selected_track.unwrap();
    let _ = app.update(Message::set_track_instrument(
        midi,
        foniq_core::midi::InstrumentKind::SubtractiveSynth,
    ));
    app.state.project.dirty = false;

    let _ = app.update(Message::ToggleMidiTrackArm(midi));
    assert!(app.state.project.dirty);

    app.state.project.dirty = false;
    let _ = app.update(Message::ToggleMidiTrackArm(midi));
    assert!(app.state.project.dirty);
}

#[test]
fn the_add_track_shortcut_never_adds_into_a_folded_group() {
    let (mut app, [kick, bass, lead], group) = app();
    app.state.view.workspace = crate::state::Workspace::Arrange;
    drag(&mut app, kick, group_row_target(group, 40.0, 80.0));
    let _ = app.update(Message::select_track(kick));
    let _ = app.update(Message::Arrangement(ArrangementMsg::ToggleGroupFold(group)));

    let placed = app.after_selected_track(Message::Arrangement(ArrangementMsg::AddTrack));
    let _ = app.update(placed);

    let added = app.state.arrangement.selected_track.unwrap();
    assert_eq!(output(&app, added), None);
    assert_eq!(order(&app), [kick, added, bass, lead]);
}

#[test]
fn the_ends_of_the_lower_list_scroll_it_and_not_the_tracks() {
    assert_eq!(super::scrolled_by_edge(-1), (false, -super::LIST_STEP));
    assert_eq!(super::scrolled_by_edge(2), (true, super::LIST_STEP));
}
