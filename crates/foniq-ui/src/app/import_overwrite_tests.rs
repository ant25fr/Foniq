//! Imported media replacing what it lands on, and sparing the other sources
//! of its own drop.

use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::id::TrackId;

use super::*;
use crate::message::{BrowserImportTarget, PreparedBrowserImport};
use crate::state::{AuditionImportInput, AuditionMode, ProjectTrack, UiClip};

fn app_with_audio_track() -> (App, TrackId) {
    let mut app = super::test_support::app();
    let track = ProjectTrack::new(TrackId::new(), "Audio".into(), 1);
    let id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    (app, id)
}

fn import(app: &mut App, track_id: TrackId, position: u64, frames: usize, batch: Option<u64>) {
    let payload = PreparedBrowserImport {
        treatment: AuditionImportInput {
            mode: AuditionMode::Raw,
            source_bpm: None,
        },
        audio: Arc::new(DecodedAudio {
            channels: vec![vec![0.5; frames]],
            sample_rate: 44_100,
        }),
        original_audio: None,
        name: format!("{position}.wav"),
        source: UiClip::test_source(),
    };
    let _ = app.apply_browser_import_prepared(
        BrowserImportTarget::ArrangementClipAt {
            track_id,
            position_samples: position,
            batch,
            order: 0,
        },
        payload,
    );
}

/// Each Clip's start and length, in timeline order.
fn spans(app: &App, track_id: TrackId) -> Vec<(u64, u64)> {
    let mut spans: Vec<_> = app
        .state
        .arrange_content(track_id)
        .unwrap()
        .clips
        .iter()
        .map(|clip| (clip.position, clip.duration))
        .collect();
    spans.sort_unstable();
    spans
}

#[test]
fn an_import_splits_the_clip_it_lands_inside() {
    let (mut app, track) = app_with_audio_track();
    import(&mut app, track, 0, 100_000, None);
    import(&mut app, track, 40_000, 20_000, None);
    assert_eq!(
        spans(&app, track),
        [(0, 40_000), (40_000, 20_000), (60_000, 40_000)]
    );
}

#[test]
fn an_import_removes_the_clip_it_covers() {
    let (mut app, track) = app_with_audio_track();
    import(&mut app, track, 10_000, 20_000, None);
    import(&mut app, track, 0, 100_000, None);
    assert_eq!(spans(&app, track), [(0, 100_000)]);
}

#[test]
fn the_sources_of_one_drop_do_not_erase_one_another() {
    let (mut app, track) = app_with_audio_track();
    import(&mut app, track, 0, 100_000, None);
    let batch = app.state.browser.begin_drop_batch();
    // Their lengths were unknown at the drop, so both aim at the same place,
    // and they may be decoded in either order.
    import(&mut app, track, 0, 30_000, Some(batch));
    import(&mut app, track, 0, 20_000, Some(batch));
    // They used to stack there, one hiding the other: the second now follows
    // the first.
    assert_eq!(
        spans(&app, track),
        [(0, 30_000), (30_000, 20_000), (50_000, 50_000)]
    );
    // A later drop replaces them like any other Clip.
    import(&mut app, track, 0, 100_000, None);
    assert_eq!(spans(&app, track), [(0, 100_000)]);
}

/// Where the drops of these tests start on their lane.
const ORIGIN: u64 = 5_000;

/// A file of a drop that finished preparing, named after its rank.
fn finished(app: &mut App, track_id: TrackId, batch: u64, order: usize, frames: usize) {
    let generation = app.browser_import_request.begin();
    let _ = app.on_browser_import_prepared(
        BrowserImportTarget::ArrangementClipAt {
            track_id,
            position_samples: 0,
            batch: Some(batch),
            order,
        },
        generation,
        PreparedBrowserImport {
            treatment: AuditionImportInput {
                mode: AuditionMode::Raw,
                source_bpm: None,
            },
            audio: Arc::new(DecodedAudio {
                channels: vec![vec![0.5; frames]],
                sample_rate: 44_100,
            }),
            original_audio: None,
            name: format!("file {order}"),
            source: UiClip::test_source(),
        },
    );
}

fn two_files() -> Vec<foniq_core::track::MediaSourceRef> {
    ["first.wav", "second.wav", "third.wav"]
        .map(|name| foniq_core::track::MediaSourceRef::LocalFile { path: name.into() })
        .into()
}

/// The names of the Clips on the lane, left to right.
fn names(app: &App, track_id: TrackId) -> Vec<String> {
    let Some(content) = app.state.arrange_content(track_id) else {
        return Vec::new();
    };
    let mut clips: Vec<_> = content
        .clips
        .iter()
        .map(|clip| (clip.position, clip.name.clone()))
        .collect();
    clips.sort();
    clips.into_iter().map(|(_, name)| name).collect()
}

#[test]
fn the_files_of_a_drop_land_in_the_order_they_were_selected() {
    let (mut app, track) = app_with_audio_track();
    let batch = app.begin_ordered_drop(&two_files(), ORIGIN).unwrap();
    // The third and second finish first; nothing lands before the first.
    finished(&mut app, track, batch, 2, 10_000);
    finished(&mut app, track, batch, 1, 20_000);
    assert!(names(&app, track).is_empty());
    finished(&mut app, track, batch, 0, 30_000);
    assert_eq!(names(&app, track), ["file 0", "file 1", "file 2"]);
    assert_eq!(
        spans(&app, track),
        [(5_000, 30_000), (35_000, 20_000), (55_000, 10_000)]
    );
    // The gate is gone once every file has landed.
    assert!(app.drop_gates.is_empty());
}

#[test]
fn a_file_that_fails_does_not_hold_back_the_ones_after_it() {
    let (mut app, track) = app_with_audio_track();
    let batch = app.begin_ordered_drop(&two_files(), ORIGIN).unwrap();
    finished(&mut app, track, batch, 2, 10_000);
    finished(&mut app, track, batch, 1, 20_000);
    let _ = app.on_browser_sample_decode_error("unreadable".into(), Some((batch, 0)));
    assert_eq!(names(&app, track), ["file 1", "file 2"]);
}

#[test]
fn a_midi_file_does_not_take_a_place_in_the_gate() {
    let (mut app, track) = app_with_audio_track();
    let sources = vec![
        foniq_core::track::MediaSourceRef::LocalFile {
            path: "riff.mid".into(),
        },
        foniq_core::track::MediaSourceRef::LocalFile {
            path: "loop.wav".into(),
        },
    ];
    let batch = app.begin_ordered_drop(&sources, ORIGIN).unwrap();
    // The audio file is the only one the gate waits for, with rank 0.
    finished(&mut app, track, batch, 0, 10_000);
    assert_eq!(names(&app, track), ["file 0"]);
}

#[test]
fn a_source_dropped_alone_lands_at_once() {
    let (mut app, track) = app_with_audio_track();
    assert!(app.begin_ordered_drop(&two_files()[..1], ORIGIN).is_none());
    let generation = app.browser_import_request.begin();
    let _ = app.on_browser_import_prepared(
        BrowserImportTarget::ArrangementClipAt {
            track_id: track,
            position_samples: 0,
            batch: None,
            order: 0,
        },
        generation,
        PreparedBrowserImport {
            treatment: AuditionImportInput {
                mode: AuditionMode::Raw,
                source_bpm: None,
            },
            audio: Arc::new(DecodedAudio {
                channels: vec![vec![0.5; 100]],
                sample_rate: 44_100,
            }),
            original_audio: None,
            name: "alone".into(),
            source: UiClip::test_source(),
        },
    );
    assert_eq!(names(&app, track), ["alone"]);
}

#[test]
fn the_files_of_a_drop_follow_one_another_without_gaps_whatever_was_guessed() {
    let (mut app, track) = app_with_audio_track();
    let batch = app.begin_ordered_drop(&two_files(), ORIGIN).unwrap();
    // `finished` asks for position 0, as a guess far from the truth would.
    for (order, frames) in [(0, 12_345), (1, 777), (2, 4_321)] {
        finished(&mut app, track, batch, order, frames);
    }
    assert_eq!(
        spans(&app, track),
        [(5_000, 12_345), (17_345, 777), (18_122, 4_321)]
    );
}

#[test]
fn a_failed_first_file_leaves_no_hole_at_the_start_of_the_drop() {
    let (mut app, track) = app_with_audio_track();
    let batch = app.begin_ordered_drop(&two_files(), ORIGIN).unwrap();
    let _ = app.on_browser_sample_decode_error("unreadable".into(), Some((batch, 0)));
    finished(&mut app, track, batch, 1, 20_000);
    finished(&mut app, track, batch, 2, 10_000);
    assert_eq!(spans(&app, track), [(5_000, 20_000), (25_000, 10_000)]);
}

#[test]
fn a_file_that_waits_for_the_ones_before_it_says_so() {
    let (mut app, track) = app_with_audio_track();
    let batch = app.begin_ordered_drop(&two_files(), ORIGIN).unwrap();
    finished(&mut app, track, batch, 1, 20_000);
    assert!(app.state.status_text.contains("file 1 is ready"));
}
