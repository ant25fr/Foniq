//! Heard/source timing, capture replay and bounded presentation ownership.

use super::presentation_queue::{PresentationAdmission, ScheduledPresentation};
use super::*;

pub(super) struct CaptureReplay {
    clip: usize,
}

impl AudioEngine {
    pub(super) fn capture_needs_closure(&self) -> bool {
        self.capture_lifecycle.is_active() || self.capture_stop_pending()
    }

    pub(super) fn capture_stop_pending(&self) -> bool {
        self.presentation_state.terminals.capture_stop().is_some()
            || self.scheduled_presentation.iter().any(|pending| {
                matches!(pending.event, EngineEvent::PerformanceCaptureStopped { .. })
            })
    }

    pub(super) fn cancel_capture_timing(&mut self) {
        self.capture_replay = None;
        self.capture_clip_positions.clear();
    }

    pub(super) fn replay_clip_capture(&mut self) {
        self.capture_replay = Some(CaptureReplay { clip: 0 });
        self.continue_capture_replay();
    }

    pub(super) fn continue_capture_replay(&mut self) {
        let Some(mut replay) = self.capture_replay.take() else {
            return;
        };
        while replay.clip < self.capture_clip_positions.len() {
            let Some(admission) = PresentationAdmission::<1>::new(
                &mut self.event_tx,
                &mut self.scheduled_presentation,
                &mut self.presentation_state.terminals,
            ) else {
                self.capture_replay = Some(replay);
                return;
            };
            let (track_id, position, effective_at_samples) =
                self.capture_clip_positions[replay.clip];
            replay.clip += 1;
            let event = EngineEvent::ClipCaptureSource {
                track_id,
                position,
                effective_at_samples,
            };
            let now = self.output_position + self.rendered_callback_frames as u64;
            admission.publish(
                [Some(ScheduledPresentation { due: now, event })],
                now,
                self.output_position,
            );
        }
        self.capture_clip_positions.clear();
    }

    pub(super) fn report_compensation_failure(
        &mut self,
        track_id: TrackId,
        effect_id: Option<foniq_core::id::EffectId>,
        reason: &'static str,
    ) {
        self.presentation_state
            .terminals
            .request_failure(track_id, effect_id, reason);
        self.flush_presentation();
    }

    pub(super) fn close_capture_for_device_failure(&mut self) {
        self.capture_lifecycle.end();
        self.cancel_capture_presentation();
        self.presentation_state
            .terminals
            .request_capture_stop(self.compensation_callback_heard_start);
        self.flush_presentation();
    }

    pub(super) fn close_capture_on_failure(&mut self) {
        self.capture_lifecycle.end();
        self.cancel_presentation();
        self.presentation_state
            .terminals
            .request_capture_stop(self.compensation_callback_heard_start);
        self.flush_presentation();
    }

    pub(super) fn stop_heard_capture(&mut self, allowance: &mut RetirementAllowance) {
        self.capture_lifecycle.end();
        let boundary = self.heard_capture_position();
        self.cancel_capture_presentation();
        self.present_event(
            EngineEvent::PerformanceCaptureStopped {
                effective_at_samples: boundary,
            },
            allowance,
        );
    }

    pub(super) fn capture_offsets(&self) -> Arc<[(TrackId, u32)]> {
        Arc::clone(&self.routing.capture_offsets)
    }

    pub(super) fn mix_latency(&self) -> u32 {
        self.routing.compensation.output_latency
    }

    pub(super) fn live_path_latency(&self, track: TrackId) -> u32 {
        live_path_latency_fields(&self.routing, track)
    }

    pub(super) fn presentation_context(
        &self,
        delay: u32,
    ) -> crate::compensation_clock::PresentationPosition {
        presentation_context_fields(
            &self.routing,
            &self.transport,
            self.performance_position,
            delay,
        )
    }

    pub(super) fn live_capture_context(
        &self,
        track: TrackId,
    ) -> crate::compensation_clock::PresentationPosition {
        self.presentation_context(
            self.mix_latency()
                .saturating_sub(self.live_path_latency(track)),
        )
    }

    pub(super) fn heard_capture_position(&self) -> u64 {
        let context = self.presentation_context(self.mix_latency());
        if self.clock_domain == ClockDomain::Perform {
            context.perform
        } else {
            context.arrange
        }
    }
}

pub(super) fn live_path_latency_fields(
    routing: &crate::routing::PreparedRouting,
    track: TrackId,
) -> u32 {
    routing
        .channels
        .iter()
        .find(|channel| channel.id == track)
        .map_or(routing.compensation.output_latency, |channel| {
            channel.direct_latency
        })
}

pub(super) fn presentation_context_fields(
    routing: &crate::routing::PreparedRouting,
    transport: &Transport,
    performance_position: u64,
    delay: u32,
) -> crate::compensation_clock::PresentationPosition {
    routing.presentation.before_block(delay).unwrap_or_else(|| {
        crate::compensation_clock::PresentationPosition {
            arrange: transport.position().saturating_sub(delay as u64),
            perform: performance_position.saturating_sub(delay as u64),
            generation: routing.compensation.generation,
        }
    })
}
