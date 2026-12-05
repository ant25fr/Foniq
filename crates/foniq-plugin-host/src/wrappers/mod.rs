pub mod effect;
pub mod instrument;

/// What the interface reads when a plugin's output held NaN or infinity.
pub const INVALID_OUTPUT_MESSAGE: &str =
    "Plugin produced invalid samples (NaN or infinity); they were silenced";

/// Keeps NaN and infinity a plugin returns from reaching the rest of the
/// mix: one would stay for good in every reverb and delay after it, and
/// reach the speakers as a full-scale burst. Reported once per instance.
#[derive(Default)]
pub(crate) struct OutputGuard {
    reported: bool,
}

impl OutputGuard {
    pub(crate) fn check(&mut self, buffer: &mut [f32], error: &mut Option<&'static str>) {
        let mut invalid = false;
        for sample in buffer.iter_mut() {
            if !sample.is_finite() {
                *sample = 0.0;
                invalid = true;
            }
        }
        if invalid && !self.reported {
            self.reported = true;
            *error = Some(INVALID_OUTPUT_MESSAGE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_samples_are_silenced_and_reported_once() {
        let mut guard = OutputGuard::default();
        let mut error = None;
        let mut buffer = [0.5, f32::NAN, f32::INFINITY, -0.25, f32::NEG_INFINITY];
        guard.check(&mut buffer, &mut error);
        assert_eq!(buffer, [0.5, 0.0, 0.0, -0.25, 0.0]);
        assert_eq!(error.take(), Some(INVALID_OUTPUT_MESSAGE));
        let mut again = [f32::NAN, 0.1];
        guard.check(&mut again, &mut error);
        assert_eq!(again, [0.0, 0.1]);
        assert_eq!(error, None);
        let mut clean = [0.3, -0.3];
        guard.check(&mut clean, &mut error);
        assert_eq!(clean, [0.3, -0.3]);
    }
}
