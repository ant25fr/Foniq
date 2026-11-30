//! Tests that a finished quantize only replaces the Clip it was asked for.

use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::track::MediaSourceRef;

use crate::message::{AudioQuantizeSuccess, Message};
use crate::state::{ProjectTrack, UiClip};

use super::*;

/// An app with one Clip, and the result of quantizing it.
fn app_with_result() -> (App, TrackId, ClipId, AudioQuantizeSuccess) {
    let mut app = test_support::app();
    let track = ProjectTrack::new(TrackId::new(), "Drums".into(), 0);
    let track_id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    let mut clip = UiClip::test_clip(100, 4_000);
    clip.color_index = Some(3);
    let clip_id = clip.id;
    app.state
        .arrange_content_mut(track_id)
        .clips
        .push(clip.clone());
    let success = AudioQuantizeSuccess {
        new_clip_id: ClipId::new(),
        new_audio: Arc::new(DecodedAudio {
            channels: vec![vec![0.0; 3_000]],
            sample_rate: 44_100,
        }),
        new_source: MediaSourceRef::LocalFile {
            path: "Quantized.wav".into(),
        },
        new_name: "Quantized".into(),
        new_position: 0,
        new_duration: 3_000,
        slice_count: 2,
        grid_label: "1/16".into(),
        source_clip: Box::new(clip),
    };
    (app, track_id, clip_id, success)
}

fn finish(app: &mut App, track_id: TrackId, old_clip_id: ClipId, success: AudioQuantizeSuccess) {
    let _ = app.update(Message::AudioQuantizeReady {
        location: foniq_project::TimelineLocation::Arrange,
        track_id,
        old_clip_id,
        result: Ok(success),
    });
}

fn clips(app: &App, track_id: TrackId) -> &[UiClip] {
    &app.state.arrange_content(track_id).unwrap().clips
}

#[test]
fn the_new_clip_keeps_the_colour_of_the_one_it_replaces() {
    let (mut app, track_id, clip_id, success) = app_with_result();

    finish(&mut app, track_id, clip_id, success);

    assert_eq!(clips(&app, track_id).len(), 1);
    assert_eq!(clips(&app, track_id)[0].color_index, Some(3));
    assert_eq!(app.state.project.history.undo.len(), 1);
}

#[test]
fn a_clip_deleted_meanwhile_stays_deleted() {
    let (mut app, track_id, clip_id, success) = app_with_result();
    app.state.arrange_content_mut(track_id).clips.clear();

    finish(&mut app, track_id, clip_id, success);

    assert!(clips(&app, track_id).is_empty());
    assert!(app.state.project.history.undo.is_empty());
}

#[test]
fn a_clip_moved_meanwhile_is_left_alone() {
    let (mut app, track_id, clip_id, success) = app_with_result();
    app.state.arrange_content_mut(track_id).clips[0].position = 900;

    finish(&mut app, track_id, clip_id, success);

    assert_eq!(clips(&app, track_id)[0].id, clip_id);
    assert!(app.state.project.history.undo.is_empty());
}
