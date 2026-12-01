//! The demo projects shipped with FONIQ.

use std::path::Path;

use foniq_engine::render::BounceMode;

#[tokio::test]
async fn every_track_of_the_demo_projects_is_heard() {
    for file in ["demo.foniq", "demo-dnb.foniq", "demo-liquid.foniq"] {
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
    for file in ["demo.foniq", "demo-dnb.foniq", "demo-liquid.foniq"] {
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
