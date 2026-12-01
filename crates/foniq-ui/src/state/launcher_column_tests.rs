//! Perform's columns with groups.

use super::*;

fn project() -> (ProjectTracksState, [TrackId; 3], TrackId) {
    let ids = [TrackId::new(), TrackId::new(), TrackId::new()];
    let mut state = ProjectTracksState::default();
    let group = TrackId::new();
    for (index, id) in ids.into_iter().enumerate() {
        let mut track = ProjectTrack::new(id, format!("T{index}"), 0);
        // The last two tracks sit in the group.
        track.output = (index > 0).then_some(group);
        state.tracks.push(track);
    }
    let mut bus = ProjectTrack::new(group, "Drums".into(), 0);
    bus.is_group = true;
    state.buses.push(bus);
    (state, ids, group)
}

#[test]
fn a_group_leads_its_tracks_and_stays_when_folded() {
    use LauncherColumn::{Group, Track};
    let (mut state, [a, b, c], group) = project();

    assert_eq!(
        state.launcher_columns(0),
        [Track(a), Group(group), Track(b), Track(c)]
    );
    assert_eq!(
        state.launcher_columns(1),
        [Group(group), Track(b), Track(c)]
    );
    assert_eq!(state.launcher_columns(2), [Track(c)]);
    assert_eq!(state.launcher_columns(9), [Track(c)], "never past the last");
    assert_eq!(state.group_members(group).collect::<Vec<_>>(), [b, c]);

    state.buses[0].folded = true;
    assert_eq!(state.launcher_columns(0), [Track(a), Group(group)]);
}
