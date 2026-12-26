//! The length a warped clip takes at the project tempo, and the stretch a
//! saved warped clip needs again when its project opens.

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::clip_stretch::ClipStretch;

/// Deterministic warped length for a clip: the naive proportional
/// length snapped to the nearest whole bar at the project tempo when
/// the naive result lands close to an integer bar count.
///
/// Real drum loops almost always carry a trailing pickup (the "and"
/// before beat 1 of the next bar) for crossfade purposes. A naive
/// proportional warp preserves that pickup, which then leaks past the
/// arrangement loop boundary and sounds like a double beat. Snapping
/// to the nearest bar trims / extends the clip so a "1 bar" loop
/// plays as exactly one bar at the project tempo.
///
/// The 0.25-bar guard means we only snap when the source is plausibly
/// "about N bars"; a 1.5-bar clip stays at 1.5 bars rather than being
/// aggressively remapped.
pub fn warp_target_frames(
    source_frames: usize,
    sample_rate: f64,
    clip_bpm: f64,
    project_bpm: f64,
) -> usize {
    // Same number of beats at a different tempo:
    //   source_frames = beats * 60 / clip_bpm * sample_rate
    //   target_frames = beats * 60 / project_bpm * sample_rate
    //   => target / source = clip_bpm / project_bpm
    let naive_ratio = clip_bpm / project_bpm;
    let naive_target = source_frames as f64 * naive_ratio;

    let bar_samples = 4.0 * 60.0 * sample_rate / project_bpm;
    if bar_samples >= 1.0 {
        let naive_bars = naive_target / bar_samples;
        if naive_bars >= 0.5 {
            let rounded = naive_bars.round();
            if (naive_bars - rounded).abs() < 0.25 {
                return (rounded * bar_samples).round() as usize;
            }
        }
    }
    naive_target as usize
}

/// Regenerate the stretched audio a saved warped clip's geometry
/// refers to. Used on project load: the project file stores the raw
/// source reference plus geometry in warped-sample units, so the
/// stretch has to be re-applied before the clip is handed to the
/// engine. Deterministic: same inputs as the original warp produce
/// the same target length.
pub fn rewarp_for_load(
    raw: &std::sync::Arc<DecodedAudio>,
    clip_bpm: f64,
    warped_to_bpm: f64,
    transpose_semitones: i8,
    stretch: ClipStretch,
) -> Option<std::sync::Arc<DecodedAudio>> {
    if clip_bpm <= 0.0 || warped_to_bpm <= 0.0 {
        return None;
    }
    let source_frames = raw.num_frames();
    if source_frames == 0 {
        return None;
    }
    let sample_rate = raw.sample_rate as f64;
    if sample_rate <= 0.0 {
        return None;
    }
    let target = stretch.frames(warp_target_frames(
        source_frames,
        sample_rate,
        clip_bpm,
        warped_to_bpm,
    ));
    if target == 0 {
        return None;
    }
    let (rendered, _) = crate::stretch_modes::render_stretch(
        raw,
        target,
        f32::from(transpose_semitones),
        stretch.mode(),
    );
    Some(std::sync::Arc::new(rendered))
}
