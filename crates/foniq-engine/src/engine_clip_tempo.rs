//! The one tempo and time signature Clips play at, changed while they play:
//! every position of the Perform clock keeps its musical time.

use super::*;
use crate::events::PerformMeter;
use crate::playback_source::PreparedClipPlayback;
use foniq_core::meter::TimeSignature;

/// What a scene changes, waiting for the boundary its Clips start on.
#[derive(Debug, Clone, Copy)]
pub(super) struct SceneChange {
    pub bpm: Option<f64>,
    pub signature: Option<TimeSignature>,
    pub at: u64,
}

/// Where a playhead `played` samples along goes when beats take `ratio` times
/// as many. Notes are read from the sample before it on, so that sample must
/// not move past the last one read, or what lies between is never played.
pub(super) fn moved_playhead(played: u64, ratio: f64) -> u64 {
    match played.checked_sub(1) {
        Some(read) => (read as f64 * ratio).floor() as u64 + 1,
        None => 0,
    }
}

/// Keeps the warped audio of a launcher Clip on its beats when a beat takes
/// `ratio` times as many samples: it reads its stretch faster or slower until
/// the interface hands it the one made for the new tempo.
fn follow_tempo(clips: &mut [crate::playback_source::EngineClip], ratio: f64) {
    if !(ratio.is_finite() && ratio > 0.0) {
        return;
    }
    for clip in clips.iter_mut().filter(|clip| clip.follows_tempo) {
        clip.position = (clip.position as f64 * ratio).round() as u64;
        clip.tempo_rate = clip.read_rate() / ratio;
    }
}

impl AudioEngine {
    /// Gives the project `bpm`. Sections, their takes, a Clip take and a
    /// Performance Capture keep the tempo they started at.
    pub(super) fn set_project_tempo(&mut self, bpm: f64) {
        if self.active_section.is_some()
            || self.pending_section_record.is_some()
            || self.active_section_record.is_some()
        {
            return;
        }
        if !self.clip_performance {
            let old = self.transport.bpm();
            self.transport.set_bpm(bpm);
            if self.transport.bpm() != old {
                self.keep_arrange_beat(old / self.transport.bpm());
            }
            self.recalculate_audio_length();
            self.reschedule_note_repeats();
            return;
        }
        if self.clip_record.is_some() || self.capture_needs_closure() {
            return;
        }
        let old = self.transport.bpm();
        self.transport.set_bpm(bpm);
        if self.transport.bpm() != old {
            self.rescale_clip_positions(old / self.transport.bpm());
        }
    }

    /// A playing Arrange playhead stays on its beat, as the warped clips, the
    /// notes and the loop around it do. Stopped, the interface places it.
    fn keep_arrange_beat(&mut self, ratio: f64) {
        if !self.transport.is_playing()
            || self.clock_domain != ClockDomain::Arrange
            || self.arrangement_recording
        {
            return;
        }
        let moved = |position: u64| (position as f64 * ratio).round() as u64;
        self.transport
            .seek(moved_playhead(self.transport.position(), ratio));
        let position = self.transport.position();
        self.performance_position = position;
        // A jump only fires ahead of the playhead, and the two round apart.
        self.pending_jump = self
            .pending_jump
            .map(|(at, to)| (moved(at).max(position + 1), moved(to)));
    }

    /// Moves the Perform clock and everything counted on it by `ratio`, the
    /// new length of a beat over the old.
    fn rescale_clip_positions(&mut self, ratio: f64) {
        let moved = |position: u64| (position as f64 * ratio).round() as u64;
        let resize = |clip: &mut PreparedClipPlayback| {
            clip.length_samples = moved(clip.length_samples).max(1);
            follow_tempo(&mut clip.source.clips, ratio);
        };
        for track in &mut self.tracks {
            follow_tempo(&mut track.launcher_source.clips, ratio);
        }
        self.performance_position = moved_playhead(self.performance_position, ratio);
        // The Arrange cursor, which Perform leaves where it is, keeps its beat.
        self.transport.seek(moved(self.transport.position()));
        for track in &mut self.tracks {
            if let Some(active) = &mut track.active_clip {
                active.length = moved(active.length).max(1);
                active.position = moved_playhead(active.position, ratio).min(active.length);
            }
            if let Some(queued) = &mut track.queued_clip {
                queued.effective_at = moved(queued.effective_at);
                resize(&mut queued.prepared);
            }
        }
        if let Some(batch) = &mut self.pending_clip_batch {
            batch.rescale(moved);
            batch.clips.iter_mut().for_each(|clip| resize(clip));
        }
        if let Some(scene) = &mut self.scene_change {
            scene.at = moved(scene.at);
        }
        self.perform_meter.anchor = moved(self.perform_meter.anchor);
        // What is still to be heard was counted at the old tempo: counted at
        // the new one, the interface finds each Clip where it plays.
        let routing = self.routing.as_mut();
        routing
            .presentation
            .rescale_performance(|position| moved_playhead(position, ratio));
        for (channel, clock) in routing.channels.iter().zip(&mut routing.channel_clocks) {
            if matches!(channel.binding, crate::routing::ChannelIndex::Track(_)) {
                clock.rescale(|position| moved_playhead(position, ratio));
            }
        }
        self.reschedule_note_repeats();
        // The interface counts each Clip's playhead from where it started.
        self.clip_resync_track = Some(0);
    }

    /// Takes what the waiting scene changes once its boundary comes before
    /// `horizon`: at the start of the block holding it, so that its Clips
    /// start on their beat at their own tempo.
    pub(super) fn apply_due_scene_change(&mut self, horizon: u64) {
        let Some(scene) = self.scene_change.filter(|scene| scene.at < horizon) else {
            return;
        };
        self.scene_change = None;
        // The signature first: its boundary is counted at the old tempo.
        if let Some(signature) = scene.signature {
            self.begin_signature(signature, scene.at);
        }
        if let Some(bpm) = scene.bpm {
            self.set_project_tempo(bpm);
        }
    }

    /// Samples one quarter-note beat takes at the project tempo.
    fn beat_samples(&self) -> f64 {
        f64::from(self.sample_rate) * 60.0 / self.transport.bpm()
    }

    /// Counts bars in `signature` from the bar line at Perform position `at`.
    fn begin_signature(&mut self, signature: TimeSignature, at: u64) {
        let meter = self.perform_meter;
        if signature == meter.signature {
            return;
        }
        let bar_samples = meter.signature.bar_length() * self.beat_samples();
        // A boundary rounded to a whole sample is still on its bar line.
        let bars = (at.saturating_sub(meter.anchor) as f64 / bar_samples - 1e-3).ceil();
        self.perform_meter = PerformMeter {
            signature,
            anchor: at,
            bar: meter.bar.saturating_add(bars as u32),
        };
        self.clip_resync_track = Some(0);
    }

    /// Samples one bar takes in the signature Clips play in.
    pub(super) fn perform_bar_samples(&self) -> u64 {
        self.section_length_samples(self.perform_meter.signature.bar_length())
    }

    /// The first bar line of the Perform signature at or after `now`.
    pub(super) fn next_perform_bar(&self, now: u64) -> u64 {
        let meter = self.perform_meter;
        if now <= meter.anchor {
            return meter.anchor;
        }
        meter.anchor + self.next_grid_boundary(now - meter.anchor, meter.signature.bar_length())
    }

    /// The next boundary of a launch grid `beats` long, counted in 4/4 bars:
    /// whole bars follow the signature, and every grid starts on its anchor.
    pub(super) fn next_launch_boundary(&self, now: u64, beats: f64) -> u64 {
        let meter = self.perform_meter;
        let beats = if beats >= 4.0 {
            beats / 4.0 * meter.signature.bar_length()
        } else {
            beats
        };
        let since = |position: u64| position.saturating_sub(meter.anchor);
        let heard = self.presentation_context(self.mix_latency()).perform;
        let wanted = meter.anchor + self.next_grid_boundary(since(heard), beats);
        if wanted >= now {
            wanted
        } else {
            meter.anchor + self.next_grid_boundary(since(now), beats)
        }
    }
}
