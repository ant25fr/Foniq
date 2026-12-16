//! What points at a rack's chains and devices follows them when one is
//! removed or moved: automation in every timeline, modulation links and MIDI
//! mappings.

use std::sync::Arc;

use foniq_core::automation::{AutomationLane, AutomationTarget};
use foniq_core::id::{EffectId, TrackId};
use foniq_core::midi::InstrumentKind;
use foniq_core::rack::{split_inner_param, split_range_param, RackState};
use foniq_engine::clip_insertion::PreparedAutomationLaneInsertion;

use crate::domains::devices::DevicesMsg;
use crate::domains::rack::{target_after_rack_edit, RackEdit};
use crate::state::ArrangementTimeline;

use super::*;

/// Where a target goes after its devices changed.
type Retarget<'a> = dyn Fn(AutomationTarget) -> Option<AutomationTarget> + 'a;

/// The instrument of a track: its built-in kind or its plugin.
type InstrumentIdentity = (Option<InstrumentKind>, Option<String>);

/// The devices a `ReplaceRack` or an instrument change is about to remove.
pub(super) enum DevicesBefore {
    Rack(TrackId, EffectId, RackState),
    Instrument(TrackId, InstrumentIdentity),
}

/// The lanes of `track_id` in `timeline` after the edit, when any moves.
fn retargeted(
    timeline: &ArrangementTimeline,
    track_id: TrackId,
    keep: &Retarget<'_>,
) -> Option<Vec<AutomationLane>> {
    let lanes = &timeline.get(track_id)?.automation;
    let next: Vec<_> = lanes
        .iter()
        .filter_map(|lane| {
            let target = keep(lane.target)?;
            Some(AutomationLane {
                target,
                ..lane.clone()
            })
        })
        .collect();
    (next != *lanes).then_some(next)
}

/// Whether the device `target` drives inside the rack `effect_id` is another
/// one in `now` than it was in `before`.
fn inner_device_left(
    target: AutomationTarget,
    effect_id: EffectId,
    before: &RackState,
    now: &RackState,
) -> bool {
    let AutomationTarget::EffectParam {
        effect_id: of,
        param_index,
    } = target
    else {
        return false;
    };
    let place = split_inner_param(param_index)
        .map(|(chain, device, _)| (chain, device))
        .or_else(|| split_range_param(param_index).map(|(chain, device, ..)| (chain, device)));
    let Some((chain, device)) = place else {
        return false;
    };
    let effect_type = |rack: &RackState| {
        let devices = &rack.chains.get(chain)?.devices;
        devices.get(device).map(|device| device.effect_type)
    };
    of == effect_id && effect_type(before) != effect_type(now)
}

impl App {
    fn instrument_identity(&self, track_id: TrackId) -> InstrumentIdentity {
        self.state
            .find_track(track_id)
            .map_or((None, None), |track| {
                let plugin = track.plugin_instrument_ref.as_ref();
                (
                    track.instrument_kind,
                    plugin.map(|plugin| plugin.uid.clone()),
                )
            })
    }

    fn rack_of(&self, track_id: TrackId, effect_id: EffectId) -> Option<&RackState> {
        let effects = &self.state.find_track(track_id)?.effects;
        effects
            .iter()
            .find(|effect| effect.id == effect_id)?
            .rack
            .as_ref()
    }

    /// What `msg` may take away, to be given to [`Self::release_left_devices`]
    /// once it ran.
    pub(super) fn devices_before(&self, msg: &DevicesMsg) -> Option<DevicesBefore> {
        match msg {
            DevicesMsg::ReplaceRack(track, effect, _) => self
                .rack_of(*track, *effect)
                .map(|rack| DevicesBefore::Rack(*track, *effect, rack.clone())),
            DevicesMsg::SetTrackInstrument(track, _) | DevicesMsg::RemoveTrackInstrument(track) => {
                Some(DevicesBefore::Instrument(
                    *track,
                    self.instrument_identity(*track),
                ))
            }
            _ => None,
        }
    }

    /// Frees what drove the parameters of a device that is no longer there.
    pub(super) fn release_left_devices(&mut self, before: DevicesBefore) {
        match before {
            DevicesBefore::Rack(track_id, effect_id, before) => {
                let Some(now) = self.rack_of(track_id, effect_id).cloned() else {
                    return;
                };
                self.retarget_targets(track_id, &move |target| {
                    (!inner_device_left(target, effect_id, &before, &now)).then_some(target)
                });
            }
            DevicesBefore::Instrument(track_id, before) => {
                if before != (None, None) && before != self.instrument_identity(track_id) {
                    self.release_instrument_lanes(track_id);
                }
            }
        }
    }

    /// Drops what drove a send into `gone`, a removed channel, everywhere.
    pub(super) fn release_sends_to(&mut self, gone: TrackId) {
        let tracks = &self.state.project_tracks;
        let channels: Vec<_> = tracks
            .tracks
            .iter()
            .chain(&tracks.buses)
            .map(|channel| channel.id)
            .collect();
        for channel in channels {
            self.retarget_targets(channel, &move |target| {
                (target != AutomationTarget::Send { bus_id: gone }).then_some(target)
            });
        }
    }

    pub(super) fn release_instrument_lanes(&mut self, track_id: TrackId) {
        self.retarget_targets(track_id, &|target| {
            let of_instrument = matches!(
                target,
                AutomationTarget::InstrumentParam { .. }
                    | AutomationTarget::PluginParam {
                        effect_id: None,
                        ..
                    }
            );
            (!of_instrument).then_some(target)
        });
    }

    pub(super) fn retarget_rack(&mut self, track_id: TrackId, effect_id: EffectId, edit: RackEdit) {
        self.retarget_targets(track_id, &|target| {
            target_after_rack_edit(target, effect_id, edit)
        });
    }

    /// Moves or drops everything of `track_id` that drives a device: lanes,
    /// manual overrides, MIDI mappings and modulator links. `keep` gives the
    /// new target, or `None` when its parameter is gone.
    pub(super) fn retarget_targets(&mut self, track_id: TrackId, keep: &Retarget<'_>) {
        self.retarget_arrange_lanes(track_id, keep);
        self.retarget_perform_lanes(track_id, keep);

        // Manual overrides keep their own copies of the targets.
        let overridden = std::mem::take(&mut self.state.automation_ui.overridden);
        self.state.automation_ui.overridden = overridden
            .into_iter()
            .filter_map(|(track, target)| {
                if track != track_id {
                    return Some((track, target));
                }
                keep(target).map(|target| (track, target))
            })
            .collect();

        let project = Arc::make_mut(&mut self.state.project_tracks);
        project.midi_mappings.retain_mut(|mapping| {
            if mapping.track_id != track_id {
                return true;
            }
            let target = keep(mapping.target);
            target.map(|target| mapping.target = target).is_some()
        });
        let Some(track) = project.find_mut(track_id) else {
            return;
        };
        let mut modulators = track.modulators.clone();
        for modulator in &mut modulators {
            modulator.links.retain_mut(|link| {
                let target = keep(link.target);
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

    fn retarget_arrange_lanes(&mut self, track_id: TrackId, keep: &Retarget<'_>) {
        let Some(next) = retargeted(&self.state.arrangement.timeline, track_id, keep) else {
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

    fn retarget_perform_lanes(&mut self, track_id: TrackId, keep: &Retarget<'_>) {
        let sections: Vec<_> = self
            .state
            .perform
            .sections
            .sections
            .iter()
            .filter_map(|section| {
                retargeted(&section.timeline, track_id, keep).map(|lanes| (section.id, lanes))
            })
            .collect();
        let clips: Vec<_> = self
            .state
            .perform
            .clips
            .clips
            .iter()
            .filter_map(|clip| {
                retargeted(&clip.timeline, track_id, keep).map(|lanes| (clip.id, lanes))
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
        self.state.perform.sync_selected_timeline_editor();
    }
}

#[cfg(test)]
#[path = "rack_chains_tests.rs"]
mod tests;
