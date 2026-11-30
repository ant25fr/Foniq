//! The pitch wheel and the vibrato of the modulation wheel or aftertouch as
//! an instrument hears them: glided over a few milliseconds so a
//! controller's steps do not zipper.

/// How far the wheel bends at either end, in semitones (the usual default
/// of hardware and of other instruments' bend ranges).
pub const PITCH_BEND_RANGE_SEMITONES: f32 = 2.0;
/// How far the vibrato swings either way at full modulation, in semitones.
const VIBRATO_SEMITONES: f32 = 0.5;
const VIBRATO_HZ: f32 = 5.5;
const GLIDE_SECONDS: f32 = 0.005;

#[derive(Debug, Clone, Copy)]
pub(crate) struct PitchBend {
    target: f32,
    value: f32,
    coefficient: f32,
    depth_target: f32,
    depth: f32,
    /// The vibrato's place in its cycle, and its step per sample.
    phase: f32,
    step: f32,
}

impl PitchBend {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            target: 0.0,
            value: 0.0,
            coefficient: 1.0 - (-1.0 / (GLIDE_SECONDS * sample_rate)).exp(),
            depth_target: 0.0,
            depth: 0.0,
            phase: 0.0,
            step: VIBRATO_HZ / sample_rate.max(1.0),
        }
    }

    pub fn set(&mut self, semitones: f32) {
        if semitones.is_finite() {
            self.target = semitones.clamp(-48.0, 48.0);
        }
    }

    /// The vibrato asked for, from none at 0 to full at 1.
    pub fn set_modulation(&mut self, amount: f32) {
        if amount.is_finite() {
            self.depth_target = amount.clamp(0.0, 1.0) * VIBRATO_SEMITONES;
        }
    }

    /// Jumps to the target, for an instrument with nothing sounding.
    pub fn snap(&mut self) {
        self.value = self.target;
        self.depth = self.depth_target;
    }

    /// The bend for the next sample, in semitones.
    pub fn tick(&mut self) -> f32 {
        if self.value != self.target {
            self.value += (self.target - self.value) * self.coefficient;
            if (self.target - self.value).abs() < 1e-3 {
                self.value = self.target;
            }
        }
        if self.depth != self.depth_target {
            self.depth += (self.depth_target - self.depth) * self.coefficient;
            if (self.depth_target - self.depth).abs() < 1e-4 {
                self.depth = self.depth_target;
            }
        }
        if self.depth == 0.0 {
            // The next vibrato starts from the note's own pitch.
            self.phase = 0.0;
            return self.value;
        }
        self.phase = (self.phase + self.step).fract();
        self.value + self.depth * (std::f32::consts::TAU * self.phase).sin()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modulation_swings_the_pitch_around_the_bend_and_stops_with_it() {
        let mut bend = PitchBend::new(48_000.0);
        bend.set(1.0);
        bend.snap();
        bend.set_modulation(1.0);

        let swing: Vec<f32> = (0..48_000).map(|_| bend.tick()).collect();

        let highest = swing.iter().copied().fold(f32::MIN, f32::max);
        let lowest = swing.iter().copied().fold(f32::MAX, f32::min);
        assert!((highest - 1.5).abs() < 0.01, "{highest}");
        assert!((lowest - 0.5).abs() < 0.01, "{lowest}");

        bend.set_modulation(0.0);
        let settled = (0..4_800).map(|_| bend.tick()).last();
        assert_eq!(settled, Some(1.0));
    }
}
