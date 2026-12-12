use super::super::test_support::RecordingEngine;
use super::*;
use crate::state::PianoRollEditMode;

fn midi_track_with_clip() -> (TimelineEditorState, TrackId, ClipId) {
    let track_id = TrackId::new();
    let clip_id = ClipId::new();
    let mut timeline = TimelineEditorState::default();
    let track = timeline.ensure(track_id);
    track.note_clips.push(UiNoteClip {
        muted: false,
        id: clip_id,
        name: "Pattern 1".to_string(),
        position_beats: 0.0,
        duration_beats: 4.0,
        notes: vec![
            MidiNote {
                play: Default::default(),
                pitch: 60,
                velocity: 100,
                start_beat: 0.1,
                duration_beats: 0.5,
            },
            MidiNote {
                play: Default::default(),
                pitch: 64,
                velocity: 100,
                start_beat: 1.9,
                duration_beats: 0.5,
            },
        ],
        selected_notes: HashSet::new(),
        start_marker_beats: 0.0,
        loop_enabled: false,
        loop_start_beats: 0.0,
        loop_end_beats: 0.0,
        groove_grid: GrooveGrid::Off,
        scale: None,
        color_index: None,
    });
    (timeline, track_id, clip_id)
}

/// The fixture holds two notes: pitch 60 at beats 0.1..0.6, and
/// pitch 64 at beats 1.9..2.4.
#[allow(clippy::too_many_arguments)]
fn region(
    tracks: &mut TimelineEditorState,
    tid: TrackId,
    cid: ClipId,
    start_beat: f64,
    end_beat: f64,
    low_pitch: u8,
    high_pitch: u8,
    additive: bool,
) {
    let mut pr = PianoRollState::default();
    let mut engine = RecordingEngine::default();
    pr.update(
        PianoRollMsg::SelectNotesInRegion {
            track_id: tid,
            clip_id: cid,
            start_beat,
            end_beat,
            low_pitch,
            high_pitch,
            additive,
        },
        &mut engine,
        tracks,
        PianoRollCtx::default(),
    );
}

fn selected(tracks: &TimelineEditorState, tid: TrackId) -> HashSet<usize> {
    tracks.get(tid).unwrap().note_clips[0]
        .selected_notes
        .clone()
}

#[test]
fn a_rubber_band_catches_notes_inside_both_its_beat_and_pitch_range() {
    let (mut tracks, tid, cid) = midi_track_with_clip();

    region(&mut tracks, tid, cid, 0.0, 4.0, 0, 127, false);
    assert_eq!(selected(&tracks, tid), HashSet::from([0, 1]));

    // Same beats, pitch range excluding the second note.
    region(&mut tracks, tid, cid, 0.0, 4.0, 55, 62, false);
    assert_eq!(selected(&tracks, tid), HashSet::from([0]));

    // Same pitches, beat range excluding the first note.
    region(&mut tracks, tid, cid, 1.0, 4.0, 0, 127, false);
    assert_eq!(selected(&tracks, tid), HashSet::from([1]));
}

#[test]
fn a_note_only_clipped_by_the_edge_of_the_band_still_counts() {
    let (mut tracks, tid, cid) = midi_track_with_clip();

    // Ends at 0.3, partway through the first note's 0.1..0.6 span.
    region(&mut tracks, tid, cid, 0.0, 0.3, 0, 127, false);

    assert_eq!(selected(&tracks, tid), HashSet::from([0]));
}

#[test]
fn a_non_additive_band_replaces_the_selection_while_shift_extends_it() {
    let (mut tracks, tid, cid) = midi_track_with_clip();

    region(&mut tracks, tid, cid, 0.0, 1.0, 0, 127, false);
    assert_eq!(selected(&tracks, tid), HashSet::from([0]));

    // Non-additive band elsewhere drops the earlier note.
    region(&mut tracks, tid, cid, 1.5, 4.0, 0, 127, false);
    assert_eq!(selected(&tracks, tid), HashSet::from([1]));

    // Additive band brings it back alongside.
    region(&mut tracks, tid, cid, 0.0, 1.0, 0, 127, true);
    assert_eq!(selected(&tracks, tid), HashSet::from([0, 1]));
}

#[test]
fn add_note_updates_clip_and_engine() {
    let (mut tracks, tid, cid) = midi_track_with_clip();
    let mut pr = PianoRollState::default();
    let mut engine = RecordingEngine::default();
    pr.update(
        PianoRollMsg::AddNote {
            track_id: tid,
            clip_id: cid,
            pitch: 67,
            start_beat: 2.0,
            duration_beats: 1.0,
        },
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );
    assert_eq!(tracks.get(tid).unwrap().note_clips[0].notes.len(), 3);
    assert!(matches!(engine.0[0], EngineCommand::AddNote { .. }));
}

#[test]
fn batch_velocity_edit_updates_valid_notes_and_the_engine() {
    let (mut tracks, tid, cid) = midi_track_with_clip();
    let mut piano_roll = PianoRollState::default();
    let mut engine = RecordingEngine::default();

    piano_roll.update(
        PianoRollMsg::SetNoteVelocities {
            track_id: tid,
            clip_id: cid,
            velocities: vec![(0, 72), (1, 118), (99, 64)],
        },
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );

    let clip = &tracks.get(tid).unwrap().note_clips[0];
    assert_eq!(clip.notes[0].velocity, 72);
    assert_eq!(clip.notes[1].velocity, 118);
    assert_eq!(engine.0.len(), 2);
    assert!(matches!(
        engine.0[0],
        EngineCommand::EditNote {
            note_index: 0,
            note: MidiNote { velocity: 72, .. },
            ..
        }
    ));
    assert!(matches!(
        engine.0[1],
        EngineCommand::EditNote {
            note_index: 1,
            note: MidiNote { velocity: 118, .. },
            ..
        }
    ));
}

#[test]
fn velocity_edit_clamps_zero_without_changing_shared_selection() {
    let (mut tracks, tid, cid) = midi_track_with_clip();
    tracks.get_mut(tid).unwrap().note_clips[0].selected_notes = HashSet::from([0, 1]);
    let mut piano_roll = PianoRollState::default();
    let mut engine = RecordingEngine::default();

    piano_roll.update(
        PianoRollMsg::SetNoteVelocities {
            track_id: tid,
            clip_id: cid,
            velocities: vec![(0, 0), (1, u8::MAX)],
        },
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );

    let clip = &tracks.get(tid).unwrap().note_clips[0];
    assert_eq!(clip.notes[0].velocity, 1);
    assert_eq!(clip.notes[1].velocity, 127);
    assert_eq!(clip.selected_notes, HashSet::from([0, 1]));
}

#[test]
fn add_note_clip_creates_missing_timeline_lane_for_a_shared_track() {
    let track_id = TrackId::new();
    let mut editor = TimelineEditorState::default();
    let mut piano_roll = PianoRollState::default();
    let mut engine = RecordingEngine::default();

    let action = piano_roll.update(
        PianoRollMsg::AddNoteClipToTrack(track_id),
        &mut engine,
        &mut editor,
        PianoRollCtx::default(),
    );

    assert_eq!(editor.timeline.get(track_id).unwrap().note_clips.len(), 1);
    assert_eq!(action.select_note_clip.unwrap().0, track_id);
    assert!(matches!(engine.0[0], EngineCommand::AddNoteClip { .. }));
}

#[test]
fn remove_note_reindexes_selection() {
    let (mut tracks, tid, cid) = midi_track_with_clip();
    tracks.get_mut(tid).unwrap().note_clips[0].selected_notes = [0, 1].into_iter().collect();
    let mut pr = PianoRollState::default();
    let mut engine = RecordingEngine::default();
    pr.update(
        PianoRollMsg::RemoveNote(tid, cid, 0),
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );
    let clip = &tracks.get(tid).unwrap().note_clips[0];
    assert_eq!(clip.notes.len(), 1);
    assert_eq!(
        clip.selected_notes.iter().copied().collect::<Vec<_>>(),
        vec![0]
    );
}

#[test]
fn quantize_snaps_notes_and_reports_count() {
    let (mut tracks, tid, cid) = midi_track_with_clip();
    let mut pr = PianoRollState::default();
    let mut engine = RecordingEngine::default();
    let action = pr.update(
        PianoRollMsg::QuantizeNoteClip {
            track_id: tid,
            clip_id: cid,
        },
        &mut engine,
        &mut tracks,
        PianoRollCtx {
            snap_grid: SnapGrid::QUARTER,
            project_key: None,
        },
    );
    let clip = &tracks.get(tid).unwrap().note_clips[0];
    assert_eq!(clip.notes[0].start_beat, 0.0);
    assert_eq!(clip.notes[1].start_beat, 2.0);
    assert_eq!(action.status.as_deref(), Some("Quantized 2 note(s) to 1/4"));
}

#[test]
fn double_clip_clones_notes_and_doubles_its_length() {
    let (mut tracks, tid, cid) = midi_track_with_clip();
    let mut pr = PianoRollState::default();
    let mut engine = RecordingEngine::default();
    pr.update(
        PianoRollMsg::DoubleNoteClip(tid, cid),
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );
    let clip = &tracks.get(tid).unwrap().note_clips[0];
    assert_eq!(clip.duration_beats, 8.0);
    assert_eq!(clip.notes.len(), 4);
    assert_eq!(clip.notes[2].start_beat, 4.1);
}

#[test]
fn doubling_a_halved_clip_replaces_the_notes_hidden_past_its_end() {
    let (mut tracks, tid, cid) = midi_track_with_clip();
    let clip = &mut tracks.get_mut(tid).unwrap().note_clips[0];
    let mut hidden = clip.notes[0];
    hidden.start_beat = 5.0;
    clip.notes.push(hidden);

    PianoRollState::default().update(
        PianoRollMsg::DoubleNoteClip(tid, cid),
        &mut RecordingEngine::default(),
        &mut tracks,
        PianoRollCtx::default(),
    );

    let starts: Vec<f64> = tracks.get(tid).unwrap().note_clips[0]
        .notes
        .iter()
        .map(|note| note.start_beat)
        .collect();
    assert_eq!(starts.len(), 4);
    for (start, expected) in starts.iter().zip([0.1, 1.9, 4.1, 5.9]) {
        assert!((start - expected).abs() < 1e-9, "{starts:?}");
    }
}

#[test]
fn nudged_notes_stop_together_at_the_clip_start_and_the_top_key() {
    let (mut tracks, tid, cid) = midi_track_with_clip();
    let clip = &mut tracks.get_mut(tid).unwrap().note_clips[0];
    clip.notes[1].pitch = 127;
    clip.selected_notes = [0, 1].into_iter().collect();

    PianoRollState::default().update(
        PianoRollMsg::NudgeSelectedNotes {
            track_id: tid,
            clip_id: cid,
            delta_beats: -1.0,
            delta_semitones: 1,
        },
        &mut RecordingEngine::default(),
        &mut tracks,
        PianoRollCtx::default(),
    );

    let notes = &tracks.get(tid).unwrap().note_clips[0].notes;
    assert!(notes[0].start_beat.abs() < 1e-9);
    assert!((notes[1].start_beat - 1.8).abs() < 1e-9);
    assert_eq!((notes[0].pitch, notes[1].pitch), (60, 127));
}

#[test]
fn doubling_a_clip_sends_it_to_the_engine_as_one_insertion() {
    let (mut tracks, tid, cid) = midi_track_with_clip();
    let mut pr = PianoRollState::default();
    let mut engine = RecordingEngine::default();
    pr.update(
        PianoRollMsg::DoubleNoteClip(tid, cid),
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );
    assert!(
        matches!(
            engine.0.as_slice(),
            [
                EngineCommand::RemoveNoteClip(removed_track, removed_clip),
                EngineCommand::AddNoteClip { track_id, .. },
            ] if (*removed_track, *removed_clip, *track_id) == (tid, cid, tid)
        ),
        "one swap of the whole doubled clip, never a command per note"
    );
}

#[test]
fn enabling_loop_without_a_loop_region_loops_the_current_clip_length() {
    let (mut tracks, tid, cid) = midi_track_with_clip();
    let clip = &mut tracks.get_mut(tid).unwrap().note_clips[0];
    clip.duration_beats = 8.0;
    clip.loop_enabled = false;
    clip.loop_start_beats = 0.0;
    clip.loop_end_beats = 0.0;
    clip.notes.push(MidiNote {
        play: Default::default(),
        pitch: 67,
        velocity: 100,
        start_beat: 6.0,
        duration_beats: 0.5,
    });

    let mut piano_roll = PianoRollState::default();
    let mut engine = RecordingEngine::default();
    piano_roll.update(
        PianoRollMsg::ToggleNoteClipLoop(tid, cid),
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );

    let clip = &tracks.get(tid).unwrap().note_clips[0];
    assert!(clip.loop_enabled);
    assert_eq!(clip.loop_start_beats, 0.0);
    assert_eq!(clip.loop_end_beats, 8.0);
    assert!(matches!(
        engine.0.as_slice(),
        [EngineCommand::SetNoteClipLoop {
            enabled: true,
            loop_start_beats: 0.0,
            loop_end_beats: 8.0,
            ..
        }]
    ));
}

#[test]
fn extending_a_non_looping_clip_does_not_infer_a_loop_from_note_content() {
    let (mut tracks, tid, cid) = midi_track_with_clip();
    let mut piano_roll = PianoRollState::default();
    let mut engine = RecordingEngine::default();

    piano_roll.update(
        PianoRollMsg::ResizeNoteClipDuration {
            track_id: tid,
            clip_id: cid,
            new_duration_beats: 8.0,
        },
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );

    let clip = &tracks.get(tid).unwrap().note_clips[0];
    assert_eq!(clip.duration_beats, 8.0);
    assert!(!clip.loop_enabled);
    assert_eq!(clip.loop_start_beats, 0.0);
    assert_eq!(clip.loop_end_beats, 0.0);
}

#[test]
fn a_clip_length_drag_step_edits_the_clip_bounds_in_place() {
    let (mut tracks, tid, cid) = midi_track_with_clip();
    let clip = &mut tracks.get_mut(tid).unwrap().note_clips[0];
    clip.loop_enabled = true;
    clip.loop_start_beats = 1.0;
    clip.loop_end_beats = 4.0;
    let mut piano_roll = PianoRollState::default();
    let mut engine = RecordingEngine::default();

    piano_roll.update(
        PianoRollMsg::ResizeNoteClipDuration {
            track_id: tid,
            clip_id: cid,
            new_duration_beats: 3.0,
        },
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );

    assert!(
        matches!(
            engine.0.as_slice(),
            [EngineCommand::SetNoteClipBounds {
                track_id,
                clip_id,
                duration_beats: 3.0,
                loop_start_beats: 1.0,
                loop_end_beats: 4.0,
                ..
            }] if (*track_id, *clip_id) == (tid, cid)
        ),
        "one in-place edit, never a re-insertion of the clip and its notes"
    );
}

#[test]
fn halving_a_clip_edits_its_bounds_in_place() {
    let (mut tracks, tid, cid) = midi_track_with_clip();
    let mut piano_roll = PianoRollState::default();
    let mut engine = RecordingEngine::default();

    piano_roll.update(
        PianoRollMsg::HalveNoteClip(tid, cid),
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );

    assert!(
        matches!(
            engine.0.as_slice(),
            [EngineCommand::SetNoteClipBounds {
                track_id,
                clip_id,
                duration_beats: 2.0,
                ..
            }] if (*track_id, *clip_id) == (tid, cid)
        ),
        "one in-place edit, never three separate ones"
    );
}

#[test]
fn halving_and_regrowing_a_looped_clip_keeps_its_loop() {
    let (mut tracks, tid, cid) = midi_track_with_clip();
    let clip = &mut tracks.get_mut(tid).unwrap().note_clips[0];
    clip.loop_enabled = true;
    clip.loop_start_beats = 1.0;
    clip.loop_end_beats = 4.0;
    let mut piano_roll = PianoRollState::default();
    let mut engine = RecordingEngine::default();

    piano_roll.update(
        PianoRollMsg::HalveNoteClip(tid, cid),
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );
    piano_roll.update(
        PianoRollMsg::ResizeNoteClipDuration {
            track_id: tid,
            clip_id: cid,
            new_duration_beats: 1.5,
        },
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );
    piano_roll.update(
        PianoRollMsg::ResizeNoteClipDuration {
            track_id: tid,
            clip_id: cid,
            new_duration_beats: 16.0,
        },
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );

    let clip = &tracks.get(tid).unwrap().note_clips[0];
    assert_eq!(clip.duration_beats, 16.0);
    assert_eq!((clip.loop_start_beats, clip.loop_end_beats), (1.0, 4.0));
}

#[test]
fn turning_a_midi_loop_off_and_on_keeps_a_loop_reaching_past_the_clip() {
    let (mut tracks, tid, cid) = midi_track_with_clip();
    let clip = &mut tracks.get_mut(tid).unwrap().note_clips[0];
    clip.loop_enabled = true;
    clip.loop_start_beats = 4.0;
    clip.loop_end_beats = 8.0;
    clip.start_marker_beats = 6.0;
    let mut piano_roll = PianoRollState::default();
    let mut engine = RecordingEngine::default();

    for _ in 0..2 {
        piano_roll.update(
            PianoRollMsg::ToggleNoteClipLoop(tid, cid),
            &mut engine,
            &mut tracks,
            PianoRollCtx::default(),
        );
    }

    let clip = &tracks.get(tid).unwrap().note_clips[0];
    assert!(clip.loop_enabled);
    assert_eq!((clip.loop_start_beats, clip.loop_end_beats), (4.0, 8.0));
    assert!(matches!(
        engine.0.last(),
        Some(EngineCommand::SetNoteClipLoop {
            enabled: true,
            loop_start_beats: 4.0,
            loop_end_beats: 8.0,
            ..
        })
    ));
}

#[test]
fn start_marker_moves_without_changing_the_midi_loop_region() {
    let (mut tracks, track_id, clip_id) = midi_track_with_clip();
    let clip = &mut tracks.get_mut(track_id).unwrap().note_clips[0];
    clip.loop_enabled = true;
    clip.loop_start_beats = 1.0;
    clip.loop_end_beats = 4.0;
    let mut piano_roll = PianoRollState::default();
    let mut engine = RecordingEngine::default();

    piano_roll.update(
        PianoRollMsg::SetNoteClipStartMarker {
            track_id,
            clip_id,
            start_marker_beats: 2.0,
        },
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );

    let clip = &tracks.get(track_id).unwrap().note_clips[0];
    assert_eq!(clip.start_marker_beats, 2.0);
    assert_eq!((clip.loop_start_beats, clip.loop_end_beats), (1.0, 4.0));
    assert!(matches!(
        engine.0.as_slice(),
        [EngineCommand::SetNoteClipStartMarker {
            start_marker_beats: 2.0,
            ..
        }]
    ));
}

#[test]
fn midi_loop_region_must_be_ordered_and_may_reach_past_the_clip() {
    let (mut tracks, track_id, clip_id) = midi_track_with_clip();
    let mut piano_roll = PianoRollState::default();
    let mut engine = RecordingEngine::default();

    piano_roll.update(
        PianoRollMsg::SetNoteClipLoopRegion {
            track_id,
            clip_id,
            loop_start_beats: 5.0,
            loop_end_beats: 3.0,
        },
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );
    let clip = &tracks.get(track_id).unwrap().note_clips[0];
    assert_eq!((clip.loop_start_beats, clip.loop_end_beats), (0.0, 0.0));
    assert!(engine.0.is_empty());

    piano_roll.update(
        PianoRollMsg::SetNoteClipLoopRegion {
            track_id,
            clip_id,
            loop_start_beats: 1.0,
            loop_end_beats: 6.0,
        },
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );
    let clip = &tracks.get(track_id).unwrap().note_clips[0];
    assert_eq!((clip.loop_start_beats, clip.loop_end_beats), (1.0, 6.0));
    assert!(matches!(
        engine.0.as_slice(),
        [EngineCommand::SetNoteClipLoop { .. }]
    ));

    engine.0.clear();
    piano_roll.update(
        PianoRollMsg::SetNoteClipLoopRegion {
            track_id,
            clip_id,
            loop_start_beats: 1.0,
            loop_end_beats: 6.0,
        },
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );
    assert!(engine.0.is_empty());
}

#[test]
fn a_midi_loop_cannot_reach_a_billion_beats() {
    let (mut tracks, track_id, clip_id) = midi_track_with_clip();
    let mut piano_roll = PianoRollState::default();
    let mut engine = RecordingEngine::default();

    piano_roll.update(
        PianoRollMsg::SetNoteClipLoopRegion {
            track_id,
            clip_id,
            loop_start_beats: 0.0,
            loop_end_beats: 1.0e9,
        },
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );

    let clip = &tracks.get(track_id).unwrap().note_clips[0];
    assert!(clip.loop_end_beats < 1.0e9);
    assert!(engine.0.is_empty());
}

#[test]
fn groove_grid_updates_the_clip_and_live_engine_source() {
    let (mut tracks, tid, cid) = midi_track_with_clip();
    let mut piano_roll = PianoRollState::default();
    let mut engine = RecordingEngine::default();

    let action = piano_roll.update(
        PianoRollMsg::SetNoteClipGrooveGrid(tid, cid, GrooveGrid::Sixteenth),
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );

    assert_eq!(
        tracks.get(tid).unwrap().note_clips[0].groove_grid,
        GrooveGrid::Sixteenth
    );
    assert!(matches!(
        engine.0[0],
        EngineCommand::SetNoteClipGrooveGrid {
            track_id,
            clip_id,
            groove_grid: GrooveGrid::Sixteenth,
        } if track_id == tid && clip_id == cid
    ));
    assert_eq!(
        action.status.as_deref(),
        Some("Clip Swing follows Track on 1/16")
    );
}

#[test]
fn toggle_edit_mode_flips_and_reports() {
    let mut pr = PianoRollState::default();
    let mut engine = RecordingEngine::default();
    let mut tracks = TimelineEditorState::default();
    let action = pr.update(
        PianoRollMsg::ToggleEditMode,
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );
    assert_eq!(pr.edit_mode, PianoRollEditMode::Draw);
    assert_eq!(action.status.as_deref(), Some("Piano roll: Draw mode"));
}

#[test]
fn a_drawn_note_snaps_to_the_scale_and_becomes_its_chord() {
    use foniq_core::scale::{ChordKind, Scale, ScaleKind};
    let (mut tracks, track_id, clip_id) = midi_track_with_clip();
    let mut state = PianoRollState {
        chord: ChordKind::ScaleTriad,
        ..PianoRollState::default()
    };
    let mut engine = RecordingEngine::default();
    state.update(
        PianoRollMsg::SetScale(
            track_id,
            clip_id,
            Some(Scale {
                root: 0,
                kind: ScaleKind::Major,
            }),
        ),
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );
    let before = tracks.get(track_id).unwrap().note_clips[0].notes.len();
    state.update(
        PianoRollMsg::AddNote {
            track_id,
            clip_id,
            // C sharp moves down to C.
            pitch: 61,
            start_beat: 3.0,
            duration_beats: 1.0,
        },
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );
    let notes = &tracks.get(track_id).unwrap().note_clips[0].notes;
    let pitches: Vec<u8> = notes[before..].iter().map(|note| note.pitch).collect();
    assert_eq!(pitches, [60, 64, 67]);
    assert_eq!(engine.0.len(), 3);

    // Moving a note keeps it in the clip's scale.
    let index = before;
    let mut moved = tracks.get(track_id).unwrap().note_clips[0].notes[index];
    moved.pitch = 66;
    state.update(
        PianoRollMsg::EditNote(track_id, clip_id, index, moved),
        &mut engine,
        &mut tracks,
        PianoRollCtx::default(),
    );
    assert_eq!(
        tracks.get(track_id).unwrap().note_clips[0].notes[index].pitch,
        65
    );
}

#[test]
fn dragging_the_lane_edge_up_makes_it_taller_within_its_limits() {
    use crate::widgets::piano_roll::VelocityLaneWidget as Lane;
    let mut state = PianoRollState::default();
    assert_eq!(state.lane_height, Lane::HEIGHT);
    state.resize_lane_to(100.0);
    assert_eq!(state.lane_height, Lane::HEIGHT, "nothing is held yet");

    state.lane_resize = Some((300.0, state.lane_height));
    state.resize_lane_to(270.0);
    assert_eq!(state.lane_height, Lane::HEIGHT + 30.0);
    state.resize_lane_to(5_000.0);
    assert_eq!(state.lane_height, Lane::MIN_HEIGHT);
    state.resize_lane_to(-5_000.0);
    assert_eq!(state.lane_height, Lane::MAX_HEIGHT);
    state.resize_lane_to(f32::NAN);
    assert_eq!(state.lane_height, Lane::HEIGHT, "a bad pointer falls back");

    assert!(state.end_lane_resize());
    assert!(!state.end_lane_resize());
}

#[test]
fn crop_keeps_what_the_clip_plays_where_it_plays_it() {
    let (mut editor, track_id, clip_id) = midi_track_with_clip();
    let note = |start_beat| MidiNote {
        play: Default::default(),
        pitch: 60,
        velocity: 100,
        start_beat,
        duration_beats: 0.5,
    };
    let clip = Arc::make_mut(&mut editor.timeline)
        .get_mut(track_id)
        .unwrap()
        .note_clips
        .first_mut()
        .unwrap();
    // Starts a beat into its content and ends before the last note.
    clip.position_beats = 4.0;
    clip.duration_beats = 4.0;
    clip.start_marker_beats = 1.0;
    clip.loop_enabled = false;
    clip.notes = vec![note(0.0), note(2.0), note(9.0)];

    PianoRollState::default().update(
        PianoRollMsg::CropNoteClip(track_id, clip_id),
        &mut RecordingEngine::default(),
        &mut editor,
        PianoRollCtx::default(),
    );

    let clip = &editor.timeline.get(track_id).unwrap().note_clips[0];
    assert_eq!(clip.position_beats, 5.0);
    assert_eq!(clip.duration_beats, 0.5);
    assert_eq!(clip.notes.len(), 1);
}

fn run(tracks: &mut TimelineEditorState, msg: PianoRollMsg, grid: SnapGrid) {
    PianoRollState::default().update(
        msg,
        &mut RecordingEngine::default(),
        tracks,
        PianoRollCtx {
            snap_grid: grid,
            project_key: None,
        },
    );
}

fn starts(tracks: &TimelineEditorState, tid: TrackId) -> Vec<(u8, f64, f64)> {
    tracks.get(tid).unwrap().note_clips[0]
        .notes
        .iter()
        .map(|n| (n.pitch, n.start_beat, n.duration_beats))
        .collect()
}

fn with_notes(notes: &[(u8, f64, f64)]) -> (TimelineEditorState, TrackId, ClipId) {
    let (mut tracks, tid, cid) = midi_track_with_clip();
    tracks.get_mut(tid).unwrap().note_clips[0].notes = notes
        .iter()
        .map(|&(pitch, start_beat, duration_beats)| MidiNote {
            play: Default::default(),
            pitch,
            velocity: 100,
            start_beat,
            duration_beats,
        })
        .collect();
    (tracks, tid, cid)
}

#[test]
fn a_new_clip_goes_after_the_last_one() {
    let (mut tracks, tid, _) = midi_track_with_clip();
    run(
        &mut tracks,
        PianoRollMsg::AddNoteClipToTrack(tid),
        SnapGrid::QUARTER,
    );
    let clips = &tracks.get(tid).unwrap().note_clips;
    assert_eq!(
        clips[1].position_beats,
        clips[0].position_beats + clips[0].duration_beats
    );
}

#[test]
fn doubling_stops_at_a_clip_too_full() {
    let (mut tracks, tid, cid) = with_notes(&[(60, 0.0, 1.0)]);
    for _ in 0..40 {
        run(
            &mut tracks,
            PianoRollMsg::DoubleNoteClip(tid, cid),
            SnapGrid::QUARTER,
        );
    }
    assert!(tracks.get(tid).unwrap().note_clips[0].duration_beats <= NOTE_CONTENT_END_BEATS);
    assert!(starts(&tracks, tid).len() <= 20_000);
}

#[test]
fn a_note_held_past_the_end_stops_where_its_doubled_copy_begins() {
    let (mut tracks, tid, cid) = with_notes(&[(60, 3.0, 6.0)]);
    run(
        &mut tracks,
        PianoRollMsg::DoubleNoteClip(tid, cid),
        SnapGrid::QUARTER,
    );
    assert_eq!(starts(&tracks, tid), [(60, 3.0, 4.0), (60, 7.0, 6.0)]);
}

#[test]
fn quantize_neither_stacks_notes_nor_pushes_one_off_the_clip() {
    let (mut tracks, tid, cid) = with_notes(&[(60, 0.9, 0.5), (60, 1.1, 0.5), (62, 3.9, 0.1)]);
    let quantize = PianoRollMsg::QuantizeNoteClip {
        track_id: tid,
        clip_id: cid,
    };
    run(&mut tracks, quantize, SnapGrid::QUARTER);
    assert_eq!(starts(&tracks, tid), [(60, 1.0, 0.5), (62, 3.0, 0.1)]);
}

#[test]
fn quantize_keeps_to_the_selected_notes() {
    let (mut tracks, tid, cid) = with_notes(&[(60, 0.9, 0.5), (62, 1.9, 0.5)]);
    tracks.get_mut(tid).unwrap().note_clips[0].selected_notes = [1].into_iter().collect();
    let quantize = PianoRollMsg::QuantizeNoteClip {
        track_id: tid,
        clip_id: cid,
    };
    run(&mut tracks, quantize, SnapGrid::QUARTER);
    assert_eq!(starts(&tracks, tid), [(60, 0.9, 0.5), (62, 2.0, 0.5)]);
}

#[test]
fn halving_never_lengthens_a_tiny_clip() {
    let (mut tracks, tid, cid) = midi_track_with_clip();
    tracks.get_mut(tid).unwrap().note_clips[0].duration_beats = 0.125;
    run(
        &mut tracks,
        PianoRollMsg::HalveNoteClip(tid, cid),
        SnapGrid::QUARTER,
    );
    assert_eq!(tracks.get(tid).unwrap().note_clips[0].duration_beats, 0.125);
}

#[test]
fn step_input_writes_inside_a_shortened_clip_and_never_twice() {
    let (mut tracks, tid, cid) = with_notes(&[]);
    let mut piano_roll = PianoRollState::default();
    let mut send = |tracks: &mut TimelineEditorState, msg: PianoRollMsg| {
        piano_roll.update(
            msg,
            &mut RecordingEngine::default(),
            tracks,
            PianoRollCtx {
                snap_grid: SnapGrid::QUARTER,
                project_key: None,
            },
        );
    };
    let key = |on: bool| {
        if on {
            PianoRollMsg::StepNoteOn {
                pitch: 60,
                velocity: 100,
                audition: false,
            }
        } else {
            PianoRollMsg::StepNoteOff {
                pitch: 60,
                audition: false,
            }
        }
    };
    send(&mut tracks, PianoRollMsg::ToggleStepInput(tid, cid));
    for _ in 0..3 {
        send(&mut tracks, PianoRollMsg::StepMove { forward: true });
    }
    tracks.get_mut(tid).unwrap().note_clips[0].duration_beats = 2.0;
    send(&mut tracks, key(true));
    send(&mut tracks, key(false));
    send(&mut tracks, PianoRollMsg::StepMove { forward: false });
    send(&mut tracks, key(true));
    assert_eq!(starts(&tracks, tid), [(60, 0.0, 1.0)]);
}
