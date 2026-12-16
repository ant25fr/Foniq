//! Clip packets reuse their transferred storage while acknowledgements wait for UI capacity.

use super::clip_launcher::ClipEventContext;
use super::clip_tempo::SceneChange;
use super::presentation_queue::PresentationAdmission;
use super::*;
use crate::playback_source::{PreparedClipPlayback, QueuedClipPlayback};
use foniq_core::perform::{ClipLaunchMode, MusicalBoundary};

#[derive(Clone, Copy, PartialEq, Eq)]
enum BatchPhase {
    Staging,
    Waiting,
    Publishing { source: u64, physical: u64 },
}

// Unboxing a main-created source would free its allocation in the callback.
#[allow(clippy::vec_box)]
pub(super) struct PendingClipBatch {
    pub(super) clips: Vec<Box<PreparedClipPlayback>>,
    quantization: MusicalBoundary,
    /// The exact position asked for, ahead of the grid while it lies ahead.
    at: Option<u64>,
    boundary: u64,
    starting: bool,
    /// Frames the boundary keeps ahead of the moment it is chosen, so a
    /// Legato swap has room to dip the outgoing Clip first.
    swap_lead: u64,
    phase: BatchPhase,
}

impl PendingClipBatch {
    /// Moves the positions asked of the Perform clock when its tempo changes.
    pub(super) fn rescale(&mut self, moved: impl Fn(u64) -> u64) {
        self.boundary = moved(self.boundary);
        self.at = self.at.map(moved);
    }
}

impl AudioEngine {
    fn clip_batch_boundary(
        &self,
        now: u64,
        quantization: MusicalBoundary,
        at: Option<u64>,
        starting: bool,
        swap_lead: u64,
    ) -> u64 {
        if starting {
            return now;
        }
        if let Some(at) = at.filter(|at| *at >= now + swap_lead) {
            return at;
        }
        quantization
            .beats()
            .map_or(now, |beats| self.next_launch_boundary(now, beats))
            .max(now + swap_lead)
    }

    pub(super) fn clip_batch_blocks_commands(&self) -> bool {
        self.pending_clip_batch
            .as_ref()
            .is_some_and(|batch| batch.phase != BatchPhase::Waiting)
    }

    pub(super) fn clip_batch_waiting_boundary(&self) -> bool {
        self.pending_clip_batch
            .as_ref()
            .is_some_and(|batch| batch.phase == BatchPhase::Waiting)
    }

    fn clip_batch_event_room(&self, future: bool) -> usize {
        let scheduled = self.scheduled_presentation.capacity() - self.scheduled_presentation.len();
        let inline = self.presentation_state.terminals.occupied_slots();
        // Inline notifications flush before packet publication, so their
        // reserved ring credits cannot also admit the next retained owner.
        scheduled
            + if future {
                0
            } else {
                self.event_tx.slots().saturating_sub(inline)
            }
    }

    pub(super) fn clip_batch_holds_transition(&self, track: TrackId) -> bool {
        !self.presentation_state.is_faulted()
            && self.pending_clip_batch.as_ref().is_some_and(|batch| {
                matches!(batch.phase, BatchPhase::Publishing { .. })
                    && batch
                        .clips
                        .iter()
                        .any(|prepared| prepared.track_id == track)
            })
    }

    /// [`Self::queue_clips`] for a scene: its tempo and signature, if it sets
    /// them, come with its Clips. A scene drops a change still waiting.
    #[allow(clippy::vec_box)]
    pub(super) fn queue_scene(
        &mut self,
        clips: Vec<Box<PreparedClipPlayback>>,
        quantization: MusicalBoundary,
        tempo: Option<f64>,
        signature: Option<foniq_core::meter::TimeSignature>,
        allowance: &mut RetirementAllowance,
    ) {
        self.scene_change = None;
        self.queue_batch(clips, quantization, None, (tempo, signature), allowance);
    }

    #[allow(clippy::vec_box)]
    pub(super) fn queue_clips(
        &mut self,
        clips: Vec<Box<PreparedClipPlayback>>,
        quantization: MusicalBoundary,
        at: Option<u64>,
        allowance: &mut RetirementAllowance,
    ) {
        self.queue_batch(clips, quantization, at, (None, None), allowance);
    }

    #[allow(clippy::vec_box)]
    fn queue_batch(
        &mut self,
        clips: Vec<Box<PreparedClipPlayback>>,
        quantization: MusicalBoundary,
        at: Option<u64>,
        (bpm, signature): (Option<f64>, Option<foniq_core::meter::TimeSignature>),
        allowance: &mut RetirementAllowance,
    ) {
        if let Some(batch) = self.pending_clip_batch.take() {
            // Only a completed staging phase permits newer command ingress.
            // Existing unrelated requests retain their own original deadlines.
            debug_assert!(batch.phase == BatchPhase::Waiting);
            for track in &mut self.tracks {
                if let Some(queued) = &mut track.queued_clip {
                    queued.pending_batch = false;
                }
            }
            self.clip_event(EngineEvent::ClipBatchRetired(batch.clips), allowance);
        }
        let starting = !self.clip_performance || !self.transport.is_playing();
        self.begin_clip_performance(allowance);
        let now = self.performance_position;
        let swap_lead = if clips
            .iter()
            .any(|clip| clip.launch_mode == ClipLaunchMode::Legato)
        {
            self.launch_declick_frames()
        } else {
            0
        };
        let boundary = self.clip_batch_boundary(now, quantization, at, starting, swap_lead);
        self.pending_clip_batch = Some(PendingClipBatch {
            clips,
            quantization,
            at,
            boundary,
            starting,
            swap_lead,
            phase: BatchPhase::Staging,
        });
        // Other launches leave a waiting scene its changes.
        if bpm.is_some() || signature.is_some() {
            self.scene_change = Some(SceneChange {
                bpm,
                signature,
                at: boundary,
            });
        }
        // A scene starting at once changes them before its Clips start.
        self.apply_due_scene_change(now + 1);
        self.apply_clip_boundaries(self.performance_position);
    }

    pub(super) fn continue_clip_batch(&mut self, now: u64) {
        let current_event_is_future = self.rendered_callback_frames != 0;
        let Some(mut batch) = self.pending_clip_batch.take() else {
            return;
        };
        if self.presentation_state.is_faulted() {
            for track in &mut self.tracks {
                if track
                    .queued_clip
                    .as_ref()
                    .is_some_and(|queued| queued.pending_batch)
                {
                    debug_assert!(batch.clips.len() < batch.clips.capacity());
                    if let Some(queued) = track.queued_clip.take() {
                        batch.clips.push(queued.prepared);
                    }
                }
            }
            while !batch.clips.is_empty() {
                if self.clip_batch_event_room(current_event_is_future) == 0 {
                    self.pending_clip_batch = Some(batch);
                    return;
                }
                let Some(admission) = PresentationAdmission::<1>::new_clip_batch(
                    &mut self.event_tx,
                    &mut self.scheduled_presentation,
                    &mut self.presentation_state.terminals,
                    current_event_is_future,
                ) else {
                    self.pending_clip_batch = Some(batch);
                    return;
                };
                let Some(owner) = batch.clips.pop() else {
                    break;
                };
                let event = EngineEvent::ClipRequestRetired(owner);
                let physical = self.output_position + self.rendered_callback_frames as u64;
                admission.publish_clip(
                    [Some(event)],
                    ClipEventContext {
                        routing: &self.routing,
                        physical,
                        through_request: &mut self.clip_through_request,
                        drops: &mut self.clip_event_drops,
                        resync_track: &mut self.clip_resync_track,
                    },
                    physical,
                    self.output_position,
                );
            }
            if self.clip_batch_event_room(current_event_is_future) == 0 {
                self.pending_clip_batch = Some(batch);
                return;
            }
            let Some(admission) = PresentationAdmission::<1>::new_clip_batch(
                &mut self.event_tx,
                &mut self.scheduled_presentation,
                &mut self.presentation_state.terminals,
                current_event_is_future,
            ) else {
                self.pending_clip_batch = Some(batch);
                return;
            };
            let physical = self.output_position + self.rendered_callback_frames as u64;
            admission.publish_clip(
                [Some(EngineEvent::ClipBatchRetired(batch.clips))],
                ClipEventContext {
                    routing: &self.routing,
                    physical,
                    through_request: &mut self.clip_through_request,
                    drops: &mut self.clip_event_drops,
                    resync_track: &mut self.clip_resync_track,
                },
                physical,
                self.output_position,
            );
            return;
        }
        if batch.phase == BatchPhase::Staging {
            while !batch.clips.is_empty() {
                // One displaced owner and one queue acknowledgement are the
                // worst case. Ownership stays in the packet until both fit.
                if self.clip_batch_event_room(current_event_is_future) < 2 {
                    self.pending_clip_batch = Some(batch);
                    return;
                }
                let Some(admission) = PresentationAdmission::<2>::new_clip_batch(
                    &mut self.event_tx,
                    &mut self.scheduled_presentation,
                    &mut self.presentation_state.terminals,
                    current_event_is_future,
                ) else {
                    self.pending_clip_batch = Some(batch);
                    return;
                };
                let Some(prepared) = batch.clips.pop() else {
                    self.pending_clip_batch = Some(batch);
                    return;
                };
                let Some(track) = self
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == prepared.track_id)
                else {
                    let physical = self.output_position + self.rendered_callback_frames as u64;
                    admission.publish_clip(
                        [Some(EngineEvent::ClipRequestRetired(prepared)), None],
                        ClipEventContext {
                            routing: &self.routing,
                            physical,
                            through_request: &mut self.clip_through_request,
                            drops: &mut self.clip_event_drops,
                            resync_track: &mut self.clip_resync_track,
                        },
                        physical,
                        self.output_position,
                    );
                    continue;
                };
                let event = EngineEvent::ClipQueued {
                    track_id: prepared.track_id,
                    clip_id: prepared.clip_id,
                    request_id: prepared.request_id,
                };
                let own_boundary = track.own_launch_boundary(prepared.launch_mode, now);
                let old = track.queued_clip.replace(QueuedClipPlayback {
                    pending_batch: own_boundary.is_none(),
                    prepared,
                    effective_at: own_boundary.unwrap_or(batch.boundary),
                });
                let retired = old.map(|old| EngineEvent::ClipRequestRetired(old.prepared));
                let physical = self.output_position + self.rendered_callback_frames as u64;
                admission.publish_clip(
                    [retired, Some(event)],
                    ClipEventContext {
                        routing: &self.routing,
                        physical,
                        through_request: &mut self.clip_through_request,
                        drops: &mut self.clip_event_drops,
                        resync_track: &mut self.clip_resync_track,
                    },
                    physical,
                    self.output_position,
                );
            }
            if batch.boundary < now {
                batch.boundary = self.clip_batch_boundary(
                    now,
                    batch.quantization,
                    batch.at,
                    batch.starting,
                    batch.swap_lead,
                );
            }
            for track in &mut self.tracks {
                if let Some(queued) = track
                    .queued_clip
                    .as_mut()
                    .filter(|queued| queued.pending_batch)
                {
                    queued.effective_at = batch.boundary;
                }
            }
            batch.phase = BatchPhase::Waiting;
        }
        if batch.phase == BatchPhase::Waiting {
            if batch.boundary > now {
                self.pending_clip_batch = Some(batch);
                return;
            }
            // At most one surviving queued source exists per original packet
            // entry. Its emptied capacity can retain every replaced source,
            // allowing one atomic swap even for rows larger than the event ring.
            for track in &mut self.tracks {
                if !track
                    .queued_clip
                    .as_ref()
                    .is_some_and(|queued| queued.pending_batch)
                {
                    continue;
                }
                debug_assert!(batch.clips.len() < batch.clips.capacity());
                let Some(queued) = track.queued_clip.take() else {
                    continue;
                };
                let mut prepared = queued.prepared;
                track.start_launcher_clip(&mut prepared);
                batch.clips.push(prepared);
            }
            batch.clips.reverse();
            batch.phase = BatchPhase::Publishing {
                source: now,
                physical: self.output_position + self.rendered_callback_frames as u64,
            };
        }
        if let BatchPhase::Publishing { source, physical } = batch.phase {
            while let Some(prepared) = batch.clips.last() {
                let due = physical.saturating_add(self.live_path_latency(prepared.track_id) as u64);
                let current = self.output_position;
                if self.clip_batch_event_room(due > current) == 0 {
                    self.pending_clip_batch = Some(batch);
                    return;
                }
                let Some(admission) = PresentationAdmission::<1>::new_clip_batch(
                    &mut self.event_tx,
                    &mut self.scheduled_presentation,
                    &mut self.presentation_state.terminals,
                    due > current,
                ) else {
                    self.pending_clip_batch = Some(batch);
                    return;
                };
                let Some(prepared) = batch.clips.pop() else {
                    self.pending_clip_batch = Some(batch);
                    return;
                };
                let event = EngineEvent::ClipTransitioned {
                    track_id: prepared.track_id,
                    clip_id: prepared.clip_id,
                    request_id: prepared.request_id,
                    effective_at_samples: source,
                    start_position: prepared.start_position,
                    retired: Some(prepared),
                };
                let source_now = self.output_position + self.rendered_callback_frames as u64;
                admission.publish_clip(
                    [Some(event)],
                    ClipEventContext {
                        routing: &self.routing,
                        physical,
                        through_request: &mut self.clip_through_request,
                        drops: &mut self.clip_event_drops,
                        resync_track: &mut self.clip_resync_track,
                    },
                    source_now,
                    self.output_position,
                );
            }
            if self.clip_batch_event_room(current_event_is_future) == 0 {
                self.pending_clip_batch = Some(batch);
                return;
            }
            let Some(admission) = PresentationAdmission::<1>::new_clip_batch(
                &mut self.event_tx,
                &mut self.scheduled_presentation,
                &mut self.presentation_state.terminals,
                current_event_is_future,
            ) else {
                self.pending_clip_batch = Some(batch);
                return;
            };
            let physical = self.output_position + self.rendered_callback_frames as u64;
            admission.publish_clip(
                [Some(EngineEvent::ClipBatchRetired(batch.clips))],
                ClipEventContext {
                    routing: &self.routing,
                    physical,
                    through_request: &mut self.clip_through_request,
                    drops: &mut self.clip_event_drops,
                    resync_track: &mut self.clip_resync_track,
                },
                physical,
                self.output_position,
            );
        }
    }
}

#[cfg(test)]
#[path = "engine_clip_batch_tests.rs"]
mod tests;
