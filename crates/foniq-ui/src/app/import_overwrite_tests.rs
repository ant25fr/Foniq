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
