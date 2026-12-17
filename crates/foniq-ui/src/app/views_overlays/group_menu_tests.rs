use super::*;
use crate::state::{ArrangementState, ProjectTrack, ProjectTracksState};
use foniq_core::id::TrackId;

#[test]
fn headers_offer_the_grouping_that_applies_to_them() {
    let mut group = ProjectTrack::new(TrackId::new(), "Group 1".into(), 0);
    group.is_group = true;
    let ret = ProjectTrack::new(TrackId::new(), "A Return".into(), 0);
    let mut member = ProjectTrack::new(TrackId::new(), "Kick".into(), 0);
    member.output = Some(group.id);
    let free = ProjectTrack::new(TrackId::new(), "Bass".into(), 0);
    let ids = (group.id, ret.id, member.id, free.id);
    let project = ProjectTracksState {
        tracks: vec![member, free],
        buses: vec![group, ret],
        ..Default::default()
    };
    let arrangement = ArrangementState::default();
    let labels = |id| -> Vec<&'static str> {
        group_menu(&project, &arrangement, id)
            .into_iter()
            .map(|(_, label, _)| label)
            .collect()
    };
    assert_eq!(labels(ids.3), ["Group Tracks"]);
    assert_eq!(
        labels(ids.2),
        ["Group Tracks", "Remove from Group", "Ungroup"]
    );
    assert_eq!(labels(ids.0), ["Group Tracks", "Ungroup"]);
    assert!(labels(ids.1).is_empty());
}
