//! Swing, for the whole project and track by track.

use super::*;

impl PerformState {
    pub(super) fn update_track_swing(
        &mut self,
        track_id: TrackId,
        value: Option<f32>,
        engine: &mut impl EngineHandle,
        ctx: PerformCtx<'_>,
    ) -> PerformAction {
        if !ctx
            .project_tracks
            .iter()
            .any(|track| track.id == track_id && track.kind.is_midi())
        {
            return PerformAction::default();
        }
        let swing_offset = value.map(SwingOffset::new);
        let effective = self.project_swing.effective(swing_offset);
        self.target_swing_input = format!("{:.0}", effective.get() * 100.0);
        self.target_swing_input_track = Some(track_id);
        engine.send(foniq_engine::commands::EngineCommand::SetTrackSwingOffset(
            track_id,
            swing_offset,
        ));
        PerformAction {
            track_swing_request: Some(TrackSwingRequest {
                track_id,
                swing_offset,
            }),
            ..PerformAction::default()
        }
    }

    pub const fn project_swing(&self) -> SwingAmount {
        self.project_swing
    }

    pub fn target_swing_input(&self, track_id: TrackId) -> &str {
        if self.target_swing_input_track == Some(track_id) {
            &self.target_swing_input
        } else {
            ""
        }
    }

    pub fn set_project_swing(&mut self, swing: SwingAmount) {
        self.project_swing = swing;
        self.target_swing_input.clear();
        self.target_swing_input_track = None;
    }
}
