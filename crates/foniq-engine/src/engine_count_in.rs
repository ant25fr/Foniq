//! The count-in ahead of an Arrange take: the transport is playing but holds
//! its position while the bars are counted, then moves on at the exact
//! sample the last one ends. The count is clicked whether or not the
//! metronome is on, as in Live.

use super::*;

/// Length of one click.
const CLICK_SECONDS: f32 = 0.03;

#[derive(Debug, Clone, Copy)]
pub(super) struct ArrangeCountIn {
    elapsed: u64,
    total: u64,
    beat_samples: u64,
    beats_per_bar: u64,
}

/// The part of one block a count-in takes.
#[derive(Debug, Clone, Copy)]
pub(super) struct CountedFrames {
    pub(super) frames: usize,
    from: ArrangeCountIn,
}

impl AudioEngine {
    /// Starts Arrange playback behind `bars` of count-in. A transport already
    /// playing is not held back.
    pub(super) fn command_play_with_count_in(
        &mut self,
        bars: u8,
        allowance: &mut RetirementAllowance,
    ) {
        let was_playing = self.transport.is_playing();
        self.command_play(allowance);
        let bpm = self.transport.bpm();
        if was_playing || bars == 0 || bpm <= 0.0 || self.sample_rate == 0 {
            // Nothing to count: whatever waits for the count may begin.
            self.count_in_ended_at = Some(0);
            return;
        }
        let samples_per_beat = f64::from(self.sample_rate) * 60.0 / bpm;
        let here = self.transport.position() as f64 / samples_per_beat;
        let signature = self.meter.position_at(here).signature;
        let beat_samples = (signature.beat_length() * samples_per_beat)
            .round()
            .max(1.0) as u64;
        let beats_per_bar = u64::from(signature.numerator().max(1));
        self.count_in = Some(ArrangeCountIn {
            elapsed: 0,
            total: beat_samples * beats_per_bar * u64::from(bars),
            beat_samples,
            beats_per_bar,
        });
    }

    /// Where in the last block a count-in ended, once: what records behind it
    /// starts at that frame.
    pub fn take_count_in_end(&mut self) -> Option<usize> {
        self.count_in_ended_at.take()
    }

    /// Claims the frames at the head of this block that are still counted.
    pub(super) fn claim_count_in(&mut self, frames: usize) -> Option<CountedFrames> {
        let from = self.count_in?;
        // Perform taking the transport over leaves the count behind.
        if !self.transport.is_playing() || self.clock_domain != ClockDomain::Arrange {
            self.count_in = None;
            return None;
        }
        let left = from.total - from.elapsed;
        let counted = usize::try_from(left).map_or(frames, |left| left.min(frames));
        if counted as u64 == left {
            self.count_in = None;
            self.count_in_ended_at = Some(counted);
        } else if let Some(count_in) = &mut self.count_in {
            count_in.elapsed += counted as u64;
        }
        Some(CountedFrames {
            frames: counted,
            from,
        })
    }

    /// Adds the count's clicks to the frames it took, accented on each bar.
    pub(super) fn mix_count_in(&self, output: &mut [f32], channels: usize, counted: CountedFrames) {
        if channels == 0 {
            return;
        }
        let ArrangeCountIn {
            elapsed,
            beat_samples,
            beats_per_bar,
            ..
        } = counted.from;
        let click_samples =
            ((self.sample_rate as f32 * CLICK_SECONDS).round() as u64).clamp(1, beat_samples);
        // The song the count leads is heard this much after it is rendered.
        let latency = u64::from(self.mix_latency());
        for (frame, samples) in output.chunks_mut(channels).take(counted.frames).enumerate() {
            let Some(at) = (elapsed + frame as u64).checked_sub(latency) else {
                continue;
            };
            let into = at % beat_samples;
            if into >= click_samples {
                continue;
            }
            let accent = (at / beat_samples).is_multiple_of(beats_per_bar);
            let frequency = if accent { 1_760.0 } else { 1_320.0 };
            let amplitude = if accent { 0.32 } else { 0.22 };
            let time = into as f32 / self.sample_rate as f32;
            let envelope = 1.0 - into as f32 / click_samples as f32;
            let click = (std::f32::consts::TAU * frequency * time).cos()
                * envelope.powi(4)
                * amplitude
                * self.metronome_volume;
            for sample in samples {
                *sample += click;
            }
        }
    }
}

#[cfg(test)]
#[path = "engine_count_in_tests.rs"]
mod tests;
