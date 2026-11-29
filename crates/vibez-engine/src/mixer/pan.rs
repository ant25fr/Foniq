use super::EngineTrack;

/// Equal-power pan law.
/// `pan` ranges from 0.0 (hard left) to 1.0 (hard right).
/// Returns `(left_gain, right_gain)`.
/// At center (0.5): both channels get ~0.707 (-3dB).
pub fn equal_power_pan(pan: f32) -> (f32, f32) {
    let pan = pan.clamp(0.0, 1.0);
    let angle = pan * std::f32::consts::FRAC_PI_2;
    (angle.cos(), angle.sin())
}

/// Stereo balance law for channels that carry already-panned
/// material (buses): center passes both channels at unity, off-
/// center attenuates the far side. Equal-power panning here would
/// tax every centered return 3 dB.
pub fn balance_pan(pan: f32) -> (f32, f32) {
    let pan = pan.clamp(0.0, 1.0);
    (((1.0 - pan) * 2.0).min(1.0), (pan * 2.0).min(1.0))
}

/// Returns `true` if any track in the slice has solo enabled.
pub fn any_solo(tracks: &[Box<EngineTrack>]) -> bool {
    tracks.iter().any(|track| track.solo)
}

/// The gain the post-fader stage applies to `channel` of `channels`: the
/// pan moves the stereo pair, and any further channel passes it untouched
/// instead of riding the right channel's gain.
pub fn post_fader_pan_gain(left: f32, right: f32, channels: usize, channel: usize) -> f32 {
    if channels == 1 {
        1.0
    } else {
        match channel {
            0 => left,
            1 => right,
            _ => 1.0,
        }
    }
}
