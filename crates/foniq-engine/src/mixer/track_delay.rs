//! Track Delay: a channel sounds a fixed number of milliseconds later.
//!
//! Unlike device latency, it is not compensated: the point is to place a
//! track behind the beat on purpose (or to line up a late hardware chain by
//! ear). The line is allocated with the channel, so the render thread never
//! allocates.

use foniq_core::track::{clamp_track_delay_ms, MAX_TRACK_DELAY_MS};

/// Room for the longest delay at 192 kHz; higher rates are cut to it.
const CAPACITY_FRAMES: usize = (MAX_TRACK_DELAY_MS as usize) * 192 + 1;
/// Channels the line holds; wider layouts pass undelayed.
const LINE_CHANNELS: usize = 2;
/// A change of delay slides over this many frames, so it does not click.
const SLIDE_FRAMES: u32 = 64;

#[derive(Debug)]
pub(crate) struct TrackDelay {
    milliseconds: f32,
    /// Frame-major history; zeroed when the delay switches on.
    line: Vec<f32>,
    cursor: usize,
    /// The delay in frames the line currently plays.
    applied: usize,
    /// Where an ongoing slide started from.
    from: usize,
    slide_left: u32,
    /// The line holds the audio of the frames just before `cursor`.
    primed: bool,
}

impl Default for TrackDelay {
    fn default() -> Self {
        Self {
            milliseconds: 0.0,
            line: vec![0.0; CAPACITY_FRAMES * LINE_CHANNELS],
            cursor: 0,
            applied: 0,
            from: 0,
            slide_left: 0,
            primed: false,
        }
    }
}

impl TrackDelay {
    pub(crate) fn set_milliseconds(&mut self, milliseconds: f32) {
        self.milliseconds = clamp_track_delay_ms(milliseconds);
    }

    #[cfg(test)]
    pub(crate) fn milliseconds(&self) -> f32 {
        self.milliseconds
    }

    fn target_frames(&self, sample_rate: u32) -> usize {
        let frames = (self.milliseconds as f64 * sample_rate as f64 / 1000.0).round();
        if frames.is_finite() && frames > 0.0 {
            (frames as usize).min(CAPACITY_FRAMES - 1)
        } else {
            0
        }
    }

    /// Delay `samples` (interleaved, `channels` wide) in place.
    pub(crate) fn process(&mut self, samples: &mut [f32], channels: usize, sample_rate: u32) {
        if !(1..=LINE_CHANNELS).contains(&channels) {
            return;
        }
        let target = self.target_frames(sample_rate);
        if target == 0 && self.applied == 0 && self.slide_left == 0 {
            self.primed = false;
            return;
        }
        if !self.primed {
            self.line.fill(0.0);
            self.cursor = 0;
            self.applied = target;
            self.from = target;
            self.slide_left = 0;
            self.primed = true;
        } else if target != self.applied {
            self.from = self.applied;
            self.applied = target;
            self.slide_left = SLIDE_FRAMES;
        }
        for frame in samples.chunks_exact_mut(channels) {
            for (channel, sample) in frame.iter().enumerate() {
                self.line[self.cursor * LINE_CHANNELS + channel] = *sample;
            }
            let blend = if self.slide_left > 0 {
                1.0 - self.slide_left as f32 / SLIDE_FRAMES as f32
            } else {
                1.0
            };
            for (channel, sample) in frame.iter_mut().enumerate() {
                let now = self.read(self.applied, channel);
                *sample = if self.slide_left > 0 {
                    self.read(self.from, channel) * (1.0 - blend) + now * blend
                } else {
                    now
                };
            }
            self.slide_left = self.slide_left.saturating_sub(1);
            self.cursor = (self.cursor + 1) % CAPACITY_FRAMES;
        }
    }

    fn read(&self, delay: usize, channel: usize) -> f32 {
        let at = (self.cursor + CAPACITY_FRAMES - delay) % CAPACITY_FRAMES;
        self.line[at * LINE_CHANNELS + channel]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn impulse(frames: usize, at: usize) -> Vec<f32> {
        let mut block = vec![0.0; frames * 2];
        block[at * 2] = 1.0;
        block[at * 2 + 1] = -1.0;
        block
    }

    #[test]
    fn no_delay_leaves_the_block_alone() {
        let mut delay = TrackDelay::default();
        let mut block = impulse(64, 10);
        let original = block.clone();
        delay.process(&mut block, 2, 48_000);
        assert_eq!(block, original);
    }

    #[test]
    fn an_impulse_comes_back_the_asked_number_of_milliseconds_later() {
        let mut delay = TrackDelay::default();
        delay.set_milliseconds(10.0);
        // 10 ms at 48 kHz = 480 frames, across several blocks.
        let mut heard = Vec::new();
        for block_index in 0..10 {
            let mut block = if block_index == 0 {
                impulse(128, 5)
            } else {
                vec![0.0; 256]
            };
            delay.process(&mut block, 2, 48_000);
            heard.extend(block);
        }
        let at = heard.iter().position(|sample| *sample != 0.0).unwrap();
        assert_eq!(at / 2, 5 + 480);
        assert_eq!(heard[at], 1.0);
        assert_eq!(heard[at + 1], -1.0);
        assert_eq!(heard.iter().filter(|sample| **sample != 0.0).count(), 2);
    }

    #[test]
    fn a_mono_layout_is_delayed_too() {
        let mut delay = TrackDelay::default();
        delay.set_milliseconds(1.0);
        let mut block = vec![0.0; 200];
        block[0] = 0.5;
        delay.process(&mut block, 1, 48_000);
        assert_eq!(block[48], 0.5);
        assert_eq!(block[0], 0.0);
    }

    #[test]
    fn a_layout_wider_than_the_line_passes_untouched() {
        let mut delay = TrackDelay::default();
        delay.set_milliseconds(5.0);
        let mut block = vec![0.25; 6 * 32];
        delay.process(&mut block, 6, 48_000);
        assert!(block.iter().all(|sample| *sample == 0.25));
    }

    #[test]
    fn values_out_of_bounds_or_not_finite_are_brought_back() {
        let mut delay = TrackDelay::default();
        delay.set_milliseconds(f32::NAN);
        assert_eq!(delay.milliseconds(), 0.0);
        delay.set_milliseconds(-5.0);
        assert_eq!(delay.milliseconds(), 0.0);
        delay.set_milliseconds(1.0e9);
        assert_eq!(delay.milliseconds(), MAX_TRACK_DELAY_MS);
        let mut block = impulse(64, 0);
        delay.process(&mut block, 2, 384_000);
        assert!(block.iter().all(|sample| sample.is_finite()));
    }

    #[test]
    fn switching_the_delay_on_never_replays_old_audio() {
        let mut delay = TrackDelay::default();
        delay.set_milliseconds(2.0);
        let mut loud = vec![1.0; 2 * 512];
        delay.process(&mut loud, 2, 48_000);
        delay.set_milliseconds(0.0);
        let mut block = vec![0.0; 2 * 512];
        delay.process(&mut block, 2, 48_000);
        delay.process(&mut block, 2, 48_000);
        delay.set_milliseconds(2.0);
        let mut block = vec![0.0; 2 * 512];
        delay.process(&mut block, 2, 48_000);
        assert!(block.iter().all(|sample| *sample == 0.0));
    }

    #[test]
    fn a_change_of_delay_slides_without_a_jump() {
        let mut delay = TrackDelay::default();
        delay.set_milliseconds(5.0);
        let mut block: Vec<f32> = (0..2 * 4096)
            .map(|i| ((i / 2) as f32 * 0.01).sin() * 0.5)
            .collect();
        delay.process(&mut block, 2, 48_000);
        delay.set_milliseconds(6.0);
        let mut next: Vec<f32> = (4096..4096 + 4096)
            .flat_map(|i| {
                let v = (i as f32 * 0.01).sin() * 0.5;
                [v, v]
            })
            .collect();
        delay.process(&mut next, 2, 48_000);
        let left: Vec<f32> = next.iter().step_by(2).copied().collect();
        let worst = left
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .fold(0.0f32, f32::max);
        assert!(worst < 0.1, "step of {worst}");
    }
}
