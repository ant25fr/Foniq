//! What points at a rack's chains follows them when one is removed:
//! automation in every timeline, modulation links and MIDI mappings.

use std::sync::Arc;

use vibez_core::automation::AutomationLane;
use vibez_core::id::{EffectId, TrackId};
use vibez_engine::clip_insertion::PreparedAutomationLaneInsertion;

use crate::domains::rack::target_after_chain_removal;
use crate::state::ArrangementTimeline;

use super::*;

/// The lanes of `track_id` in `timeline` after the removal, when any moves.
fn retargeted(
    timeline: &ArrangementTimeline,
    track_id: TrackId,
    effect_id: EffectId,
    removed: usize,
) -> Option<Vec<AutomationLane>> {
    let lanes = &timeline.get(track_id)?.automation;
    let next: Vec<_> = lanes
        .iter()
        .filter_map(|lane| {
            let target = target_after_chain_removal(lane.target, effect_id, removed)?;
            Some(AutomationLane {
                target,
                ..lane.clone()
            })
        })
        .collect();
    (next != *lanes).then_some(next)
}

impl App {
    pub(super) fn retarget_rack_chains(
        &mut self,
        track_id: TrackId,
        effect_id: EffectId,
        removed: usize,
    ) {
        self.retarget_arrange_lanes(track_id, effect_id, removed);
        self.retarget_perform_lanes(track_id, effect_id, removed);

        // Manual overrides keep their own copies of the targets.
        let overridden = std::mem::take(&mut self.state.automation_ui.overridden);
        self.state.automation_ui.overridden = overridden
            .into_iter()
            .filter_map(|(track, target)| {
                if track != track_id {
                    return Some((track, target));
                }
                target_after_chain_removal(target, effect_id, removed).map(|target| (track, target))
            })
            .collect();

        let project = Arc::make_mut(&mut self.state.project_tracks);
        project.midi_mappings.retain_mut(|mapping| {
            if mapping.track_id != track_id {
                return true;
            }
            let target = target_after_chain_removal(mapping.target, effect_id, removed);
            target.map(|target| mapping.target = target).is_some()
        });
        let Some(track) = project.find_mut(track_id) else {
            return;
        };
        let mut modulators = track.modulators.clone();
        for modulator in &mut modulators {
            modulator.links.retain_mut(|link| {
                let target = target_after_chain_removal(link.target, effect_id, removed);
                target.map(|target| link.target = target).is_some()
            });
        }
        crate::domains::modulation::sync_modulators(
            &mut crate::domains::EngineTx(&mut self.cmd_tx),
            track_id,
            &track.modulators,
            &modulators,
        );
        track.modulators = modulators;
    }

    fn retarget_arrange_lanes(&mut self, track_id: TrackId, effect_id: EffectId, removed: usize) {
        let Some(next) = retargeted(
            &self.state.arrangement.timeline,
            track_id,
            effect_id,
            removed,
        ) else {
            return;
        };
        let current = std::mem::replace(
            &mut self.state.arrange_content_mut(track_id).automation,
            next.clone(),
        );
        for lane in &current {
            if !next.iter().any(|kept| kept.id == lane.id) {
                self.send_command(EngineCommand::RemoveAutomationLane {
                    track_id,
                    lane_id: lane.id,
                });
            }
        }
        for lane in next {
            if !current.contains(&lane) {
                self.send_command(EngineCommand::SetAutomationLane {
                    track_id,
                    insertion: PreparedAutomationLaneInsertion::new(lane),
                });
            }
        }
        // The selected point may have been on a lane that is gone.
        self.state.automation_ui.selected = None;
    }

    fn retarget_perform_lanes(&mut self, track_id: TrackId, effect_id: EffectId, removed: usize) {
        let sections: Vec<_> = self
            .state
            .perform
            .sections
            .sections
            .iter()
            .filter_map(|section| {
                retargeted(&section.timeline, track_id, effect_id, removed)
                    .map(|lanes| (section.id, lanes))
            })
            .collect();
        let clips: Vec<_> = self
            .state
            .perform
            .clips
            .clips
            .iter()
            .filter_map(|clip| {
                retargeted(&clip.timeline, track_id, effect_id, removed)
                    .map(|lanes| (clip.id, lanes))
            })
            .collect();
        if sections.is_empty() && clips.is_empty() {
            return;
        }
        for (id, lanes) in &sections {
            if let Some(section) = Arc::make_mut(&mut self.state.perform.sections).by_id_mut(*id) {
                Arc::make_mut(&mut section.timeline)
                    .ensure(track_id)
                    .automation = lanes.clone();
            }
        }
        for (id, lanes) in clips {
            if let Some(clip) = Arc::make_mut(&mut self.state.perform.clips).by_id_mut(id) {
                Arc::make_mut(&mut clip.timeline)
                    .ensure(track_id)
                    .automation = lanes;
            }
        }
        // The open editor holds its own copy of the timeline.
        self.state
            .perform
            .sync_selected_timeline_editor(self.state.arrangement.selected_track);
        for (id, _) in sections {
            self.refresh_playing_section_after_edit(id);
        }
    }
}

#[cfg(test)]
#[path = "rack_chains_tests.rs"]
mod tests;
