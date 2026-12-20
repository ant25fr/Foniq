//! Bounded transfer of removed engine owners to the UI for destruction.

use std::cell::UnsafeCell;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use crate::{events::EngineEvent, mixer::EngineTrack, retirement_queue::RetirementAllowance};

pub(crate) const RETIREMENT_CAPACITY: usize = 32;
struct ChannelSlot {
    occupied: AtomicBool,
    owner: UnsafeCell<Option<Box<EngineTrack>>>,
}
// SAFETY: the audio producer writes only a free slot. Its unique event token publishes
// that owner to the UI, whose final Release makes the empty slot reusable.
unsafe impl Sync for ChannelSlot {}

pub(crate) struct ChannelRetirementPool {
    slots: Box<[ChannelSlot]>,
}
impl ChannelRetirementPool {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            slots: (0..RETIREMENT_CAPACITY)
                .map(|_| ChannelSlot {
                    occupied: AtomicBool::new(false),
                    owner: UnsafeCell::new(None),
                })
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        })
    }
    pub fn has_capacity(&self) -> bool {
        self.slots
            .iter()
            .any(|slot| !slot.occupied.load(Ordering::Acquire))
    }
    /// Parks `track` in a free slot. The command drain reserves capacity first;
    /// should none be free the track is dropped here (a late free on the audio
    /// thread, never a panic) and `None` is returned.
    fn retire(self: &Arc<Self>, track: Box<EngineTrack>) -> Option<RetiredChannel> {
        let index = self.slots.iter().position(|slot| {
            slot.occupied
                .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
                .is_ok()
        })?;
        // SAFETY: the slot was just claimed by the compare-exchange above, so no other thread
        // reads or writes its owner until `occupied` is released.
        unsafe {
            *self.slots[index].owner.get() = Some(track);
        }
        Some(RetiredChannel {
            pool: Arc::clone(self),
            index,
        })
    }
    fn take(&self, index: usize) -> Option<Box<EngineTrack>> {
        let slot = &self.slots[index];
        // SAFETY: the caller holds the unique `RetiredChannel` token for this slot, so
        // `occupied` is set and no one else touches the owner until it is cleared below.
        let owner = unsafe { (*slot.owner.get()).take() };
        slot.occupied.store(false, Ordering::Release);
        owner
    }
}

pub struct RetiredChannel {
    pool: Arc<ChannelRetirementPool>,
    index: usize,
}
impl std::fmt::Debug for RetiredChannel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RetiredChannel")
            .field("slot", &self.index)
            .finish()
    }
}
impl Drop for RetiredChannel {
    fn drop(&mut self) {
        drop(self.pool.take(self.index));
    }
}

impl crate::engine::AudioEngine {
    pub(super) fn flush_retirements(&mut self) {
        self.pending_retirements.flush(&mut self.event_tx);
    }
    pub(super) fn flush_removed_clip_owners(&mut self) -> bool {
        for index in 0..self.tracks().len() {
            loop {
                let allowance = self.pending_retirements.reserve(1);
                let track = &mut self.tracks_mut_for_retirement()[index];
                let sources = [
                    track.playback_source.as_mut(),
                    track.launcher_source.as_mut(),
                    track.empty_launcher_source.as_mut(),
                ];
                let Some(source) = sources.into_iter().find(|source| {
                    source.has_removed_audio_clips() || source.has_removed_note_clips()
                }) else {
                    break;
                };
                // Take ownership only after admission, including when the UI ring stays full.
                let Some(mut allowance) = allowance else {
                    return false;
                };
                let event = if let Some(clip) = source.pop_removed_audio_clip() {
                    EngineEvent::RetiredAudioClip(clip)
                } else if let Some(clip) = source.pop_removed_note_clip() {
                    EngineEvent::RetiredNoteClip(clip)
                } else {
                    break;
                };
                self.retire_event(event, &mut allowance);
            }
        }
        true
    }

    pub(super) fn clean_removed_bus_automation(&mut self) {
        let Some((bus, mut track_index)) = self.pending_bus_cleanup else {
            return;
        };
        while track_index < self.sender_count() {
            let Some(mut allowance) = self.pending_retirements.reserve(1) else {
                break;
            };
            let track = self.sender_mut(track_index);
            track.sends.retain(|(id, _)| *id != bus);
            track.pre_fader_sends.retain(|id| *id != bus);
            if let Some(index) = track.playback_source.automation.iter().position(|lane| {
                lane.target == foniq_core::automation::AutomationTarget::Send { bus_id: bus }
            }) {
                let lane = track.playback_source.automation.remove(index);
                self.retire_event(EngineEvent::RetiredAutomationLane(lane), &mut allowance);
            } else {
                track_index += 1;
            }
        }
        self.pending_bus_cleanup =
            (track_index < self.sender_count()).then_some((bus, track_index));
    }

    pub(super) fn retire_event(&mut self, event: EngineEvent, allowance: &mut RetirementAllowance) {
        // The closed owner-return path stays within its admitted budget, and the
        // engine's sole queue issued the allowance. Were either untrue, the owner
        // is dropped here (a late free on the audio thread) rather than panicking.
        let Some(permit) = allowance.next() else {
            return;
        };
        let _ = self
            .pending_retirements
            .publish(&mut self.event_tx, event, permit)
            .map_err(crate::retirement_queue::WrongQueue::into_parts);
    }
    pub(super) fn dispose_effect(
        &mut self,
        mut effect: Box<dyn foniq_dsp::effect::AudioEffect>,
        allowance: &mut RetirementAllowance,
    ) {
        effect.stop_processing();
        self.retire_event(
            EngineEvent::DisposeEffect(crate::events::DisposalCell::new(effect)),
            allowance,
        );
    }
    pub(super) fn dispose_instrument(
        &mut self,
        mut instrument: Box<dyn foniq_instruments::Instrument>,
        allowance: &mut RetirementAllowance,
    ) {
        instrument.stop_processing();
        self.retire_event(
            EngineEvent::DisposeInstrument(crate::events::DisposalCell::new(instrument)),
            allowance,
        );
    }
    pub(super) fn dispose_channel(
        &mut self,
        mut channel: Box<EngineTrack>,
        allowance: &mut RetirementAllowance,
    ) {
        for slot in &mut channel.effects {
            slot.effect.stop_processing();
        }
        if let Some(instrument) = channel.instrument.as_mut() {
            instrument.stop_processing();
        }
        if let Some(token) = self.channel_retirement.retire(channel) {
            self.retire_event(EngineEvent::RetiredChannel(token), allowance);
        }
    }
}

#[cfg(test)]
#[path = "retirement_tests.rs"]
pub(crate) mod tests;
