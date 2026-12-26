//! A real project, damaged one value at a time, taken the whole way: loaded,
//! rebuilt into the app, drawn in every workspace, played by a live engine and
//! rendered offline. A refusal with a message is a fine answer; a panic or a
//! non-finite sample is not. Every failure prints its seed.
//!
//! `FONIQ_FUZZ_SEEDS=300 cargo test -p foniq-ui --lib damaged_project_fuzz --release`
//! runs a longer pass.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

use foniq_engine::commands::EngineCommand;
use foniq_engine::engine::{AudioEngine, AudioProcessBlock};
use foniq_project_file::project_format_v1::{ProjectContainer, ProjectDocumentV1};
use serde_json::Value;

use super::hostile_project_tests::draw;
use super::load_project_async;

const SEEDS: u64 = 12;
const BASES: [&str; 4] = [
    "demo.foniq",
    "demo-perform.foniq",
    "demo-minimal.foniq",
    "demo-lofi.foniq",
];

fn seed_count() -> u64 {
    std::env::var("FONIQ_FUZZ_SEEDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(SEEDS)
}

/// The seeds to run: `FONIQ_FUZZ_FIRST` (default 1) and the `count` after it.
/// The nightly run moves it each day, so each night explores seeds not seen before.
fn seed_range(count: u64) -> std::ops::RangeInclusive<u64> {
    let first = std::env::var("FONIQ_FUZZ_FIRST")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1u64);
    first..=first.saturating_add(count.saturating_sub(1))
}

pub(super) struct Rng(pub(super) u64);
impl Rng {
    pub(super) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub(super) fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

#[derive(Clone)]
enum Step {
    Key(String),
    Index(usize),
}

fn collect(value: &Value, here: &mut Vec<Step>, numbers: &mut Vec<Vec<Step>>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                here.push(Step::Key(key.clone()));
                collect(child, here, numbers);
                here.pop();
            }
        }
        Value::Array(items) => {
            for (index, child) in items.iter().enumerate() {
                here.push(Step::Index(index));
                collect(child, here, numbers);
                here.pop();
            }
        }
        Value::Number(_) => numbers.push(here.clone()),
        _ => {}
    }
}

fn extreme(rng: &mut Rng, original: &Value) -> Value {
    let integer = original.is_u64() || original.is_i64();
    let pool: &[Value] = if integer {
        &[
            serde_json::json!(0),
            serde_json::json!(1),
            serde_json::json!(255),
            serde_json::json!(127),
            serde_json::json!(128),
            serde_json::json!(65_535),
            serde_json::json!(4_294_967_295_u64),
        ]
    } else {
        &[
            serde_json::json!(0.0),
            serde_json::json!(-1.0),
            serde_json::json!(1.0e-9),
            serde_json::json!(-1.0e-9),
            serde_json::json!(1.0e12),
            serde_json::json!(-1.0e12),
            serde_json::json!(1.0e30),
            serde_json::json!(-1.0e30),
            serde_json::json!(1.0e308),
        ]
    };
    pool[rng.below(pool.len())].clone()
}

/// Sets one numeric field of the document far out of range.
pub(super) fn damage(value: &mut Value, rng: &mut Rng) {
    let mut numbers = Vec::new();
    collect(value, &mut Vec::new(), &mut numbers);
    let Some(path) = numbers.get(rng.below(numbers.len())) else {
        return;
    };
    let mut node = value;
    for step in path {
        node = match step {
            Step::Key(key) => &mut node[key.as_str()],
            Step::Index(index) => &mut node[*index],
        };
    }
    *node = extreme(rng, node);
}

fn damaged_container(base: &str, seed: u64, into: &Path) -> Option<std::path::PathBuf> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets")
        .join(base);
    // The demos are of both formats: a container, or the older plain JSON.
    let (mut value, container) =
        match ProjectContainer::open(&source).and_then(|container| container.load_document()) {
            Ok(document) => (serde_json::to_value(document).ok()?, true),
            Err(_) => (
                serde_json::from_slice(&std::fs::read(&source).ok()?).ok()?,
                false,
            ),
        };
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    for _ in 0..1 + rng.below(6) {
        damage(&mut value, &mut rng);
    }
    let path = into.join(format!("{base}-{seed}.foniq"));
    if container {
        let mut document: ProjectDocumentV1 = serde_json::from_value(value).ok()?;
        ProjectContainer::create_from_staged(&path, &mut document, &[]).ok()?;
    } else {
        std::fs::write(&path, serde_json::to_vec(&value).ok()?).ok()?;
    }
    Some(path)
}

fn callback(engine: &mut AudioEngine, frames: usize) -> Result<(), String> {
    let mut output = vec![0.0_f32; frames * 2];
    engine.process_block(AudioProcessBlock::new(&mut output, 2));
    match output.iter().position(|sample| !sample.is_finite()) {
        Some(at) => Err(format!("live sample {at} is {}", output[at])),
        None => Ok(()),
    }
}

/// Everything the user does after opening, on a project already loaded.
fn take_the_whole_way(loaded: crate::message::ProjectLoadResult) -> Result<(), String> {
    let mut app = super::test_support::app();
    let (mut engine, commands, events) = AudioEngine::new();
    app.cmd_tx =
        crate::domains::EngineCommandQueue::new(commands, engine.take_transport_sender().unwrap());
    app.event_rx = Some(events);
    app.rebuild_from_loaded_project(loaded);
    app.state.view.window_width = 1400.0;
    app.state.view.window_height = 900.0;
    for workspace in [
        crate::state::Workspace::Arrange,
        crate::state::Workspace::Mix,
        crate::state::Workspace::Perform,
    ] {
        app.state.view.workspace = workspace;
        draw(&app);
    }
    // The live engine takes what the rebuild sent, then plays it.
    for _ in 0..64 {
        callback(&mut engine, 512)?;
        app.poll_engine_events();
    }
    app.send_command(EngineCommand::Play);
    for _ in 0..64 {
        callback(&mut engine, 512)?;
        app.poll_engine_events();
    }
    let end = app.state.total_duration_samples().clamp(4_096, 48_000);
    let request = app.offline_render_request(foniq_engine::render::BounceMode::Master, (0, end));
    let rendered = foniq_engine::render::render_offline(&request);
    if rendered
        .audio
        .channels
        .iter()
        .flatten()
        .any(|sample| !sample.is_finite())
    {
        return Err("non-finite offline sample".into());
    }
    let _ = app.project_for_save();
    Ok(())
}

#[tokio::test]
async fn damaged_real_projects_open_draw_play_and_render_without_a_panic() {
    let directory = tempfile::tempdir().unwrap();
    let seeds = seed_count();
    let (mut reached, mut refused, mut failures) = (0, 0, Vec::new());
    for base in BASES {
        for seed in seed_range(seeds) {
            let Some(path) = damaged_container(base, seed, directory.path()) else {
                if std::env::var("FONIQ_FUZZ_WHY").is_ok() {
                    eprintln!("{base} seed {seed}: no container");
                }
                refused += 1;
                continue;
            };
            let loaded = match load_project_async(path.clone(), 48_000).await {
                Ok(loaded) => loaded,
                Err(error) => {
                    if std::env::var("FONIQ_FUZZ_WHY").is_ok() {
                        eprintln!("{base} seed {seed} refused: {error}");
                    }
                    refused += 1;
                    continue;
                }
            };
            reached += 1;
            let outcome = catch_unwind(AssertUnwindSafe(|| take_the_whole_way(loaded)));
            match outcome {
                Ok(Ok(())) => {}
                Ok(Err(why)) => failures.push(format!("{base} seed {seed}: {why}")),
                Err(_) => failures.push(format!("{base} seed {seed}: panic")),
            }
            let _ = std::fs::remove_file(path);
        }
    }
    // Refusing every file would pass for the wrong reason.
    assert!(
        reached * 3 >= refused + reached,
        "only {reached} damaged projects loaded, {refused} were refused: the damage is too blunt"
    );
    assert!(
        failures.is_empty(),
        "{} damaged projects failed, first ones:\n{}",
        failures.len(),
        failures
            .iter()
            .take(8)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
