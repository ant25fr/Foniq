//! Settings > Project > New track volume: the level a track the user adds
//! starts at.

use super::test_support::app;
use super::*;
use crate::domains::arrangement::ArrangementMsg;

fn last_track_gain(app: &App) -> f32 {
    app.state
        .project_tracks
        .tracks
        .last()
        .expect("a track")
        .gain
}

#[test]
fn an_added_track_starts_at_the_level_set_in_settings() {
    let mut app = app();
    let _ = app.update(Message::SetNewTrackVolumeDb(-6.0));
    let _ = app.update(Message::Arrangement(ArrangementMsg::AddTrack));
    assert!((last_track_gain(&app) - 0.501).abs() < 0.001);
    let _ = app.update(Message::Arrangement(ArrangementMsg::AddMidiTrack));
    assert!((last_track_gain(&app) - 0.501).abs() < 0.001);
}

#[test]
fn zero_db_keeps_unity_and_the_setting_is_bounded() {
    let mut app = app();
    let _ = app.update(Message::Arrangement(ArrangementMsg::AddTrack));
    assert_eq!(last_track_gain(&app), 1.0);
    let _ = app.update(Message::SetNewTrackVolumeDb(40.0));
    assert_eq!(app.state.new_track_volume_db, 6.0);
    let _ = app.update(Message::SetNewTrackVolumeDb(f32::NAN));
    assert_eq!(app.state.new_track_volume_db, 0.0);
}

#[test]
fn undo_removes_the_added_track_with_its_level() {
    let mut app = app();
    let before = app.state.project_tracks.tracks.len();
    let _ = app.update(Message::SetNewTrackVolumeDb(-12.0));
    let _ = app.update(Message::Arrangement(ArrangementMsg::AddTrack));
    assert_eq!(app.state.project_tracks.tracks.len(), before + 1);
    let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
    assert_eq!(app.state.project_tracks.tracks.len(), before);
}
