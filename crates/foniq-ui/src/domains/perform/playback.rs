//! What the engine is given to play a launcher Clip.

use std::sync::Arc;

use foniq_engine::playback_source::{EngineClip, EngineNoteClip, PreparedPlaybackSource};

/// Frames of its audio a warped Clip reads per sample at `samples_per_beat`:
/// above or below 1 while its stretch for that tempo is still being made.
pub(crate) fn stale_stretch_rate(clip: &crate::state::UiClip, samples_per_beat: f64) -> f64 {
    let Some(stretched_bpm) = clip.warped_to_bpm.filter(|_| clip.warped) else {
        return 1.0;
    };
    let stretched_spb = f64::from(clip.audio.sample_rate) * 60.0 / stretched_bpm;
    let rate = stretched_spb / samples_per_beat;
    if rate.is_finite() && rate > 0.0 && (rate - 1.0).abs() > 1e-6 {
        rate
    } else {
        1.0
    }
}

/// The engine's copy of a track's Clips. A launcher Clip passes the tempo it
/// plays at, so a warped Clip still waiting for its new stretch plays on its
/// beats.
pub(super) fn prepare_track_source(
    content: Option<&crate::state::TrackTimelineContent>,
    samples_per_beat: Option<f64>,
) -> PreparedPlaybackSource {
    let clips = content
        .into_iter()
        .flat_map(|content| content.clips.iter())
        .map(|clip| EngineClip {
            gain_envelope: clip.gain_envelope.clone(),
            muted: clip.muted,
            tempo_rate: samples_per_beat.map_or(1.0, |spb| stale_stretch_rate(clip, spb)),
            follows_tempo: samples_per_beat.is_some() && clip.warped,
            audition: false,
            id: clip.id,
            audio: Arc::clone(&clip.audio),
            position: clip.position,
            source_offset: clip.source_offset,
            start_marker: clip.start_marker,
            duration: clip.duration,
            loop_enabled: clip.loop_enabled,
            loop_start: clip.loop_start,
            loop_end: clip.loop_end,
            linear_gain: clip.gain_db.linear(),
            fades: clip.fades.clamped_to(clip.duration),
            playback_direction: clip.playback_direction,
            warp_markers: clip.warp_markers.clone(),
        })
        .collect();
    let note_clips = content
        .into_iter()
        .flat_map(|content| content.note_clips.iter())
        .map(|clip| {
            let mut prepared = EngineNoteClip::new(
                clip.id,
                clip.position_beats,
                clip.duration_beats,
                clip.notes.clone(),
                clip.start_marker_beats,
                clip.loop_enabled,
                clip.loop_start_beats,
                clip.loop_end_beats,
                clip.groove_grid,
            );
            prepared.muted = clip.muted;
            prepared.controllers = clip.controllers.clone();
            prepared
        })
        .collect();
    let automation = content
        .map(|content| content.automation.clone())
        .unwrap_or_default();

    PreparedPlaybackSource::new(clips, note_clips, automation)
}
