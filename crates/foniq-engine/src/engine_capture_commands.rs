//! Typed audio-thread capture commands helpers.

use super::*;
use crate::events::PerformanceCaptureStartedEvent;
use foniq_core::note_output::BlockNote;

impl AudioEngine {
    pub(super) fn command_start_performance_capture(
        &mut self,
        allowance: &mut RetirementAllowance,
    ) {
        if let Some(reason) = self.observe_capture_admission().refusal_reason() {
            self.close_capture_for_device_failure();
            self.report_compensation_failure(TrackId::MASTER, None, reason);
            return;
        }
        if self.clip_performance {
            self.apply_clip_boundaries(self.performance_position);
        }
        self.capture_lifecycle.begin();
        self.present_event(
            EngineEvent::PerformanceCaptureStarted(PerformanceCaptureStartedEvent {
                offsets: self.capture_offsets(),
                effective_at_samples: self.heard_capture_position(),
            }),
            allowance,
        );
        self.capture_clip_positions.clear();
        for index in 0..self.tracks.len() {
            {
                let id = self.tracks[index].id;
                let delay = self.live_path_latency(id);
                let current = self.tracks[index]
                    .active_clip
                    .map_or(0, |active| active.position);
                let position = self
                    .routing
                    .channel_clocks
                    .iter()
                    .find(|clock| clock.track == id)
                    .and_then(|clock| clock.before_block(delay))
                    .unwrap_or(current.saturating_sub(delay as u64));
                if self.capture_clip_positions.len() < self.capture_clip_positions.capacity() {
                    self.capture_clip_positions
                        .push((id, position, self.heard_capture_position()));
                }
            }
        }
        self.replay_clip_capture();
    }

    pub(super) fn command_stop_performance_capture(&mut self, allowance: &mut RetirementAllowance) {
        self.capture_lifecycle.end();
        self.present_event(
            EngineEvent::PerformanceCaptureStopped {
                effective_at_samples: self.heard_capture_position(),
            },
            allowance,
        );
    }

    pub(super) fn command_external_note_on(
        &mut self,
        track_id: foniq_core::id::TrackId,
        pitch: u8,
        velocity: u8,
        allowance: &mut RetirementAllowance,
    ) {
        if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
            if let Some(instrument) = track.instrument.as_mut() {
                instrument.note_on(pitch, velocity);
            }
            track.hold_live_key(pitch);
            track.push_hardware_note(BlockNote::on(0, pitch, velocity));
        }
        self.present_live_input(track_id, BlockNote::on(0, pitch, velocity), allowance);
    }

    /// A live key placed `frame` frames into the block: it sounds there, not
    /// at the start. One with no frame, or that the track cannot hold, is
    /// played at once as [`Self::command_external_note_on`] does.
    pub(super) fn command_external_note_on_at(
        &mut self,
        track_id: foniq_core::id::TrackId,
        pitch: u8,
        velocity: u8,
        frame: u32,
        allowance: &mut RetirementAllowance,
    ) {
        let note = BlockNote::on(frame, pitch, velocity);
        let queued = frame > 0
            && self
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .is_some_and(|track| {
                    let held = track.queue_live_note(note);
                    if held {
                        track.hold_live_key(pitch);
                        track.push_hardware_note(note);
                    }
                    held
                });
        if queued {
            self.present_live_input(track_id, note, allowance);
        } else {
            self.command_external_note_on(track_id, pitch, velocity, allowance);
        }
    }

    pub(super) fn command_external_note_off_at(
        &mut self,
        track_id: foniq_core::id::TrackId,
        pitch: u8,
        frame: u32,
        allowance: &mut RetirementAllowance,
    ) {
        let note = BlockNote::off(frame, pitch);
        let queued = frame > 0
            && self
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .is_some_and(|track| {
                    let held = track.queue_live_note(note);
                    if held {
                        track.release_live_key(pitch);
                        track.push_hardware_note(note);
                    }
                    held
                });
        if queued {
            self.present_live_input(track_id, note, allowance);
        } else {
            self.command_external_note_off(track_id, pitch, allowance);
        }
    }

    pub(super) fn command_external_note_off(
        &mut self,
        track_id: foniq_core::id::TrackId,
        pitch: u8,
        allowance: &mut RetirementAllowance,
    ) {
        if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
            if let Some(instrument) = track.instrument.as_mut() {
                instrument.note_off(pitch);
            }
            track.release_live_key(pitch);
            track.push_hardware_note(BlockNote::off(0, pitch));
        }
        self.present_live_input(track_id, BlockNote::off(0, pitch), allowance);
    }

    /// A note played `note.frame` frames into the block reaches recording at
    /// that place and is heard that much later than the block start, after
    /// the track's live path. The frames count as positions, which they are
    /// but under an automated tempo.
    fn present_live_input(
        &mut self,
        track_id: foniq_core::id::TrackId,
        note: BlockNote,
        allowance: &mut RetirementAllowance,
    ) {
        let context = self.live_capture_context(track_id);
        let frame = u64::from(note.frame);
        let at = self.source_recording_position();
        let (source, heard) = EngineEvent::input_pair(
            track_id,
            note,
            crate::events::SourceRecordingPosition {
                effective_at_samples: at.effective_at_samples.saturating_add(frame),
                canonical_at_samples: at.canonical_at_samples.saturating_add(frame),
            },
            crate::events::HeardNotePosition {
                effective_at_samples: context.perform.saturating_add(frame),
            },
        );
        self.present_event(source, allowance);
        self.present_event_after(
            heard,
            self.live_path_latency(track_id).saturating_add(note.frame),
            allowance,
        );
    }
}
