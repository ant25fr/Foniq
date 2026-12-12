//! Audio Clip Inspector edits and asynchronous Transpose render lifecycle.

use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::clip_stretch::ClipStretch;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::track::{ClipGainDb, ClipPlaybackDirection, ClipTranspose};
use foniq_engine::commands::EngineCommand;

use crate::message::ClipTransposeSuccess;
use crate::state::{
    ArrangementSelection, AudioClipFadeEdge, AudioClipInspectorField, AudioClipRotaryField,
    TimelineEditorState, UiClip,
};

use super::{ArrangementAction, ClipRenderedGeometry, ClipTransposeRenderRequest, EngineHandle};

fn rendered_geometry(clip: &UiClip) -> ClipRenderedGeometry {
    ClipRenderedGeometry {
        source_offset: clip.source_offset,
        start_marker: clip.start_marker,
        duration: clip.duration,
        loop_start: clip.loop_start,
        loop_end: clip.loop_end,
    }
}

fn transpose_request(track_id: TrackId, clip: &UiClip) -> ClipTransposeRenderRequest {
    let source_audio = clip
        .original_audio
        .clone()
        .unwrap_or_else(|| Arc::clone(&clip.audio));
    ClipTransposeRenderRequest {
        track_id,
        clip_id: clip.id,
        source_audio,
        target_frames: clip.audio.num_frames(),
        transpose: clip.transpose,
        stretch: clip.stretch,
        expected_warped: clip.warped,
        expected_audio: Arc::clone(&clip.audio),
        expected_geometry: None,
        geometry: None,
    }
}

/// The frames the source lasts before any stretch: its own, or the tempo
/// matched ones when `warped`.
fn natural_frames(clip: &UiClip, source: &DecodedAudio, warped: bool) -> usize {
    match (warped, clip.original_bpm, clip.warped_to_bpm) {
        (true, Some(clip_bpm), Some(project_bpm)) => crate::warp::warp_target_frames(
            source.num_frames(),
            f64::from(source.sample_rate),
            clip_bpm,
            project_bpm,
        ),
        _ => source.num_frames(),
    }
}

impl UiClip {
    /// The stretch the Clip's present length comes from. Until a render
    /// arrives this is not yet the one asked for, and a handle grabbed
    /// meanwhile counts from the length it is drawn at.
    pub(crate) fn shown_stretch(&self) -> ClipStretch {
        let source = self.original_audio.as_deref().unwrap_or(&self.audio);
        let natural = natural_frames(self, source, self.warped);
        let frames = self.audio.num_frames();
        if natural == 0 || self.stretch.frames(natural).abs_diff(frames) <= 1 {
            return self.stretch;
        }
        self.stretch
            .with_ratio((frames as f64 / natural as f64) as f32)
    }
}

/// A render giving `clip` the length its timing asks for: the source's, or the
/// warped one when `warped`, then stretched. The Clip's bounds follow.
fn resize_request(track_id: TrackId, clip: &UiClip, warped: bool) -> ClipTransposeRenderRequest {
    let source_audio = clip
        .original_audio
        .clone()
        .unwrap_or_else(|| Arc::clone(&clip.audio));
    let target = clip
        .stretch
        .frames(natural_frames(clip, &source_audio, warped));
    let ratio = target as f64 / clip.audio.num_frames().max(1) as f64;
    let limit = target as u64;
    let scale = |frames: u64| (frames as f64 * ratio).round() as u64;
    let source_offset = scale(clip.source_offset).min(limit);
    let source_end = scale(clip.source_end()).min(limit).max(source_offset);
    // A looped Clip repeats past its sample, so its length simply scales.
    let duration = if clip.loop_enabled {
        scale(clip.duration)
    } else {
        source_end - source_offset
    };
    ClipTransposeRenderRequest {
        track_id,
        clip_id: clip.id,
        source_audio,
        target_frames: target,
        transpose: clip.transpose,
        stretch: clip.stretch,
        expected_warped: warped,
        expected_audio: Arc::clone(&clip.audio),
        expected_geometry: Some(rendered_geometry(clip)),
        geometry: Some(ClipRenderedGeometry {
            source_offset,
            start_marker: scale(clip.start_marker).min(limit.saturating_sub(1)),
            duration,
            loop_start: scale(clip.loop_start).min(limit),
            loop_end: scale(clip.loop_end).min(limit),
        }),
    }
}

pub(super) fn clear_warp_request(
    track_id: TrackId,
    clip: &UiClip,
) -> Option<ClipTransposeRenderRequest> {
    clip.original_audio.as_ref()?;
    Some(resize_request(track_id, clip, false))
}

/// The render of a new Transpose. While a stretch is still `pending`, the
/// Clip's audio has not its new length yet, so this render brings both.
fn retranspose_request(
    track_id: TrackId,
    clip: &UiClip,
    pending: bool,
) -> ClipTransposeRenderRequest {
    if pending {
        resize_request(track_id, clip, clip.warped)
    } else {
        transpose_request(track_id, clip)
    }
}

impl TimelineEditorState {
    /// A render that failed leaves its Clip as it was: nothing waits for it.
    pub fn forget_clip_render(&mut self, clip_id: ClipId) {
        self.audio_clip_pending_stretch.remove(&clip_id);
    }

    /// Whether a Clip's new length is still rendering.
    pub fn renders_stretch(&self) -> bool {
        !self.audio_clip_pending_stretch.is_empty()
    }

    pub fn apply_clip_transpose_success(
        &mut self,
        engine: &mut impl EngineHandle,
        track_id: TrackId,
        clip_id: ClipId,
        success: ClipTransposeSuccess,
    ) -> ArrangementAction {
        let mut action = ArrangementAction::default();
        let Some(clip) = self
            .find_content(track_id)
            .and_then(|content| content.clips.iter().find(|clip| clip.id == clip_id))
        else {
            return action;
        };
        if clip.transpose != success.transpose || clip.stretch != success.stretch {
            // Undo or Redo gave the Clip another stretch while its length
            // was rendering: render that one, so the length follows the
            // percentage shown.
            if success.geometry.is_some() && self.audio_clip_pending_stretch.contains(&clip_id) {
                action.transpose_render = Some(resize_request(track_id, clip, clip.warped));
            }
            return action;
        }
        let stale_audio = !Arc::ptr_eq(&clip.audio, &success.expected_audio);
        let stale_geometry = success
            .expected_geometry
            .is_some_and(|expected| rendered_geometry(clip) != expected);
        if clip.warped != success.expected_warped || stale_audio || stale_geometry {
            action.transpose_render = Some(if success.geometry.is_some() {
                resize_request(track_id, clip, clip.warped)
            } else {
                transpose_request(track_id, clip)
            });
            action.status = Some("Refreshing Clip render after a newer edit...".into());
            return action;
        }
        if success.geometry.is_some() {
            self.unlink_crossfades_for_clip(engine, track_id, clip_id);
        }
        let Some(clip) = self
            .find_content_mut(track_id)
            .and_then(|content| content.clips.iter_mut().find(|clip| clip.id == clip_id))
        else {
            return action;
        };
        let previous_audio_frames = clip.audio.num_frames().max(1);
        let previous_mapping_end = clip.warp_timeline_end().max(1);
        clip.audio = Arc::clone(&success.audio);
        let replaces_geometry = success.geometry.is_some();
        if let Some(geometry) = success.geometry {
            let marker_ratio = success.audio.num_frames() as f64 / previous_audio_frames as f64;
            clip.transient_markers
                .scale_source_frames(marker_ratio, success.audio.num_frames() as u64);
            clip.fades = clip.fades.scaled(clip.duration, geometry.duration);
            clip.source_offset = geometry.source_offset;
            clip.start_marker = geometry.start_marker;
            clip.duration = geometry.duration;
            clip.loop_start = geometry.loop_start;
            clip.loop_end = geometry.loop_end;
            // Warp Markers keep their place in the resized audio.
            let frames = success.audio.num_frames() as u64;
            let mapping_end = geometry
                .duration
                .min(frames.saturating_sub(geometry.source_offset));
            clip.warp_markers.scale_frames(
                marker_ratio,
                mapping_end as f64 / previous_mapping_end as f64,
                frames,
                mapping_end,
            );
            engine.send(EngineCommand::SetClipWarpMarkers {
                track_id,
                clip_id,
                warp_markers: clip.warp_markers.clone(),
            });
            engine.send(EngineCommand::ReplaceClipAudio {
                track_id,
                clip_id,
                audio: Arc::clone(&success.audio),
                duration: geometry.duration,
                source_offset: geometry.source_offset,
                start_marker: geometry.start_marker,
                loop_start: geometry.loop_start,
                loop_end: geometry.loop_end,
            });
            engine.send(EngineCommand::SetClipFades {
                track_id,
                clip_id,
                fades: clip.fades,
            });
        } else {
            engine.send(EngineCommand::ReplaceClipBuffer {
                track_id,
                clip_id,
                audio: Arc::clone(&success.audio),
            });
        }
        let untouched =
            clip.transpose.semitones() == 0 && !clip.warped && clip.stretch.is_neutral();
        clip.original_audio = if untouched {
            None
        } else {
            Some(success.source_audio)
        };
        action.status = success.warning.or_else(|| {
            Some(if replaces_geometry {
                format!("Clip length {:.0} %", clip.stretch.percent())
            } else if clip.transpose.semitones() == 0 {
                format!("Stretch mode {}", clip.stretch.mode())
            } else {
                format!("Clip Transpose {:+} st", clip.transpose.semitones())
            })
        });
        if replaces_geometry {
            self.audio_clip_pending_stretch.remove(&clip_id);
            self.discard_audio_clip_inspector_edits_for(clip_id);
        }
        action
    }

    /// Applies a finished render. A Clip a stretch lengthened overwrites what
    /// it now covers on its lane, like any Clip extended there.
    pub(crate) fn apply_clip_render(
        &mut self,
        engine: &mut impl EngineHandle,
        track_id: TrackId,
        clip_id: ClipId,
        success: ClipTransposeSuccess,
        samples_per_beat: f64,
    ) -> ArrangementAction {
        let stretching = self.audio_clip_pending_stretch.contains(&clip_id);
        let duration = |editor: &Self| {
            let content = editor.find_content(track_id)?;
            let clip = content.clips.iter().find(|clip| clip.id == clip_id)?;
            Some(clip.duration)
        };
        let before = duration(self);
        let action = self.apply_clip_transpose_success(engine, track_id, clip_id, success);
        if stretching && duration(self) > before {
            let placed = [ArrangementSelection::AudioClip { track_id, clip_id }];
            self.overwrite_under(engine, &placed, samples_per_beat);
        }
        action
    }

    /// Give a Clip another stretch, length or mode, and render it; nothing
    /// when unchanged.
    pub(super) fn set_clip_stretch(
        &mut self,
        engine: &mut impl EngineHandle,
        track_id: TrackId,
        clip_id: ClipId,
        stretch: ClipStretch,
    ) -> ArrangementAction {
        let mut action = ArrangementAction::default();
        self.audio_clip_inspector_edits
            .remove(&(clip_id, AudioClipInspectorField::Stretch));
        let Some(previous) = self.find_content(track_id).and_then(|content| {
            let clip = content.clips.iter().find(|clip| clip.id == clip_id)?;
            Some(clip.stretch)
        }) else {
            return action;
        };
        if previous == stretch {
            return action;
        }
        // Another mode alone keeps the length, and so the crossfades.
        let resizes = previous.ratio() != stretch.ratio()
            || self.audio_clip_pending_stretch.contains(&clip_id);
        if resizes {
            self.unlink_crossfades_for_clip(engine, track_id, clip_id);
        }
        let Some(clip) = self
            .find_content_mut(track_id)
            .and_then(|content| content.clips.iter_mut().find(|clip| clip.id == clip_id))
        else {
            return action;
        };
        clip.stretch = stretch;
        action.mark_dirty = true;
        // A Clip playing its source as it is has nothing to render again.
        let untouched = clip.transpose.semitones() == 0 && !clip.warped && stretch.is_neutral();
        if !resizes && untouched {
            action.status = Some(format!("Stretch mode {}", stretch.mode()));
            return action;
        }
        let request = if resizes {
            resize_request(track_id, clip, clip.warped)
        } else {
            transpose_request(track_id, clip)
        };
        clip.original_audio = Some(Arc::clone(&request.source_audio));
        if resizes {
            self.audio_clip_pending_stretch.insert(clip_id);
        }
        action.transpose_render = Some(request);
        action.status = Some(format!(
            "Stretching Clip to {:.0} % ({})...",
            stretch.percent(),
            stretch.mode()
        ));
        action
    }

    pub(super) fn commit_audio_clip_inspector_field(
        &mut self,
        engine: &mut impl EngineHandle,
        track_id: TrackId,
        clip_id: ClipId,
        field: AudioClipInspectorField,
    ) -> ArrangementAction {
        let mut action = ArrangementAction::default();
        let Some(text) = self
            .audio_clip_inspector_edits
            .get(&(clip_id, field))
            .map(|text| text.trim().replace(',', "."))
        else {
            return action;
        };
        match field {
            AudioClipInspectorField::FadeIn => {
                let edge = AudioClipFadeEdge::In;
                return self.commit_fade_seconds(engine, track_id, clip_id, edge, &text);
            }
            AudioClipInspectorField::FadeOut => {
                let edge = AudioClipFadeEdge::Out;
                return self.commit_fade_seconds(engine, track_id, clip_id, edge, &text);
            }
            AudioClipInspectorField::Stretch => {
                let typed = text.trim().trim_end_matches('%').trim().replace(',', ".");
                let range = (ClipStretch::MIN * 100.0)..=(ClipStretch::MAX * 100.0);
                let Some(percent) = typed
                    .parse::<f32>()
                    .ok()
                    .filter(|percent| range.contains(percent))
                else {
                    action.status = Some(format!(
                        "Stretch must be {:.0} to {:.0} %",
                        range.start(),
                        range.end()
                    ));
                    return action;
                };
                let Some(current) = self.find_content(track_id).and_then(|content| {
                    let clip = content.clips.iter().find(|clip| clip.id == clip_id)?;
                    Some(clip.stretch)
                }) else {
                    return action;
                };
                let stretch = current.with_ratio(percent / 100.0);
                return self.set_clip_stretch(engine, track_id, clip_id, stretch);
            }
            AudioClipInspectorField::SourceStart | AudioClipInspectorField::SourceEnd => {
                self.unlink_crossfades_for_clip(engine, track_id, clip_id);
            }
            _ => {}
        }
        let pending = self.audio_clip_pending_stretch.contains(&clip_id);
        let Some(clip) = self
            .find_content_mut(track_id)
            .and_then(|content| content.clips.iter_mut().find(|clip| clip.id == clip_id))
        else {
            self.discard_audio_clip_inspector_edits_for(clip_id);
            action.status = Some("Audio Clip is no longer available".into());
            return action;
        };

        let source_frames = clip.audio.num_frames() as u64;
        let sample_rate = u64::from(clip.audio.sample_rate.max(1));
        let seconds_to_frames = |seconds: f64| -> Option<u64> {
            (seconds.is_finite() && seconds >= 0.0)
                .then(|| (seconds * sample_rate as f64).round() as u64)
        };
        let format_seconds = |frames: u64| frames as f64 / sample_rate as f64;

        match field {
            AudioClipInspectorField::Gain => {
                let Some(gain) = text.parse::<f32>().ok().and_then(ClipGainDb::new) else {
                    action.status = Some(format!(
                        "Clip Gain must be {:.0} to +{:.0} dB",
                        ClipGainDb::MIN,
                        ClipGainDb::MAX
                    ));
                    return action;
                };
                clip.gain_db = gain;
                engine.send(EngineCommand::SetClipGain {
                    track_id,
                    clip_id,
                    linear_gain: gain.linear(),
                });
                action.status = Some(format!("Clip Gain {:+.1} dB", gain.db()));
            }
            AudioClipInspectorField::FadeIn | AudioClipInspectorField::FadeOut => {
                unreachable!("fades are committed above")
            }
            AudioClipInspectorField::Stretch => unreachable!("a stretch is committed above"),
            AudioClipInspectorField::SourceBpm => {
                let Some(bpm) = text
                    .parse::<f64>()
                    .ok()
                    .filter(|bpm| bpm.is_finite() && *bpm > 0.0 && *bpm < 1_000.0)
                else {
                    action.status = Some("Source BPM must be between 0 and 1000".into());
                    return action;
                };
                clip.original_bpm = Some(bpm);
                if clip.warped {
                    action.warp_refresh = Some((track_id, clip_id));
                }
                action.status = Some(format!("Source tempo {bpm:.1} BPM"));
            }
            AudioClipInspectorField::SourceStart | AudioClipInspectorField::SourceEnd => {
                let Some(value) = text.parse::<f64>().ok().and_then(seconds_to_frames) else {
                    action.status =
                        Some("Source boundary must be a positive time in seconds".into());
                    return action;
                };
                let current_end = clip.source_end().min(source_frames);
                let (new_start, new_end) = match field {
                    AudioClipInspectorField::SourceStart => (value, current_end),
                    AudioClipInspectorField::SourceEnd => (clip.source_offset, value),
                    _ => unreachable!(),
                };
                if new_start >= new_end || new_end > source_frames {
                    action.status = Some(format!(
                        "Source bounds must stay ordered inside 0.000 to {:.3} s",
                        format_seconds(source_frames)
                    ));
                    return action;
                }
                let (old_duration, old_marker) = (clip.duration, clip.start_marker);
                let old_envelope = clip.gain_envelope.clone();
                clip.source_offset = new_start;
                clip.duration = new_end - new_start;
                let cleared_warp_markers = clip.warp_markers.clear();
                clip.transient_markers
                    .retain_source_range(new_start, new_end);
                clip.clamp_fades_to_clip();
                clip.clamp_start_to_source();
                clip.fit_loop_region_to_source();
                // The envelope stays on the sound: it moves with the frame
                // the Clip now opens on, the far end when reversed.
                if old_duration > 0 {
                    let moved = match clip.playback_direction {
                        ClipPlaybackDirection::Forward => {
                            clip.start_marker as f64 - old_marker as f64
                        }
                        ClipPlaybackDirection::Reverse => current_end as f64 - new_end as f64,
                    };
                    let from = moved / old_duration as f64;
                    let to = from + clip.duration as f64 / old_duration as f64;
                    clip.gain_envelope = old_envelope.segment(from as f32, to as f32);
                }
                engine.send(clip.bounds_command(track_id));
                if clip.gain_envelope != old_envelope {
                    engine.send(EngineCommand::SetClipGainEnvelope {
                        track_id,
                        clip_id,
                        envelope: clip.gain_envelope.clone(),
                    });
                }
                engine.send(EngineCommand::SetClipFades {
                    track_id,
                    clip_id,
                    fades: clip.fades,
                });
                if cleared_warp_markers {
                    engine.send(EngineCommand::SetClipWarpMarkers {
                        track_id,
                        clip_id,
                        warp_markers: Default::default(),
                    });
                }
                engine.send(EngineCommand::SetClipLoop {
                    track_id,
                    clip_id,
                    enabled: clip.loop_enabled,
                    loop_start: clip.loop_start,
                    loop_end: clip.loop_end,
                });
                action.status = Some(if cleared_warp_markers {
                    format!(
                        "Source {:.3} to {:.3} s · Warp Markers cleared",
                        format_seconds(new_start),
                        format_seconds(new_end)
                    )
                } else {
                    format!(
                        "Source {:.3} to {:.3} s",
                        format_seconds(new_start),
                        format_seconds(new_end)
                    )
                });
                if cleared_warp_markers {
                    self.selected_warp_marker = None;
                }
            }
            AudioClipInspectorField::Start => {
                let Some(value) = text.parse::<f64>().ok().and_then(seconds_to_frames) else {
                    action.status = Some("Start must be a positive time in seconds".into());
                    return action;
                };
                if !clip.set_start_marker(value) {
                    let source_end = clip.source_offset.saturating_add(clip.duration);
                    action.status = Some(format!(
                        "Start must be inside {:.3} to {:.3} s and before Loop End",
                        format_seconds(clip.source_offset),
                        format_seconds(source_end)
                    ));
                    return action;
                }
                engine.send(EngineCommand::SetClipStartMarker {
                    track_id,
                    clip_id,
                    start_marker: value,
                });
                action.status = Some(format!("Clip Start {:.3} s", format_seconds(value)));
            }
            AudioClipInspectorField::LoopStart | AudioClipInspectorField::LoopEnd => {
                let Some(value) = text.parse::<f64>().ok().and_then(seconds_to_frames) else {
                    action.status = Some("Loop boundary must be a positive time in seconds".into());
                    return action;
                };
                let clip_end = clip.source_offset.saturating_add(clip.duration);
                let loop_limit = clip.loop_content_end();
                let (new_start, new_end) = match field {
                    AudioClipInspectorField::LoopStart => {
                        let end = if clip.loop_end > value && clip.loop_end <= loop_limit {
                            clip.loop_end
                        } else {
                            clip_end
                        };
                        (value, end)
                    }
                    AudioClipInspectorField::LoopEnd => {
                        let start =
                            if clip.loop_start >= clip.source_offset && clip.loop_start < value {
                                clip.loop_start
                            } else {
                                clip.source_offset
                            };
                        (start, value)
                    }
                    _ => unreachable!(),
                };
                if (new_start, new_end) != (clip.loop_start, clip.loop_end)
                    && !clip.set_loop_region(new_start, new_end)
                {
                    action.status = Some(format!(
                        "Loop bounds must stay ordered inside {:.3} to {:.3} s",
                        format_seconds(clip.source_offset),
                        format_seconds(loop_limit)
                    ));
                    return action;
                }
                engine.send(EngineCommand::SetClipLoop {
                    track_id,
                    clip_id,
                    enabled: clip.loop_enabled,
                    loop_start: new_start,
                    loop_end: new_end,
                });
                action.status = Some(format!(
                    "Loop {:.3} to {:.3} s",
                    format_seconds(new_start),
                    format_seconds(new_end)
                ));
            }
            AudioClipInspectorField::Transpose => {
                let Some(semitones) = text
                    .parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite())
                    .map(|value| value.round())
                    .filter(|value| {
                        (f64::from(ClipTranspose::MIN)..=f64::from(ClipTranspose::MAX))
                            .contains(value)
                    })
                    .map(|value| value as i8)
                else {
                    action.status = Some(format!(
                        "Transpose must be {} to +{} semitones",
                        ClipTranspose::MIN,
                        ClipTranspose::MAX
                    ));
                    return action;
                };
                if semitones == clip.transpose.semitones() {
                    self.audio_clip_inspector_edits.remove(&(clip_id, field));
                    self.audio_clip_transpose_debounce.remove(&clip_id);
                    return action;
                }
                clip.transpose = ClipTranspose::new(semitones);
                let request = retranspose_request(track_id, clip, pending);
                clip.original_audio = Some(Arc::clone(&request.source_audio));
                action.transpose_render = Some(request);
                action.status = Some(format!("Transposing Clip {semitones:+} st..."));
            }
        }
        self.audio_clip_inspector_edits.remove(&(clip_id, field));
        if field == AudioClipInspectorField::Transpose {
            self.audio_clip_transpose_debounce.remove(&clip_id);
        }
        action.mark_dirty = true;
        action
    }

    /// A fade typed in seconds is the same edit as its handle, crossfade
    /// links included.
    fn commit_fade_seconds(
        &mut self,
        engine: &mut impl EngineHandle,
        track_id: TrackId,
        clip_id: ClipId,
        edge: AudioClipFadeEdge,
        text: &str,
    ) -> ArrangementAction {
        let field = match edge {
            AudioClipFadeEdge::In => AudioClipInspectorField::FadeIn,
            AudioClipFadeEdge::Out => AudioClipInspectorField::FadeOut,
        };
        let Some(clip) = self
            .find_content(track_id)
            .and_then(|content| content.clips.iter().find(|clip| clip.id == clip_id))
        else {
            self.discard_audio_clip_inspector_edits_for(clip_id);
            return ArrangementAction {
                status: Some("Audio Clip is no longer available".into()),
                ..ArrangementAction::default()
            };
        };
        let sample_rate = f64::from(clip.audio.sample_rate.max(1));
        let current = match edge {
            AudioClipFadeEdge::In => clip.fades.fade_in_frames(),
            AudioClipFadeEdge::Out => clip.fades.fade_out_frames(),
        };
        let Some(seconds) = text
            .parse::<f64>()
            .ok()
            .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
        else {
            return ArrangementAction {
                status: Some("Fade length must be a positive time in seconds".into()),
                ..ArrangementAction::default()
            };
        };
        self.audio_clip_inspector_edits.remove(&(clip_id, field));
        // The field shows milliseconds: entering what it shows changes nothing.
        if format!("{seconds:.3}") == format!("{:.3}", current as f64 / sample_rate) {
            return ArrangementAction::default();
        }
        let frames = (seconds * sample_rate).round() as u64;
        let mut action = self.set_audio_clip_fade(engine, track_id, clip_id, edge, frames);
        if let Some(clip) = self
            .find_content(track_id)
            .and_then(|content| content.clips.iter().find(|clip| clip.id == clip_id))
        {
            action.status = Some(format!(
                "Clip fades {:.3} s in, {:.3} s out",
                clip.fades.fade_in_frames() as f64 / sample_rate,
                clip.fades.fade_out_frames() as f64 / sample_rate
            ));
        }
        action
    }

    pub(super) fn set_audio_clip_rotary_value(
        &mut self,
        engine: &mut impl EngineHandle,
        track_id: TrackId,
        clip_id: ClipId,
        field: AudioClipRotaryField,
        value: f32,
    ) -> ArrangementAction {
        let mut action = ArrangementAction::default();
        let pending = self.audio_clip_pending_stretch.contains(&clip_id);
        let Some(clip) = self
            .find_content_mut(track_id)
            .and_then(|content| content.clips.iter_mut().find(|clip| clip.id == clip_id))
        else {
            action.status = Some("Audio Clip is no longer available".into());
            return action;
        };
        let edge = match field {
            AudioClipRotaryField::FadeIn => Some(AudioClipFadeEdge::In),
            AudioClipRotaryField::FadeOut => Some(AudioClipFadeEdge::Out),
            AudioClipRotaryField::Gain | AudioClipRotaryField::Transpose => None,
        };
        if let Some(edge) = edge {
            if !value.is_finite() {
                return action;
            }
            // The same edit as the timeline handle, crossfade links included.
            let frames = AudioClipRotaryField::fade_frames_at(value, clip.duration);
            return self.set_audio_clip_fade(engine, track_id, clip_id, edge, frames);
        }
        match field {
            AudioClipRotaryField::FadeIn | AudioClipRotaryField::FadeOut => unreachable!(),
            AudioClipRotaryField::Gain => {
                let Some(gain) = ClipGainDb::new(value).filter(|gain| *gain != clip.gain_db) else {
                    return action;
                };
                clip.gain_db = gain;
                engine.send(EngineCommand::SetClipGain {
                    track_id,
                    clip_id,
                    linear_gain: gain.linear(),
                });
                action.status = Some(format!("Clip Gain {:+.1} dB", gain.db()));
            }
            AudioClipRotaryField::Transpose => {
                let semitones = value
                    .round()
                    .clamp(f32::from(ClipTranspose::MIN), f32::from(ClipTranspose::MAX))
                    as i8;
                if semitones == clip.transpose.semitones() {
                    self.audio_clip_inspector_edits
                        .remove(&(clip_id, field.inspector_field()));
                    self.audio_clip_transpose_debounce.remove(&clip_id);
                    return action;
                }
                clip.transpose = ClipTranspose::new(semitones);
                let request = retranspose_request(track_id, clip, pending);
                clip.original_audio = Some(Arc::clone(&request.source_audio));
                action.transpose_render = Some(request);
                action.status = Some(format!("Transposing Clip {semitones:+} st..."));
            }
        }
        self.audio_clip_inspector_edits
            .remove(&(clip_id, field.inspector_field()));
        self.audio_clip_transpose_debounce.remove(&clip_id);
        action.mark_dirty = true;
        action
    }

    pub(super) fn preview_audio_clip_rotary_value(
        &mut self,
        track_id: TrackId,
        clip_id: ClipId,
        field: AudioClipRotaryField,
        value: f32,
    ) -> ArrangementAction {
        let mut action = ArrangementAction::default();
        if field != AudioClipRotaryField::Transpose {
            return action;
        }
        let semitones = value
            .round()
            .clamp(f32::from(ClipTranspose::MIN), f32::from(ClipTranspose::MAX))
            as i8;
        self.audio_clip_inspector_edits.insert(
            (clip_id, AudioClipInspectorField::Transpose),
            semitones.to_string(),
        );
        let revision = self
            .audio_clip_transpose_debounce
            .entry(clip_id)
            .and_modify(|revision| *revision = revision.wrapping_add(1))
            .or_insert(1);
        action.transpose_debounce = Some((track_id, clip_id, semitones, *revision));
        action
    }
}
