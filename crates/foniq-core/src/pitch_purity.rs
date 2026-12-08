//! Whether a stretch of sound is one voice at one pitch. Pitch detection
//! answers for any periodic sound: a chord gives the pitch of what its notes
//! have in common, and a note over another gives one of the two. Such a
//! reading is not a note sung, so it is told from a single voice by its
//! spectrum: a voice has energy at the multiples of its pitch and little
//! between them.

use std::f32::consts::TAU;

/// The highest multiple of the pitch looked at.
const HARMONICS: usize = 10;
/// Energy between the multiples, against the strongest multiple, above which
/// a second sound is playing. A breathy voice stays well under this.
const BETWEEN: f32 = 0.4;
/// The first two multiples must hold at least this much of the strongest
/// one (-18 dB): a pitch below all its strong partials is the common root of
/// a chord, such as the D two octaves down that a fourth's two notes share.
const ROOT_SUPPORT: f32 = 0.12;
/// Below this pitch the multiples are too close for the window to tell them
/// from what lies between.
const LOWEST_FOR_BETWEEN: f32 = 60.0;
/// The window the check is made on, in samples: longer than the one the pitch
/// is read in, so that multiples of a low pitch are told apart.
pub(crate) const WINDOW: usize = 4_096;
/// Only the lowest multiples are looked between: a vibrato smears the higher
/// ones into what lies between them.
const BETWEEN_HARMONICS: usize = 6;

/// The weight of each sample of a window, so that what the window cuts does
/// not leak into the frequencies around it.
pub(crate) fn hann(length: usize) -> Vec<f32> {
    (0..length)
        .map(|n| 0.5 - 0.5 * (TAU * n as f32 / length.max(1) as f32).cos())
        .collect()
}

/// The size of `window`'s content at `frequency`.
fn magnitude(window: &[f32], weight: &[f32], frequency: f32, rate: f32) -> f32 {
    let step = TAU * frequency / rate;
    let (mut re, mut im) = (0.0f32, 0.0f32);
    for (n, (sample, weight)) in window.iter().zip(weight).enumerate() {
        let value = sample * weight;
        let angle = step * n as f32;
        re += value * angle.cos();
        im -= value * angle.sin();
    }
    re.hypot(im)
}

/// Whether `window`, heard at pitch `pitch` (Hz), is one voice.
pub(crate) fn is_single_voice(window: &[f32], weight: &[f32], pitch: f32, rate: f32) -> bool {
    if !(pitch.is_finite() && pitch > 0.0 && rate > 0.0) || window.len() != weight.len() {
        return false;
    }
    let reach = rate * 0.45;
    let count = HARMONICS.min((reach / pitch) as usize);
    if count < 3 {
        // Too high to hold three multiples: nothing to compare.
        return true;
    }
    let harmonic: Vec<f32> = (1..=count)
        .map(|h| magnitude(window, weight, pitch * h as f32, rate))
        .collect();
    let strongest = harmonic.iter().copied().fold(0.0f32, f32::max);
    // Written so that a sound with no energy, or one that is not a number,
    // is not a voice.
    let sounds = strongest > 0.0 && strongest.is_finite();
    if !sounds {
        return false;
    }
    if harmonic[..2].iter().copied().fold(0.0f32, f32::max) < strongest * ROOT_SUPPORT {
        return false;
    }
    if pitch < LOWEST_FOR_BETWEEN {
        return true;
    }
    let mut between = 0.0f32;
    for h in 1..count.min(BETWEEN_HARMONICS) {
        for part in [0.25, 0.5, 0.75] {
            let at = pitch * (h as f32 + part);
            between = between.max(magnitude(window, weight, at, rate));
        }
    }
    between <= strongest * BETWEEN
}
