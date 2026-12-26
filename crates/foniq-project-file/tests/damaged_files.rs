#![allow(clippy::unwrap_used)] // integration test: a failed unwrap is the test failing
//! Damaged project files must come back as an error, never as a panic: a
//! crash on opening loses the user's work and their trust. Every failure
//! prints its seed so it replays alone.

use foniq_project::Project;
use foniq_project_file::project_format_v1::{
    detect_project_format, representative_document, ProjectContainer, ProjectDocumentV1,
};
use serde_json::Value;
use std::path::Path;

#[path = "fuzz_support/mod.rs"]
mod fuzz_support;
use fuzz_support::{damage_bytes, guard, report, rng_for, seed_count, seed_range, Rng};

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
                let _ = foniq_project_file::format_policy::migrate_document(&mut migrating);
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
    let json = serde_json::to_vec(&Project::default()).unwrap();
    serde_json::from_slice::<Project>(&json).unwrap();
}
