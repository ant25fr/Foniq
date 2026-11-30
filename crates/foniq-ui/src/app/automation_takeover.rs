//! A mixer control moved by hand takes over from its automation lane, as in
//! Live: the lane is suspended until it is re-enabled.

use foniq_core::automation::AutomationTarget;
use foniq_core::id::TrackId;
use foniq_engine::commands::EngineCommand;

use crate::domains::arrangement::ArrangementMsg;
use crate::message::Message;

use super::App;

/// The channel and the lane a mixer edit moves.
fn moved(message: &Message) -> Option<(TrackId, AutomationTarget)> {
    let Message::Arrangement(message) = message else {
        return None;
    };
    match *message {
        ArrangementMsg::SetTrackGain(track, _) => Some((track, AutomationTarget::TrackGain)),
        ArrangementMsg::SetTrackPan(track, _) => Some((track, AutomationTarget::TrackPan)),
        ArrangementMsg::SetSend {
            track_id, bus_id, ..
        } => Some((track_id, AutomationTarget::Send { bus_id })),
        _ => None,
    }
}

impl App {
    /// Suspends the lanes a mixer edit would otherwise lose to. The selected
    /// channels move together, so each of theirs is suspended too. A track
    /// under Capture records the movement instead, and gives the lane back
    /// when the movement ends.
    pub(super) fn take_over_automation(&mut self, message: &Message) {
        let Some((track, target)) = moved(message) else {
            return;
        };
        let selected = &self.state.arrangement.selected_channels;
        let channels = if selected.contains(&track) {
            selected.clone()
        } else {
            vec![track]
        };
        for track_id in channels {
            let drives = |content: Option<&crate::state::TrackTimelineContent>| {
                content.is_some_and(|content| {
                    content
                        .automation
                        .iter()
                        .any(|lane| lane.target == target && !lane.points.is_empty())
                })
            };
            // Whatever plays the track now or is about to counts too, shown
            // or not.
            let perform = &self.state.perform;
            let sections = [
                perform.playing_section,
                perform.queued_section,
                perform.sent_section,
            ]
            .into_iter()
            .flatten()
            .filter_map(|id| perform.sections.by_id(id))
            .map(|section| section.timeline.get(track_id));
            let launcher = &perform.clip_editor;
            // A launch the engine has yet to take up, then one it holds.
            let queued = launcher
                .queued
                .get(&track_id)
                .copied()
                .flatten()
                .and_then(|id| perform.clips.by_id(id));
            let clips = launcher
                .playing
                .get(&track_id)
                .into_iter()
                .chain(
                    launcher
                        .pending
                        .values()
                        .filter(|clip| clip.track_id == track_id),
                )
                .chain(queued)
                .map(|clip| clip.timeline.get(track_id));
            let automated = drives(self.state.arrange_content(track_id))
                || drives(self.state.active_timeline_editor().timeline.get(track_id))
                || sections.chain(clips).any(drives);
            if !automated
                || self.state.automation_ui.is_overridden(track_id, target)
                || self.state.perform.capture.is_controlled_track(track_id)
            {
                continue;
            }
            self.state
                .automation_ui
                .set_override(track_id, target, true);
            self.send_command(EngineCommand::SetAutomationOverride {
                track_id,
                target,
                overridden: true,
            });
        }
    }
}

#[cfg(test)]
#[path = "automation_takeover_tests.rs"]
mod tests;
