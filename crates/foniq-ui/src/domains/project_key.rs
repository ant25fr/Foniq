//! The project's key, which the piano roll and the Scale effects follow.

use std::sync::Arc;

use foniq_core::scale::Scale;
use foniq_engine::commands::EngineCommand;

use super::EngineHandle;
use crate::state::ProjectTracksState;

/// Sets the key and resends the effects that follow it.
pub fn set_project_key(
    key: Option<Scale>,
    tracks: &mut Arc<ProjectTracksState>,
    engine: &mut impl EngineHandle,
) {
    if tracks.key == key {
        return;
    }
    Arc::make_mut(tracks).key = key;
    for track in &tracks.tracks {
        if track.midi_effects.follow_key {
            engine.send(EngineCommand::SetMidiEffects(
                track.id,
                track.midi_effects.in_key(key),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domains::test_support::RecordingEngine;
    use crate::state::ProjectTrack;
    use foniq_core::id::TrackId;
    use foniq_core::scale::ScaleKind;

    #[test]
    fn only_effects_following_the_key_hear_it_change() {
        let mut state = ProjectTracksState::default();
        for follow_key in [false, true] {
            let mut track = ProjectTrack::new(TrackId::new(), "Keys".into(), 0);
            track.midi_effects.follow_key = follow_key;
            state.tracks.push(track);
        }
        let follower = state.tracks[1].id;
        let mut tracks = Arc::new(state);
        let mut engine = RecordingEngine::default();
        let key = Some(Scale {
            root: 2,
            kind: ScaleKind::Minor,
        });
        set_project_key(key, &mut tracks, &mut engine);
        set_project_key(key, &mut tracks, &mut engine);
        assert!(matches!(
            engine.0.as_slice(),
            [EngineCommand::SetMidiEffects(id, effects)]
                if *id == follower && effects.scale == key
        ));
    }
}
