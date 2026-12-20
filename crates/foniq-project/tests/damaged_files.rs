#![allow(clippy::unwrap_used)] // integration test: a failed unwrap is the test failing
//! Damaged project files must come back as an error, never as a panic: a
//! crash on opening loses the user's work and their trust. Every failure
//! prints its seed so it replays alone.

use foniq_project::project_format_v1::{
    detect_project_format, representative_document, ProjectContainer, ProjectDocumentV1,
};
use foniq_project::Project;
use serde_json::Value;
use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

const SEEDS: u64 = 150;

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

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn rng_for(seed: u64) -> Rng {
    Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
}

/// Damage of the kinds a disk, a sync client or a half-finished copy cause.
fn damage_bytes(bytes: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut out = bytes.to_vec();
    match rng.below(5) {
        0 => out.truncate(rng.below(out.len() + 1)),
        1 => {
            for _ in 0..1 + rng.below(8) {
                let at = rng.below(out.len());
                out[at] ^= 1 << rng.below(8);
            }
        }
        2 => {
            let start = rng.below(out.len());
            let end = (start + 1 + rng.below(4096)).min(out.len());
            out[start..end].fill(0);
        }
        3 => out.extend((0..1 + rng.below(512)).map(|_| rng.below(256) as u8)),
        _ => {
            // The header is the part every reader trusts first.
            for _ in 0..1 + rng.below(4) {
                let at = rng.below(out.len().min(128));
                out[at] = rng.below(256) as u8;
            }
        }
    }
    out
}

fn replacement(rng: &mut Rng) -> Value {
    match rng.below(10) {
        0 => Value::Null,
        1 => Value::String(String::new()),
        2 => Value::String("x".repeat(100_000)),
        3 => serde_json::json!(-1),
        4 => serde_json::json!(u64::MAX),
        5 => serde_json::json!(1.0e308),
        6 => serde_json::json!(-0.0),
        7 => serde_json::json!([]),
        8 => serde_json::json!({}),
        _ => Value::Bool(true),
    }
}

/// Replaces, removes or retypes one random value somewhere in the tree.
fn damage_json(value: &mut Value, rng: &mut Rng) {
    let mut paths = Vec::new();
    collect(value, &mut Vec::new(), &mut paths);
    let Some(path) = paths.get(rng.below(paths.len())).cloned() else {
        return;
    };
    let mut node = &mut *value;
    for step in &path[..path.len().saturating_sub(1)] {
        node = match step {
            Step::Key(key) => &mut node[key.as_str()],
            Step::Index(index) => &mut node[*index],
        };
    }
    match (path.last(), node) {
        (Some(Step::Key(key)), Value::Object(map)) => {
            if rng.below(3) == 0 {
                map.remove(key);
            } else {
                map.insert(key.clone(), replacement(rng));
            }
        }
        (Some(Step::Index(index)), Value::Array(items)) => {
            if rng.below(3) == 0 {
                items.remove(*index);
            } else {
                items[*index] = replacement(rng);
            }
        }
        _ => *value = replacement(rng),
    }
}

#[derive(Clone)]
enum Step {
    Key(String),
    Index(usize),
}

fn collect(value: &Value, here: &mut Vec<Step>, out: &mut Vec<Vec<Step>>) {
    out.push(here.clone());
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                here.push(Step::Key(key.clone()));
                collect(child, here, out);
                here.pop();
            }
        }
        Value::Array(items) => {
            for (index, child) in items.iter().enumerate() {
                here.push(Step::Index(index));
                collect(child, here, out);
                here.pop();
            }
        }
        _ => {}
    }
}

fn open_everything(path: &Path) {
    let _ = detect_project_format(path);
    if let Ok(container) = ProjectContainer::open(path) {
        let _ = container.load_document_migrated();
        let _ = container.read_media("proof-media");
    }
    let _ = Project::load_from_file(path);
    let _ = foniq_project::dawproject::preview(path, 48_000);
}

fn guard(seed: u64, what: &str, body: impl FnOnce()) -> Result<(), String> {
    catch_unwind(AssertUnwindSafe(body)).map_err(|_| format!("{what}, seed {seed}: panic"))
}

fn report(failures: Vec<String>, total: u64) {
    assert!(
        failures.is_empty(),
        "{} of {total} damaged files panicked, first ones:\n{}",
        failures.len(),
        failures
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

fn good_container(dir: &Path) -> Vec<u8> {
    let path = dir.join("good.foniq");
    let mut document = representative_document();
    ProjectContainer::create_from_staged(&path, &mut document, &[]).unwrap();
    std::fs::read(path).unwrap()
}

#[test]
fn damaged_containers_open_as_errors() {
    let dir = tempfile::tempdir().unwrap();
    let good = good_container(dir.path());
    let seeds = seed_count();
    let failures: Vec<_> = seed_range(seeds)
        .filter_map(|seed| {
            let mut rng = rng_for(seed);
            let bytes = damage_bytes(&good, &mut rng);
            let path = dir.path().join(format!("damaged-{seed}.foniq"));
            std::fs::write(&path, bytes).unwrap();
            let result = guard(seed, "container bytes", || open_everything(&path)).err();
            let _ = std::fs::remove_file(&path);
            result
        })
        .collect();
    report(failures, seeds);
}

#[test]
fn damaged_documents_parse_and_migrate_as_errors() {
    let base = serde_json::to_value(representative_document()).unwrap();
    let seeds = seed_count() * 10;
    let failures: Vec<_> = seed_range(seeds)
        .filter_map(|seed| {
            let mut rng = rng_for(seed);
            let mut value = base.clone();
            for _ in 0..1 + rng.below(4) {
                damage_json(&mut value, &mut rng);
            }
            guard(seed, "document json", || {
                let mut migrating = value.clone();
                let _ = foniq_project::format_policy::migrate_document(&mut migrating);
                let _ = serde_json::from_value::<ProjectDocumentV1>(migrating);
            })
            .err()
        })
        .collect();
    report(failures, seeds);
}

#[test]
fn damaged_legacy_json_loads_as_errors() {
    let base = serde_json::to_vec(&Project::default()).unwrap();
    let seeds = seed_count() * 4;
    let failures: Vec<_> = seed_range(seeds)
        .filter_map(|seed| {
            let mut rng = rng_for(seed);
            let bytes = if seed % 2 == 0 {
                damage_bytes(&base, &mut rng)
            } else {
                let mut value: Value = serde_json::from_slice(&base).unwrap();
                damage_json(&mut value, &mut rng);
                serde_json::to_vec(&value).unwrap()
            };
            guard(seed, "legacy json", || {
                let _ = serde_json::from_slice::<Project>(&bytes);
            })
            .err()
        })
        .collect();
    report(failures, seeds);
}

fn dawproject_bytes(xml: &str) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("project.xml", options).unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
        zip.start_file("metadata.xml", options).unwrap();
        zip.write_all(b"<MetaData><Title>t</Title></MetaData>")
            .unwrap();
        zip.finish().unwrap();
    }
    cursor.into_inner()
}

const SAMPLE_XML: &str = r#"<Project version="1.0"><Application name="x" version="1"/>
<Transport><Tempo value="120" unit="bpm"/><TimeSignature numerator="4" denominator="4"/></Transport>
<Structure><Track contentType="audio" loaded="true" id="t1" name="One"><Channel role="regular" audioChannels="2" id="c1"><Volume value="0.7"/><Pan value="0.5"/></Channel></Track></Structure>
<Arrangement><Lanes timeUnit="beats"><Lanes track="t1"><Clips><Clip time="0" duration="4"><Notes><Note time="0" duration="1" key="60" vel="0.8"/></Notes></Clip></Clips></Lanes></Lanes></Arrangement></Project>"#;

#[test]
fn damaged_dawproject_archives_preview_as_errors() {
    let dir = tempfile::tempdir().unwrap();
    let seeds = seed_count() * 2;
    let failures: Vec<_> = seed_range(seeds)
        .filter_map(|seed| {
            let mut rng = rng_for(seed);
            // Half damage the archive, half the XML inside a sound archive.
            let bytes = if seed % 2 == 0 {
                damage_bytes(&dawproject_bytes(SAMPLE_XML), &mut rng)
            } else {
                let xml = damage_bytes(SAMPLE_XML.as_bytes(), &mut rng);
                dawproject_bytes(&String::from_utf8_lossy(&xml))
            };
            let path = dir.path().join(format!("damaged-{seed}.dawproject"));
            std::fs::write(&path, bytes).unwrap();
            let result = guard(seed, "dawproject", || {
                let _ = foniq_project::dawproject::preview(&path, 48_000);
            })
            .err();
            let _ = std::fs::remove_file(&path);
            result
        })
        .collect();
    report(failures, seeds);
}

/// The fuzz inputs start from files that load; otherwise every test above
/// would pass by failing at the first byte.
#[test]
fn the_undamaged_originals_load() {
    let dir = tempfile::tempdir().unwrap();
    let good = dir.path().join("good.foniq");
    std::fs::write(&good, good_container(dir.path())).unwrap();
    ProjectContainer::open(&good)
        .unwrap()
        .load_document_migrated()
        .unwrap();
    let daw = dir.path().join("good.dawproject");
    std::fs::write(&daw, dawproject_bytes(SAMPLE_XML)).unwrap();
    let imported = foniq_project::dawproject::preview(&daw, 48_000).unwrap();
    assert_eq!(imported.project.tracks.len(), 1);
    let json = serde_json::to_vec(&Project::default()).unwrap();
    serde_json::from_slice::<Project>(&json).unwrap();
}
