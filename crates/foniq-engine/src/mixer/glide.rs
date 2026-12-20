//! Mixer values that move a short way each frame, so a fader, a pan, a send
//! or a solo changed between two blocks does not step the signal.

/// How long a change takes to arrive.
const GLIDE_MS: u32 = 5;

/// The frames a change is spread over at `sample_rate`.
pub(crate) fn glide_frames(sample_rate: u32) -> u32 {
    (sample_rate * GLIDE_MS / 1_000).max(1)
}

/// One value on its way to where it was last sent.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Glide {
    /// `None` until the first value, which is taken at once: a render starts
    /// on its settings.
    current: Option<f32>,
    target: f32,
    step: f32,
    left: u32,
}

impl Glide {
    /// Takes `value` at once, as an automation lane sets it.
    pub(crate) fn snap(&mut self, value: f32) -> f32 {
        self.current = Some(value);
        self.target = value;
        self.left = 0;
        value
    }

    /// The value for the next frame, `frames` being what a new target takes
    /// to reach.
    pub(crate) fn toward(&mut self, target: f32, frames: u32) -> f32 {
        let Some(current) = self.current else {
            return self.snap(target);
        };
        if target != self.target {
            self.target = target;
            self.left = frames.max(1);
            self.step = (target - current) / self.left as f32;
        }
        if self.left == 0 {
            return current;
        }
        self.left -= 1;
        let next = if self.left == 0 {
            self.target
        } else {
            current + self.step
        };
        self.current = Some(next);
        next
    }

    /// Whether any value has been taken.
    pub(crate) fn started(&self) -> bool {
        self.current.is_some()
    }
}

/// What a send glides: its amount, and its tap from after the fader, 0, to
/// before it, 1.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SendGlides {
    pub gain: Glide,
    pub tap: Glide,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_value_is_taken_at_once_and_later_ones_glide() {
        let mut glide = Glide::default();
        assert_eq!(glide.toward(0.5, 4), 0.5);
        let heard: Vec<f32> = (0..6).map(|_| glide.toward(1.5, 4)).collect();
        assert_eq!(heard, [0.75, 1.0, 1.25, 1.5, 1.5, 1.5]);
        assert_eq!(glide.snap(0.0), 0.0);
        assert_eq!(glide.toward(0.0, 4), 0.0);
    }

    #[test]
    fn a_new_target_turns_the_glide_from_where_it_is() {
        let mut glide = Glide::default();
        glide.snap(0.0);
        glide.toward(1.0, 4);
        assert_eq!(glide.toward(0.0, 2), 0.125);
        assert_eq!(glide.toward(0.0, 2), 0.0);
        assert_eq!(glide_frames(48_000), 240);
    }
}
