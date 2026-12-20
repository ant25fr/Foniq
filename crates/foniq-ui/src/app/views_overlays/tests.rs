use std::sync::Arc;

use super::{
    bounce_menu, drum_rack_slice_can_create, project_track_deletion_list_height,
    track_header_menu,
};
use crate::domains::view::ViewMsg;
use crate::message::{MenuOverlay, Message};
use crate::state::{ContextMenuTarget, ProjectTrack};
use foniq_core::id::TrackId;

#[test]
fn the_track_header_menu_bounces_tracks_only() {
    let mut project = crate::state::ProjectTracksState::default();
    let track = foniq_core::id::TrackId::new();
    project
        .tracks
        .push(crate::state::ProjectTrack::new(track, "Keys".into(), 1));

    let (_, label, message) = bounce_menu(&project, track).unwrap();
    assert_eq!(label, "Bounce In Place");
    assert!(matches!(message, Message::BounceTrackInPlace(id) if id == track));
    assert!(bounce_menu(&project, foniq_core::id::TrackId::MASTER).is_none());

    project.tracks[0].frozen_clip = Some(foniq_core::id::ClipId::new());
    assert!(bounce_menu(&project, track).is_none());
}

#[test]
fn the_track_header_menu_deletes_that_track() {
    let mut app = super::super::test_support::app();
    let track = ProjectTrack::new(TrackId::new(), "Vox".into(), 0);
    let track_id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    let _ = app.update(Message::View(ViewMsg::ShowContextMenu {
        x: 10.0,
        y: 10.0,
        target: ContextMenuTarget::TrackHeader { track_id },
    }));
    let [(_, label, delete)] = track_header_menu(track_id);
    assert_eq!(label, "Delete Track");

    let _ = app.update(Message::menu_item(MenuOverlay::ArrangementContext, delete));

    assert!(app.state.view.context_menu.is_none());
    assert!(app.state.project_tracks.find(track_id).is_none());
}

#[test]
fn deletion_location_list_grows_with_content_then_caps() {
    assert_eq!(project_track_deletion_list_height(0), 28.0);
    assert_eq!(project_track_deletion_list_height(1), 28.0);
    assert_eq!(project_track_deletion_list_height(2), 60.0);
    assert_eq!(project_track_deletion_list_height(8), 120.0);
}

#[test]
fn drum_rack_slice_dialog_never_accepts_empty_or_overflowing_racks() {
    assert!(!drum_rack_slice_can_create(0));
    assert!(drum_rack_slice_can_create(1));
    assert!(drum_rack_slice_can_create(16));
    assert!(drum_rack_slice_can_create(64));
    assert!(!drum_rack_slice_can_create(65));
}
