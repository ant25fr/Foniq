//! What a demo costs to render while playing and once stopped.

use std::path::Path;

use foniq_engine::render::BounceMode;

/// Prints the share of real time the engine spends on each demo, played
/// for 16 bars from bar 33, then stopped for 40 seconds. A measure, not a
/// check: `cargo test --release -p foniq-ui stop_load -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "measure"]
async fn stop_load_of_the_demos() {
    for file in ["demo-anthem.foniq", "demo-dnb.foniq", "demo-meridian.foniq"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets")
            .join(file);
        let loaded = super::load_project_async(path, 48_000).await.unwrap();
        let mut app = super::test_support::app();
        app.rebuild_from_loaded_project(loaded);
        let rate = f64::from(app.state.transport.sample_rate);
        let beat = rate * 60.0 / app.state.transport.bpm;
        let range = ((128.0 * beat) as u64, (192.0 * beat) as u64);
        let request = app.offline_render_request(BounceMode::Master, range);
        let load = foniq_engine::render::measure_stop_load(&request, 40 * 48_000).unwrap();
        let share = |spent: std::time::Duration, frames: u64| {
            100.0 * spent.as_secs_f64() / (frames as f64 / rate)
        };
        println!(
            "{file}: before {:.2} %, playing {:.1} %, stopped {:.2} %, last 10 s stopped {:.2} % ({:.0} ms for 40 s)",
            share(load.before, load.stopped_frames / 4),
            share(load.playing, load.played_frames),
            share(load.stopped, load.stopped_frames),
            share(load.stopped_last_quarter, load.stopped_frames / 4),
            load.stopped.as_secs_f64() * 1000.0,
        );
    }
}
