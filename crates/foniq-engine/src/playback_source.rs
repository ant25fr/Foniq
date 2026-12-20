//! Resident timeline content that feeds a shared engine channel strip.
//!
//! A playback source contains time-based musical content only. Instruments,
//! effects, sends, gain/pan, mute/solo, meters, and scratch buffers remain on
//! [`EngineTrack`](crate::mixer::EngineTrack), the project-owned channel strip.

use std::cell::Cell;
use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::automation::AutomationLane;
use foniq_core::clip_timeline::{BeatClipTimeline, FrameClipTimeline};
use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::MidiNote;
use foniq_core::perform::GrooveGrid;
use foniq_core::track::{ClipFades, ClipPlaybackDirection, GainEnvelope};
use foniq_core::warp_marker::WarpMarkers;

#[cfg(test)]
thread_local! {
    static AUDIO_THREAD_NOTE_END_LOOKUPS: Cell<usize> = const { Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn reset_audio_thread_note_end_lookups() {
    AUDIO_THREAD_NOTE_END_LOOKUPS.set(0);
}

#[cfg(test)]
pub(crate) fn audio_thread_note_end_lookups() -> usize {
    AUDIO_THREAD_NOTE_END_LOOKUPS.get()
}

/// A resident audio clip on a prepared timeline.
pub struct EngineClip {
    /// Switched off by the user: the clip stays on the timeline, silent.
    pub muted: bool,
    /// A take being listened to: while the track holds any, it plays only
    /// those.
    pub audition: bool,
    pub id: ClipId,
    pub audio: Arc<DecodedAudio>,
    pub position: u64,
    pub source_offset: u64,
    pub start_marker: u64,
    pub duration: u64,
    pub loop_enabled: bool,
    pub loop_start: u64,
    pub loop_end: u64,
    /// Pre-channel scalar resolved on the UI thread from the persisted dB value.
    pub linear_gain: f32,
    pub fades: ClipFades,
    /// The gain drawn along the Clip, applied with its fades.
    pub gain_envelope: GainEnvelope,
    pub playback_direction: ClipPlaybackDirection,
    pub warp_markers: WarpMarkers,
    /// Frames of its audio the Clip reads per sample played: 1, except for a
    /// warped Clip whose new stretch is still being made after a tempo
    /// change. Its old stretch then plays faster or slower, on the beats it
    /// was stretched to, until the new one replaces it. `duration`, the fades
    /// and the loop stay counted in frames of the audio.
    pub tempo_rate: f64,
    /// A warped launcher Clip: when the tempo changes while it plays, the
    /// engine changes its `tempo_rate` so it stays on its beats.
    pub follows_tempo: bool,
}

impl std::fmt::Debug for EngineClip {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EngineClip")
            .field("id", &self.id)
            .field("position", &self.position)
            .field("duration", &self.duration)
            .finish()
    }
}

impl EngineClip {
    pub(crate) fn same_retired_owner(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.audio, &other.audio)
            && std::ptr::eq(self.warp_markers.as_slice(), other.warp_markers.as_slice())
            && self.id == other.id
            && self.position == other.position
            && self.source_offset == other.source_offset
            && self.start_marker == other.start_marker
            && self.duration == other.duration
            && self.loop_enabled == other.loop_enabled
            && self.loop_start == other.loop_start
            && self.loop_end == other.loop_end
            && self.linear_gain == other.linear_gain
            && self.fades == other.fades
            && self.gain_envelope == other.gain_envelope
            && self.playback_direction == other.playback_direction
            && self.tempo_rate.to_bits() == other.tempo_rate.to_bits()
    }

    /// The speed the Clip reads its audio at, kept finite and positive.
    pub fn read_rate(&self) -> f64 {
        if self.tempo_rate.is_finite() && self.tempo_rate > 0.0 {
            self.tempo_rate.clamp(0.125, 8.0)
        } else {
            1.0
        }
    }

    /// Samples the Clip lasts on the timeline.
    pub fn played_duration(&self) -> u64 {
        let rate = self.read_rate();
        if rate == 1.0 {
            self.duration
        } else {
            (self.duration as f64 / rate).round() as u64
        }
    }
    pub fn timeline(&self) -> FrameClipTimeline {
        FrameClipTimeline::new(
            self.start_marker,
            self.loop_start,
            self.loop_end,
            self.duration,
            self.loop_enabled,
        )
    }

    pub fn end_position(&self) -> u64 {
        self.position.saturating_add(self.played_duration())
    }

    pub fn is_active(&self, pos: u64, frames: u64) -> bool {
        let end = pos.saturating_add(frames);
        self.position < end && self.end_position() > pos
    }

    /// The frame of the Clip's own timeline sample `played` reads, and the
    /// source frame it reads there, between two frames at a read rate.
    fn read_position(
        &self,
        played: u64,
        timeline: FrameClipTimeline,
        warp_timeline_end: u64,
    ) -> (u64, f64) {
        let rate = self.read_rate();
        if rate == 1.0 {
            return (
                played,
                self.source_frame_at(played, timeline, warp_timeline_end),
            );
        }
        let exact = played as f64 * rate;
        let frame = (exact.floor() as u64).min(self.duration.saturating_sub(1));
        let here = self.source_frame_at(frame, timeline, warp_timeline_end);
        let next = self.source_frame_at(frame + 1, timeline, warp_timeline_end);
        let fraction = (exact - frame as f64).clamp(0.0, 1.0);
        // Across a loop wrap or a reversed read the next frame is not one on.
        let source = if (next - here).abs() <= 2.0 {
            here + (next - here) * fraction
        } else {
            here
        };
        (frame, source)
    }

    fn source_frame_at(
        &self,
        clip_frame: u64,
        timeline: FrameClipTimeline,
        warp_timeline_end: u64,
    ) -> f64 {
        let timeline_frame = timeline.source_at(
            self.playback_direction
                .map_clip_frame(clip_frame, self.duration),
        );
        if self.warp_markers.is_empty() {
            return timeline_frame as f64;
        }
        self.warp_markers.source_at_timeline(
            timeline_frame.saturating_sub(self.source_offset) as f64,
            self.source_offset,
            warp_timeline_end,
        )
    }
}

/// A resident MIDI note clip on a prepared timeline.
pub struct EngineNoteClip {
    /// Switched off by the user: the clip stays on the timeline, silent.
    pub muted: bool,
    pub id: ClipId,
    pub position_beats: f64,
    pub duration_beats: f64,
    pub notes: Vec<MidiNote>,
    /// The wheels and aftertouch written in the clip, in beat order.
    pub controllers: Vec<foniq_core::midi_expression::ControllerEvent>,
    pub start_marker_beats: f64,
    pub loop_enabled: bool,
    pub loop_start_beats: f64,
    pub loop_end_beats: f64,
    pub groove_grid: GrooveGrid,
    next_same_pitch_start_beats: Vec<Option<f64>>,
    note_sort_indices: Vec<usize>,
    groove_latch: Cell<Option<(i64, foniq_core::perform::SwingAmount)>>,
    /// Pitches whose current note lost its draw, for its later repeats.
    skipped_pitches: Cell<u128>,
    /// The Arrangement loop's pass now playing.
    loop_pass: Cell<u32>,
}

impl std::fmt::Debug for EngineNoteClip {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EngineNoteClip")
            .field("id", &self.id)
            .field("note_count", &self.notes.len())
            .finish()
    }
}

pub(crate) struct NoteInsertionStorage {
    notes: Vec<MidiNote>,
    clamps: Vec<Option<f64>>,
    sort_indices: Vec<usize>,
}

#[path = "playback_source_notes.rs"]
mod notes;

/// Map a raw timeline frame through the active Arrange loop.
#[inline]
fn apply_loop_wrap(global_frame: u64, loop_region: Option<(u64, u64)>) -> u64 {
    match loop_region {
        Some((start, end)) if end > start && global_frame >= end => {
            let loop_len = end - start;
            let overshoot = global_frame - end;
            start + (overshoot % loop_len)
        }
        _ => global_frame,
    }
}

/// Timeline content prepared before it is handed to the audio callback.
///
/// All audio clips already own decoded sample `Arc`s. The type deliberately
/// exposes no loading or I/O API: a later source switch can transfer one
/// prepared owner and swap only its pointer in the callback.
#[derive(Default)]
pub struct PreparedPlaybackSource {
    pub clips: Vec<EngineClip>,
    pub note_clips: Vec<EngineNoteClip>,
    pub automation: Vec<AutomationLane>,
    pub(crate) removed_audio_clips: Vec<EngineClip>,
    pub(crate) removed_note_clips: Vec<EngineNoteClip>,
}

impl PreparedPlaybackSource {
    pub fn new(
        mut clips: Vec<EngineClip>,
        note_clips: Vec<EngineNoteClip>,
        automation: Vec<AutomationLane>,
    ) -> Self {
        // Built on the sending thread: a gain or a rate that is not a number
        // would turn the output to NaN, so it is read as a neutral one here.
        for clip in &mut clips {
            if !clip.linear_gain.is_finite() {
                clip.linear_gain = 0.0;
            }
            if !clip.tempo_rate.is_finite() {
                clip.tempo_rate = 1.0;
            }
        }
        // The interpolation table is built here, never on the audio thread.
        foniq_core::sinc::prepare();
        let removed_audio_clips = Vec::with_capacity(clips.len());
        let removed_note_clips = Vec::with_capacity(note_clips.len());
        Self {
            clips,
            note_clips,
            automation,
            removed_audio_clips,
            removed_note_clips,
        }
    }
}

#[path = "playback_source_edit.rs"]
mod edit;

#[path = "playback_source_render.rs"]
mod render;

/// Calculate the total resident length across already-resolved sources.
pub fn calculate_total_length<'a, I>(sources: I, samples_per_beat: f64) -> u64
where
    I: Iterator<Item = &'a PreparedPlaybackSource> + Clone,
{
    let audio_end = sources
        .clone()
        .flat_map(|source| source.clips.iter())
        .map(EngineClip::end_position)
        .max()
        .unwrap_or(0);
    let note_end = if samples_per_beat.is_finite() && samples_per_beat > 0.0 {
        sources
            .flat_map(|source| source.note_clips.iter())
            .map(|clip| {
                ((clip.position_beats + clip.duration_beats) * samples_per_beat).round() as u64
            })
            .max()
            .unwrap_or(0)
    } else {
        0
    };
    audio_end.max(note_end)
}

/// Arrange's adapter into the engine playback-source boundary.
///
/// Live Arrange editing still mutates this resident source through the
/// existing lock-free command queue. Section playback supplies the second
/// adapter and pointer-switch behavior in Card 10.
pub struct ArrangementPlaybackSource;

impl ArrangementPlaybackSource {
    pub fn prepare_empty() -> PreparedPlaybackSource {
        PreparedPlaybackSource::default()
    }
}

/// A single independent launcher slot, or a stop when `clip_id` is absent.
pub struct PreparedClipPlayback {
    pub track_id: TrackId,
    pub clip_id: Option<ClipId>,
    pub request_id: u64,
    pub length_samples: u64,
    pub looping: bool,
    pub launch_mode: foniq_core::perform::ClipLaunchMode,
    /// Written by the engine when this Clip takes over, so a deferred
    /// acknowledgement can still report where playback began.
    pub start_position: u64,
    pub source: Box<PreparedPlaybackSource>,
}

impl PreparedClipPlayback {
    pub fn stop(track_id: TrackId, request_id: u64) -> Box<Self> {
        Box::new(Self {
            track_id,
            clip_id: None,
            request_id,
            length_samples: 1,
            looping: false,
            launch_mode: Default::default(),
            start_position: 0,
            source: Box::default(),
        })
    }
}

impl std::fmt::Debug for PreparedClipPlayback {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreparedClipPlayback")
            .field("track_id", &self.track_id)
            .field("clip_id", &self.clip_id)
            .field("request_id", &self.request_id)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ActiveClipPlayback {
    pub clip_id: ClipId,
    pub request_id: u64,
    pub position: u64,
    pub length: u64,
    pub looping: bool,
}

pub(crate) struct QueuedClipPlayback {
    pub pending_batch: bool,
    pub prepared: Box<PreparedClipPlayback>,
    pub effective_at: u64,
}

#[cfg(test)]
#[path = "playback_source_note_value_insertion_tests.rs"]
pub(crate) mod note_value_insertion_tests;

#[cfg(test)]
#[path = "playback_source_note_insertion_tests.rs"]
pub(crate) mod note_insertion_tests;

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use foniq_core::audio_buffer::DecodedAudio;
    use foniq_core::id::{ClipId, TrackId};
    use foniq_core::track::ClipFades;

    use super::*;
    use crate::mixer::EngineTrack;

    fn note(pitch: u8, start_beat: f64) -> MidiNote {
        MidiNote {
            pitch,
            velocity: 100,
            start_beat,
            duration_beats: 0.5,
            play: Default::default(),
        }
    }

    #[test]
    fn note_end_clamps_are_precomputed_without_reordering_notes() {
        let original = vec![
            note(42, 1.0),
            note(42, 0.5),
            note(43, 0.75),
            note(42, 1.5),
            note(42, 1.0),
        ];
        let mut clip = EngineNoteClip::new(
            ClipId::new(),
            0.0,
            4.0,
            original.clone(),
            0.0,
            false,
            0.0,
            0.0,
            GrooveGrid::Sixteenth,
        );

        assert_eq!(clip.notes, original);
        assert_eq!(clip.next_same_pitch_start_beat(0), Some(1.5));
        assert_eq!(clip.next_same_pitch_start_beat(1), Some(1.0));
        assert_eq!(clip.next_same_pitch_start_beat(2), None);
        assert_eq!(clip.next_same_pitch_start_beat(3), None);
        assert_eq!(clip.next_same_pitch_start_beat(4), Some(1.5));

        clip.push_note(note(42, 1.25));
        assert_eq!(clip.next_same_pitch_start_beat(0), Some(1.25));
        assert!(clip.edit_note(5, note(43, 1.25)));
        assert_eq!(clip.next_same_pitch_start_beat(0), Some(1.5));
        assert!(clip.remove_note(3));
        assert_eq!(clip.next_same_pitch_start_beat(0), None);
    }

    #[test]
    fn arrangement_adapter_prepares_an_empty_resident_source() {
        let source = ArrangementPlaybackSource::prepare_empty();
        assert!(source.clips.is_empty());
        assert!(source.note_clips.is_empty());
        assert!(source.automation.is_empty());
    }

    #[test]
    fn prepared_arrangement_source_renders_identically_through_the_channel_strip() {
        let audio = Arc::new(DecodedAudio {
            channels: vec![vec![0.25, -0.5, 0.75, -1.0]],
            sample_rate: 48_000,
        });
        let clip = || EngineClip {
            gain_envelope: Default::default(),
            muted: false,
            tempo_rate: 1.0,
            follows_tempo: false,
            audition: false,
            id: ClipId::new(),
            audio: Arc::clone(&audio),
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration: 4,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        };

        let mut existing_path = EngineTrack::new(TrackId::new());
        existing_path.playback_source.push_audio_clip(clip());
        let mut prepared_path = EngineTrack::with_playback_source(
            TrackId::new(),
            PreparedPlaybackSource::new(vec![clip()], Vec::new(), Vec::new()),
        );

        assert!(existing_path.render(0, 4, 1, None));
        assert!(prepared_path.render(0, 4, 1, None));
        assert_eq!(existing_path.mix_buffer, prepared_path.mix_buffer);
    }

    #[test]
    fn a_muted_clip_plays_nothing_while_its_neighbour_does() {
        let audio = Arc::new(DecodedAudio {
            channels: vec![vec![0.5; 8]],
            sample_rate: 48_000,
        });
        let clip = |muted: bool| EngineClip {
            gain_envelope: Default::default(),
            muted,
            tempo_rate: 1.0,
            follows_tempo: false,
            audition: false,
            id: ClipId::new(),
            audio: Arc::clone(&audio),
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration: 8,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 8,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        };
        let mut output = vec![9.0; 8];

        let muted = PreparedPlaybackSource::new(vec![clip(true)], Vec::new(), Vec::new());
        assert!(!muted.render_audio(&mut output, 0, 8, 1, None));
        assert!(output.iter().all(|sample| *sample == 0.0));

        let both =
            PreparedPlaybackSource::new(vec![clip(true), clip(false)], Vec::new(), Vec::new());
        assert!(both.render_audio(&mut output, 0, 8, 1, None));
        assert!(output.iter().all(|sample| (*sample - 0.5).abs() < 1e-6));
    }

    #[test]
    fn a_gain_envelope_shapes_the_clip_and_composes_with_its_fades() {
        use foniq_core::track::{EnvelopePoint, GainEnvelope};
        let audio = Arc::new(DecodedAudio {
            channels: vec![vec![1.0; 8]],
            sample_rate: 48_000,
        });
        let clip = |envelope: GainEnvelope, fades: ClipFades| EngineClip {
            gain_envelope: envelope,
            muted: false,
            tempo_rate: 1.0,
            follows_tempo: false,
            audition: false,
            id: ClipId::new(),
            audio: Arc::clone(&audio),
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration: 8,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 8,
            linear_gain: 1.0,
            fades,
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        };
        // Silent at the start, full halfway, then held.
        let envelope = GainEnvelope::new(vec![
            EnvelopePoint::new(0.0, foniq_core::track::gain_envelope::MIN_DB, 0),
            EnvelopePoint::new(0.5, 0.0, 0),
        ]);
        let render = |clip| {
            let source = PreparedPlaybackSource::new(vec![clip], Vec::new(), Vec::new());
            let mut output = vec![0.0; 8];
            source.render_audio(&mut output, 0, 8, 1, None);
            output
        };
        let shaped = render(clip(envelope.clone(), ClipFades::default()));
        assert_eq!(shaped, vec![0.0, 0.25, 0.5, 0.75, 1.0, 1.0, 1.0, 1.0]);
        let both = render(clip(envelope, ClipFades::new(0, 4, 8)));
        assert_eq!(both, vec![0.0, 0.25, 0.5, 0.75, 0.75, 0.5, 0.25, 0.0]);
        assert_eq!(
            render(clip(GainEnvelope::default(), ClipFades::default())),
            vec![1.0; 8]
        );
    }

    #[test]
    fn audio_clip_fades_are_applied_at_timeline_edges() {
        let audio = Arc::new(DecodedAudio {
            channels: vec![vec![1.0; 8]],
            sample_rate: 48_000,
        });
        let source = PreparedPlaybackSource::new(
            vec![EngineClip {
                gain_envelope: Default::default(),
                muted: false,
                tempo_rate: 1.0,
                follows_tempo: false,
                audition: false,
                id: ClipId::new(),
                audio,
                position: 0,
                source_offset: 0,
                start_marker: 0,
                duration: 8,
                loop_enabled: false,
                loop_start: 0,
                loop_end: 8,
                linear_gain: 1.0,
                fades: ClipFades::new(4, 4, 8),
                playback_direction: Default::default(),
                warp_markers: Default::default(),
            }],
            Vec::new(),
            Vec::new(),
        );
        let mut output = vec![0.0; 8];

        assert!(source.render_audio(&mut output, 0, 8, 1, None));
        assert_eq!(output, vec![0.0, 0.25, 0.5, 0.75, 0.75, 0.5, 0.25, 0.0]);
    }

    #[test]
    fn piecewise_warp_composes_with_reverse_loops_gain_and_edge_fades() {
        let mut warp_markers = WarpMarkers::default();
        assert!(warp_markers.add(1, 2, 0, 4, 4));
        let source = PreparedPlaybackSource::new(
            vec![EngineClip {
                gain_envelope: Default::default(),
                muted: false,
                tempo_rate: 1.0,
                follows_tempo: false,
                audition: false,
                id: ClipId::new(),
                audio: Arc::new(DecodedAudio {
                    channels: vec![vec![0.0, 1.0, 2.0, 3.0, 4.0]],
                    sample_rate: 48_000,
                }),
                position: 0,
                source_offset: 0,
                start_marker: 0,
                duration: 8,
                loop_enabled: true,
                loop_start: 0,
                loop_end: 4,
                linear_gain: 0.5,
                fades: ClipFades::new(2, 2, 8),
                playback_direction: ClipPlaybackDirection::Reverse,
                warp_markers,
            }],
            Vec::new(),
            Vec::new(),
        );
        let mut output = vec![0.0; 8];

        assert!(source.render_audio(&mut output, 0, 8, 1, None));
        // Between frames the source is read through windowed sinc, which
        // rings a little at the kinks of a warped ramp and at its ends; the
        // positions, gain and fades are those of the exact values
        // [0, 0.25, 0.25, 0, 1.25, 0.5, 0.125, 0]. The faster stretches are
        // low-passed as well.
        let expected = [
            0.0,
            0.260_355_77,
            0.239_294_75,
            0.0,
            1.246_301_8,
            0.520_711_54,
            0.119_647_376,
            0.0,
        ];
        for (sample, expected) in output.iter().zip(expected) {
            assert!((sample - expected).abs() < 1e-4, "{output:?}");
        }
    }

    #[test]
    fn loop_wraps_do_not_restart_the_clip_fade() {
        let audio = Arc::new(DecodedAudio {
            channels: vec![vec![1.0; 4]],
            sample_rate: 48_000,
        });
        let source = PreparedPlaybackSource::new(
            vec![EngineClip {
                gain_envelope: Default::default(),
                muted: false,
                tempo_rate: 1.0,
                follows_tempo: false,
                audition: false,
                id: ClipId::new(),
                audio,
                position: 0,
                source_offset: 0,
                start_marker: 0,
                duration: 8,
                loop_enabled: true,
                loop_start: 0,
                loop_end: 4,
                linear_gain: 1.0,
                fades: ClipFades::new(2, 0, 8),
                playback_direction: Default::default(),
                warp_markers: Default::default(),
            }],
            Vec::new(),
            Vec::new(),
        );
        let mut output = vec![0.0; 8];

        assert!(source.render_audio(&mut output, 0, 8, 1, None));
        assert_eq!(output, vec![0.0, 0.5, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]);
    }

    #[test]
    fn reverse_traverses_the_resolved_clip_without_mutating_its_audio() {
        let clip_id = ClipId::new();
        let audio = Arc::new(DecodedAudio {
            channels: vec![(0..8).map(|frame| frame as f32).collect()],
            sample_rate: 48_000,
        });
        let original = Arc::clone(&audio);
        let mut source = PreparedPlaybackSource::new(
            vec![EngineClip {
                gain_envelope: Default::default(),
                muted: false,
                tempo_rate: 1.0,
                follows_tempo: false,
                audition: false,
                id: clip_id,
                audio,
                position: 0,
                source_offset: 0,
                start_marker: 0,
                duration: 8,
                loop_enabled: false,
                loop_start: 0,
                loop_end: 8,
                linear_gain: 1.0,
                fades: Default::default(),
                playback_direction: Default::default(),
                warp_markers: Default::default(),
            }],
            Vec::new(),
            Vec::new(),
        );
        source.set_clip_playback_direction(clip_id, ClipPlaybackDirection::Reverse);
        let mut output = vec![0.0; 8];

        assert!(source.render_audio(&mut output, 0, 8, 1, None));
        assert_eq!(output, vec![7.0, 6.0, 5.0, 4.0, 3.0, 2.0, 1.0, 0.0]);
        assert_eq!(
            original.channels[0],
            vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]
        );
    }

    #[test]
    fn reverse_traverses_the_complete_visible_loop_and_keeps_fades_on_timeline_edges() {
        let clip_id = ClipId::new();
        let mut source = PreparedPlaybackSource::new(
            vec![EngineClip {
                gain_envelope: Default::default(),
                muted: false,
                tempo_rate: 1.0,
                follows_tempo: false,
                audition: false,
                id: clip_id,
                audio: Arc::new(DecodedAudio {
                    channels: vec![vec![1.0, 2.0, 3.0, 4.0]],
                    sample_rate: 48_000,
                }),
                position: 0,
                source_offset: 0,
                start_marker: 0,
                duration: 8,
                loop_enabled: true,
                loop_start: 0,
                loop_end: 4,
                linear_gain: 1.0,
                fades: ClipFades::new(2, 2, 8),
                playback_direction: Default::default(),
                warp_markers: Default::default(),
            }],
            Vec::new(),
            Vec::new(),
        );
        source.set_clip_playback_direction(clip_id, ClipPlaybackDirection::Reverse);
        let mut output = vec![0.0; 8];

        assert!(source.render_audio(&mut output, 0, 8, 1, None));
        assert_eq!(output, vec![0.0, 1.5, 2.0, 1.0, 4.0, 3.0, 1.0, 0.0]);
    }

    #[test]
    fn linked_overlap_renders_as_a_complementary_equal_power_pair() {
        let outgoing_id = ClipId::new();
        let incoming_id = ClipId::new();
        let source = PreparedPlaybackSource::new(
            vec![
                EngineClip {
                    gain_envelope: Default::default(),
                    muted: false,
                    tempo_rate: 1.0,
                    follows_tempo: false,
                    audition: false,
                    id: outgoing_id,
                    audio: Arc::new(DecodedAudio {
                        channels: vec![vec![1.0; 8], vec![0.0; 8]],
                        sample_rate: 48_000,
                    }),
                    position: 0,
                    source_offset: 0,
                    start_marker: 0,
                    duration: 8,
                    loop_enabled: false,
                    loop_start: 0,
                    loop_end: 8,
                    linear_gain: 1.0,
                    fades: ClipFades::default().linked_fade_out(4, incoming_id, 8),
                    playback_direction: Default::default(),
                    warp_markers: Default::default(),
                },
                EngineClip {
                    gain_envelope: Default::default(),
                    muted: false,
                    tempo_rate: 1.0,
                    follows_tempo: false,
                    audition: false,
                    id: incoming_id,
                    audio: Arc::new(DecodedAudio {
                        channels: vec![vec![0.0; 8], vec![1.0; 8]],
                        sample_rate: 48_000,
                    }),
                    position: 4,
                    source_offset: 0,
                    start_marker: 0,
                    duration: 8,
                    loop_enabled: false,
                    loop_start: 0,
                    loop_end: 8,
                    linear_gain: 1.0,
                    fades: ClipFades::default().linked_fade_in(4, outgoing_id, 8),
                    playback_direction: Default::default(),
                    warp_markers: Default::default(),
                },
            ],
            Vec::new(),
            Vec::new(),
        );
        let mut output = vec![0.0; 8];

        assert!(source.render_audio(&mut output, 4, 4, 2, None));
        let (frames, _) = output.as_chunks::<2>();
        for frame in frames {
            let power = frame[0].powi(2) + frame[1].powi(2);
            assert!((power - 1.0).abs() < 1e-5, "{frame:?}: {power}");
        }
    }

    #[test]
    fn total_length_combines_resident_audio_and_note_sources() {
        let audio = Arc::new(DecodedAudio {
            channels: vec![vec![0.5; 100]],
            sample_rate: 44_100,
        });
        let audio_source = PreparedPlaybackSource::new(
            vec![EngineClip {
                gain_envelope: Default::default(),
                muted: false,
                tempo_rate: 1.0,
                follows_tempo: false,
                audition: false,
                id: ClipId::new(),
                audio,
                position: 50,
                source_offset: 0,
                start_marker: 0,
                duration: 100,
                loop_enabled: false,
                loop_start: 0,
                loop_end: 0,
                linear_gain: 1.0,
                fades: Default::default(),
                playback_direction: Default::default(),
                warp_markers: Default::default(),
            }],
            Vec::new(),
            Vec::new(),
        );
        let note_source = PreparedPlaybackSource::new(
            Vec::new(),
            vec![EngineNoteClip::new(
                ClipId::new(),
                2.0,
                4.0,
                Vec::new(),
                0.0,
                false,
                0.0,
                0.0,
                GrooveGrid::Off,
            )],
            Vec::new(),
        );
        let sources = [audio_source, note_source];

        assert_eq!(calculate_total_length(sources.iter(), 22_050.0), 132_300);
        assert_eq!(
            calculate_total_length(std::iter::empty::<&PreparedPlaybackSource>(), 22_050.0),
            0
        );
    }

    #[test]
    fn an_auditioned_clip_plays_alone() {
        let clip = |value: f32, audition| EngineClip {
            gain_envelope: Default::default(),
            muted: false,
            tempo_rate: 1.0,
            follows_tempo: false,
            audition,
            id: foniq_core::id::ClipId::new(),
            audio: std::sync::Arc::new(foniq_core::audio_buffer::DecodedAudio {
                channels: vec![vec![value; 8]],
                sample_rate: 48_000,
            }),
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration: 8,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        };
        let mut source = PreparedPlaybackSource::default();
        source.push_audio_clip(clip(0.25, false));
        source.push_audio_clip(clip(0.5, true));
        let mut heard = [0.0; 4];
        source.render_audio(&mut heard, 0, 4, 1, None);
        assert_eq!(heard, [0.5; 4]);

        source.clips.pop();
        source.render_audio(&mut heard, 0, 4, 1, None);
        assert_eq!(heard, [0.25; 4]);
    }
}

#[cfg(test)]
#[path = "playback_source_automation_lane_construction_tests.rs"]
pub(crate) mod automation_lane_construction_tests;
