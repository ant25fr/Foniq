//! The rest of the piano roll's `update`: one part per run of messages, chained so
//! the last names every message the earlier ones handle and the compiler
//! keeps the match exhaustive.

use super::*;

impl PianoRollState {
    pub(super) fn update_part_2(
        &mut self,
        msg: PianoRollMsg,
        tracks: &mut TimelineContent,
        engine: &mut impl EngineHandle,
        ctx: PianoRollCtx,
        action: &mut PianoRollAction,
    ) {
        match msg {
            PianoRollMsg::ToggleStepInput(track_id, clip_id) => {
                self.toggle_step_input(track_id, clip_id);
                action.status = Some(if self.step.is_some() {
                    "Step input: play notes, arrows move, Backspace deletes".to_string()
                } else {
                    "Step input off".to_string()
                });
            }
            PianoRollMsg::Steps(msg) => self.steps.apply(msg),
            PianoRollMsg::SetStep {
                track_id,
                clip_id,
                pitch,
                start_beat,
                step_beats,
                on,
            } => {
                // The lane follows the row written.
                self.steps.row = Some(pitch);
                steps::set_step(
                    tracks,
                    engine,
                    (track_id, clip_id),
                    pitch,
                    (start_beat, step_beats),
                    on,
                );
            }
            PianoRollMsg::StepNoteOn {
                pitch, velocity, ..
            } => self.step_note_on(tracks, engine, pitch, velocity, ctx),
            PianoRollMsg::StepNoteOff { pitch, .. } => self.step_note_off(tracks, pitch, ctx),
            PianoRollMsg::StepMove { forward } => self.step_move(tracks, forward, ctx),
            PianoRollMsg::StepDelete => self.step_delete(tracks, engine, ctx),
            PianoRollMsg::SetScale(track_id, clip_id, scale) => {
                if let Some(clip) = find_track_mut(tracks, track_id)
                    .and_then(|track| track.note_clips.iter_mut().find(|c| c.id == clip_id))
                {
                    clip.scale = scale;
                }
            }
            PianoRollMsg::ToggleScaleSnap => self.snap_to_scale = !self.snap_to_scale,
            PianoRollMsg::SetChord(chord) => self.chord = chord,
            PianoRollMsg::RemoveNote(track_id, clip_id, note_index) => {
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        if note_index < clip.notes.len() {
                            clip.notes.remove(note_index);
                            // Re-index: remove deleted index, shift down any higher indices
                            clip.selected_notes.remove(&note_index);
                            clip.selected_notes = clip
                                .selected_notes
                                .iter()
                                .map(|&i| if i > note_index { i - 1 } else { i })
                                .collect();
                        }
                    }
                }
                engine.send(EngineCommand::RemoveNote {
                    track_id,
                    clip_id,
                    note_index,
                });
            }
            PianoRollMsg::EditNote(track_id, clip_id, note_index, mut new_note) => {
                // A note moved to another pitch lands on the scale.
                if let Some(clip) = find_track(tracks, track_id)
                    .and_then(|track| track.note_clips.iter().find(|c| c.id == clip_id))
                {
                    let moved = clip
                        .notes
                        .get(note_index)
                        .is_some_and(|note| note.pitch != new_note.pitch);
                    let scale = clip.scale.or(ctx.project_key);
                    if let Some(scale) = scale.filter(|_| self.snap_to_scale && moved) {
                        new_note.pitch = scale.snap(new_note.pitch);
                    }
                }
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        if note_index < clip.notes.len() {
                            clip.notes[note_index] = new_note;
                        }
                    }
                }
                engine.send(EngineCommand::EditNote {
                    track_id,
                    clip_id,
                    note_index,
                    note: new_note,
                });
            }
            PianoRollMsg::ShowLane(lane) => self.lane = lane,
            // From the height on screen: a short panel shows less than the
            // one kept, and the edge must follow the pointer at once.
            PianoRollMsg::BeginLaneResize { y, height } => self.lane_resize = Some((y, height)),
            PianoRollMsg::SetNoteLaneValues {
                track_id,
                clip_id,
                lane,
                values,
            } => edit_notes(tracks, engine, track_id, clip_id, values, |note, value| {
                note.play = lane.with_value(note.play, value)
            }),
            PianoRollMsg::SetNoteVelocities {
                track_id,
                clip_id,
                velocities,
            } => edit_notes(
                tracks,
                engine,
                track_id,
                clip_id,
                velocities,
                |note, velocity| {
                    note.velocity = velocity.clamp(1, 127);
                },
            ),
            PianoRollMsg::SetNoteDurations {
                track_id,
                clip_id,
                durations,
            } => edit_notes(
                tracks,
                engine,
                track_id,
                clip_id,
                durations,
                |note, duration| {
                    note.duration_beats = duration;
                },
            ),
            other => self.update_part_3(other, tracks, engine, ctx, action),
        }
    }

    pub(super) fn update_part_3(
        &mut self,
        msg: PianoRollMsg,
        tracks: &mut TimelineContent,
        engine: &mut impl EngineHandle,
        ctx: PianoRollCtx,
        action: &mut PianoRollAction,
    ) {
        match msg {
            PianoRollMsg::SelectNote(track_id, clip_id, note_index, shift_held) => {
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        match note_index {
                            Some(idx) => {
                                if shift_held {
                                    // Toggle note in/out of selection
                                    if !clip.selected_notes.remove(&idx) {
                                        clip.selected_notes.insert(idx);
                                    }
                                } else {
                                    // Clear all, select only this note
                                    clip.selected_notes.clear();
                                    clip.selected_notes.insert(idx);
                                }
                            }
                            None => {
                                clip.selected_notes.clear();
                            }
                        }
                    }
                }
            }
            PianoRollMsg::SelectAllNotes(track_id, clip_id) => {
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        clip.selected_notes = (0..clip.notes.len()).collect();
                    }
                }
            }
            PianoRollMsg::SelectNotesInRegion {
                track_id,
                clip_id,
                start_beat,
                end_beat,
                low_pitch,
                high_pitch,
                additive,
            } => {
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        if !additive {
                            clip.selected_notes.clear();
                        }
                        for (index, note) in clip.notes.iter().enumerate() {
                            // Overlap, not containment: a note only clipped
                            // by the edge of the box still reads as caught.
                            let overlaps_time = note.start_beat < end_beat
                                && note.start_beat + note.duration_beats > start_beat;
                            if overlaps_time && (low_pitch..=high_pitch).contains(&note.pitch) {
                                clip.selected_notes.insert(index);
                            }
                        }
                    }
                }
            }
            PianoRollMsg::RemoveSelectedNotes(track_id, clip_id) => {
                // Collect indices to remove in reverse order
                let indices_to_remove: Vec<usize> =
                    if let Some(track) = find_track(tracks, track_id) {
                        if let Some(clip) = track.note_clips.iter().find(|c| c.id == clip_id) {
                            let mut indices: Vec<usize> = clip
                                .selected_notes
                                .iter()
                                .copied()
                                .filter(|&i| i < clip.notes.len())
                                .collect();
                            indices.sort_unstable_by(|a, b| b.cmp(a));
                            indices
                        } else {
                            Vec::new()
                        }
                    } else {
                        Vec::new()
                    };

                // Remove from engine in reverse order (indices stay valid)
                for &idx in &indices_to_remove {
                    engine.send(EngineCommand::RemoveNote {
                        track_id,
                        clip_id,
                        note_index: idx,
                    });
                }

                // Remove from UI state
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        for &idx in &indices_to_remove {
                            if idx < clip.notes.len() {
                                clip.notes.remove(idx);
                            }
                        }
                        clip.selected_notes.clear();
                    }
                }
            }
            PianoRollMsg::NudgeSelectedNotes {
                track_id,
                clip_id,
                delta_beats,
                delta_semitones,
            } => {
                let mut updates: Vec<(usize, MidiNote)> = Vec::new();
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        let indices: Vec<usize> = clip
                            .selected_notes
                            .iter()
                            .copied()
                            .filter(|&i| i < clip.notes.len())
                            .collect();
                        // In scale mode the arrows step through the scale's
                        // degrees; octaves stay octaves.
                        let scale = clip.scale.or(ctx.project_key).filter(|_| {
                            self.snap_to_scale && delta_semitones.unsigned_abs() % 12 != 0
                        });
                        // The selection moves as one block: it stops at the
                        // clip's start and at the ends of the keyboard
                        // instead of folding onto itself.
                        let earliest = indices
                            .iter()
                            .map(|&i| clip.notes[i].start_beat)
                            .fold(f64::INFINITY, f64::min);
                        let delta_beats = delta_beats.max(-earliest.max(0.0));
                        let fits = indices.iter().all(|&i| {
                            let moved = clip.notes[i].pitch as i16 + delta_semitones as i16;
                            (0..=127).contains(&moved)
                        });
                        for &idx in &indices {
                            let note = &mut clip.notes[idx];
                            note.start_beat = (note.start_beat + delta_beats).max(0.0);
                            note.pitch = match scale {
                                Some(scale) => scale.shift(note.pitch, delta_semitones.into()),
                                None if fits => (note.pitch as i16 + delta_semitones as i16) as u8,
                                None => note.pitch,
                            };
                            updates.push((idx, *note));
                        }
                    }
                }
                for (idx, note) in updates {
                    engine.send(EngineCommand::EditNote {
                        track_id,
                        clip_id,
                        note_index: idx,
                        note,
                    });
                }
            }
            PianoRollMsg::MoveNotesAbsolute {
                track_id,
                clip_id,
                moves,
            } => {
                let mut updates: Vec<(usize, MidiNote)> = Vec::new();
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        let scale = clip
                            .scale
                            .or(ctx.project_key)
                            .filter(|_| self.snap_to_scale);
                        for &(idx, new_beat, new_pitch) in &moves {
                            if idx < clip.notes.len() {
                                let new_pitch = match scale {
                                    Some(scale) if clip.notes[idx].pitch != new_pitch => {
                                        scale.snap(new_pitch)
                                    }
                                    _ => new_pitch,
                                };
                                clip.notes[idx].start_beat = new_beat;
                                clip.notes[idx].pitch = new_pitch;
                                updates.push((idx, clip.notes[idx]));
                            }
                        }
                    }
                }
                for (idx, note) in updates {
                    engine.send(EngineCommand::EditNote {
                        track_id,
                        clip_id,
                        note_index: idx,
                        note,
                    });
                }
            }
            PianoRollMsg::DuplicateNotes {
                track_id,
                clip_id,
                source_indices,
            } => {
                let mut added: Vec<MidiNote> = Vec::new();
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        let mut copies = Vec::new();
                        for &idx in &source_indices {
                            if let Some(note) = clip.notes.get(idx) {
                                copies.push(*note);
                            }
                        }
                        let first_new = clip.notes.len();
                        clip.notes.extend_from_slice(&copies);
                        clip.selected_notes = (first_new..clip.notes.len()).collect();
                        added = copies;
                    }
                }
                for note in added {
                    engine.send(EngineCommand::AddNote {
                        track_id,
                        clip_id,
                        insertion: foniq_engine::clip_insertion::PreparedNoteInsertion::new(note),
                    });
                }
                action.status = Some("Duplicated notes".to_string());
            }
            PianoRollMsg::DuplicateSelectedNotes { track_id, clip_id } => {
                let source_indices: Vec<usize> = if let Some(track) = find_track(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter().find(|c| c.id == clip_id) {
                        let mut indices: Vec<usize> = clip
                            .selected_notes
                            .iter()
                            .copied()
                            .filter(|&i| i < clip.notes.len())
                            .collect();
                        indices.sort_unstable();
                        indices
                    } else {
                        Vec::new()
                    }
                } else {
                    Vec::new()
                };
                if source_indices.is_empty() {
                    action.status = Some("No notes selected".to_string());
                    return;
                }
                self.update_part_3(
                    PianoRollMsg::DuplicateNotes {
                        track_id,
                        clip_id,
                        source_indices,
                    },
                    tracks,
                    engine,
                    ctx,
                    action,
                );
            }
            other => self.update_part_4(other, tracks, engine, ctx, action),
        }
    }

    pub(super) fn update_part_4(
        &mut self,
        msg: PianoRollMsg,
        tracks: &mut TimelineContent,
        engine: &mut impl EngineHandle,
        ctx: PianoRollCtx,
        action: &mut PianoRollAction,
    ) {
        match msg {
            PianoRollMsg::DoubleNoteClip(track_id, clip_id) => {
                let mut sync_data = None;
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        let orig_dur = clip.duration_beats;
                        if clip.notes.len() > MOST_DOUBLED_NOTES / 2
                            || orig_dur * 2.0 > NOTE_CONTENT_END_BEATS
                        {
                            action.status = Some("The clip is too long to double".to_string());
                            return;
                        }
                        // Notes hidden past the end, as a halved Clip keeps
                        // them, would play on top of the copies: the copies
                        // take their place.
                        let from_its_start = clip.start_marker_beats == 0.0
                            && (!clip.loop_enabled
                                || (clip.loop_start_beats == 0.0
                                    && clip.loop_end_beats >= orig_dur - 1e-9));
                        if from_its_start {
                            let before = clip.notes.len();
                            clip.notes
                                .retain(|n| !(orig_dur..orig_dur * 2.0).contains(&n.start_beat));
                            if clip.notes.len() != before {
                                clip.selected_notes.clear();
                            }
                        }
                        let cloned_notes: Vec<MidiNote> = clip
                            .notes
                            .iter()
                            .filter(|n| !from_its_start || n.start_beat < orig_dur)
                            .map(|n| MidiNote {
                                start_beat: n.start_beat + orig_dur,
                                ..*n
                            })
                            .collect();
                        // A note held past the end stops where its copy
                        // begins.
                        for note in &mut clip.notes {
                            for copy in &cloned_notes {
                                if copy.pitch == note.pitch
                                    && copy.start_beat > note.start_beat
                                    && copy.start_beat < note.start_beat + note.duration_beats
                                {
                                    note.duration_beats = copy.start_beat - note.start_beat;
                                }
                            }
                        }
                        clip.notes.extend_from_slice(&cloned_notes);
                        // The wheels and aftertouch go with their notes.
                        if from_its_start {
                            clip.controllers
                                .retain(|e| !(orig_dur..orig_dur * 2.0).contains(&e.beat));
                        }
                        let copied: Vec<_> = clip
                            .controllers
                            .iter()
                            .filter(|e| !from_its_start || e.beat < orig_dur)
                            .map(|e| {
                                let mut copy = *e;
                                copy.beat += orig_dur;
                                copy
                            })
                            .collect();
                        clip.controllers.extend(copied);
                        foniq_core::midi_expression::sort_controllers(&mut clip.controllers);
                        let was_full_clip_loop = clip.loop_enabled
                            && clip.loop_start_beats == clip.start_marker_beats
                            && (clip.loop_end_beats - clip.duration_beats).abs() < 1e-9;
                        clip.duration_beats *= 2.0;
                        if was_full_clip_loop {
                            clip.loop_end_beats = clip.duration_beats;
                        }
                        action.grown_clip = Some((track_id, clip_id));
                        sync_data = Some(clip.clone());
                    }
                }
                if let Some(clip) = sync_data {
                    engine.send(EngineCommand::RemoveNoteClip(track_id, clip_id));
                    engine.send(clip.add_command(track_id));
                    action.status = Some("Doubled clip length".to_string());
                }
            }
            PianoRollMsg::CropNoteClip(track_id, clip_id) => {
                let mut sync_data = None;
                if let Some(track) = find_track_mut(tracks, track_id) {
                    if let Some(clip) = track.note_clips.iter_mut().find(|c| c.id == clip_id) {
                        // What the clip plays: the loop written out, nothing
                        // hidden before its start or past its end.
                        let played = crate::domains::arrangement::visible_notes(
                            clip,
                            0.0,
                            clip.duration_beats,
                        );
                        let controllers = crate::domains::arrangement::visible_controllers(
                            clip,
                            0.0,
                            clip.duration_beats,
                        );
                        if !played.is_empty() {
                            let min_beat = played
                                .iter()
                                .map(|n| n.start_beat)
                                .fold(f64::INFINITY, f64::min);
                            let max_beat = played
                                .iter()
                                .map(|n| n.start_beat + n.duration_beats)
                                .fold(f64::NEG_INFINITY, f64::max);

                            // Shift notes so first note starts at 0
                            clip.notes = played;
                            for note in &mut clip.notes {
                                note.start_beat -= min_beat;
                            }
                            clip.selected_notes.clear();
                            // A wheel moved before the first note keeps its
                            // place at the new start.
                            clip.controllers = controllers;
                            for event in &mut clip.controllers {
                                event.beat = (event.beat - min_beat).max(0.0);
                            }
                            clip.controllers
                                .retain(|event| event.beat < max_beat - min_beat);
                            clip.position_beats += min_beat;
                            clip.duration_beats = max_beat - min_beat;
                            clip.start_marker_beats = 0.0;
                            clip.loop_enabled = false;
                            clip.loop_start_beats = 0.0;
                            clip.loop_end_beats = 0.0;

                            sync_data = Some(clip.clone());
                        }
                    }
                }
                // Sync to engine outside the mutable borrow
                if let Some(clip) = sync_data {
                    engine.send(EngineCommand::RemoveNoteClip(track_id, clip_id));
                    engine.send(clip.add_command(track_id));
                }
                action.status = Some("Cropped clip to content".to_string());
            }
            PianoRollMsg::ScrollY(y) => {
                self.scroll_y = y;
            }
            PianoRollMsg::HalveNoteClip(track_id, clip_id) => {
                if let Some(clip) = find_track_mut(tracks, track_id)
                    .and_then(|track| track.note_clips.iter_mut().find(|c| c.id == clip_id))
                {
                    // Never longer than it was, however short.
                    let shortest = clip.duration_beats.min(SHORTEST_HALVED_BEATS);
                    clip.resize((clip.duration_beats / 2.0).max(shortest));
                    engine.send(clip.bounds_command(track_id));
                }
                action.status = Some("Halved clip duration".to_string());
            }
            PianoRollMsg::ToggleEditMode => {
                use crate::state::PianoRollEditMode;
                self.edit_mode = match self.edit_mode {
                    PianoRollEditMode::Select => PianoRollEditMode::Draw,
                    PianoRollEditMode::Draw => PianoRollEditMode::Select,
                };
                let mode_name = match self.edit_mode {
                    PianoRollEditMode::Select => "Select",
                    PianoRollEditMode::Draw => "Draw",
                };
                action.status = Some(format!("Piano roll: {mode_name} mode"));
            }
            PianoRollMsg::QuantizeNoteClip { track_id, clip_id } => {
                quantize_note_clip(tracks, track_id, clip_id, ctx.snap_grid, engine, action);
            }
            PianoRollMsg::GenerateNoteClip {
                track_id,
                clip_id,
                kind,
                seed,
            } => {
                generate_note_clip(
                    tracks,
                    (track_id, clip_id),
                    (kind, seed),
                    (ctx.project_key, &ctx.meter),
                    engine,
                    action,
                );
            }
            // Handled by the parts before this one.
            PianoRollMsg::ToggleNoteClipLoop(..)
            | PianoRollMsg::SetNoteClipGrooveGrid(..)
            | PianoRollMsg::SetNoteClipLoopRegion { .. }
            | PianoRollMsg::SetStepLoopEnd { .. }
            | PianoRollMsg::SetNoteClipStartMarker { .. }
            | PianoRollMsg::AddNoteClipToTrack(..)
            | PianoRollMsg::AddNote { .. }
            | PianoRollMsg::SetSelectedNotePlay { .. }
            | PianoRollMsg::ToggleStepInput(..)
            | PianoRollMsg::Steps(..)
            | PianoRollMsg::SetStep { .. }
            | PianoRollMsg::StepNoteOn { .. }
            | PianoRollMsg::StepNoteOff { .. }
            | PianoRollMsg::StepMove { .. }
            | PianoRollMsg::StepDelete
            | PianoRollMsg::SetScale(..)
            | PianoRollMsg::ToggleScaleSnap
            | PianoRollMsg::SetChord(..)
            | PianoRollMsg::RemoveNote(..)
            | PianoRollMsg::EditNote(..)
            | PianoRollMsg::ShowLane(..)
            | PianoRollMsg::BeginLaneResize { .. }
            | PianoRollMsg::SetNoteLaneValues { .. }
            | PianoRollMsg::SetNoteVelocities { .. }
            | PianoRollMsg::SetNoteDurations { .. }
            | PianoRollMsg::SelectNote(..)
            | PianoRollMsg::SelectAllNotes(..)
            | PianoRollMsg::SelectNotesInRegion { .. }
            | PianoRollMsg::RemoveSelectedNotes(..)
            | PianoRollMsg::NudgeSelectedNotes { .. }
            | PianoRollMsg::MoveNotesAbsolute { .. }
            | PianoRollMsg::DuplicateNotes { .. }
            | PianoRollMsg::DuplicateSelectedNotes { .. } => {}
        }
    }
}
