//! A voice's velocity: taken at once by a free voice, followed by a sounding
//! one, so a repeated or stolen note does not step in level.

/// How long the level takes to follow a new velocity, in seconds.
const GLIDE_SECONDS: f32 = 0.005;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Velocity {
    now: f32,
    target: f32,
}

impl Velocity {
    /// A note struck at `velocity` on a voice that is `sounding` or not.
    pub fn strike(&mut self, velocity: u8, sounding: bool) {
        self.target = f32::from(velocity.min(127)) / 127.0;
        if !sounding {
            self.now = self.target;
        }
    }

    /// The velocity from 0 to 1 for the next sample.
    pub fn tick(&mut self, sample_rate: f32) -> f32 {
        if self.now != self.target {
            let step = (1.0 / (GLIDE_SECONDS * sample_rate)).min(1.0);
            self.now += (self.target - self.now) * step;
            if (self.target - self.now).abs() < 1e-4 {
                self.now = self.target;
            }
        }
        self.now
    }
}

#[cfg(test)]
mod tests {
    use crate::Instrument;

    /// The loudest step between two neighbouring samples around a second
    /// strike of a held note, and the loudest one before it.
    fn steps(synth: &mut dyn Instrument) -> (f32, f32) {
        let render = |synth: &mut dyn Instrument, frames: usize| {
            let mut buffer = vec![0.0; frames];
            synth.render(&mut buffer, 1);
            buffer
        };
        let step = |samples: &[f32]| {
            samples
                .windows(2)
                .map(|pair| (pair[1] - pair[0]).abs())
                .fold(0.0, f32::max)
        };
        synth.note_on(45, 127);
        let held = render(synth, 24_000);
        // Strike again at a peak, where a jump in level shows the most.
        let mut last = held[held.len() - 1];
        for _ in 0..2_000 {
            let sample = render(synth, 1)[0];
            if sample.abs() < last.abs() && last.abs() > 0.05 {
                break;
            }
            last = sample;
        }
        let before = render(synth, 1)[0];
        synth.note_on(45, 1);
        let mut after = vec![before];
        after.extend(render(synth, 64));
        (step(&after), step(&held[12_000..]))
    }

    #[test]
    fn a_note_struck_again_softer_does_not_step() {
        use crate::synth_params::param;
        let mut synth = crate::synth::SubtractiveSynth::new(48_000.0);
        // A sine, whose own steps are small.
        assert!(synth.set_param(param::WAVEFORM, 0.0));
        let (struck, held) = steps(&mut synth);
        assert!(struck <= held * 1.5, "{struck} against {held}");
    }
}
