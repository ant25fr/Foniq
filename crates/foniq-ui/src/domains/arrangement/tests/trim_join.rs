use super::*;

#[test]
fn trim_track_mutes_replaces_audio_with_unmuted_fragments_and_preserves_loop_phase() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut a, 0, 0, 800);
    let clip = &mut a.tracks[0].clips[0];
    clip.loop_enabled = true;
    clip.loop_start = 0;
    clip.loop_end = 100;
    let mut lane = AutomationLane::new(AutomationTarget::TrackMute);
    for (beat, value) in [(2.5, 1.0), (4.5, 0.0)] {
        lane.insert_point(AutomationPoint {
            beat,
            value,
            curve: 0.0,
        });
    }
    a.tracks[0].automation.push(lane);
    a.selected_clips
        .insert(ArrangementSelection::AudioClip { track_id, clip_id });
    let mut engine = RecordingEngine::default();

    let action = a.update(
        ArrangementMsg::TrimSelectedByTrackMutes,
        &mut engine,
        ArrangementCtx {
            samples_per_beat: 100.0,
            ..Default::default()
        },
    );

    let mut fragments: Vec<_> = a.tracks[0].clips.iter().collect();
    fragments.sort_by_key(|clip| clip.position);
    assert_eq!(fragments.len(), 2);
    assert_eq!((fragments[0].position, fragments[0].duration), (0, 250));
    assert_eq!((fragments[1].position, fragments[1].duration), (450, 350));
    assert_eq!(fragments[1].source_offset, 50);
    assert!(fragments.iter().all(|clip| clip.loop_enabled));
    assert_eq!(a.selected_clips.len(), 2);
    assert_eq!(
        engine
            .0
            .iter()
            .filter(|command| matches!(command, EngineCommand::RemoveClip(..)))
            .count(),
        1
    );
    assert_eq!(
        engine
            .0
            .iter()
            .filter(|command| matches!(command, EngineCommand::AddClip { .. }))
            .count(),
        2
    );
    assert_eq!(
        action.status.as_deref(),
        Some("Trimmed 1 clip by Track Mutes · kept 2 fragments")
    );
}

#[test]
fn trim_track_mutes_materializes_midi_notes_across_unmuted_fragments() {
    let mut a = arrangement_with_tracks(1);
    let mut engine = RecordingEngine::default();
    a.update(
        ArrangementMsg::AddMidiTrack,
        &mut engine,
        ArrangementCtx::default(),
    );
    engine.0.clear();
    let track_id = a.tracks[1].id;
    let clip_id = ClipId::new();
    a.tracks[1].note_clips.push(UiNoteClip {
        muted: false,
        id: clip_id,
        name: "Held note".to_string(),
        position_beats: 0.0,
        duration_beats: 8.0,
        notes: vec![MidiNote {
            play: Default::default(),
            pitch: 60,
            velocity: 100,
            start_beat: 1.0,
            duration_beats: 5.0,
        }],
        selected_notes: HashSet::new(),
        start_marker_beats: 0.0,
        loop_enabled: false,
        loop_start_beats: 0.0,
        loop_end_beats: 0.0,
        groove_grid: foniq_core::perform::GrooveGrid::Off,
        scale: None,
        color_index: None,
    });
    let mut lane = AutomationLane::new(AutomationTarget::TrackMute);
    for (beat, value) in [(2.0, 1.0), (4.0, 0.0)] {
        lane.insert_point(AutomationPoint {
            beat,
            value,
            curve: 0.0,
        });
    }
    a.tracks[1].automation.push(lane);
    a.selected_clips
        .insert(ArrangementSelection::NoteClip { track_id, clip_id });

    a.update(
        ArrangementMsg::TrimSelectedByTrackMutes,
        &mut engine,
        ArrangementCtx {
            samples_per_beat: 100.0,
            ..Default::default()
        },
    );

    let mut fragments: Vec<_> = a.tracks[1].note_clips.iter().collect();
    fragments.sort_by(|a, b| a.position_beats.partial_cmp(&b.position_beats).unwrap());
    assert_eq!(fragments.len(), 2);
    assert_eq!(
        (fragments[0].position_beats, fragments[0].duration_beats),
        (0.0, 2.0)
    );
    assert_eq!(
        (fragments[1].position_beats, fragments[1].duration_beats),
        (4.0, 4.0)
    );
    assert_eq!(
        (
            fragments[0].notes[0].start_beat,
            fragments[0].notes[0].duration_beats
        ),
        (1.0, 1.0)
    );
    assert_eq!(
        (
            fragments[1].notes[0].start_beat,
            fragments[1].notes[0].duration_beats
        ),
        (0.0, 2.0)
    );
}

#[test]
fn trim_track_mutes_leaves_selected_clip_without_mute_automation_untouched() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut a, 0, 0, 800);
    a.selected_clips
        .insert(ArrangementSelection::AudioClip { track_id, clip_id });
    let mut engine = RecordingEngine::default();

    let action = a.update(
        ArrangementMsg::TrimSelectedByTrackMutes,
        &mut engine,
        ArrangementCtx {
            samples_per_beat: 100.0,
            ..Default::default()
        },
    );

    assert_eq!(a.tracks[0].clips[0].id, clip_id);
    assert!(engine.0.is_empty());
    assert_eq!(
        action.status.as_deref(),
        Some("No selected clip material overlaps Track Mutes")
    );
}

#[test]
fn trim_track_mutes_ignores_redundant_unmuted_automation_points() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut a, 0, 0, 800);
    let mut lane = AutomationLane::new(AutomationTarget::TrackMute);
    for beat in [2.5, 6.0] {
        lane.insert_point(AutomationPoint {
            beat,
            value: 0.0,
            curve: 0.0,
        });
    }
    a.tracks[0].automation.push(lane);
    a.selected_clips
        .insert(ArrangementSelection::AudioClip { track_id, clip_id });
    let mut engine = RecordingEngine::default();

    let action = a.update(
        ArrangementMsg::TrimSelectedByTrackMutes,
        &mut engine,
        ArrangementCtx {
            samples_per_beat: 100.0,
            ..Default::default()
        },
    );

    assert_eq!(a.tracks[0].clips.len(), 1);
    assert_eq!(a.tracks[0].clips[0].id, clip_id);
    assert!(engine.0.is_empty());
    assert_eq!(
        action.status.as_deref(),
        Some("No selected clip material overlaps Track Mutes")
    );
}

#[test]
fn split_looped_midi_materializes_both_looped_halves() {
    let mut a = arrangement_with_tracks(1);
    let mut engine = RecordingEngine::default();
    a.update(
        ArrangementMsg::AddMidiTrack,
        &mut engine,
        ArrangementCtx::default(),
    );
    let track_id = a.tracks[1].id;
    let clip_id = ClipId::new();
    a.tracks[1].note_clips.push(UiNoteClip {
        muted: false,
        id: clip_id,
        name: "Pattern".to_string(),
        position_beats: 0.0,
        duration_beats: 8.0,
        notes: vec![MidiNote {
            play: Default::default(),
            pitch: 60,
            velocity: 100,
            start_beat: 2.0,
            duration_beats: 1.0,
        }],
        selected_notes: HashSet::new(),
        start_marker_beats: 0.0,
        loop_enabled: true,
        loop_start_beats: 0.0,
        loop_end_beats: 4.0,
        groove_grid: foniq_core::perform::GrooveGrid::Sixteenth,
        scale: None,
        color_index: None,
    });

    a.update(
        ArrangementMsg::SplitNoteClip {
            track_id,
            clip_id,
            split_beat: 5.0,
        },
        &mut engine,
        ArrangementCtx::default(),
    );

    let mut halves: Vec<_> = a.tracks[1].note_clips.iter().collect();
    halves.sort_by(|a, b| a.position_beats.partial_cmp(&b.position_beats).unwrap());
    assert!(halves.iter().all(|clip| clip.loop_enabled));
    assert_eq!(halves[0].loop_end_beats, 5.0);
    assert_eq!(halves[1].loop_end_beats, 3.0);
    assert_eq!(halves[1].notes[0].start_beat, 1.0);
}

#[test]
fn join_looped_audio_consolidates_wrapped_samples_and_remains_looped() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, first_id) = add_audio_clip(&mut a, 0, 0, 200);
    let (_, second_id) = add_audio_clip(&mut a, 0, 200, 100);
    let source = Arc::new(foniq_core::audio_buffer::DecodedAudio {
        channels: vec![(0..100).map(|frame| frame as f32).collect()],
        sample_rate: 44_100,
    });
    for clip in &mut a.tracks[0].clips {
        clip.audio = Arc::clone(&source);
        clip.loop_enabled = true;
        clip.loop_start = 0;
        clip.loop_end = 100;
    }
    for clip_id in [first_id, second_id] {
        a.selected_clips
            .insert(ArrangementSelection::AudioClip { track_id, clip_id });
    }
    let mut engine = RecordingEngine::default();

    join_selected_audio(&mut a, &mut engine);

    let joined = &a.tracks[0].clips[0];
    assert!(joined.loop_enabled);
    assert_eq!((joined.loop_start, joined.loop_end), (0, 300));
    assert_eq!(joined.audio.channels[0][150], 50.0);
}

#[test]
fn join_looped_midi_expands_repetitions_and_remains_looped() {
    let mut a = arrangement_with_tracks(1);
    let mut engine = RecordingEngine::default();
    a.update(
        ArrangementMsg::AddMidiTrack,
        &mut engine,
        ArrangementCtx::default(),
    );
    let track_id = a.tracks[1].id;
    for position_beats in [0.0, 8.0] {
        let clip_id = ClipId::new();
        a.tracks[1].note_clips.push(UiNoteClip {
            muted: false,
            id: clip_id,
            name: "Pattern".to_string(),
            position_beats,
            duration_beats: 8.0,
            notes: vec![MidiNote {
                play: Default::default(),
                pitch: 60,
                velocity: 100,
                start_beat: 0.0,
                duration_beats: 1.0,
            }],
            selected_notes: HashSet::new(),
            start_marker_beats: 0.0,
            loop_enabled: true,
            loop_start_beats: 0.0,
            loop_end_beats: 4.0,
            groove_grid: foniq_core::perform::GrooveGrid::Sixteenth,
            scale: None,
            color_index: None,
        });
        a.selected_clips
            .insert(ArrangementSelection::NoteClip { track_id, clip_id });
    }

    a.update(
        ArrangementMsg::JoinSelectedClips,
        &mut engine,
        ArrangementCtx::default(),
    );

    let joined = &a.tracks[1].note_clips[0];
    assert!(joined.loop_enabled);
    assert_eq!(joined.loop_end_beats, 16.0);
    let starts: Vec<_> = joined.notes.iter().map(|note| note.start_beat).collect();
    assert_eq!(starts, vec![0.0, 4.0, 8.0, 12.0]);
}

fn faded_down_envelope() -> foniq_core::track::GainEnvelope {
    use foniq_core::track::gain_envelope::{EnvelopePoint, GainEnvelope, MIN_DB};
    GainEnvelope::new(vec![
        EnvelopePoint::new(0.0, 0.0, 0),
        EnvelopePoint::new(1.0, MIN_DB, 0),
    ])
}

#[test]
fn joining_writes_each_clips_gain_envelope_into_the_audio() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, first) = add_audio_clip(&mut a, 0, 0, 100);
    let (_, second) = add_audio_clip(&mut a, 0, 100, 100);
    for clip in &mut a.tracks[0].clips {
        clip.audio = Arc::new(foniq_core::audio_buffer::DecodedAudio {
            channels: vec![vec![0.5; 200]],
            sample_rate: 44_100,
        });
    }
    a.tracks[0].clips[0].gain_envelope = faded_down_envelope();
    for clip_id in [first, second] {
        a.selected_clips
            .insert(ArrangementSelection::AudioClip { track_id, clip_id });
    }
    let mut engine = RecordingEngine::default();

    join_selected_audio(&mut a, &mut engine);

    let joined = &a.tracks[0].clips[0];
    assert!((joined.audio.channels[0][50] - 0.25).abs() < 0.01);
    assert_eq!(joined.audio.channels[0][150], 0.5);
}

#[test]
fn resizing_the_right_edge_tells_the_engine_and_gives_the_envelope_back() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut a, 0, 0, 100);
    a.tracks[0].clips[0].gain_envelope = faded_down_envelope();
    let mut engine = RecordingEngine::default();
    let resize = |a: &mut ArrangementFixture, engine: &mut RecordingEngine, new_duration| {
        a.update(
            ArrangementMsg::ResizeAudioClip {
                track_id,
                clip_id,
                new_duration,
            },
            engine,
            ArrangementCtx {
                samples_per_beat: 100.0,
                ..ArrangementCtx::default()
            },
        );
    };

    resize(&mut a, &mut engine, 50);
    let cut = a.tracks[0].clips[0].gain_envelope.clone();
    assert!((cut.gain_at(50, 50) - 0.5).abs() < 0.01);
    assert!(engine.0.iter().any(|command| matches!(
        command,
        foniq_engine::commands::EngineCommand::SetClipGainEnvelope { envelope, .. }
            if *envelope == cut
    )));

    // Back out within the same drag.
    resize(&mut a, &mut engine, 100);
    assert_eq!(a.tracks[0].clips[0].gain_envelope, faded_down_envelope());

    // A left trim after a resize starts from the Clip as it is now.
    resize(&mut a, &mut engine, 60);
    a.update(
        ArrangementMsg::TrimSelectedClipsStart {
            anchor: ArrangementSelection::AudioClip { track_id, clip_id },
            new_start_beats: 0.1,
        },
        &mut engine,
        ArrangementCtx {
            samples_per_beat: 100.0,
            ..ArrangementCtx::default()
        },
    );
    assert_eq!(a.tracks[0].clips[0].duration, 50);
}

#[test]
fn joining_leaves_out_the_audio_of_a_clip_switched_off() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, first) = add_audio_clip(&mut a, 0, 0, 100);
    let (_, second) = add_audio_clip(&mut a, 0, 100, 100);
    for clip in &mut a.tracks[0].clips {
        clip.audio = Arc::new(foniq_core::audio_buffer::DecodedAudio {
            channels: vec![vec![0.5; 200]],
            sample_rate: 44_100,
        });
    }
    a.tracks[0].clips[0].muted = true;
    for clip_id in [first, second] {
        a.selected_clips
            .insert(ArrangementSelection::AudioClip { track_id, clip_id });
    }
    let mut engine = RecordingEngine::default();

    join_selected_audio(&mut a, &mut engine);

    let joined = &a.tracks[0].clips[0];
    assert!(!joined.muted);
    assert_eq!(
        joined.audio.channels[0][50], 0.0,
        "the silent clip stays so"
    );
    assert_eq!(joined.audio.channels[0][150], 0.5);
}

#[test]
fn joining_clips_all_switched_off_keeps_them_off_with_their_audio() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, first) = add_audio_clip(&mut a, 0, 0, 100);
    let (_, second) = add_audio_clip(&mut a, 0, 100, 100);
    for clip in &mut a.tracks[0].clips {
        clip.audio = Arc::new(foniq_core::audio_buffer::DecodedAudio {
            channels: vec![vec![0.5; 200]],
            sample_rate: 44_100,
        });
        clip.muted = true;
    }
    for clip_id in [first, second] {
        a.selected_clips
            .insert(ArrangementSelection::AudioClip { track_id, clip_id });
    }
    let mut engine = RecordingEngine::default();

    join_selected_audio(&mut a, &mut engine);

    let joined = &a.tracks[0].clips[0];
    assert!(joined.muted);
    assert_eq!(joined.audio.channels[0][50], 0.5);
}

#[test]
fn joining_note_clips_leaves_out_the_notes_of_one_switched_off() {
    let mut a = arrangement_with_tracks(1);
    let mut engine = RecordingEngine::default();
    a.update(
        ArrangementMsg::AddMidiTrack,
        &mut engine,
        ArrangementCtx::default(),
    );
    let track_id = a.tracks[1].id;
    for (position_beats, muted) in [(0.0, true), (4.0, false)] {
        let clip_id = ClipId::new();
        a.tracks[1].note_clips.push(UiNoteClip {
            muted,
            id: clip_id,
            name: "Pattern".to_string(),
            position_beats,
            duration_beats: 4.0,
            notes: vec![MidiNote {
                play: Default::default(),
                pitch: 60,
                velocity: 100,
                start_beat: 1.0,
                duration_beats: 1.0,
            }],
            selected_notes: HashSet::new(),
            start_marker_beats: 0.0,
            loop_enabled: false,
            loop_start_beats: 0.0,
            loop_end_beats: 0.0,
            groove_grid: foniq_core::perform::GrooveGrid::Off,
            scale: None,
            color_index: None,
        });
        a.selected_clips
            .insert(ArrangementSelection::NoteClip { track_id, clip_id });
    }

    a.update(
        ArrangementMsg::JoinSelectedClips,
        &mut engine,
        ArrangementCtx::default(),
    );

    let joined = &a.tracks[1].note_clips[0];
    assert!(!joined.muted);
    let starts: Vec<_> = joined.notes.iter().map(|note| note.start_beat).collect();
    assert_eq!(starts, vec![5.0]);
}

fn two_selected_audio_clips() -> (ArrangementFixture, TrackId, ClipId) {
    let mut a = arrangement_with_tracks(1);
    let (track_id, first_id) = add_audio_clip(&mut a, 0, 0, 100);
    let (_, second_id) = add_audio_clip(&mut a, 0, 100, 100);
    for clip_id in [first_id, second_id] {
        a.selected_clips
            .insert(ArrangementSelection::AudioClip { track_id, clip_id });
    }
    (a, track_id, first_id)
}

#[test]
fn audio_join_waits_for_staged_media_before_changing_clips() {
    let (mut a, _, _) = two_selected_audio_clips();
    let mut engine = RecordingEngine::default();

    let action = a.update(
        ArrangementMsg::JoinSelectedClips,
        &mut engine,
        ArrangementCtx::default(),
    );

    assert_eq!(
        action.join_audio.map(|request| request.clips.len()),
        Some(2)
    );
    assert!(!action.mark_dirty);
    assert_eq!(a.tracks[0].clips.len(), 2);
    assert!(engine.0.is_empty());
}

#[test]
fn audio_join_is_cancelled_when_a_clip_moved_while_staging() {
    let (mut a, _, first_id) = two_selected_audio_clips();
    let mut engine = RecordingEngine::default();
    let request = a
        .update(
            ArrangementMsg::JoinSelectedClips,
            &mut engine,
            ArrangementCtx::default(),
        )
        .join_audio
        .unwrap();
    let prepared = PreparedAudioJoin {
        joined: render_joined_audio(&request.clips),
        source: joined_source(),
    };
    a.tracks[0]
        .clips
        .iter_mut()
        .find(|clip| clip.id == first_id)
        .unwrap()
        .position = 50;

    let action = a.update(
        ArrangementMsg::ApplyAudioJoin { request, prepared },
        &mut engine,
        ArrangementCtx::default(),
    );

    assert!(!action.mark_dirty);
    assert_eq!(
        action.status.as_deref(),
        Some("Join cancelled because the Audio Clips changed")
    );
    assert_eq!(a.tracks[0].clips.len(), 2);
}

#[test]
fn joining_mono_with_stereo_keeps_both_channels() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, first) = add_audio_clip(&mut a, 0, 0, 100);
    let (_, second) = add_audio_clip(&mut a, 0, 100, 100);
    let audio = |channels: Vec<Vec<f32>>| {
        Arc::new(foniq_core::audio_buffer::DecodedAudio {
            channels,
            sample_rate: 44_100,
        })
    };
    a.tracks[0].clips[0].audio = audio(vec![vec![0.5; 200]]);
    a.tracks[0].clips[0].color_index = Some(3);
    a.tracks[0].clips[1].audio = audio(vec![vec![0.25; 200], vec![-0.25; 200]]);
    for clip_id in [first, second] {
        a.selected_clips
            .insert(ArrangementSelection::AudioClip { track_id, clip_id });
    }
    let mut engine = RecordingEngine::default();

    join_selected_audio(&mut a, &mut engine);

    let joined = &a.tracks[0].clips[0];
    assert_eq!(joined.audio.channels.len(), 2);
    assert_eq!(joined.audio.channels[1][50], 0.5);
    assert_eq!(joined.audio.channels[1][150], -0.25);
    assert_eq!(joined.color_index, Some(3));
}

#[test]
fn joining_note_clips_keeps_the_swing_grid_they_share() {
    use foniq_core::perform::GrooveGrid;
    let mut a = arrangement_with_tracks(1);
    let mut engine = RecordingEngine::default();
    a.update(
        ArrangementMsg::AddMidiTrack,
        &mut engine,
        ArrangementCtx::default(),
    );
    let track_id = a.tracks[1].id;
    for position_beats in [0.0, 4.0] {
        let clip_id = ClipId::new();
        a.tracks[1].note_clips.push(UiNoteClip {
            muted: false,
            id: clip_id,
            name: "Pattern".to_string(),
            position_beats,
            duration_beats: 4.0,
            notes: Vec::new(),
            selected_notes: HashSet::new(),
            start_marker_beats: 0.0,
            loop_enabled: false,
            loop_start_beats: 0.0,
            loop_end_beats: 0.0,
            groove_grid: GrooveGrid::Sixteenth,
            scale: None,
            color_index: Some(2),
        });
        a.selected_clips
            .insert(ArrangementSelection::NoteClip { track_id, clip_id });
    }

    a.update(
        ArrangementMsg::JoinSelectedClips,
        &mut engine,
        ArrangementCtx::default(),
    );

    let joined = &a.tracks[1].note_clips[0];
    assert_eq!(joined.groove_grid, GrooveGrid::Sixteenth);
    assert_eq!(joined.color_index, Some(2));
}

#[test]
fn reaching_earlier_keeps_the_gain_envelope_on_the_sound() {
    let mut a = arrangement_with_tracks(1);
    add_audio_clip(&mut a, 0, 100, 100);
    let mut clip = a.tracks[0].clips[0].clone();
    clip.loop_enabled = true;
    clip.loop_start = 0;
    clip.loop_end = 100;
    clip.gain_envelope = faded_down_envelope();

    let longer = super::super::clip_trims::audio_start_trimmed(&clip, -100, 0)
        .expect("the loop repeats before the start");

    assert_eq!((longer.position, longer.duration), (0, 200));
    // The part gained holds the first level; the fade stays where it was.
    assert_eq!(longer.gain_envelope.gain_at(50, 200), 1.0);
    assert!((longer.gain_envelope.gain_at(150, 200) - 0.5).abs() < 0.01);
}

#[test]
fn joining_takes_in_the_audio_clip_lying_between_the_chosen_ones() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, first) = add_audio_clip(&mut a, 0, 0, 100);
    add_audio_clip(&mut a, 0, 100, 100);
    let (_, last) = add_audio_clip(&mut a, 0, 200, 100);
    for clip_id in [first, last] {
        a.selected_clips
            .insert(ArrangementSelection::AudioClip { track_id, clip_id });
    }

    join_selected_audio(&mut a, &mut RecordingEngine::default());

    assert_eq!(a.tracks[0].clips.len(), 1);
    assert_eq!(a.tracks[0].clips[0].duration, 300);
}

fn midi_clips(a: &mut ArrangementFixture, spans: &[(f64, f64)]) -> (TrackId, Vec<ClipId>) {
    a.update(
        ArrangementMsg::AddMidiTrack,
        &mut RecordingEngine::default(),
        ArrangementCtx::default(),
    );
    let index = a.tracks.len() - 1;
    let ids = spans
        .iter()
        .map(|&(position_beats, duration_beats)| {
            let id = ClipId::new();
            a.tracks[index].note_clips.push(UiNoteClip {
                muted: false,
                id,
                name: "Pattern".to_string(),
                position_beats,
                duration_beats,
                notes: Vec::new(),
                selected_notes: HashSet::new(),
                start_marker_beats: 0.0,
                loop_enabled: false,
                loop_start_beats: 0.0,
                loop_end_beats: duration_beats,
                groove_grid: Default::default(),
                scale: None,
                color_index: None,
            });
            id
        })
        .collect();
    (a.tracks[index].id, ids)
}

#[test]
fn splitting_a_hair_from_an_edge_leaves_the_note_clip_whole() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, ids) = midi_clips(&mut a, &[(1.0, 2.0)]);
    for split_beat in [1.0 + 1.0e-12, 3.0 - 1.0e-12] {
        a.update(
            ArrangementMsg::SplitNoteClip {
                track_id,
                clip_id: ids[0],
                split_beat,
            },
            &mut RecordingEngine::default(),
            ArrangementCtx::default(),
        );
    }
    assert_eq!(a.tracks[1].note_clips.len(), 1);
}

#[test]
fn joining_takes_in_the_note_clip_lying_between_the_chosen_ones() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, ids) = midi_clips(&mut a, &[(0.0, 1.0), (2.0, 1.0), (4.0, 1.0)]);
    for clip_id in [ids[0], ids[2]] {
        a.selected_clips
            .insert(ArrangementSelection::NoteClip { track_id, clip_id });
    }
    a.update(
        ArrangementMsg::JoinSelectedClips,
        &mut RecordingEngine::default(),
        ArrangementCtx::default(),
    );
    assert_eq!(a.tracks[1].note_clips.len(), 1);
    assert_eq!(a.tracks[1].note_clips[0].duration_beats, 5.0);
}

#[test]
fn copying_a_selection_that_only_grazes_a_note_clip_copies_nothing() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, _) = midi_clips(&mut a, &[(0.0, 1.0)]);
    for msg in [
        ArrangementMsg::SetTimeSelection {
            start_beats: 1.0 - 1.0e-12,
            end_beats: 2.0,
            track_id: Some(track_id),
        },
        ArrangementMsg::SetTimeSelectionActive(true),
        ArrangementMsg::CopySelectedClips,
        ArrangementMsg::PasteClips,
    ] {
        a.update(
            msg,
            &mut RecordingEngine::default(),
            ArrangementCtx::default(),
        );
    }
    assert!(a.tracks[1]
        .note_clips
        .iter()
        .all(|clip| clip.duration_beats > 0.5));
}

#[test]
fn a_split_leaves_no_note_of_no_length() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, ids) = midi_clips(&mut a, &[(0.0, 4.0)]);
    a.tracks[1].note_clips[0].notes.push(MidiNote {
        play: Default::default(),
        pitch: 60,
        velocity: 100,
        start_beat: 0.0,
        duration_beats: 1.0 + 1.0e-12,
    });
    a.update(
        ArrangementMsg::SplitNoteClip {
            track_id,
            clip_id: ids[0],
            split_beat: 1.0,
        },
        &mut RecordingEngine::default(),
        ArrangementCtx::default(),
    );
    assert_eq!(a.tracks[1].note_clips.len(), 2);
    assert!(a.tracks[1].note_clips[1].notes.is_empty());
}
