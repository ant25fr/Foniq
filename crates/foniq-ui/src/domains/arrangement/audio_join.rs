//! Join selected Audio Clips into one Clip holding their consolidated audio.

use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::track::MediaSourceRef;
use foniq_engine::commands::EngineCommand;

use super::{ArrangementAction, EngineHandle};
use crate::state::{ArrangementSelection, TimelineEditorState, UiClip};

/// Audio Clips to join, sorted by position, as they were when Join was asked.
#[derive(Debug, Clone)]
pub struct AudioJoinRequest {
    pub track_id: TrackId,
    pub clips: Vec<UiClip>,
}

impl PartialEq for AudioJoinRequest {
    fn eq(&self, other: &Self) -> bool {
        self.track_id == other.track_id
            && self.clips.len() == other.clips.len()
            && self
                .clips
                .iter()
                .zip(&other.clips)
                .all(|(a, b)| unchanged_since(a, b))
    }
}

/// Whether `clip` is still `original` as far as joining it is concerned.
fn unchanged_since(clip: &UiClip, original: &UiClip) -> bool {
    clip.id == original.id
        && clip.position == original.position
        && clip.muted == original.muted
        && clip.has_same_audible_geometry(original)
}

/// Joined audio and the Project Media it was staged as.
#[derive(Debug, Clone)]
pub struct PreparedAudioJoin {
    pub joined: JoinedAudio,
    pub source: MediaSourceRef,
}

/// The audible result of joining Audio Clips, laid out from the first Clip.
#[derive(Debug, Clone)]
pub struct JoinedAudio {
    pub position: u64,
    pub duration: u64,
    pub loop_enabled: bool,
    /// Every Clip joined was switched off, so the result is too.
    pub muted: bool,
    pub audio: Arc<DecodedAudio>,
}

/// Consolidates `clips` (sorted by position) into one buffer, including
/// gain, fades and source wrapping for Clips whose visible duration exceeds
/// their loop. A Clip switched off adds nothing, as it plays nothing; when
/// all of them are, their audio is kept and the result stays switched off.
pub fn render_joined_audio(clips: &[UiClip]) -> JoinedAudio {
    let position = clips[0].position;
    let end = clips
        .iter()
        .map(|clip| clip.position.saturating_add(clip.duration))
        .max()
        .unwrap_or(position);
    let duration = end - position;
    // As wide as the widest Clip: a narrower one plays its last channel on
    // the others, as playback does.
    let channels = clips
        .iter()
        .map(|clip| clip.audio.num_channels())
        .max()
        .unwrap_or(0);
    let mut joined: Vec<Vec<f32>> = (0..channels)
        .map(|_| vec![0.0f32; duration as usize])
        .collect();
    let muted = clips.iter().all(|clip| clip.muted);
    for clip in clips.iter().filter(|clip| muted || !clip.muted) {
        let offset = (clip.position - position) as usize;
        let Some(last_channel) = clip.audio.num_channels().checked_sub(1) else {
            continue;
        };
        for (channel, dst) in joined.iter_mut().enumerate() {
            for local in 0..clip.duration {
                let Some(frame) = dst.get_mut(offset + local as usize) else {
                    break;
                };
                // Read between the samples, as playback does: the nearest
                // one would distort a warped Clip.
                let at = clip.source_frame_position_at(local);
                let step = (clip.source_frame_position_at(local + 1) - at).abs();
                // A larger step is a loop wrap, not a speed.
                let speed = if step <= 16.0 { step } else { 1.0 };
                let sample = clip
                    .audio
                    .sample_sinc_at_rate(channel.min(last_channel), at, speed);
                *frame += sample
                    * clip.gain_db.linear()
                    * clip.fades.gain_at(local, clip.duration)
                    * clip.gain_envelope.gain_at(local, clip.duration);
            }
        }
    }
    JoinedAudio {
        position,
        duration,
        loop_enabled: clips.iter().any(|clip| clip.loop_enabled),
        muted,
        audio: Arc::new(DecodedAudio {
            channels: joined,
            sample_rate: clips[0].audio.sample_rate,
        }),
    }
}

impl TimelineEditorState {
    pub(super) fn audio_join_request(
        &self,
        track_id: TrackId,
        selections: &[ArrangementSelection],
    ) -> Option<AudioJoinRequest> {
        let track = self.find_content(track_id)?;
        let mut clips: Vec<UiClip> = selections
            .iter()
            .filter_map(|selection| match selection {
                ArrangementSelection::AudioClip { clip_id, .. } => {
                    track.clips.iter().find(|clip| clip.id == *clip_id).cloned()
                }
                ArrangementSelection::NoteClip { .. } => None,
            })
            .collect();
        if clips.len() < 2 {
            return None;
        }
        // As for note clips: what lies between is joined, not buried.
        let end = |clip: &UiClip| clip.position.saturating_add(clip.duration);
        let from = clips.iter().map(|clip| clip.position).min().unwrap_or(0);
        let to = clips.iter().map(end).max().unwrap_or(0);
        let between: Vec<UiClip> = track
            .clips
            .iter()
            .filter(|clip| clip.position >= from && end(clip) <= to)
            .filter(|clip| clips.iter().all(|chosen| chosen.id != clip.id))
            .cloned()
            .collect();
        clips.extend(between);
        clips.sort_by_key(|clip| clip.position);
        Some(AudioJoinRequest { track_id, clips })
    }

    /// Applies a prepared join unless any original Clip moved, changed or
    /// went away while its audio was being staged.
    pub(super) fn apply_audio_join(
        &mut self,
        engine: &mut impl EngineHandle,
        request: &AudioJoinRequest,
        prepared: PreparedAudioJoin,
    ) -> ArrangementAction {
        let unchanged = self.find_content(request.track_id).is_some_and(|track| {
            request.clips.iter().all(|original| {
                track
                    .clips
                    .iter()
                    .any(|clip| unchanged_since(clip, original))
            })
        });
        if !unchanged {
            return ArrangementAction {
                status: Some("Join cancelled because the Audio Clips changed".to_string()),
                ..ArrangementAction::default()
            };
        }
        let originals: Vec<ClipId> = request.clips.iter().map(|clip| clip.id).collect();
        self.replace_with_joined_clip(engine, request.track_id, &originals, prepared);
        ArrangementAction {
            status: Some("Joined audio clips".to_string()),
            mark_dirty: true,
            ..ArrangementAction::default()
        }
    }

    fn replace_with_joined_clip(
        &mut self,
        engine: &mut impl EngineHandle,
        track_id: TrackId,
        originals: &[ClipId],
        prepared: PreparedAudioJoin,
    ) {
        let PreparedAudioJoin { joined, source } = prepared;
        // The first Clip's colour carries over.
        let color_index = originals.first().and_then(|first| {
            let track = self.find_content(track_id)?;
            track.clips.iter().find(|c| c.id == *first)?.color_index
        });
        for clip_id in originals {
            self.unlink_crossfades_for_clip(engine, track_id, *clip_id);
            engine.send(EngineCommand::RemoveClip(track_id, *clip_id));
            if let Some(track) = self.find_content_mut(track_id) {
                track.clips.retain(|c| c.id != *clip_id);
            }
        }

        let new_id = ClipId::new();
        engine.send(EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: foniq_engine::clip_insertion::PreparedClipInsertion::new()
                .with_muted(joined.muted),
            track_id,
            clip_id: new_id,
            audio: Arc::clone(&joined.audio),
            position: joined.position,
            source_offset: 0,
            start_marker: 0,
            duration: joined.duration,
            loop_enabled: joined.loop_enabled,
            loop_start: 0,
            loop_end: joined.duration,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        });
        if let Some(track) = self.find_content_mut(track_id) {
            track.clips.push(UiClip {
                gain_envelope: Default::default(),
                muted: joined.muted,
                stretch: Default::default(),
                color_index,
                id: new_id,
                name: "Joined".to_string(),
                audio: joined.audio,
                source,
                position: joined.position,
                source_offset: 0,
                start_marker: 0,
                duration: joined.duration,
                loop_enabled: joined.loop_enabled,
                loop_start: 0,
                loop_end: joined.duration,
                gain_db: Default::default(),
                fades: Default::default(),
                playback_direction: Default::default(),
                transient_markers: Default::default(),
                warp_markers: Default::default(),
                transpose: Default::default(),
                original_bpm: None,
                warped: false,
                warped_to_bpm: None,
                original_audio: None,
            });
        }

        self.selected_clips.clear();
        self.selected_clips.insert(ArrangementSelection::AudioClip {
            track_id,
            clip_id: new_id,
        });
    }
}
