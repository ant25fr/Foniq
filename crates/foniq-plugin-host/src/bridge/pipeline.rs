//! The optional extra block between a sandboxed plugin and the engine: the
//! plugin has until the next block to answer, instead of what is left of this
//! one, and its sound leaves a fixed number of frames later, which the engine
//! compensates like any device's delay.
//!
//! The queue holds exactly that many frames whenever every block handed over
//! has been accounted for, by its sound or by silence in its place.

/// Interleaved samples waiting to leave, in storage made once.
pub(super) struct Pipeline {
    /// Frames the sound leaves later.
    delay: usize,
    ring: Vec<f32>,
    read: usize,
    length: usize,
    channels: usize,
    /// Where an answered block is gathered before it joins the queue.
    pub(super) answered: Vec<f32>,
    /// Frames of the block out with the plugin whose sound is still wanted.
    pub(super) awaited: Option<usize>,
}

impl Pipeline {
    /// For a delay of `delay` frames, with blocks of at most `delay` frames
    /// of at most `channels` channels.
    pub(super) fn new(delay: usize, channels: usize) -> Self {
        Self {
            delay,
            ring: vec![0.0; delay * 2 * channels],
            read: 0,
            length: 0,
            channels: 0,
            answered: vec![0.0; delay * channels],
            awaited: None,
        }
    }

    pub(super) fn delay(&self) -> usize {
        self.delay
    }

    /// The most channels a block of the whole delay may have.
    pub(super) fn channel_room(&self) -> usize {
        self.answered.len() / self.delay.max(1)
    }

    /// Fills the queue with the delay's worth of silence unless it already
    /// carries blocks of `channels`.
    pub(super) fn prepare(&mut self, channels: usize) {
        if self.channels != channels {
            self.restart();
            self.channels = channels;
            self.push_silence(self.delay);
        }
    }

    /// Empties everything, as after a reset: the next block starts anew.
    pub(super) fn restart(&mut self) {
        self.read = 0;
        self.length = 0;
        self.channels = 0;
        self.awaited = None;
    }

    pub(super) fn push_silence(&mut self, frames: usize) {
        for _ in 0..frames * self.channels {
            self.push_sample(0.0);
        }
    }

    /// Queues the first `frames` of [`Self::answered`].
    pub(super) fn push_answered(&mut self, frames: usize) {
        for index in 0..frames * self.channels {
            self.push_sample(self.answered[index]);
        }
    }

    fn push_sample(&mut self, sample: f32) {
        if self.length < self.ring.len() {
            let at = (self.read + self.length) % self.ring.len();
            self.ring[at] = sample;
            self.length += 1;
        }
    }

    /// Takes the oldest samples into `out`.
    pub(super) fn pop(&mut self, out: &mut [f32]) {
        for sample in out {
            *sample = if self.length == 0 {
                0.0
            } else {
                let oldest = self.ring[self.read];
                self.read = (self.read + 1) % self.ring.len();
                self.length -= 1;
                oldest
            };
        }
    }

    #[cfg(test)]
    fn queued(&self) -> usize {
        self.length / self.channels.max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_queue_delays_by_its_frames_whatever_the_blocks() {
        let mut pipeline = Pipeline::new(64, 2);
        let mut heard = Vec::new();
        let mut given = 0u32;
        for (turn, frames) in [64usize, 1, 17, 64, 5, 64, 64].into_iter().enumerate() {
            pipeline.prepare(2);
            // The block handed over last time is answered, or written off.
            if let Some(awaited) = pipeline.awaited.take() {
                if turn == 4 {
                    pipeline.push_silence(awaited);
                } else {
                    pipeline.push_answered(awaited);
                }
            }
            assert_eq!(pipeline.queued(), 64);
            for sample in &mut pipeline.answered[..frames * 2] {
                *sample = given as f32 + 1.0;
                given += 1;
            }
            pipeline.awaited = Some(frames);
            let mut out = vec![0.0; frames * 2];
            pipeline.pop(&mut out);
            heard.extend(out);
        }
        assert!(heard[..128].iter().all(|&sample| sample == 0.0));
        for (index, &sample) in heard.iter().enumerate().skip(128) {
            let expected = (index - 128) as f32 + 1.0;
            // The block written off leaves its place silent.
            assert!(sample == expected || sample == 0.0, "{index}: {sample}");
        }
        assert!(heard.iter().filter(|&&sample| sample == 0.0).count() == 128 + 128);
    }
}
