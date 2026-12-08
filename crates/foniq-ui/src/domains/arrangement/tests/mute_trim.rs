//! Muting clips and cutting their start or end back to the playhead.

use super::*;
use foniq_engine::commands::EngineCommand;

fn ctx(playhead_beats: f64) -> ArrangementCtx {
    ArrangementCtx {
        samples_per_beat: 100.0,
        playhead_samples: (playhead_beats * 100.0) as u64,
        playhead_beats,
        meter: foniq_core::meter::MeterMap::FOUR_FOUR,
    }
}

fn select_audio(a: &mut ArrangementFixture, track_id: TrackId, clip_id: ClipId) {
    a.selected_clips
        .insert(ArrangementSelection::AudioClip { track_id, clip_id });
}

#[test]
fn muting_toggles_the_selected_clips_and_tells_the_engine() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut a, 0, 0, 400);
    select_audio(&mut a, track_id, clip_id);
    let mut engine = RecordingEngine::default();

    let action = a.update(
        ArrangementMsg::ToggleSelectedClipMute,
        &mut engine,
        ctx(0.0),
    );
    assert!(action.mark_dirty);
    assert!(a.tracks[0].clips[0].muted);
    assert!(matches!(
        engine.0.last(),
        Some(EngineCommand::SetClipMuted { muted: true, .. })
    ));

    a.update(
        ArrangementMsg::ToggleSelectedClipMute,
        &mut engine,
        ctx(0.0),
    );
    assert!(!a.tracks[0].clips[0].muted);
    assert!(matches!(
        engine.0.last(),
        Some(EngineCommand::SetClipMuted { muted: false, .. })
    ));
}

#[test]
fn a_mixed_selection_is_muted_first_then_unmuted_together() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, first) = add_audio_clip(&mut a, 0, 0, 100);
    let (_, second) = add_audio_clip(&mut a, 0, 200, 100);
    select_audio(&mut a, track_id, first);
    let mut engine = RecordingEngine::default();
    a.update(
        ArrangementMsg::ToggleSelectedClipMute,
        &mut engine,
        ctx(0.0),
    );
    select_audio(&mut a, track_id, second);

    a.update(
        ArrangementMsg::ToggleSelectedClipMute,
        &mut engine,
        ctx(0.0),
    );
    assert!(a.tracks[0].clips.iter().all(|clip| clip.muted));
    a.update(
        ArrangementMsg::ToggleSelectedClipMute,
        &mut engine,
        ctx(0.0),
    );
    assert!(a.tracks[0].clips.iter().all(|clip| !clip.muted));
}

#[test]
fn trimming_an_audio_clips_end_to_the_playhead_shortens_it() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut a, 0, 100, 400);
    select_audio(&mut a, track_id, clip_id);
    let mut engine = RecordingEngine::default();

    a.update(
        ArrangementMsg::TrimSelectedToPlayhead { end: true },
        &mut engine,
        ctx(3.0),
    );
    assert_eq!(a.tracks[0].clips[0].position, 100);
    assert_eq!(a.tracks[0].clips[0].duration, 200);
}

#[test]
fn trimming_an_audio_clips_start_to_the_playhead_keeps_its_end_and_content() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut a, 0, 100, 400);
    select_audio(&mut a, track_id, clip_id);
    let mut engine = RecordingEngine::default();

    a.update(
        ArrangementMsg::TrimSelectedToPlayhead { end: false },
        &mut engine,
        ctx(3.0),
    );
    let clips = &a.tracks[0].clips;
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].position, 300);
    assert_eq!(clips[0].position + clips[0].duration, 500);
    assert_eq!(clips[0].source_offset, 200);
}

#[test]
fn a_playhead_outside_the_clip_trims_nothing() {
    let mut a = arrangement_with_tracks(1);
    let (track_id, clip_id) = add_audio_clip(&mut a, 0, 100, 400);
    select_audio(&mut a, track_id, clip_id);
    let mut engine = RecordingEngine::default();

    for end in [false, true] {
        for beats in [0.5, 1.0, 5.0, 9.0] {
            let action = a.update(
                ArrangementMsg::TrimSelectedToPlayhead { end },
                &mut engine,
                ctx(beats),
            );
            assert!(!action.mark_dirty, "{end} {beats}");
        }
    }
    assert_eq!(a.tracks[0].clips[0].duration, 400);
    assert!(engine.0.is_empty());
}

#[test]
fn midi_clips_are_muted_and_trimmed_too() {
    let mut a = arrangement_with_tracks(1);
    let clip_id = ClipId::new();
    let track_id = a.tracks[0].id;
    a.tracks[0].note_clips.push(UiNoteClip {
        id: clip_id,
        loop_end_beats: 0.0,
        ..UiNoteClip::test_clip(1.0, 4.0)
    });
    a.selected_clips
        .insert(ArrangementSelection::NoteClip { track_id, clip_id });
    let mut engine = RecordingEngine::default();

    a.update(
        ArrangementMsg::ToggleSelectedClipMute,
        &mut engine,
        ctx(0.0),
    );
    assert!(a.tracks[0].note_clips[0].muted);

    a.update(
        ArrangementMsg::TrimSelectedToPlayhead { end: true },
        &mut engine,
        ctx(3.0),
    );
    assert!((a.tracks[0].note_clips[0].duration_beats - 2.0).abs() < 1e-9);

    a.update(
        ArrangementMsg::TrimSelectedToPlayhead { end: false },
        &mut engine,
        ctx(2.0),
    );
    let clip = &a.tracks[0].note_clips[0];
    assert!((clip.position_beats - 2.0).abs() < 1e-9);
    assert!((clip.position_beats + clip.duration_beats - 3.0).abs() < 1e-9);
}
