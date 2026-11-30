//! Letting a device with a short memory rest once it has long heard and
//! given nothing: whatever it remembers has died away, so silence costs
//! nothing until a sound or a setting wakes it.
//!
//! A device whose oscillator runs on its own keeps it in time while it
//! rests. One with a long tail rests only while its output shows that tail,
//! and for longer than anything it holds.

/// A level at or under this, 180 dB under full scale, is nothing. Filters
/// upstream die away without always reaching zero.
const NOTHING: f32 = 1e-9;

/// How long a device has heard and given nothing, in frames.
#[derive(Default)]
pub(crate) struct Quiet {
    frames: u64,
    /// The tempo last heard of, in beats per minute.
    tempo: f64,
}

impl Quiet {
    /// Whether every sample is nothing. Sound answers at its first sample, so
    /// a playing channel pays little.
    pub(crate) fn silence(buffer: &[f32]) -> bool {
        buffer.iter().all(|sample| sample.abs() <= NOTHING)
    }

    /// Whether a device that heard silence may give the buffer back as it
    /// is, having been quiet for `hold` seconds.
    pub(crate) fn rests(&self, heard_nothing: bool, hold: f32, sample_rate: f32) -> bool {
        #[cfg(test)]
        if tests::KEPT_AWAKE.get() {
            return false;
        }
        heard_nothing && self.frames as f32 >= hold * sample_rate
    }

    /// Counts a processed block, `output` being what the device made of it.
    pub(crate) fn note(&mut self, heard_nothing: bool, output: &[f32], channels: usize) {
        self.note_under(NOTHING, heard_nothing, output, channels);
    }

    /// As [`Self::note`], for a device whose idle output stays at or under
    /// `ceiling`, such as a noise of its own.
    pub(crate) fn note_under(
        &mut self,
        ceiling: f32,
        heard_nothing: bool,
        output: &[f32],
        channels: usize,
    ) {
        if heard_nothing && output.iter().all(|sample| sample.abs() <= ceiling) {
            self.frames = self
                .frames
                .saturating_add((output.len() / channels.max(1)) as u64);
        } else {
            self.frames = 0;
        }
    }

    /// The tempo a synced device is told of: a change wakes it.
    pub(crate) fn tempo(&mut self, bpm: f64) {
        if bpm != self.tempo {
            self.tempo = bpm;
            self.wake();
        }
    }

    /// A setting moved: the device runs again until it is quiet anew.
    pub(crate) fn wake(&mut self) {
        self.frames = 0;
    }
}

#[cfg(test)]
#[path = "quiet_tests.rs"]
mod tests;
