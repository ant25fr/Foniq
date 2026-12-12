//! The demo projects shipped with FONIQ.

use std::path::Path;

use foniq_engine::render::BounceMode;

/// The demos laid out in Arrange.
const ARRANGED: [&str; 11] = [
    "demo.foniq",
    "demo-dnb.foniq",
    "demo-liquid.foniq",
    "demo-jumpup.foniq",
    "demo-anthem.foniq",
    "demo-meridian.foniq",
    "demo-lofi.foniq",
    "demo-psytrance.foniq",
    "demo-minimal.foniq",
    "demo-trap-bazaar.foniq",
    "demo-trap-minaret.foniq",
];
/// The demos played from Perform's launcher, with their tempo and buses.
const LIVE: [(&str, f64, usize); 2] = [
    ("demo-perform.foniq", 174.0, 2),
    ("demo-throne.foniq", 140.0, 3),
];

#[tokio::test]
async fn every_track_of_the_demo_projects_is_heard() {
    for file in ARRANGED {
        assert_every_track_is_heard(file).await;
    }
}

async fn assert_every_track_is_heard(file: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets")
        .join(file);
    let loaded = super::load_project_async(path, 48_000).await.unwrap();
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let mut app = super::test_support::app();
    app.rebuild_from_loaded_project(loaded);

    // Rendering whole songs is slow, so each track plays its first two bars.
    let rate = f64::from(app.state.transport.sample_rate);
    let beat = rate * 60.0 / app.state.transport.bpm;
    for track in &app.state.project_tracks.tracks {
        let first = app
            .state
            .arrange_content(track.id)
            .and_then(|content| {
                content
                    .note_clips
                    .iter()
                    .map(|clip| clip.position_beats)
                    .min_by(f64::total_cmp)
            })
            .unwrap_or_else(|| panic!("{} of {file} has no clip", track.name));
        let range = ((first * beat) as u64, ((first + 8.0) * beat) as u64);
        let request = app.offline_render_request(BounceMode::Track(track.id), range);
        let render = foniq_engine::render::render_offline(&request);
        assert!(
            render
                .audio
                .channels
                .iter()
                .flatten()
                .any(|sample| sample.abs() > 0.01),
            "{} is silent in {file}",
            track.name
        );
    }
}

/// Opening a demonstration never lets a save, automatic or not, write over it.
#[tokio::test]
async fn a_demo_project_opens_as_a_new_one() {
    for file in ARRANGED.into_iter().chain(LIVE.map(|(file, ..)| file)) {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets")
            .join(file);
        let loaded = super::load_project_async(path, 48_000).await.unwrap();
        assert!(loaded.project.demonstration, "{file}");
        let mut app = super::test_support::app();
        app.rebuild_from_loaded_project(loaded);
        assert_eq!(app.state.project.current_path, None, "{file}");
        assert!(!app.state.project.dirty);
        assert!(!app.project_from_state().demonstration, "a copy is yours");
    }
}

#[tokio::test]
async fn the_perform_demos_open_on_named_scenes_with_a_clip_for_every_track() {
    for (file, tempo, buses) in LIVE {
        assert_a_playable_set(file, tempo, buses).await;
    }
}

async fn assert_a_playable_set(file: &str, tempo: f64, buses: usize) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets")
        .join(file);
    let loaded = super::load_project_async(path, 48_000).await.unwrap();
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let mut app = super::test_support::app();
    app.rebuild_from_loaded_project(loaded);

    assert_eq!(
        app.state.perform.layout,
        foniq_project::PerformLayout::Clips
    );
    let clips = &app.state.perform.clips;
    for track in &app.state.project_tracks.tracks {
        assert!(
            clips.clips.iter().any(|clip| clip.track_id == track.id),
            "{} has no Clip",
            track.name
        );
    }
    for clip in &clips.clips {
        let notes = &clip.timeline.get(clip.track_id).unwrap().note_clips[0];
        assert!(!notes.notes.is_empty(), "{} is empty", clip.name());
        assert!(notes.loop_enabled);
        assert!(clips
            .scene(clip.row)
            .is_some_and(|scene| !scene.name.is_empty()));
    }
    assert_eq!(clips.scene(0).and_then(|scene| scene.tempo), Some(tempo));
    assert_eq!(app.state.project_tracks.buses.len(), buses);
}

/// Opening a project shows the whole of it in Arrange: its last clip ends
/// inside the lanes, near their right edge. A project opened before the
/// window reports its size is framed again once it does.
#[tokio::test]
async fn an_opened_project_shows_whole_in_arrange() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets")
        .join(ARRANGED[0]);
    let loaded = super::load_project_async(path.clone(), 48_000)
        .await
        .unwrap();
    let mut app = super::test_support::app();
    let _ = app.update(crate::message::Message::ProjectLoaded {
        path,
        result: Box::new(Ok(loaded)),
    });
    let ends_at = |app: &super::App| {
        let end = app.state.song_beats();
        assert!(end > 16.0, "the demo is a song: {end}");
        let x = app.state.view.viewport.geometry().beat_to_x(end);
        (x, app.arrange_lane_width())
    };
    let (x, width) = ends_at(&app);
    assert!(x <= width && x > 0.8 * width, "ends at {x} of {width}");
    assert!(app.state.view.frame_song_on_resize);

    let _ = app.update(crate::message::Message::View(
        crate::domains::view::ViewMsg::WindowResized(2_400.0, 1_200.0),
    ));
    let (x, width) = ends_at(&app);
    assert!(x <= width && x > 0.8 * width, "ends at {x} of {width}");
    assert!(!app.state.view.frame_song_on_resize);

    // Later resizes leave the producer's view alone.
    let before = app.state.view.viewport;
    let _ = app.update(crate::message::Message::View(
        crate::domains::view::ViewMsg::WindowResized(1_200.0, 900.0),
    ));
    assert_eq!(app.state.view.viewport, before);
}
