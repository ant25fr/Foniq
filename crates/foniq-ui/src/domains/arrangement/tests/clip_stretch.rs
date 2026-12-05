//! Tests of stretching an Audio Clip without changing its pitch.

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::clip_stretch::{ClipStretch, StretchMode};

use super::*;
use crate::state::AudioClipInspectorField;

/// What the background render of `request` hands back: silence of the length
/// it asked for.
fn rendered(request: ClipTransposeRenderRequest) -> crate::message::ClipTransposeSuccess {
    crate::message::ClipTransposeSuccess {
        stretch: request.stretch,
        audio: Arc::new(DecodedAudio {
            channels: vec![vec![0.0; request.target_frames]],
            sample_rate: 44100,
        }),
        source_audio: request.source_audio,
        transpose: request.transpose,
        expected_warped: request.expected_warped,
        expected_audio: request.expected_audio,
        expected_geometry: request.expected_geometry,
        geometry: request.geometry,
        warning: None,
    }
}

fn ctx() -> ArrangementCtx {
    ArrangementCtx {
        samples_per_beat: 22_050.0,
        playhead_samples: 0,
        playhead_beats: 0.0,
        meter: foniq_core::meter::MeterMap::FOUR_FOUR,
    }
}

fn stretch(track_id: TrackId, clip_id: ClipId, ratio: f32) -> ArrangementMsg {
    ArrangementMsg::SetClipStretch {
        track_id,
        clip_id,
        stretch: ClipStretch::new(ratio),
    }
}

fn clip(a: &ArrangementFixture, track_id: TrackId) -> &UiClip {
    &a.arrangement.timeline.get(track_id).unwrap().clips[0]
}

#[test]
fn a_stretch_lengthens_the_clip_and_returns_to_the_source() {
    let mut a = arrangement_with_tracks(1);
    let (tid, cid) = add_audio_clip(&mut a, 0, 0, 1_000);
    let source = Arc::clone(&clip(&a, tid).audio);
    let mut engine = RecordingEngine::default();

    let msg = stretch(tid, cid, 2.0);
    assert!(msg.is_timeline_editor_message() && msg.defers_project_edit());
    let action = a.update(msg, &mut engine, ctx());
    assert!(action.mark_dirty);
    let request = action.transpose_render.expect("a stretch renders");
    assert_eq!(request.target_frames, 2_000);
    a.apply_clip_transpose_success(&mut engine, tid, cid, rendered(request));
    assert_eq!(clip(&a, tid).duration, 2_000);
    assert_eq!(clip(&a, tid).audio.num_frames(), 2_000);
    assert!(Arc::ptr_eq(
        clip(&a, tid).original_audio.as_ref().unwrap(),
        &source
    ));

    let action = a.update(stretch(tid, cid, 1.0), &mut engine, ctx());
    let request = action.transpose_render.expect("back to natural length");
    assert!(Arc::ptr_eq(&request.source_audio, &source));
    a.apply_clip_transpose_success(&mut engine, tid, cid, rendered(request));
    assert_eq!(clip(&a, tid).duration, 1_000);
    assert!(clip(&a, tid).original_audio.is_none());
}

#[test]
fn a_handle_grabbed_before_the_render_counts_from_the_length_shown() {
    let mut a = arrangement_with_tracks(1);
    let (tid, cid) = add_audio_clip(&mut a, 0, 0, 1_000);
    let mut engine = RecordingEngine::default();
    let first = a.update(stretch(tid, cid, 2.0), &mut engine, ctx());
    // Not rendered yet: the Clip is still its natural length.
    assert_eq!(clip(&a, tid).duration, 1_000);
    assert_eq!(clip(&a, tid).shown_stretch().ratio(), 1.0);

    a.apply_clip_transpose_success(
        &mut engine,
        tid,
        cid,
        rendered(first.transpose_render.expect("a stretch renders")),
    );
    assert_eq!(clip(&a, tid).shown_stretch(), ClipStretch::new(2.0));

    // Straight to the editor: the fixture would put the first timeline back.
    a.set_clip_stretch(&mut engine, tid, cid, ClipStretch::new(4.0));
    assert_eq!(clip(&a, tid).shown_stretch().ratio(), 2.0);
}

#[test]
fn the_same_stretch_changes_nothing() {
    let mut a = arrangement_with_tracks(1);
    let (tid, cid) = add_audio_clip(&mut a, 0, 0, 1_000);
    let mut engine = RecordingEngine::default();

    let action = a.update(stretch(tid, cid, 1.0), &mut engine, ctx());

    assert!(!action.mark_dirty);
    assert!(action.transpose_render.is_none());
}

#[test]
fn a_transpose_made_while_a_stretch_renders_keeps_the_stretch() {
    let mut a = arrangement_with_tracks(1);
    let (tid, cid) = add_audio_clip(&mut a, 0, 0, 1_000);
    let mut engine = RecordingEngine::default();
    let first = a
        .update(stretch(tid, cid, 1.5), &mut engine, ctx())
        .transpose_render
        .unwrap();

    let second = a
        .set_audio_clip_rotary_value(
            &mut engine,
            tid,
            cid,
            crate::state::AudioClipRotaryField::Transpose,
            3.0,
        )
        .transpose_render
        .unwrap();

    a.apply_clip_transpose_success(&mut engine, tid, cid, rendered(first));
    assert_eq!(clip(&a, tid).duration, 1_000, "outdated by the Transpose");
    a.apply_clip_transpose_success(&mut engine, tid, cid, rendered(second));
    assert_eq!(clip(&a, tid).duration, 1_500);
    assert_eq!(clip(&a, tid).transpose.semitones(), 3);
}

#[test]
fn a_typed_percentage_stretches_and_one_out_of_range_is_refused() {
    let mut a = arrangement_with_tracks(1);
    let (tid, cid) = add_audio_clip(&mut a, 0, 0, 1_000);
    let mut engine = RecordingEngine::default();
    let mut type_in = |a: &mut ArrangementFixture, text: &str| {
        a.update(
            ArrangementMsg::AudioClipInspectorInputChanged {
                clip_id: cid,
                field: AudioClipInspectorField::Stretch,
                text: text.into(),
            },
            &mut engine,
            ctx(),
        );
        a.update(
            ArrangementMsg::SubmitAudioClipInspectorField {
                track_id: tid,
                clip_id: cid,
                field: AudioClipInspectorField::Stretch,
            },
            &mut engine,
            ctx(),
        )
    };

    let refused = type_in(&mut a, "500");
    assert!(refused.transpose_render.is_none() && !refused.mark_dirty);
    assert!(clip(&a, tid).stretch.is_neutral());

    let accepted = type_in(&mut a, "50 %");
    assert_eq!(accepted.transpose_render.unwrap().target_frames, 500);
    assert_eq!(clip(&a, tid).stretch.ratio(), 0.5);
}

#[test]
fn a_clip_stretched_over_its_neighbour_overwrites_it() {
    let mut a = arrangement_with_tracks(1);
    let (tid, first) = add_audio_clip(&mut a, 0, 0, 22_050);
    let (_, second) = add_audio_clip(&mut a, 0, 22_050, 22_050);
    let mut engine = RecordingEngine::default();
    let request = a
        .update(stretch(tid, first, 1.5), &mut engine, ctx())
        .transpose_render
        .unwrap();

    a.apply_clip_render(&mut engine, tid, first, rendered(request), 22_050.0);

    let clips = &a.arrangement.timeline.get(tid).unwrap().clips;
    let neighbour = clips.iter().find(|clip| clip.id == second).unwrap();
    assert_eq!((neighbour.position, neighbour.duration), (33_075, 11_025));
}

#[test]
fn a_looped_clip_keeps_its_repeats_when_stretched() {
    let mut a = arrangement_with_tracks(1);
    let (tid, cid) = add_audio_clip(&mut a, 0, 0, 1_000);
    let looped = &mut a.tracks[0].clips[0];
    looped.loop_enabled = true;
    looped.loop_end = 1_000;
    looped.duration = 4_000;
    let mut engine = RecordingEngine::default();

    let request = a
        .update(stretch(tid, cid, 2.0), &mut engine, ctx())
        .transpose_render
        .unwrap();
    a.apply_clip_transpose_success(&mut engine, tid, cid, rendered(request));

    let clip = clip(&a, tid);
    assert_eq!((clip.duration, clip.loop_end), (8_000, 2_000));
}

#[test]
fn another_mode_alone_renders_only_a_clip_that_needs_it() {
    let mut a = arrangement_with_tracks(1);
    let (tid, cid) = add_audio_clip(&mut a, 0, 0, 1_000);
    let mut engine = RecordingEngine::default();
    let beats = ArrangementMsg::SetClipStretch {
        track_id: tid,
        clip_id: cid,
        stretch: ClipStretch::default().with_mode(StretchMode::Beats),
    };

    let action = a.update(beats, &mut engine, ctx());

    assert!(action.mark_dirty && action.transpose_render.is_none());
    assert_eq!(clip(&a, tid).stretch.mode(), StretchMode::Beats);

    let longer = a
        .update(
            ArrangementMsg::SetClipStretch {
                track_id: tid,
                clip_id: cid,
                stretch: clip(&a, tid).stretch.with_ratio(2.0),
            },
            &mut engine,
            ctx(),
        )
        .transpose_render
        .unwrap();
    assert_eq!(longer.stretch.mode(), StretchMode::Beats);
    a.apply_clip_transpose_success(&mut engine, tid, cid, rendered(longer));
    // The fixture edits from its own copy of the lane.
    a.tracks[0].clips = a.arrangement.timeline.get(tid).unwrap().clips.clone();

    let texture = a
        .update(
            ArrangementMsg::SetClipStretch {
                track_id: tid,
                clip_id: cid,
                stretch: clip(&a, tid).stretch.with_mode(StretchMode::Texture),
            },
            &mut engine,
            ctx(),
        )
        .transpose_render
        .expect("a stretched Clip renders again in the new mode");
    assert_eq!(texture.target_frames, 2_000);
    assert!(texture.geometry.is_none(), "the length stays");
}
