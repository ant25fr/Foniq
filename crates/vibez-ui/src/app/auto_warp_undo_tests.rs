use vibez_core::id::{ClipId, TrackId};

use crate::message::{AutoWarpOutcome, Message};
use crate::state::ProjectTrack;

#[test]
fn an_auto_warp_that_changes_nothing_makes_no_undo_step() {
    let mut app = super::test_support::app();
    let track = ProjectTrack::new(TrackId::new(), "Loop".into(), 0);
    let track_id = track.id;
    std::sync::Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);

    // Nothing detected, then a tempo for a clip that is gone.
    for outcome in [
        AutoWarpOutcome::NotDetected,
        AutoWarpOutcome::DetectedOnly {
            bpm: 120.0,
            confidence: 0.1,
        },
    ] {
        let _ = app.update(Message::ClipAutoWarpReady {
            track_id,
            clip_id: ClipId::new(),
            outcome,
        });
    }

    assert!(!app.state.project.history.can_undo());
    assert!(!app.state.project.dirty);
}
