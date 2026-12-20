//! Audio-thread handlers for manual automation ownership and live gestures.

use crate::events::{
    AutomationGestureChangedEvent, AutomationOverrideChangedEvent, TrackMuteChangedEvent,
};
use foniq_core::automation::AutomationTarget;
use foniq_core::id::{EffectId, TrackId};
use foniq_core::perform::SwingOffset;

use crate::events::{AutomationGesturePhase, EngineEvent};
use crate::mixer::PlaybackTimeline;

use super::{AudioEngine, RetirementAllowance};

impl AudioEngine {
    pub(super) fn remove_automation_lane(
        &mut self,
        track_id: TrackId,
        lane_id: foniq_core::id::LaneId,
        allowance: &mut RetirementAllowance,
    ) {
        let retired = self.channel_mut(track_id).and_then(|track| {
            track
                .playback_source
                .automation
                .iter()
                .position(|lane| lane.id == lane_id)
                .map(|index| track.playback_source.automation.remove(index))
        });
        if let Some(lane) = retired {
            self.retire_event(EngineEvent::RetiredAutomationLane(lane), allowance);
        }
    }

    pub(super) fn set_track_gain(&mut self, id: TrackId, gain: f32) {
        if let Some(track) = self.channel_mut(id) {
            track.gain = crate::mixer::safe_gain(gain);
        }
    }

    pub(super) fn set_track_pan(&mut self, id: TrackId, pan: f32) {
        if let Some(track) = self.channel_mut(id) {
            track.pan = pan.clamp(0.0, 1.0);
        }
    }

    pub(super) fn set_track_swing_offset(&mut self, id: TrackId, offset: Option<SwingOffset>) {
        if let Some(track) = self.tracks.iter_mut().find(|track| track.id == id) {
            track.swing_offset = offset;
        }
    }

    pub(super) fn set_effect_param(
        &mut self,
        track_id: TrackId,
        effect_id: EffectId,
        param_index: usize,
        value: f32,
    ) {
        if let Some(track) = self.channel_mut(track_id) {
            if let Some(slot) = track.effects.iter_mut().find(|slot| slot.id == effect_id) {
                slot.effect.set_param(param_index, value);
            }
        }
    }

    pub(super) fn set_track_mute(
        &mut self,
        id: TrackId,
        muted: bool,
        allowance: &mut RetirementAllowance,
    ) {
        let effective_at_samples = self.effective_position();
        self.apply_track_mute_at_reserved(id, muted, effective_at_samples, allowance);
    }

    fn apply_track_mute_at_reserved(
        &mut self,
        id: TrackId,
        muted: bool,
        effective_at_samples: u64,
        allowance: &mut RetirementAllowance,
    ) {
        let playing = self.transport.is_playing();
        let (changed, override_changed) = if let Some(track) = self.channel_mut(id) {
            (true, apply_manual_mute_state(track, muted, playing))
        } else {
            (false, false)
        };
        if changed {
            let target = AutomationTarget::TrackMute;
            let now = self.effective_position();
            let at_target = self.target_automation_position(id, target);
            let mapped = if effective_at_samples >= now {
                at_target.saturating_add(effective_at_samples - now)
            } else {
                at_target.saturating_sub(now - effective_at_samples)
            };
            self.present_event_after(
                EngineEvent::TrackMuteChanged(TrackMuteChangedEvent {
                    track_id: id,
                    muted,
                    effective_at_samples: mapped,
                }),
                self.automation_presentation_delay(id, target),
                allowance,
            );
        }
        if override_changed {
            self.present_event(
                EngineEvent::AutomationOverrideChanged(AutomationOverrideChangedEvent {
                    track_id: id,
                    target: AutomationTarget::TrackMute,
                    overridden: true,
                }),
                allowance,
            );
        }
    }

    pub(super) fn set_automation_override(
        &mut self,
        track_id: TrackId,
        target: AutomationTarget,
        overridden: bool,
        allowance: &mut RetirementAllowance,
    ) {
        let changed = self
            .channel_mut(track_id)
            .is_some_and(|track| track.set_automation_override(target, overridden));
        if changed {
            self.present_event(
                EngineEvent::AutomationOverrideChanged(AutomationOverrideChangedEvent {
                    track_id,
                    target,
                    overridden,
                }),
                allowance,
            );
        }
    }

    pub(super) fn update_automation_gesture(
        &mut self,
        track_id: TrackId,
        target: AutomationTarget,
        normalized_value: f32,
        begin: bool,
        allowance: &mut RetirementAllowance,
    ) {
        self.set_automation_override(track_id, target, true, allowance);
        self.present_event_after(
            EngineEvent::AutomationGestureChanged(AutomationGestureChangedEvent {
                track_id,
                target,
                normalized_value: normalized_value.clamp(0.0, 1.0),
                phase: if begin {
                    AutomationGesturePhase::Begin
                } else {
                    AutomationGesturePhase::Update
                },
                effective_at_samples: self.target_automation_position(track_id, target),
            }),
            self.automation_presentation_delay(track_id, target),
            allowance,
        );
    }

    pub(super) fn end_automation_gesture(
        &mut self,
        track_id: TrackId,
        target: AutomationTarget,
        allowance: &mut RetirementAllowance,
    ) {
        let beat = self.samples_to_automation_beat(self.effective_position());
        let normalized_value = self
            .tracks
            .iter()
            .find(|track| track.id == track_id)
            .map(|track| {
                track.normalized_target_value(
                    target,
                    if self.clip_performance {
                        self.samples_to_automation_beat(
                            track.active_clip.map_or(0, |clip| clip.position),
                        )
                    } else {
                        beat
                    },
                    if self.clip_performance {
                        PlaybackTimeline::Clips
                    } else {
                        PlaybackTimeline::Arrange
                    },
                )
            })
            .or_else(|| {
                if self.master.id == track_id {
                    Some(self.master.normalized_target_value(
                        target,
                        beat,
                        PlaybackTimeline::Arrange,
                    ))
                } else {
                    self.buses
                        .iter()
                        .find(|track| track.id == track_id)
                        .map(|track| {
                            track.normalized_target_value(target, beat, PlaybackTimeline::Arrange)
                        })
                }
            });
        self.set_automation_override(track_id, target, false, allowance);
        if let Some(normalized_value) = normalized_value {
            self.present_event_after(
                EngineEvent::AutomationGestureChanged(AutomationGestureChangedEvent {
                    track_id,
                    target,
                    normalized_value,
                    phase: AutomationGesturePhase::End,
                    effective_at_samples: self.target_automation_position(track_id, target),
                }),
                self.automation_presentation_delay(track_id, target),
                allowance,
            );
        }
    }

    fn samples_to_automation_beat(&self, samples: u64) -> f64 {
        let bpm = self.transport.bpm();
        if bpm > 0.0 {
            samples as f64 * bpm / (self.sample_rate as f64 * 60.0)
        } else {
            0.0
        }
    }
}

fn apply_manual_mute_state(
    track: &mut crate::mixer::EngineTrack,
    muted: bool,
    playing: bool,
) -> bool {
    let target = AutomationTarget::TrackMute;
    let override_changed =
        track.has_automation_target(target) && track.set_automation_override(target, true);
    track.set_manual_mute(muted, !playing);
    override_changed
}
