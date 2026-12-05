//! Effects at rest while the transport is stopped.
//!
//! A stopped project keeps its instruments running, so a note played on a
//! key or a pad always sounds. An effect that has heard and made only
//! silence for [`SLEEP_AFTER_SECONDS`] is not called again until something
//! reaches it, a command arrives or playback starts: its output is silence,
//! which it would have made anyway. Plugins never rest (see
//! `AudioEffect::may_sleep`), nor effects with a sidechain input.

/// How long an effect stays silent before it rests, unless it asks for longer
/// (`AudioEffect::rest_after_seconds`: a delay's echoes leave silence between
/// them).
pub(crate) const SLEEP_AFTER_SECONDS: f32 = 4.0;

/// Below this level, about -100 dB, a sample counts as silence.
const QUIET: f32 = 1.0e-5;

/// Whether every sample is below the silence level. A NaN is not silence.
pub(crate) fn is_quiet(samples: &[f32]) -> bool {
    samples.iter().all(|sample| sample.abs() < QUIET)
}

/// Whether an effect that may rest skips this block: the transport is
/// stopped, it has been silent for `rest_after` seconds (at least
/// [`SLEEP_AFTER_SECONDS`]) and its input is silent.
pub(crate) fn skips(
    idle: bool,
    quiet_frames: u32,
    sample_rate: u32,
    rest_after: f32,
    input: &[f32],
) -> bool {
    let seconds = if rest_after.is_finite() {
        rest_after.clamp(SLEEP_AFTER_SECONDS, 600.0)
    } else {
        SLEEP_AFTER_SECONDS
    };
    idle && quiet_frames as f32 >= seconds * sample_rate.max(1) as f32 && is_quiet(input)
}

/// Counts the silence an effect has heard and made, from `input` and its
/// `output` over `frames`. Playback counts as sound: an effect rests only
/// once stopped.
pub(crate) fn count(
    idle: bool,
    quiet_frames: &mut u32,
    input_quiet: bool,
    output: &[f32],
    frames: usize,
) {
    *quiet_frames = if idle && input_quiet && is_quiet(output) {
        quiet_frames.saturating_add(frames as u32)
    } else {
        0
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_effect_rests_only_after_seconds_of_silence_while_stopped() {
        let silence = [0.0f32; 64];
        let mut quiet = 0;
        for _ in 0..(4 * 100 / 64) {
            count(true, &mut quiet, true, &silence, 64);
        }
        assert!(!skips(true, quiet, 100, 4.0, &silence));
        count(true, &mut quiet, true, &silence, 64);
        assert!(skips(true, quiet, 100, 4.0, &silence));
        // A slow delay waits for its next echo: 20 s here.
        assert!(!skips(true, quiet, 100, 20.0, &silence));
        // Never less than four seconds, whatever an effect says.
        assert!(skips(true, quiet, 100, 0.0, &silence));
        assert!(skips(true, quiet, 100, f32::NAN, &silence));
        // Sound in, playback or a NaN wake it.
        assert!(!skips(true, quiet, 100, 4.0, &[0.5; 4]));
        assert!(!skips(false, quiet, 100, 4.0, &silence));
        assert!(!is_quiet(&[f32::NAN]));
        count(false, &mut quiet, true, &silence, 64);
        assert_eq!(quiet, 0);
    }
}
