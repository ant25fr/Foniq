//! Clip recording boundaries belong to the Perform clock; source ownership stays off the callback.

use super::clip_launcher::ClipEventContext;
use super::presentation_queue::PresentationAdmission;
use super::*;
use crate::playback_source::{PreparedClipPlayback, QueuedClipPlayback};
use foniq_core::id::ClipId;
use foniq_core::perform::ClipLaunchMode;

pub(super) struct ClipRecordRuntime {
    free_length: bool,
    clip_id: ClipId,
    track_id: TrackId,
    start: u64,
    count_in_start: u64,
    stop: Option<u64>,
    started: bool,
    prepared: Option<Box<PreparedClipPlayback>>,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct CountInClickTiming {
    pub(super) start: u64,
    pub(super) beat_samples: u64,
    pub(super) boundary: u64,
    /// Beats in a bar: the first beat of each bar before the boundary is
    /// accented.
    pub(super) beats_per_bar: u64,
}

impl AudioEngine {
    pub(super) fn mix_record_count_in_click(
        &self,
        output: &mut [f32],
        frames: usize,
        channels: usize,
        block_start: u64,
        timing: CountInClickTiming,
    ) {
        if channels == 0 || timing.beat_samples == 0 || self.sample_rate == 0 {
            return;
        }
        let click_samples = ((self.sample_rate as f32 * 0.03).round() as u64)
            .max(1)
            .min(timing.beat_samples);
        for frame in 0..frames {
            let sample_position = block_start.saturating_add(frame as u64);
            if sample_position < timing.start || sample_position >= timing.boundary {
                continue;
            }
            let elapsed = sample_position - timing.start;
            let click_position = elapsed % timing.beat_samples;
            if click_position >= click_samples {
                continue;
            }
            // Bars are counted back from the boundary, which is a bar line.
            let beat = elapsed / timing.beat_samples;
            let beats = (timing.boundary - timing.start).div_ceil(timing.beat_samples);
            let accent = beats
                .saturating_sub(beat)
                .is_multiple_of(timing.beats_per_bar.max(1));
            let frequency = if accent { 1_760.0 } else { 1_320.0 };
            let amplitude = if accent { 0.32 } else { 0.22 };
            let time = click_position as f32 / self.sample_rate as f32;
            let envelope = 1.0 - click_position as f32 / click_samples as f32;
            let click =
                (std::f32::consts::TAU * frequency * time).cos() * envelope.powi(4) * amplitude;
            for channel in 0..channels {
                output[frame * channels + channel] += click;
            }
        }
    }

    pub(super) fn arm_clip_record(
        &mut self,
        prepared: Box<PreparedClipPlayback>,
        count_in_bars: u8,
        free_length: bool,
        allowance: &mut RetirementAllowance,
    ) {
        let clip_id = match prepared.clip_id {
            Some(clip_id) if self.clip_record.is_none() => clip_id,
            _ => {
                self.clip_event(EngineEvent::ClipRequestRetired(prepared), allowance);
                return;
            }
        };
        let running = self.clip_performance && self.transport.is_playing();
        if !self
            .tracks
            .iter()
            .any(|track| track.id == prepared.track_id)
        {
            self.clip_event(
                EngineEvent::ClipRecordStopped {
                    clip_id,
                    at: self.performance_position,
                    started: false,
                },
                allowance,
            );
            self.clip_event(EngineEvent::ClipRequestRetired(prepared), allowance);
            return;
        }
        self.begin_clip_performance(allowance);
        let now = self.performance_position;
        // Bars are those of the signature Clips play in.
        let start = if running {
            self.next_perform_bar(now)
        } else {
            now.saturating_add(self.perform_bar_samples() * u64::from(count_in_bars))
        };
        let track_id = prepared.track_id;
        let output_start = self
            .output_position
            .saturating_add(start.saturating_sub(now));
        self.clip_record = Some(ClipRecordRuntime {
            free_length,
            clip_id,
            track_id,
            start,
            count_in_start: now,
            stop: None,
            started: false,
            prepared: Some(prepared),
        });
        self.clip_event(
            EngineEvent::ClipRecordArmed {
                clip_id,
                track_id,
                start,
                output_start,
            },
            allowance,
        );
        self.apply_clip_record_boundary(now);
    }

    pub(super) fn clip_count_in_timing(&self) -> Option<CountInClickTiming> {
        self.clip_record
            .as_ref()
            .filter(|record| !record.started)
            .map(|record| CountInClickTiming {
                start: record.count_in_start,
                boundary: record.start,
                beat_samples: self.beats_to_samples(self.perform_meter.signature.beat_length()),
                beats_per_bar: u64::from(self.perform_meter.signature.numerator()),
            })
    }

    pub(super) fn next_clip_record_boundary(&self) -> Option<u64> {
        self.clip_record.as_ref().and_then(|record| {
            if record.started {
                record.stop
            } else {
                Some(record.start)
            }
        })
    }

    pub(super) fn stop_clip_record(
        &mut self,
        immediate: bool,
        allowance: &mut RetirementAllowance,
    ) {
        let now = self.performance_position;
        let stop = if immediate {
            now
        } else {
            self.next_perform_bar(now)
        };
        let Some(record) = self.clip_record.as_mut() else {
            return;
        };
        record.stop = Some(record.stop.map_or(stop, |pending| pending.min(stop)));
        if immediate || !record.started {
            self.finish_clip_record(now, allowance);
        }
    }

    fn finish_clip_record(&mut self, now: u64, allowance: &mut RetirementAllowance) {
        let Some(record) = self.clip_record.take() else {
            return;
        };
        let (retired, stopped) = finish_record_events(record, &mut self.tracks, now);
        for event in [retired, Some(stopped)].into_iter().flatten() {
            self.clip_event(event, allowance);
        }
    }

    fn finish_clip_record_due(&mut self, now: u64) {
        let Some(admission) = PresentationAdmission::<2>::new(
            &mut self.event_tx,
            &mut self.scheduled_presentation,
            &mut self.presentation_state.terminals,
        ) else {
            return;
        };
        let Some(record) = self.clip_record.take() else {
            return;
        };
        let (retired, stopped) = finish_record_events(record, &mut self.tracks, now);
        let prefix = [retired, Some(stopped)];
        let physical = self.output_position + self.rendered_callback_frames as u64;
        admission.publish_clip(
            prefix,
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

    pub(super) fn apply_clip_record_boundary(&mut self, now: u64) {
        let due = self.clip_record.as_ref().is_some_and(|record| {
            if record.started {
                record.stop.is_some_and(|stop| stop <= now)
            } else {
                now >= record.start
            }
        });
        if due && !self.presentation_room(4) {
            return;
        }
        let Some(record) = self.clip_record.as_ref() else {
            return;
        };
        if record.started {
            if record.stop.is_some_and(|stop| stop <= now) {
                self.finish_clip_record_due(now);
            }
            return;
        }
        if now < record.start {
            return;
        }
        let Some(admission) = PresentationAdmission::<2>::new(
            &mut self.event_tx,
            &mut self.scheduled_presentation,
            &mut self.presentation_state.terminals,
        ) else {
            return;
        };
        let Some(record) = self.clip_record.as_mut() else {
            return;
        };
        let clip_id = record.clip_id;
        let track_id = record.track_id;
        let Some(prepared) = record.prepared.take() else {
            return;
        };
        let (retired, terminal, started) =
            if let Some(track) = self.tracks.iter_mut().find(|track| track.id == track_id) {
                let retired = track.queued_clip.replace(QueuedClipPlayback {
                    pending_batch: false,
                    prepared,
                    effective_at: now,
                });
                record.started = true;
                (
                    retired.map(|retired| EngineEvent::ClipRequestRetired(retired.prepared)),
                    EngineEvent::ClipRecordStarted { clip_id, at: now },
                    true,
                )
            } else {
                let Some(record) = self.clip_record.take() else {
                    return;
                };
                let (_, stopped) = finish_record_events(record, &mut self.tracks, now);
                (
                    Some(EngineEvent::ClipRequestRetired(prepared)),
                    stopped,
                    false,
                )
            };
        let physical = self.output_position + self.rendered_callback_frames as u64;
        // The source fact precedes the nested track-sized packet, which may
        // consume all remaining presentation room at this same boundary.
        admission.publish_clip(
            [retired, Some(terminal)],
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
        if started {
            self.apply_clip_boundaries(now);
        }
    }

    pub(super) fn refresh_clip(
        &mut self,
        mut prepared: Box<PreparedClipPlayback>,
        allowance: &mut RetirementAllowance,
    ) {
        let recording_free = self
            .clip_record
            .as_ref()
            .is_some_and(|record| record.free_length && Some(record.clip_id) == prepared.clip_id);
        let mut refreshed = None;
        if let Some(track) = self
            .tracks
            .iter_mut()
            .find(|track| track.id == prepared.track_id)
        {
            if let Some(active) = track
                .active_clip
                .as_mut()
                .filter(|active| Some(active.clip_id) == prepared.clip_id)
            {
                std::mem::swap(&mut track.launcher_source, &mut prepared.source);
                if prepared.request_id != 0 {
                    active.request_id = prepared.request_id;
                }
                if !recording_free {
                    active.length = prepared.length_samples.max(1);
                    active.looping = prepared.looping;
                    active.position = if active.looping {
                        active.position % active.length
                    } else {
                        active.position.min(active.length)
                    };
                }
                refreshed = Some((track.id, active.position));
                // A launch waiting for this Clip's end follows where the
                // edit put it.
                let end = self.performance_position + (active.length - active.position);
                if let Some(queued) = track.queued_clip.as_mut().filter(|queued| {
                    !queued.pending_batch && queued.prepared.launch_mode == ClipLaunchMode::AtEnd
                }) {
                    queued.effective_at = end;
                }
            }
        }
        if let Some((track_id, position)) = refreshed {
            self.clip_event(
                if prepared.request_id == 0 {
                    EngineEvent::ClipCaptureSource {
                        track_id,
                        position,
                        effective_at_samples: self.performance_position,
                    }
                } else {
                    EngineEvent::ClipSourceRefreshed {
                        track_id,
                        request_id: prepared.request_id,
                        position,
                        effective_at_samples: self.performance_position,
                    }
                },
                allowance,
            );
        }
        self.clip_event(EngineEvent::ClipRequestRetired(prepared), allowance);
    }
}

fn finish_record_events(
    mut record: ClipRecordRuntime,
    tracks: &mut crate::mixer::ChannelList,
    now: u64,
) -> (Option<EngineEvent>, EngineEvent) {
    let retired = record.prepared.take().map(EngineEvent::ClipRequestRetired);
    if record.started && record.free_length {
        if let Some(track) = tracks.iter_mut().find(|track| track.id == record.track_id) {
            if let Some(active) = track
                .active_clip
                .as_mut()
                .filter(|active| active.clip_id == record.clip_id)
            {
                active.length = now.saturating_sub(record.start).max(1);
                active.position = 0;
                active.looping = true;
                // A launch waiting for the take's end was given none: the
                // end is now the end of its first loop.
                let end = now + active.length;
                if let Some(queued) = track.queued_clip.as_mut().filter(|queued| {
                    !queued.pending_batch && queued.prepared.launch_mode == ClipLaunchMode::AtEnd
                }) {
                    queued.effective_at = end;
                }
                track.flush_notes();
            }
        }
    }
    (
        retired,
        EngineEvent::ClipRecordStopped {
            clip_id: record.clip_id,
            at: now,
            started: record.started,
        },
    )
}
