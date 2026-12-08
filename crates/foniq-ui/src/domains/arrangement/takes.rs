//! Take lanes and comping, as in Ableton Live: every recording keeps its
//! take on a lane under the track, and the track itself plays the comp,
//! made of the parts chosen from those lanes.
//!
//! A part joins the comp by a crossfade: where Clips of the comp already play
//! under either end of the part, they go on for one fade length beneath it,
//! linked to it as a crossfade (the two fades cross over the same frames), so
//! the join is heard as one sound changing to the other, not as a dip. A join
//! with nothing under it, or with the same recording at the same place, keeps
//! the short fade on the part's edge.

use std::sync::Arc;

use foniq_core::id::{ClipId, TrackId};
use foniq_core::track::ClipFades;
use foniq_engine::commands::EngineCommand;

use super::clip_trims::audio_start_trimmed;
use super::fragment_geometry::audio_fragment;
use super::{ArrangementAction, ArrangementCtx, EngineHandle};
use crate::state::{ArrangementSelection, TakeAudition, TakeLane, TimelineEditorState, UiClip};

/// Fade put on each edge of a comped part, and the length of the crossfade
/// where it joins other Clips of the comp.
const COMP_FADE_SECONDS: f64 = 0.004;

/// The stretches of the timeline one recording of `frames` covered: one per
/// pass when it looped over `loop_region`. Each is `(position, offset into
/// the recording, length)`.
pub(crate) fn recording_passes(
    start: u64,
    frames: u64,
    loop_region: Option<(u64, u64)>,
    shortest: u64,
) -> Vec<(u64, u64, u64)> {
    let Some((loop_start, loop_end)) = loop_region.filter(|&(from, to)| to > from && start < to)
    else {
        return vec![(start, 0, frames)];
    };
    let mut passes = Vec::new();
    let (mut position, mut offset) = (start, 0);
    while offset < frames {
        let length = (loop_end - position).min(frames - offset);
        // What is recorded in the instant before Stop is not a take.
        if length >= shortest || passes.is_empty() {
            passes.push((position, offset, length));
        }
        offset += length;
        position = loop_start;
    }
    passes
}

/// Whether `clip` plays the same audio as `take` at the same time.
fn plays_from(clip: &UiClip, take: &UiClip) -> bool {
    Arc::ptr_eq(&clip.audio, &take.audio)
        && clip.position as i128 - clip.source_offset as i128
            == take.position as i128 - take.source_offset as i128
}

/// Whether `part` and `clip` play the same audio at the same place, so that
/// joining them changes nothing to crossfade.
fn same_sound(clip: &UiClip, part: &UiClip) -> bool {
    plays_from(clip, part)
}

/// Which ends of `part` have a Clip of `clips` to cross over with: `(start,
/// end)`. One must reach the part's start from before it, or begin at its end
/// and go on past it (a Clip that was cut at the join, or lies next to it).
/// How far its audio then goes on under the part is for the cut Clip to say.
fn crossfade_ends(clips: &[UiClip], part: &UiClip, fade: u64) -> (bool, bool) {
    let end = part.position.saturating_add(part.duration);
    // Two fades and something between them.
    if fade == 0 || part.duration <= fade.saturating_mul(2) {
        return (false, false);
    }
    let others = || {
        clips
            .iter()
            .filter(|clip| clip.id != part.id && !same_sound(clip, part))
    };
    let start = others().any(|clip| {
        clip.position < part.position
            && clip.position.saturating_add(clip.duration) >= part.position
    });
    let tail = others()
        .any(|clip| clip.position <= end && clip.position.saturating_add(clip.duration) > end);
    (start, tail)
}

fn overlap(clip: &UiClip, start: u64, end: u64) -> Option<(u64, u64)> {
    let from = clip.position.max(start);
    let to = clip.position.saturating_add(clip.duration).min(end);
    (to > from).then_some((from, to))
}

impl TimelineEditorState {
    fn take_lanes(&self, track_id: TrackId) -> &[TakeLane] {
        self.timeline
            .get(track_id)
            .map_or(&[], |content| content.take_lanes.as_slice())
    }

    /// Adds a lane holding `clips` under `track_id` and returns its number.
    pub(crate) fn add_take_lane(&mut self, track_id: TrackId, clips: Vec<UiClip>) -> u32 {
        let content = Arc::make_mut(&mut self.timeline).ensure(track_id);
        let id = 1 + content
            .take_lanes
            .iter()
            .map(|lane| lane.id)
            .max()
            .unwrap_or(0);
        content.take_lanes.push(TakeLane {
            id,
            name: format!("Take {id}"),
            clips,
        });
        id
    }

    pub(super) fn toggle_take_lanes(
        &mut self,
        engine: &mut impl EngineHandle,
        track_id: TrackId,
    ) -> ArrangementAction {
        // A take out of sight is not left playing.
        if self.open_take_lanes.contains(&track_id)
            && self
                .auditioned_take
                .as_ref()
                .is_some_and(|heard| heard.track_id == track_id)
        {
            self.stop_take_audition(engine);
        }
        if !self.open_take_lanes.remove(&track_id) {
            self.open_take_lanes.insert(track_id);
        }
        ArrangementAction::default()
    }

    /// Stops listening to a take: the track plays its comp again.
    pub(crate) fn stop_take_audition(&mut self, engine: &mut impl EngineHandle) {
        if let Some(audition) = self.auditioned_take.take() {
            for clip_id in audition.clips {
                engine.send(EngineCommand::RemoveClip(audition.track_id, clip_id));
            }
        }
    }

    /// Listens to one take in place of its track, or stops when it is the
    /// one already heard. Only one take is heard at a time.
    pub(super) fn op_audition_take(
        &mut self,
        engine: &mut impl EngineHandle,
        track_id: TrackId,
        lane: u32,
    ) -> ArrangementAction {
        let heard = self
            .auditioned_take
            .as_ref()
            .is_some_and(|heard| heard.track_id == track_id && heard.lane == lane);
        self.stop_take_audition(engine);
        if heard {
            return ArrangementAction::default();
        }
        let takes: Vec<UiClip> = self
            .take_lanes(track_id)
            .iter()
            .find(|candidate| candidate.id == lane)
            .map(|lane| lane.clips.iter().map(take_copy).collect())
            .unwrap_or_default();
        if takes.is_empty() {
            return ArrangementAction::default();
        }
        let mut clips = Vec::with_capacity(takes.len());
        for take in takes {
            engine.send(add_clip_command(
                track_id,
                &take,
                foniq_engine::clip_insertion::PreparedClipInsertion::new().for_audition(),
            ));
            clips.push(take.id);
        }
        self.auditioned_take = Some(TakeAudition {
            track_id,
            lane,
            clips,
        });
        ArrangementAction::default()
    }

    /// Puts what lane `lane` holds between `start` and `end` onto the track,
    /// over whatever the comp played there. Returns the new Clips.
    fn comp_range(
        &mut self,
        engine: &mut impl EngineHandle,
        samples_per_beat: f64,
        track_id: TrackId,
        lane: u32,
        (start, end): (u64, u64),
    ) -> Vec<ClipId> {
        if samples_per_beat <= 0.0 {
            return Vec::new();
        }
        let fade = (COMP_FADE_SECONDS * f64::from(engine.sample_rate())) as u64;
        let parts: Vec<UiClip> = self
            .take_lanes(track_id)
            .iter()
            .find(|candidate| candidate.id == lane)
            .into_iter()
            .flat_map(|lane| &lane.clips)
            .filter_map(|take| {
                let (from, to) = overlap(take, start, end)?;
                let mut part =
                    audio_fragment(take, take.name.clone(), from - take.position, to - from);
                part.fades = ClipFades::new(fade, fade, part.duration);
                Some(part)
            })
            .collect();
        let mut placed = Vec::with_capacity(parts.len());
        for part in parts {
            let beats = |samples: u64| samples as f64 / samples_per_beat;
            let end = part.position + part.duration;
            let (fade_in, fade_out) = self
                .find_content(track_id)
                .map_or((false, false), |content| {
                    crossfade_ends(&content.clips, &part, fade)
                });
            self.overwrite_ranges(
                engine,
                vec![(
                    track_id,
                    (beats(part.position), beats(end)),
                    Default::default(),
                )],
                samples_per_beat,
            );
            engine.send(add_clip_command(
                track_id,
                &part,
                foniq_engine::clip_insertion::PreparedClipInsertion::new(),
            ));
            placed.push(part.id);
            let part_id = part.id;
            let (from, to) = (part.position, end);
            Arc::make_mut(&mut self.timeline)
                .ensure(track_id)
                .clips
                .push(part);
            // The Clips cut at the part's ends play on for a fade beneath it,
            // as far as their audio goes, and cross over with it.
            if fade_in {
                if let Some(outgoing) =
                    self.extend_cut_clip(engine, track_id, part_id, from, fade, true)
                {
                    self.link_crossfade_pair(engine, track_id, outgoing, part_id, fade);
                }
            }
            if fade_out {
                if let Some(incoming) =
                    self.extend_cut_clip(engine, track_id, part_id, to, fade, false)
                {
                    self.link_crossfade_pair(engine, track_id, part_id, incoming, fade);
                }
            }
        }
        placed
    }

    /// Lengthens the Clip the part cut at `edge` by `fade` frames under it: the
    /// one that ends at `edge` (`before`) or starts there, whichever is not
    /// `part`. Returns its id, or `None` when its audio does not go that far.
    fn extend_cut_clip(
        &mut self,
        engine: &mut impl EngineHandle,
        track_id: TrackId,
        part: ClipId,
        edge: u64,
        fade: u64,
        before: bool,
    ) -> Option<ClipId> {
        let cut = self.find_content(track_id)?.clips.iter().find(|clip| {
            clip.id != part
                && if before {
                    clip.position < edge && clip.position.saturating_add(clip.duration) == edge
                } else {
                    clip.position == edge
                }
        })?;
        let extended = if before {
            let mut longer = cut.clone();
            longer.resize(cut.duration + fade);
            (longer.duration == cut.duration + fade).then_some(longer)?
        } else {
            let longer = audio_start_trimmed(cut, -(fade as i64), 0)?;
            (longer.position + fade == cut.position && longer.duration == cut.duration + fade)
                .then_some(longer)?
        };
        let id = cut.id;
        self.replace_audio_clip(engine, track_id, id, vec![extended]);
        Some(id)
    }

    fn select_comp(&mut self, track_id: TrackId, clips: &[ClipId]) {
        self.selected_clips = clips
            .iter()
            .map(|&clip_id| ArrangementSelection::AudioClip { track_id, clip_id })
            .collect();
        self.selected_track = Some(track_id);
        self.clear_time_selection();
    }

    pub(super) fn op_comp_from_take(
        &mut self,
        engine: &mut impl EngineHandle,
        ctx: ArrangementCtx,
        track_id: TrackId,
        lane: u32,
        start: u64,
        end: u64,
    ) -> ArrangementAction {
        let placed = self.comp_range(engine, ctx.samples_per_beat, track_id, lane, (start, end));
        if placed.is_empty() {
            return ArrangementAction {
                status: Some("That take holds nothing there".into()),
                ..Default::default()
            };
        }
        self.select_comp(track_id, &placed);
        ArrangementAction {
            mark_dirty: true,
            status: Some("Added the take to the comp".into()),
            ..Default::default()
        }
    }

    /// Each selected comp Clip takes the next (or previous) take's audio for
    /// the same stretch of time.
    pub(super) fn op_cycle_take(
        &mut self,
        engine: &mut impl EngineHandle,
        ctx: ArrangementCtx,
        forward: bool,
    ) -> ArrangementAction {
        let selected: Vec<_> = self
            .selected_clips
            .iter()
            .filter_map(|selection| match selection {
                ArrangementSelection::AudioClip { track_id, clip_id } => {
                    Some((*track_id, *clip_id))
                }
                ArrangementSelection::NoteClip { .. } => None,
            })
            .collect();
        let mut placed = Vec::new();
        for (track_id, clip_id) in selected {
            let Some(clip) = self
                .timeline
                .get(track_id)
                .and_then(|content| content.clips.iter().find(|clip| clip.id == clip_id))
            else {
                continue;
            };
            let range = (clip.position, clip.position.saturating_add(clip.duration));
            let covering: Vec<_> = self
                .take_lanes(track_id)
                .iter()
                .filter(|lane| {
                    lane.clips
                        .iter()
                        .any(|take| overlap(take, range.0, range.1).is_some())
                })
                .collect();
            if covering.is_empty() {
                continue;
            }
            let current = covering
                .iter()
                .position(|lane| lane.clips.iter().any(|take| plays_from(clip, take)));
            let count = covering.len();
            let next = match current {
                // Only one take covers it and it is already playing.
                Some(_) if count == 1 => continue,
                Some(at) if forward => (at + 1) % count,
                Some(at) => (at + count - 1) % count,
                None if forward => 0,
                None => count - 1,
            };
            let lane = covering[next].id;
            placed.extend(
                self.comp_range(engine, ctx.samples_per_beat, track_id, lane, range)
                    .into_iter()
                    .map(|id| (track_id, id)),
            );
        }
        if placed.is_empty() {
            return ArrangementAction {
                status: Some("Select a Clip that another take covers".into()),
                ..Default::default()
            };
        }
        self.selected_clips = placed
            .into_iter()
            .map(|(track_id, clip_id)| ArrangementSelection::AudioClip { track_id, clip_id })
            .collect();
        ArrangementAction {
            mark_dirty: true,
            ..Default::default()
        }
    }

    pub(super) fn op_rename_take_lane(
        &mut self,
        track_id: TrackId,
        lane: u32,
        name: &str,
    ) -> ArrangementAction {
        let name = name.trim();
        let current = self
            .take_lanes(track_id)
            .iter()
            .find(|l| l.id == lane)
            .map(|l| l.name.as_str());
        if name.is_empty() || current.is_none_or(|current| current == name) {
            return ArrangementAction::default();
        }
        if let Some(content) = Arc::make_mut(&mut self.timeline).get_mut(track_id) {
            if let Some(take) = content.take_lanes.iter_mut().find(|l| l.id == lane) {
                take.name = name.to_owned();
            }
        }
        ArrangementAction {
            mark_dirty: true,
            ..Default::default()
        }
    }

    pub(super) fn op_delete_take_lane(
        &mut self,
        engine: &mut impl EngineHandle,
        track_id: TrackId,
        lane: u32,
    ) -> ArrangementAction {
        if !self.take_lanes(track_id).iter().any(|l| l.id == lane) {
            return ArrangementAction::default();
        }
        if self
            .auditioned_take
            .as_ref()
            .is_some_and(|heard| heard.track_id == track_id && heard.lane == lane)
        {
            self.stop_take_audition(engine);
        }
        // The comp keeps what it already took from the lane.
        if let Some(content) = Arc::make_mut(&mut self.timeline).get_mut(track_id) {
            content.take_lanes.retain(|l| l.id != lane);
            if content.take_lanes.is_empty() {
                self.open_take_lanes.remove(&track_id);
            }
        }
        ArrangementAction {
            mark_dirty: true,
            status: Some("Deleted the take".into()),
            ..Default::default()
        }
    }

    /// Copies the track's selected Clips to a new take lane, to comp from
    /// material that was imported rather than recorded.
    pub(super) fn op_selection_to_take_lane(&mut self, track_id: TrackId) -> ArrangementAction {
        let copies: Vec<UiClip> = self
            .timeline
            .get(track_id)
            .into_iter()
            .flat_map(|content| &content.clips)
            .filter(|clip| {
                self.selected_clips
                    .contains(&ArrangementSelection::AudioClip {
                        track_id,
                        clip_id: clip.id,
                    })
            })
            .map(take_copy)
            .collect();
        if copies.is_empty() {
            return ArrangementAction {
                status: Some("Select Audio Clips on this track first".into()),
                ..Default::default()
            };
        }
        self.add_take_lane(track_id, copies);
        self.open_take_lanes.insert(track_id);
        ArrangementAction {
            mark_dirty: true,
            status: Some("Kept the selection as a take".into()),
            ..Default::default()
        }
    }

    /// Lands a finished recording: each pass becomes a take, and the comp
    /// plays the latest one recorded at every point. Clips the recording
    /// covers that no take holds are kept as a take first. Returns the comp
    /// Clips now selected.
    pub(crate) fn land_recording(
        &mut self,
        engine: &mut impl EngineHandle,
        samples_per_beat: f64,
        track_id: TrackId,
        recording: &UiClip,
        passes: &[(u64, u64, u64)],
    ) -> Vec<ClipId> {
        let covered = |clip: &UiClip| {
            passes
                .iter()
                .any(|&(from, _, length)| overlap(clip, from, from + length).is_some())
        };
        let kept: Vec<UiClip> = self
            .timeline
            .get(track_id)
            .into_iter()
            .flat_map(|content| &content.clips)
            .filter(|clip| {
                covered(clip)
                    && !self
                        .take_lanes(track_id)
                        .iter()
                        .flat_map(|lane| &lane.clips)
                        .any(|take| plays_from(clip, take))
            })
            .map(take_copy)
            .collect();
        if !kept.is_empty() {
            self.add_take_lane(track_id, kept);
        }
        for (number, &(position, offset, length)) in passes.iter().enumerate() {
            let mut take = if passes.len() == 1 {
                recording.clone()
            } else {
                let mut take = audio_fragment(
                    recording,
                    format!("{} · pass {}", recording.name, number + 1),
                    offset,
                    length,
                );
                take.position = position;
                take
            };
            take.id = ClipId::new();
            let lane = self.add_take_lane(track_id, vec![take]);
            self.comp_range(
                engine,
                samples_per_beat,
                track_id,
                lane,
                (position, position + length),
            );
        }
        if passes.len() > 1 {
            self.open_take_lanes.insert(track_id);
        }
        // Later passes may have replaced earlier parts of the comp.
        let comp: Vec<ClipId> = self
            .timeline
            .get(track_id)
            .into_iter()
            .flat_map(|content| &content.clips)
            .filter(|clip| Arc::ptr_eq(&clip.audio, &recording.audio))
            .map(|clip| clip.id)
            .collect();
        self.select_comp(track_id, &comp);
        comp
    }
}

fn add_clip_command(
    track_id: TrackId,
    clip: &UiClip,
    insertion: Box<foniq_engine::clip_insertion::PreparedClipInsertion>,
) -> EngineCommand {
    EngineCommand::AddClip {
        gain_envelope: clip.gain_envelope.clone(),
        insertion: insertion.with_muted(clip.muted),
        track_id,
        clip_id: clip.id,
        audio: Arc::clone(&clip.audio),
        position: clip.position,
        source_offset: clip.source_offset,
        start_marker: clip.start_marker,
        duration: clip.duration,
        loop_enabled: clip.loop_enabled,
        loop_start: clip.loop_start,
        loop_end: clip.loop_end,
        linear_gain: clip.gain_db.linear(),
        fades: clip.fades,
        playback_direction: clip.playback_direction,
        warp_markers: clip.warp_markers.clone(),
    }
}

/// A Clip as a take holds it: its own identity, tied to no neighbour.
fn take_copy(clip: &UiClip) -> UiClip {
    let mut copy = clip.clone();
    copy.id = ClipId::new();
    copy.fades = copy.fades.unlinked();
    copy
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domains::test_support::RecordingEngine;

    /// One beat is 1 000 samples in these tests.
    const SPB: f64 = 1_000.0;
    /// The crossfade at the engine's rate: where a part joins the Clips of
    /// the comp, those run this many frames beneath it.
    const F: u64 = 176;

    fn comp(editor: &TimelineEditorState, track: TrackId) -> Vec<(u64, u64, u64)> {
        let mut parts: Vec<_> = editor
            .timeline
            .get(track)
            .unwrap()
            .clips
            .iter()
            .map(|clip| (clip.position, clip.source_offset, clip.duration))
            .collect();
        parts.sort_unstable();
        parts
    }

    #[test]
    fn a_looped_recording_splits_into_its_passes() {
        assert_eq!(
            recording_passes(2_000, 14_000, Some((0, 8_000)), 100),
            [(2_000, 0, 6_000), (0, 6_000, 8_000)]
        );
        // Stop's tail is not a take; a recording past the loop never loops.
        assert_eq!(
            recording_passes(0, 8_050, Some((0, 8_000)), 100),
            [(0, 0, 8_000)]
        );
        assert_eq!(
            recording_passes(9_000, 500, Some((0, 8_000)), 100),
            [(9_000, 0, 500)]
        );
        assert_eq!(recording_passes(10, 50, None, 100), [(10, 0, 50)]);
    }

    #[test]
    fn the_latest_pass_plays_and_earlier_ones_can_be_comped_back() {
        let track = TrackId::new();
        let mut editor = TimelineEditorState::default();
        let mut engine = RecordingEngine::default();
        let recording = UiClip::test_clip(0, 20_000);
        let passes = recording_passes(0, 20_000, Some((0, 8_000)), 100);

        editor.land_recording(&mut engine, SPB, track, &recording, &passes);

        // Three passes; the unfinished third covers the start of the second.
        assert_eq!(editor.timeline.get(track).unwrap().take_lanes.len(), 3);
        assert_eq!(
            comp(&editor, track),
            [(0, 16_000, 4_000), (4_000 - F, 12_000 - F, 4_000 + F)]
        );
        assert!(editor.open_take_lanes.contains(&track));

        let ctx = ArrangementCtx {
            samples_per_beat: SPB,
            ..Default::default()
        };
        editor.op_comp_from_take(&mut engine, ctx, track, 1, 2_000, 6_000);
        assert_eq!(
            comp(&editor, track),
            [
                (0, 16_000, 2_000 + F),
                (2_000, 2_000, 4_000),
                (6_000 - F, 14_000 - F, 2_000 + F)
            ]
        );

        // The middle Clip moves on to the next take of the same stretch.
        let middle = editor
            .timeline
            .get(track)
            .unwrap()
            .clips
            .iter()
            .find(|clip| clip.position == 2_000)
            .unwrap()
            .id;
        editor.selected_clips = [ArrangementSelection::AudioClip {
            track_id: track,
            clip_id: middle,
        }]
        .into_iter()
        .collect();
        editor.op_cycle_take(&mut engine, ctx, true);
        assert!(comp(&editor, track).contains(&(2_000, 10_000, 4_000)));

        // Deleting a take leaves the comp as it was.
        let before = comp(&editor, track);
        editor.op_delete_take_lane(&mut engine, track, 2);
        assert_eq!(comp(&editor, track), before);
        assert_eq!(editor.timeline.get(track).unwrap().take_lanes.len(), 2);
    }

    #[test]
    fn one_take_is_heard_at_a_time_and_stops_when_asked_again() {
        let track = TrackId::new();
        let mut editor = TimelineEditorState::default();
        let mut engine = RecordingEngine::default();
        let first = editor.add_take_lane(track, vec![UiClip::test_clip(0, 64)]);
        let second = editor.add_take_lane(track, vec![UiClip::test_clip(0, 64)]);

        editor.op_audition_take(&mut engine, track, first);
        let heard = editor.auditioned_take.clone().unwrap();
        editor.op_audition_take(&mut engine, track, second);
        assert_eq!(editor.auditioned_take.as_ref().unwrap().lane, second);
        assert!(engine.0.iter().any(|command| matches!(
            command,
            EngineCommand::RemoveClip(_, id) if *id == heard.clips[0]
        )));

        editor.op_audition_take(&mut engine, track, second);
        assert_eq!(editor.auditioned_take, None);
        // The takes themselves are untouched.
        assert_eq!(editor.timeline.get(track).unwrap().take_lanes.len(), 2);
        assert!(editor.timeline.get(track).unwrap().clips.is_empty());
    }

    #[test]
    fn recording_over_a_clip_keeps_it_as_a_take() {
        let track = TrackId::new();
        let mut editor = TimelineEditorState::default();
        let mut engine = RecordingEngine::default();
        let old = UiClip::test_clip(0, 8_000);
        Arc::make_mut(&mut editor.timeline)
            .ensure(track)
            .clips
            .push(old);
        let recording = UiClip::test_clip(2_000, 2_000);

        editor.land_recording(&mut engine, SPB, track, &recording, &[(2_000, 0, 2_000)]);

        let content = editor.timeline.get(track).unwrap();
        assert_eq!(content.take_lanes.len(), 2);
        assert_eq!(content.take_lanes[0].clips[0].duration, 8_000);
        assert_eq!(
            comp(&editor, track),
            [
                (0, 0, 2_000 + F),
                (2_000, 0, 2_000),
                (4_000 - F, 4_000 - F, 4_000 + F)
            ]
        );
    }

    /// The comp's Clips by position, with their fades.
    fn clips_by_position(editor: &TimelineEditorState, track: TrackId) -> Vec<UiClip> {
        let mut clips = editor.timeline.get(track).unwrap().clips.clone();
        clips.sort_by_key(|clip| clip.position);
        clips
    }

    /// A comp of two takes' audio over 0..8 000: take 1 (its own recording)
    /// everywhere, then 2 000..6 000 comped from take 2.
    fn comped_middle() -> (TimelineEditorState, TrackId, RecordingEngineLog) {
        let track = TrackId::new();
        let mut editor = TimelineEditorState::default();
        let mut engine = RecordingEngine::default();
        let first = UiClip::test_clip(0, 8_000);
        let mut second = UiClip::test_clip(0, 8_000);
        second.audio = Arc::new(foniq_core::audio_buffer::DecodedAudio {
            channels: vec![vec![0.5; 8_000]; 2],
            sample_rate: 44_100,
        });
        Arc::make_mut(&mut editor.timeline)
            .ensure(track)
            .clips
            .push(first.clone());
        editor.add_take_lane(track, vec![take_copy(&first)]);
        let lane = editor.add_take_lane(track, vec![take_copy(&second)]);
        let ctx = ArrangementCtx {
            samples_per_beat: SPB,
            ..Default::default()
        };
        editor.op_comp_from_take(&mut engine, ctx, track, lane, 2_000, 6_000);
        (editor, track, engine)
    }
    type RecordingEngineLog = RecordingEngine;

    #[test]
    fn a_part_joins_the_comp_by_a_crossfade_that_crosses_the_same_frames() {
        let (editor, track, _) = comped_middle();
        let clips = clips_by_position(&editor, track);
        assert_eq!(clips.len(), 3, "{clips:?}");
        let (before, part, after) = (&clips[0], &clips[1], &clips[2]);
        // The old Clips go on a fade length beneath the part.
        assert_eq!((before.position, before.duration), (0, 2_000 + F));
        assert_eq!((part.position, part.duration), (2_000, 4_000));
        assert_eq!(after.position, 6_000 - F);
        assert_eq!(after.position + after.duration, 8_000);
        // Each pair is linked, with the overlap as the fade on both sides.
        assert_eq!(before.fades.crossfade_out_to(), Some(part.id));
        assert_eq!(part.fades.crossfade_in_from(), Some(before.id));
        assert_eq!(before.fades.fade_out_frames(), F);
        assert_eq!(part.fades.fade_in_frames(), F);
        assert_eq!(part.fades.crossfade_out_to(), Some(after.id));
        assert_eq!(after.fades.crossfade_in_from(), Some(part.id));
        assert_eq!(part.fades.fade_out_frames(), F);
        assert_eq!(after.fades.fade_in_frames(), F);
        // And they overlap by exactly that, no more.
        assert_eq!(before.position + before.duration - part.position, F);
        assert_eq!(part.position + part.duration - after.position, F);
    }

    #[test]
    fn comping_the_same_stretch_again_leaves_no_scrap_of_the_old_part() {
        let (mut editor, track, mut engine) = comped_middle();
        let ctx = ArrangementCtx {
            samples_per_beat: SPB,
            ..Default::default()
        };
        // Take 1 again (the same sound as its neighbours: a plain join), then
        // take 2 (crossfaded at both ends), then take 1 once more.
        for (lane, covered_by_all) in [(1, 8_000), (2, 8_000 + 2 * F), (1, 8_000)] {
            editor.op_comp_from_take(&mut engine, ctx, track, lane, 2_000, 6_000);
            let clips = clips_by_position(&editor, track);
            let covered: u64 = clips.iter().map(|clip| clip.duration).sum();
            // Nothing but the crossfades is covered twice.
            assert_eq!(
                covered,
                covered_by_all,
                "lane {lane}: {:?}",
                comp(&editor, track)
            );
            // No link points at a Clip that is gone.
            let ids: Vec<_> = clips.iter().map(|clip| clip.id).collect();
            for clip in &clips {
                for peer in [
                    clip.fades.crossfade_in_from(),
                    clip.fades.crossfade_out_to(),
                ]
                .into_iter()
                .flatten()
                {
                    assert!(
                        ids.contains(&peer),
                        "lane {lane}: a link to a Clip that is gone"
                    );
                }
            }
        }
    }

    #[test]
    fn a_part_with_nothing_beneath_keeps_its_short_fades_and_links_nothing() {
        let track = TrackId::new();
        let mut editor = TimelineEditorState::default();
        let mut engine = RecordingEngine::default();
        let lane = editor.add_take_lane(track, vec![UiClip::test_clip(0, 8_000)]);
        let ctx = ArrangementCtx {
            samples_per_beat: SPB,
            ..Default::default()
        };
        editor.op_comp_from_take(&mut engine, ctx, track, lane, 2_000, 6_000);
        let clips = clips_by_position(&editor, track);
        assert_eq!(comp(&editor, track), [(2_000, 2_000, 4_000)]);
        assert_eq!(clips[0].fades.crossfade_in_from(), None);
        assert_eq!(clips[0].fades.crossfade_out_to(), None);
        assert_eq!(clips[0].fades.fade_in_frames(), F);
        assert_eq!(clips[0].fades.fade_out_frames(), F);
    }

    #[test]
    fn the_same_sound_joined_to_itself_is_not_crossfaded() {
        // The comp plays take 1; comping take 1 over a stretch of it changes
        // nothing to blend.
        let track = TrackId::new();
        let mut editor = TimelineEditorState::default();
        let mut engine = RecordingEngine::default();
        let recording = UiClip::test_clip(0, 8_000);
        Arc::make_mut(&mut editor.timeline)
            .ensure(track)
            .clips
            .push(recording.clone());
        let lane = editor.add_take_lane(track, vec![take_copy(&recording)]);
        let ctx = ArrangementCtx {
            samples_per_beat: SPB,
            ..Default::default()
        };
        editor.op_comp_from_take(&mut engine, ctx, track, lane, 2_000, 6_000);
        assert_eq!(
            comp(&editor, track),
            [(0, 0, 2_000), (2_000, 2_000, 4_000), (6_000, 6_000, 2_000)]
        );
        assert!(clips_by_position(&editor, track).iter().all(|clip| clip
            .fades
            .crossfade_in_from()
            .is_none()
            && clip.fades.crossfade_out_to().is_none()));
    }

    #[test]
    fn an_old_clip_that_ends_under_the_part_crosses_over_at_its_start_only() {
        let track = TrackId::new();
        let mut editor = TimelineEditorState::default();
        let mut engine = RecordingEngine::default();
        Arc::make_mut(&mut editor.timeline)
            .ensure(track)
            .clips
            .push(UiClip::test_clip(0, 2_000));
        let lane = editor.add_take_lane(track, vec![UiClip::test_clip(0, 8_000)]);
        let ctx = ArrangementCtx {
            samples_per_beat: SPB,
            ..Default::default()
        };
        editor.op_comp_from_take(&mut engine, ctx, track, lane, 1_000, 3_000);
        let clips = clips_by_position(&editor, track);
        assert_eq!(clips.len(), 2, "{clips:?}");
        assert_eq!((clips[0].position, clips[0].duration), (0, 1_000 + F));
        assert_eq!(clips[0].fades.crossfade_out_to(), Some(clips[1].id));
        // Nothing follows the part: its end keeps the short fade.
        assert_eq!(clips[1].fades.crossfade_out_to(), None);
        assert_eq!(clips[1].fades.fade_out_frames(), F);
    }
}
