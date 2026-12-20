//! Rendering of the audio clips of a prepared source into a block.

use super::*;

impl PreparedPlaybackSource {
    /// Render this resident source into a caller-owned channel buffer.
    /// Channel processing remains outside this type.
    pub fn render_audio(
        &self,
        output: &mut [f32],
        pos: u64,
        frames: usize,
        channels: usize,
        loop_region: Option<(u64, u64)>,
    ) -> bool {
        self.render_audio_of(None, output, pos, frames, channels, loop_region)
    }

    /// [`Self::render_audio`] for one clip alone, or all of them.
    pub(crate) fn render_audio_of(
        &self,
        only: Option<foniq_core::id::ClipId>,
        output: &mut [f32],
        pos: u64,
        frames: usize,
        channels: usize,
        loop_region: Option<(u64, u64)>,
    ) -> bool {
        output.fill(0.0);
        let mut rendered_any = false;
        // Only a block reaching the loop end wraps: a playhead already past
        // it plays on, as the transport does.
        let loop_region = loop_region.filter(|&(_, end)| pos < end);
        let block_crosses_loop = matches!(
            loop_region,
            Some((start, end)) if end > start
                && pos < end
                && pos.saturating_add(frames as u64) > end
        );

        let auditioning = self.clips.iter().any(|clip| clip.audition);
        for clip in &self.clips {
            if clip.muted {
                continue;
            }
            let silent = match only {
                Some(only) => only != clip.id,
                None => clip.audition != auditioning,
            };
            if silent {
                continue;
            }
            if !block_crosses_loop && !clip.is_active(pos, frames as u64) {
                continue;
            }
            let audio_channels = clip.audio.num_channels();
            let timeline = clip.timeline();
            let source_end = clip.warp_markers.source_end(timeline.content_end(
                clip.source_offset,
                clip.audio.num_frames() as u64,
                &clip.warp_markers,
            )) as usize;
            let identity_timeline_end = clip
                .duration
                .min((clip.audio.num_frames() as u64).saturating_sub(clip.source_offset));
            let warp_timeline_end = clip.warp_markers.timeline_end(identity_timeline_end);
            let mut clip_rendered = false;
            let mut previous_source: Option<f64> = None;
            let mut previous_step = f64::INFINITY;
            for frame in 0..frames {
                let global_frame = apply_loop_wrap(pos + frame as u64, loop_region);
                if global_frame < clip.position || global_frame >= clip.end_position() {
                    continue;
                }
                let (clip_frame, source_frame) =
                    clip.read_position(global_frame - clip.position, timeline, warp_timeline_end);
                let fade_gain = clip.fades.gain_at(clip_frame, clip.duration)
                    * clip.gain_envelope.gain_at(clip_frame, clip.duration);
                // Source frames stepped per output frame, which widens the
                // interpolation filter when the Clip plays faster. The first
                // frame of a block looks one ahead, so a block never starts
                // at another cutoff than the one before it ended.
                let step = match previous_source {
                    Some(previous) => (source_frame - previous).abs(),
                    None => {
                        let (_, next) = clip.read_position(
                            global_frame + 1 - clip.position,
                            timeline,
                            warp_timeline_end,
                        );
                        (next - source_frame).abs()
                    }
                };
                previous_source = Some(source_frame);
                // A loop wrap or a jump is not a speed: it is told from one by
                // being larger than the step just before it.
                let steady = if step.is_finite() && step <= 16.0 {
                    step.min(previous_step)
                } else {
                    1.0
                };
                previous_step = step;
                let step = steady;
                let window = foniq_core::sinc::FilterWindow::new(source_frame, step);
                let read = |channel: usize| match &window {
                    Some(window) => clip.audio.sample_filtered(channel, window),
                    None => clip.audio.sample_sinc(channel, source_frame),
                };
                for ch in 0..channels {
                    let sample = if source_frame >= source_end as f64 {
                        0.0
                    } else if ch < audio_channels {
                        read(ch)
                    } else if audio_channels > 0 {
                        read(audio_channels - 1)
                    } else {
                        0.0
                    };
                    output[frame * channels + ch] += sample * clip.linear_gain * fade_gain;
                }
                clip_rendered = true;
            }
            rendered_any |= clip_rendered;
        }
        rendered_any
    }
}
