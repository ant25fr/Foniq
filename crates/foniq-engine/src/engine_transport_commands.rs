//! Typed audio-thread transport commands handlers.

use super::*;

impl AudioEngine {
    pub(super) fn command_stop(&mut self, allowance: &mut RetirementAllowance) {
        self.pending_jump = None;
        self.count_in = None;
        let capture_needs_closure = self.capture_needs_closure();
        self.cancel_presentation();
        self.stop_section_record();
        if capture_needs_closure {
            self.stop_heard_capture(allowance);
        }
        self.clear_clip_performance(allowance);
        self.transport.stop();
        self.arrangement_recording = false;
        self.clock_domain = ClockDomain::Arrange;
        self.performance_position = self.transport.position();
        self.cancel_section_queue();
        self.cancel_queued_track_mutes();
        self.active_section = None;
        self.transport.set_audio_length(self.arrangement_end());
        for track in &mut self.tracks {
            track.flush_notes();
            track.routed_notes.release();
        }
        self.stopped_note_repeat_anchor = self
            .has_active_note_repeats()
            .then_some(self.performance_position);
        if let Some(anchor) = self.stopped_note_repeat_anchor {
            self.reanchor_note_repeats(anchor, self.performance_position);
        }
        self.present_event(EngineEvent::PlaybackStopped, allowance);
    }

    pub(super) fn command_play(&mut self, allowance: &mut RetirementAllowance) {
        self.pending_jump = None;
        self.count_in = None;
        self.count_in_ended_at = None;
        let capture_needs_closure = self.capture_needs_closure();
        self.cancel_presentation();
        if capture_needs_closure {
            self.stop_heard_capture(allowance);
        }
        self.presentation_state.terminals.cancel_playback_stop();
        self.output_gate.clear_plan_morph();
        self.presentation_state.resume();
        if !self.transport.is_playing() {
            for track in self
                .tracks
                .iter_mut()
                .chain(self.buses.iter_mut())
                .chain(std::iter::once(&mut self.master))
            {
                for slot in &mut track.effects {
                    slot.effect.reset();
                }
            }
        }
        if !self.transport.is_playing() && self.loudness_restarts {
            self.loudness.reset();
        }
        self.routing.clear_history();
        let was_clip_performance = self.clip_performance;
        self.clear_clip_performance(allowance);
        self.clock_domain = ClockDomain::Arrange;
        if !self.arrangement_recording {
            self.transport.set_audio_length(self.arrangement_end());
        }
        self.transport.play();
        let audition_queued = self.audition.resync_on_transport_start(
            self.transport.position(),
            self.transport.bpm(),
            self.sample_rate,
            audition_fade_frames(self.sample_rate),
        );
        if let Some(queued) = audition_queued {
            let event = if queued {
                EngineEvent::AuditionQueued
            } else {
                EngineEvent::AuditionStarted
            };
            self.present_event(event, allowance);
        }
        self.performance_position = self.transport.position();
        self.stopped_note_repeat_anchor = None;
        let anchor = self.playing_note_repeat_anchor();
        self.reanchor_note_repeats(anchor, self.performance_position);
        if was_clip_performance {
            self.clip_event(EngineEvent::PlaybackStarted, allowance);
        } else {
            self.present_event(EngineEvent::PlaybackStarted, allowance);
        }
    }

    pub(super) fn command_queue_jump(
        &mut self,
        at: u64,
        to: u64,
        allowance: &mut RetirementAllowance,
    ) {
        // During a Capture too: the jump waits for its bar, then closes the
        // Capture there, as an immediate jump closes it.
        let arrange = self.transport.is_playing()
            && self.clock_domain == ClockDomain::Arrange
            && !self.clip_performance
            && self.active_section.is_none();
        // A loop that wraps first would keep the playhead from ever reaching
        // `at`: its end is a boundary too.
        let position = self.transport.position();
        let at = self
            .transport
            .active_loop_region()
            .filter(|&(_, end)| position < end)
            .map_or(at, |(_, end)| at.min(end));
        if arrange && at > position {
            self.pending_jump = Some((at, to));
        } else {
            self.command_seek(to, allowance);
        }
    }

    pub(super) fn command_seek(&mut self, pos: u64, allowance: &mut RetirementAllowance) {
        self.pending_jump = None;
        if self.count_in.take().is_some() {
            // A jump leaves the count behind: what waited for it may begin.
            self.count_in_ended_at = Some(0);
        }
        if self.clock_domain == ClockDomain::Arrange && self.capture_needs_closure() {
            self.stop_heard_capture(allowance);
        }
        self.transport.seek(pos);
        for track in &mut self.tracks {
            track.flush_notes();
        }
        if self.clock_domain == ClockDomain::Arrange {
            self.performance_position = pos;
            self.reschedule_note_repeats();
        }
    }
}
