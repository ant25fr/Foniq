//! The computer keys that launch Clips from a four by four window of the grid.

use super::*;

impl PerformState {
    pub(super) fn computer_key_pressed(
        &mut self,
        key: ComputerKey,
        key_id: String,
        ctx: PerformCtx<'_>,
    ) -> PerformAction {
        if let Some(position) = self.key_rebind_target.take() {
            self.input_mapping.rebind(position, key);
            return PerformAction {
                keyboard_consumed: true,
                persist_settings: true,
                ..PerformAction::default()
            };
        }
        if !ctx.workspace_visible {
            return PerformAction::default();
        }
        if self.active_computer_keys.contains(&key_id) {
            return PerformAction {
                keyboard_consumed: true,
                ..PerformAction::default()
            };
        }
        let Some(position) = self.input_mapping.position_for(key) else {
            return PerformAction::default();
        };
        self.active_computer_keys.insert(key_id);
        let clip_launch = ctx
            .project_tracks
            .iter()
            .filter(|track| !self.clip_editor.hidden_tracks.contains(&track.id))
            .nth(self.clip_editor.first_track + position.column as usize)
            .and_then(|track| {
                self.clips
                    .at(
                        track.id,
                        self.clip_editor.first_row + u32::from(position.row),
                    )
                    .map_or(
                        Some(clip_launcher::ClipLaunchRequest::Stop(track.id)),
                        |clip| self.toggle_clip_request(clip.id),
                    )
            });
        PerformAction {
            keyboard_consumed: true,
            clip_launch,
            ..PerformAction::default()
        }
    }
}
