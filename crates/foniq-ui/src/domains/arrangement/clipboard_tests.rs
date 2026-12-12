use std::collections::HashSet;
use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::{MidiNote, TrackKind};

use super::*;
use crate::domains::perform::{Section, SectionTimelineEditor};
use crate::domains::test_support::RecordingEngine;
use crate::state::{
    new_master_track, ClipClipboard, ClipboardClip, ProjectTrack, ProjectTracksState,
    TimelineEditorState, UiClip, UiNoteClip,
};

fn project_tracks(kinds: &[TrackKind]) -> ProjectTracksState {
    ProjectTracksState {
        cue_markers: Default::default(),
        key: None,
        reduced_latency_monitoring: false,
        midi_mappings: Vec::new(),
        tracks: kinds
            .iter()
            .enumerate()
            .map(|(index, kind)| {
                let id = TrackId::new();
                if kind.is_midi() {
                    ProjectTrack::new_instrument(
                        id,
                        format!("MIDI {}", index + 1),
                        *kind,
                        index as u8,
                    )
                } else {
                    ProjectTrack::new(id, format!("Audio {}", index + 1), index as u8)
                }
            })
            .collect(),
        master: new_master_track(),
        buses: Vec::new(),
        next_track_number: kinds.len() as u32 + 1,
    }
}

fn audio_clip(position: u64) -> UiClip {
    UiClip {
        gain_envelope: Default::default(),
        muted: false,
        stretch: Default::default(),
        color_index: None,
        id: ClipId::new(),
        name: "Audio".into(),
        audio: Arc::new(DecodedAudio {
            channels: vec![vec![0.0; 800]],
            sample_rate: 48_000,
        }),
        source: crate::state::UiClip::test_source(),
        position,
        source_offset: 0,
        start_marker: 0,
        duration: 200,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 0,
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
    }
}

fn note_clip(position_beats: f64) -> UiNoteClip {
    UiNoteClip {
        muted: false,
        id: ClipId::new(),
        name: "MIDI".into(),
        position_beats,
        duration_beats: 2.0,
        notes: vec![MidiNote {
            play: Default::default(),
            pitch: 60,
            velocity: 100,
            start_beat: 0.25,
            duration_beats: 0.5,
        }],
        selected_notes: HashSet::from([0]),
        start_marker_beats: 0.0,
        loop_enabled: false,
        loop_start_beats: 0.0,
        loop_end_beats: 0.0,
        groove_grid: foniq_core::perform::GrooveGrid::Off,
        scale: None,
        color_index: None,
    }
}

fn copy(
    editor: &mut TimelineEditorState,
    project: &ProjectTracksState,
    clipboard: &mut ClipClipboard,
    ctx: ArrangementCtx,
) -> ArrangementAction {
    editor.update_clipboard(
        project,
        ArrangementMsg::CopySelectedClips,
        clipboard,
        &mut RecordingEngine::default(),
        ctx,
    )
}

fn paste(
    editor: &mut TimelineEditorState,
    project: &ProjectTracksState,
    clipboard: &mut ClipClipboard,
    ctx: ArrangementCtx,
) -> (ArrangementAction, RecordingEngine) {
    let mut engine = RecordingEngine::default();
    let action = editor.update_clipboard(
        project,
        ArrangementMsg::PasteClips,
        clipboard,
        &mut engine,
        ctx,
    );
    (action, engine)
}

#[test]
fn copy_and_paste_pass_over_the_tracks_of_a_folded_group() {
    let mut project = project_tracks(&[TrackKind::Audio; 5]);
    let [a, b, c, hidden, d] = [0, 1, 2, 3, 4].map(|index| project.tracks[index].id);
    let mut group = ProjectTrack::new(TrackId::new(), "Group".into(), 4);
    group.is_group = true;
    group.folded = true;
    project.tracks[3].output = Some(group.id);
    project.buses.push(group);
    assert!(project.is_folded_away(hidden));

    let mut editor = TimelineEditorState::default();
    for track_id in [a, b] {
        let clip = audio_clip(600);
        editor
            .selected_clips
            .insert(ArrangementSelection::AudioClip {
                track_id,
                clip_id: clip.id,
            });
        Arc::make_mut(&mut editor.timeline)
            .ensure(track_id)
            .clips
            .push(clip);
    }
    let mut clipboard = ClipClipboard::default();
    let ctx = ArrangementCtx {
        samples_per_beat: 100.0,
        playhead_samples: 9_000,
        playhead_beats: 90.0,
        meter: foniq_core::meter::MeterMap::FOUR_FOUR,
    };
    copy(&mut editor, &project, &mut clipboard, ctx);
    // Pasted from C, the second clip lands on D, the next track shown.
    editor.selected_track = Some(c);
    let (action, _) = paste(&mut editor, &project, &mut clipboard, ctx);

    assert!(action.mark_dirty);
    let clips_on = |id| {
        editor
            .timeline
            .by_track
            .get(&id)
            .map_or(0, |c| c.clips.len())
    };
    assert_eq!([a, b, c, hidden, d].map(clips_on), [1, 1, 1, 0, 1]);
}

#[test]
fn audio_cross_timeline_paste_remints_identity_and_anchors_at_playhead() {
    let project = project_tracks(&[TrackKind::Audio, TrackKind::Audio]);
    let source_track = project.tracks[0].id;
    let destination_track = project.tracks[1].id;
    let mut source = audio_clip(600);
    let source_id = source.id;
    source.fades =
        foniq_core::track::ClipFades::default().linked_fade_out(50, ClipId::new(), source.duration);
    let media = Arc::clone(&source.audio);
    let mut source_editor = TimelineEditorState::default();
    Arc::make_mut(&mut source_editor.timeline)
        .ensure(source_track)
        .clips
        .push(source);
    source_editor
        .selected_clips
        .insert(ArrangementSelection::AudioClip {
            track_id: source_track,
            clip_id: source_id,
        });
    let mut clipboard = ClipClipboard::default();
    let ctx = ArrangementCtx {
        samples_per_beat: 100.0,
        playhead_samples: 9_000,
        playhead_beats: 90.0,
        meter: foniq_core::meter::MeterMap::FOUR_FOUR,
    };

    copy(&mut source_editor, &project, &mut clipboard, ctx);
    let mut destination_editor = TimelineEditorState {
        selected_track: Some(destination_track),
        ..TimelineEditorState::default()
    };
    let (action, _) = paste(&mut destination_editor, &project, &mut clipboard, ctx);

    assert!(action.mark_dirty);
    let pasted = &destination_editor
        .timeline
        .get(destination_track)
        .unwrap()
        .clips[0];
    assert_ne!(pasted.id, source_id);
    assert_eq!(pasted.position, 9_000);
    assert!(Arc::ptr_eq(&pasted.audio, &media));
    assert_eq!(pasted.fades.fade_out_frames(), 50);
    assert!(pasted.fades.crossfade_out_to().is_none());
    assert_eq!(
        source_editor.timeline.get(source_track).unwrap().clips[0].id,
        source_id
    );
}

#[test]
fn midi_cross_timeline_paste_remints_identity_and_preserves_notes_at_playhead() {
    let project = project_tracks(&[TrackKind::Midi, TrackKind::Midi]);
    let source_track = project.tracks[0].id;
    let destination_track = project.tracks[1].id;
    let source = note_clip(7.5);
    let source_id = source.id;
    let mut source_editor = TimelineEditorState::default();
    Arc::make_mut(&mut source_editor.timeline)
        .ensure(source_track)
        .note_clips
        .push(source);
    source_editor
        .selected_clips
        .insert(ArrangementSelection::NoteClip {
            track_id: source_track,
            clip_id: source_id,
        });
    let mut clipboard = ClipClipboard::default();

    copy(
        &mut source_editor,
        &project,
        &mut clipboard,
        ArrangementCtx::default(),
    );
    let mut destination_editor = TimelineEditorState {
        selected_track: Some(destination_track),
        ..TimelineEditorState::default()
    };
    let (action, _) = paste(
        &mut destination_editor,
        &project,
        &mut clipboard,
        ArrangementCtx {
            samples_per_beat: 100.0,
            playhead_beats: 12.0,
            ..ArrangementCtx::default()
        },
    );

    assert!(action.mark_dirty);
    let pasted = &destination_editor
        .timeline
        .get(destination_track)
        .unwrap()
        .note_clips[0];
    assert_ne!(pasted.id, source_id);
    assert_eq!(pasted.position_beats, 12.0);
    assert_eq!(pasted.notes[0].start_beat, 0.25);
    assert!(pasted.selected_notes.is_empty());
}

#[test]
fn multi_track_paste_maps_relative_tracks_atomically_and_preserves_clip_timing() {
    let project = project_tracks(&[
        TrackKind::Audio,
        TrackKind::Midi,
        TrackKind::Audio,
        TrackKind::Midi,
    ]);
    let source_audio_track = project.tracks[0].id;
    let source_midi_track = project.tracks[1].id;
    let destination_audio_track = project.tracks[2].id;
    let destination_midi_track = project.tracks[3].id;
    let audio = audio_clip(200);
    let second_audio = audio_clip(500);
    let midi = note_clip(3.0);
    let mut source_editor = TimelineEditorState::default();
    let source_content = Arc::make_mut(&mut source_editor.timeline);
    source_content
        .ensure(source_audio_track)
        .clips
        .extend([audio.clone(), second_audio.clone()]);
    source_content
        .ensure(source_midi_track)
        .note_clips
        .push(midi.clone());
    for clip in [&audio, &second_audio] {
        source_editor
            .selected_clips
            .insert(ArrangementSelection::AudioClip {
                track_id: source_audio_track,
                clip_id: clip.id,
            });
    }
    source_editor
        .selected_clips
        .insert(ArrangementSelection::NoteClip {
            track_id: source_midi_track,
            clip_id: midi.id,
        });
    let mut clipboard = ClipClipboard::default();
    let ctx = ArrangementCtx {
        samples_per_beat: 100.0,
        playhead_beats: 8.0,
        ..ArrangementCtx::default()
    };
    copy(&mut source_editor, &project, &mut clipboard, ctx);

    let mut destination_editor = TimelineEditorState {
        selected_track: Some(destination_audio_track),
        ..TimelineEditorState::default()
    };
    let (action, _) = paste(&mut destination_editor, &project, &mut clipboard, ctx);

    assert!(action.mark_dirty);
    let mut audio_positions: Vec<_> = destination_editor
        .timeline
        .get(destination_audio_track)
        .unwrap()
        .clips
        .iter()
        .map(|clip| clip.position)
        .collect();
    audio_positions.sort_unstable();
    assert_eq!(audio_positions, vec![800, 1_100]);
    assert_eq!(
        destination_editor
            .timeline
            .get(destination_midi_track)
            .unwrap()
            .note_clips[0]
            .position_beats,
        9.0
    );
}

#[test]
fn incompatible_or_truncated_mapping_fails_without_changing_timeline_or_clipboard() {
    let project = project_tracks(&[TrackKind::Audio, TrackKind::Midi, TrackKind::Audio]);
    let source_audio_track = project.tracks[0].id;
    let source_midi_track = project.tracks[1].id;
    let audio = audio_clip(200);
    let midi = note_clip(3.0);
    let mut source_editor = TimelineEditorState::default();
    Arc::make_mut(&mut source_editor.timeline)
        .ensure(source_audio_track)
        .clips
        .push(audio.clone());
    Arc::make_mut(&mut source_editor.timeline)
        .ensure(source_midi_track)
        .note_clips
        .push(midi.clone());
    source_editor.selected_clips.extend([
        ArrangementSelection::AudioClip {
            track_id: source_audio_track,
            clip_id: audio.id,
        },
        ArrangementSelection::NoteClip {
            track_id: source_midi_track,
            clip_id: midi.id,
        },
    ]);
    let mut clipboard = ClipClipboard::default();
    let ctx = ArrangementCtx {
        samples_per_beat: 100.0,
        playhead_beats: 8.0,
        ..ArrangementCtx::default()
    };
    copy(&mut source_editor, &project, &mut clipboard, ctx);
    let clipboard_ids: Vec<_> = clipboard
        .clips
        .iter()
        .map(|entry| entry.source_track())
        .collect();

    let mut destination_editor = TimelineEditorState {
        selected_track: Some(project.tracks[1].id),
        ..TimelineEditorState::default()
    };
    let (action, engine) = paste(&mut destination_editor, &project, &mut clipboard, ctx);

    assert!(!action.mark_dirty);
    assert!(action.status.unwrap().contains("wrong Clip type"));
    assert!(destination_editor.timeline.by_track.is_empty());
    assert!(engine.0.is_empty());
    assert_eq!(
        clipboard
            .clips
            .iter()
            .map(|entry| entry.source_track())
            .collect::<Vec<_>>(),
        clipboard_ids
    );

    destination_editor.selected_track = Some(project.tracks[2].id);
    let (action, engine) = paste(&mut destination_editor, &project, &mut clipboard, ctx);
    assert!(!action.mark_dirty);
    assert!(action.status.unwrap().contains("runs past"));
    assert!(destination_editor.timeline.by_track.is_empty());
    assert!(engine.0.is_empty());
}

#[test]
fn cross_section_paste_uses_selected_section_and_keeps_out_of_bounds_material() {
    let project = project_tracks(&[TrackKind::Audio, TrackKind::Audio]);
    let source_track = project.tracks[0].id;
    let destination_track = project.tracks[1].id;
    let source_clip = audio_clip(600);
    let source_id = source_clip.id;
    let mut source_section = Section::new(0);
    Arc::make_mut(&mut source_section.timeline)
        .ensure(source_track)
        .clips
        .push(source_clip);
    let mut destination_section = Section::new(1);
    destination_section.length_beats = 4.0;
    let mut clipboard = ClipClipboard::default();
    let ctx = ArrangementCtx {
        samples_per_beat: 100.0,
        playhead_beats: 8.0,
        ..ArrangementCtx::default()
    };

    let mut source_editor = SectionTimelineEditor::default();
    source_editor.load(
        source_section.id,
        Arc::clone(&source_section.timeline),
        Some(source_track),
    );
    source_editor
        .editor_mut()
        .selected_clips
        .insert(ArrangementSelection::AudioClip {
            track_id: source_track,
            clip_id: source_id,
        });
    copy(source_editor.editor_mut(), &project, &mut clipboard, ctx);

    let mut destination_editor = SectionTimelineEditor::default();
    destination_editor.load(
        destination_section.id,
        Arc::clone(&destination_section.timeline),
        Some(destination_track),
    );
    let (action, _) = paste(
        destination_editor.editor_mut(),
        &project,
        &mut clipboard,
        ctx,
    );
    destination_section.timeline = Arc::clone(&destination_editor.editor().timeline);

    assert!(action.mark_dirty);
    let pasted = &destination_section
        .timeline
        .get(destination_track)
        .unwrap()
        .clips[0];
    assert_eq!(pasted.position, 800);
    assert_ne!(pasted.id, source_id);
    assert!(!destination_section.contains_playable_beat(8.0));
    assert_eq!(
        source_section.timeline.get(source_track).unwrap().clips[0].id,
        source_id
    );
}

#[test]
fn section_paste_after_undo_reload_keeps_the_same_edit_cursor_anchor() {
    let project = project_tracks(&[TrackKind::Audio, TrackKind::Audio]);
    let source_track = project.tracks[0].id;
    let destination_track = project.tracks[1].id;
    let source_clip = audio_clip(200);
    let source_id = source_clip.id;
    let mut source_section = Section::new(0);
    Arc::make_mut(&mut source_section.timeline)
        .ensure(source_track)
        .clips
        .push(source_clip);
    let destination_section = Section::new(1);
    let mut clipboard = ClipClipboard::default();
    let mut source_editor = SectionTimelineEditor::default();
    source_editor.load(
        source_section.id,
        Arc::clone(&source_section.timeline),
        Some(source_track),
    );
    source_editor
        .editor_mut()
        .selected_clips
        .insert(ArrangementSelection::AudioClip {
            track_id: source_track,
            clip_id: source_id,
        });
    copy(
        source_editor.editor_mut(),
        &project,
        &mut clipboard,
        ArrangementCtx {
            samples_per_beat: 100.0,
            ..ArrangementCtx::default()
        },
    );

    let empty_timeline = Arc::clone(&destination_section.timeline);
    let mut destination_editor = SectionTimelineEditor::default();
    destination_editor.load(
        destination_section.id,
        Arc::clone(&empty_timeline),
        Some(destination_track),
    );
    destination_editor.place_edit_cursor(8.0);
    let paste_ctx = ArrangementCtx {
        samples_per_beat: 100.0,
        playhead_beats: destination_editor.edit_cursor_beats(),
        ..ArrangementCtx::default()
    };
    paste(
        destination_editor.editor_mut(),
        &project,
        &mut clipboard,
        paste_ctx,
    );
    assert_eq!(
        destination_editor
            .editor()
            .timeline
            .get(destination_track)
            .unwrap()
            .clips[0]
            .position,
        800
    );

    destination_editor.load(
        destination_section.id,
        empty_timeline,
        Some(destination_track),
    );
    assert_eq!(destination_editor.edit_cursor_beats(), 8.0);
    let paste_ctx = ArrangementCtx {
        samples_per_beat: 100.0,
        playhead_beats: destination_editor.edit_cursor_beats(),
        ..ArrangementCtx::default()
    };
    paste(
        destination_editor.editor_mut(),
        &project,
        &mut clipboard,
        paste_ctx,
    );
    assert_eq!(
        destination_editor
            .editor()
            .timeline
            .get(destination_track)
            .unwrap()
            .clips[0]
            .position,
        800
    );
}

#[test]
fn a_muted_clip_stays_muted_when_copied_and_pasted() {
    let project = project_tracks(&[TrackKind::Audio, TrackKind::Midi]);
    let (audio_track, midi_track) = (project.tracks[0].id, project.tracks[1].id);
    let mut audio = audio_clip(600);
    audio.muted = true;
    let mut notes = note_clip(6.0);
    notes.muted = true;
    let mut editor = TimelineEditorState::default();
    for selection in [
        ArrangementSelection::AudioClip {
            track_id: audio_track,
            clip_id: audio.id,
        },
        ArrangementSelection::NoteClip {
            track_id: midi_track,
            clip_id: notes.id,
        },
    ] {
        editor.selected_clips.insert(selection);
    }
    Arc::make_mut(&mut editor.timeline)
        .ensure(audio_track)
        .clips
        .push(audio);
    Arc::make_mut(&mut editor.timeline)
        .ensure(midi_track)
        .note_clips
        .push(notes);
    let mut clipboard = ClipClipboard::default();
    let ctx = ArrangementCtx {
        samples_per_beat: 100.0,
        playhead_samples: 9_000,
        playhead_beats: 90.0,
        meter: foniq_core::meter::MeterMap::FOUR_FOUR,
    };

    copy(&mut editor, &project, &mut clipboard, ctx);
    editor.selected_track = Some(audio_track);
    let (_, engine) = paste(&mut editor, &project, &mut clipboard, ctx);

    let audio_clips = &editor.timeline.get(audio_track).unwrap().clips;
    let note_clips = &editor.timeline.get(midi_track).unwrap().note_clips;
    assert_eq!(audio_clips.len(), 2);
    assert_eq!(note_clips.len(), 2);
    assert!(audio_clips.iter().all(|clip| clip.muted));
    assert!(note_clips.iter().all(|clip| clip.muted));
    let _ = engine;
}

#[test]
fn a_copied_time_range_takes_its_own_part_of_the_gain_envelope() {
    use foniq_core::track::gain_envelope::{EnvelopePoint, GainEnvelope};
    let project = project_tracks(&[TrackKind::Audio]);
    let track = project.tracks[0].id;
    let mut clip = audio_clip(600);
    clip.gain_envelope = GainEnvelope::new(vec![
        EnvelopePoint::new(0.0, -24.0, 0),
        EnvelopePoint::new(1.0, 0.0, 0),
    ]);
    let expected = clip.gain_envelope.segment(0.5, 1.0);
    let mut editor = TimelineEditorState {
        time_selection_active: true,
        selection_start_beats: 7.0,
        selection_end_beats: 8.0,
        time_selection_track: Some(track),
        ..Default::default()
    };
    Arc::make_mut(&mut editor.timeline)
        .ensure(track)
        .clips
        .push(clip);
    let mut clipboard = ClipClipboard::default();
    let ctx = ArrangementCtx {
        samples_per_beat: 100.0,
        playhead_samples: 9_000,
        playhead_beats: 90.0,
        meter: foniq_core::meter::MeterMap::FOUR_FOUR,
    };

    copy(&mut editor, &project, &mut clipboard, ctx);

    let ClipboardClip::Audio { clip, .. } = &clipboard.clips[0] else {
        panic!("an audio fragment");
    };
    assert_eq!((clip.duration, clip.source_offset), (100, 100));
    assert_eq!(clip.gain_envelope, expected);
}
