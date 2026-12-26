#![allow(clippy::expect_used, clippy::panic)]
//! The frozen project format: what FONIQ 1.2.0 wrote must open for as long as
//! the format is promised (`docs/PROJECT_FORMAT.md`), and a newer file must be
//! refused without being touched.
//!
//! `tests/compat/baseline.json` is the representative document as it was
//! written on the day the format was frozen, before `schema_revision` existed.
//! It is never regenerated: when these tests fail, the code changed what an
//! already-written file means. Fix the code, or add a migration. The demos in
//! `assets/` are the real files from earlier releases and are opened too.
#![allow(clippy::unwrap_used)] // integration test: a failed unwrap is the test failing

use std::fs;
use std::path::{Path, PathBuf};

use foniq_project::Project;
use foniq_project_file::format_policy::{MigrationError, REVISION_KEY, SCHEMA_REVISION};
use foniq_project_file::project_format_v1::{
    detect_project_format, representative_document, ProjectContainer, ProjectDocumentV1,
    ProjectFileFormat, ProjectFormatError,
};
use serde_json::Value;

fn baseline_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/compat/baseline.json")
}

fn baseline() -> Value {
    let text = fs::read_to_string(baseline_path()).expect("the frozen baseline document exists");
    serde_json::from_str(&text).expect("the frozen baseline document is JSON")
}

/// A container whose stored document is exactly `document`.
fn container_holding(path: &Path, document: &Value) {
    let mut seed = representative_document();
    let (container, _) = ProjectContainer::create_from_staged(path, &mut seed, &[]).unwrap();
    drop(container);
    let connection = rusqlite::Connection::open(path).unwrap();
    connection
        .execute(
            "UPDATE project_document SET json = ?1 WHERE singleton = 1",
            [serde_json::to_vec(document).unwrap()],
        )
        .unwrap();
}

/// Every key and value of `frozen` must still be in `current`. New keys in
/// `current` are allowed: additions are how the format grows.
fn assert_kept(frozen: &Value, current: &Value, at: &str) {
    match (frozen, current) {
        (Value::Object(frozen), Value::Object(current)) => {
            for (key, value) in frozen {
                let here = format!("{at}.{key}");
                let kept = current
                    .get(key)
                    .unwrap_or_else(|| panic!("{here} was in the frozen baseline and is gone"));
                assert_kept(value, kept, &here);
            }
        }
        (Value::Array(frozen), Value::Array(current)) => {
            assert_eq!(frozen.len(), current.len(), "{at} changed length");
            for (index, (value, kept)) in frozen.iter().zip(current).enumerate() {
                assert_kept(value, kept, &format!("{at}[{index}]"));
            }
        }
        (Value::Number(frozen), Value::Number(current)) => {
            assert_eq!(frozen.as_f64(), current.as_f64(), "{at} changed value")
        }
        _ => assert_eq!(frozen, current, "{at} changed"),
    }
}

#[test]
fn the_frozen_baseline_still_reads_and_nothing_in_it_is_lost() {
    let frozen = baseline();
    assert!(
        frozen.get(REVISION_KEY).is_none(),
        "the baseline predates schema_revision"
    );
    let document: ProjectDocumentV1 = serde_json::from_value(frozen.clone()).unwrap();
    let mut written = serde_json::to_value(&document).unwrap();
    written.as_object_mut().unwrap().remove(REVISION_KEY);
    assert_kept(&frozen, &written, "$");
}

#[test]
fn a_baseline_container_opens_migrated_and_keeps_its_project() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("old.foniq");
    container_holding(&path, &baseline());

    let container = ProjectContainer::open(&path).unwrap();
    let (document, migrated) = container.load_document_migrated().unwrap();
    assert_eq!(migrated.from_revision, 0);
    assert_eq!(migrated.to_revision, SCHEMA_REVISION);
    assert!(migrated.was_upgraded());
    assert_eq!(document.schema_revision, SCHEMA_REVISION);
    assert_eq!(document.project.name, "Project Format V1 proof");
    assert_eq!(document.project.tracks.len(), 1);
    assert_eq!(document.project.arrange.note_clips[0].notes.len(), 2);
}

#[test]
fn opening_never_rewrites_the_file_and_saving_writes_the_current_revision() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("old.foniq");
    container_holding(&path, &baseline());
    let before = fs::read(&path).unwrap();

    let mut container = ProjectContainer::open(&path).unwrap();
    let (document, _) = container.load_document_migrated().unwrap();
    assert_eq!(
        fs::read(&path).unwrap(),
        before,
        "reading a project must not change it"
    );

    container.save_document(&document).unwrap();
    drop(container);
    let connection = rusqlite::Connection::open(&path).unwrap();
    let stored: Vec<u8> = connection
        .query_row("SELECT json FROM project_document", [], |row| row.get(0))
        .unwrap();
    let stored: Value = serde_json::from_slice(&stored).unwrap();
    assert_eq!(stored[REVISION_KEY], SCHEMA_REVISION);
}

#[test]
fn a_document_that_claims_revision_zero_is_still_saved_as_the_current_one() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("stale.foniq");
    let mut document = representative_document();
    document.schema_revision = 0;
    let (container, _) = ProjectContainer::create_from_staged(&path, &mut document, &[]).unwrap();
    let (_, migrated) = container.load_document_migrated().unwrap();
    assert!(!migrated.was_upgraded(), "what is saved is already current");
}

#[test]
fn a_newer_document_is_refused_and_the_file_is_left_untouched() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("newer.foniq");
    let mut newer = baseline();
    newer[REVISION_KEY] = Value::from(SCHEMA_REVISION + 1);
    container_holding(&path, &newer);
    let before = fs::read(&path).unwrap();

    let container = ProjectContainer::open(&path).unwrap();
    let error = container.load_document().unwrap_err();
    assert!(matches!(
        error,
        ProjectFormatError::Migration(MigrationError::TooNew { .. })
    ));
    assert!(error.to_string().contains("newer FONIQ"), "{error}");
    drop(container);
    assert!(detect_project_format(&path).is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn a_newer_container_is_refused_with_a_message_that_says_so() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("newer-container.foniq");
    container_holding(&path, &baseline());
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.pragma_update(None, "user_version", 2).unwrap();
    drop(connection);

    let error = ProjectContainer::open(&path).err().expect("refused");
    assert!(error.to_string().contains("newer FONIQ"), "{error}");
}

#[test]
fn every_shipped_demo_still_opens_and_survives_a_save() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut seen = 0;
    for entry in fs::read_dir(&assets).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("foniq") {
            continue;
        }
        seen += 1;
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        match detect_project_format(&path).unwrap_or_else(|e| panic!("{name}: {e}")) {
            ProjectFileFormat::V1 => {
                // Opened on a copy: a read-write open must not touch the asset.
                let directory = tempfile::tempdir().unwrap();
                let copy = directory.path().join(&name);
                fs::copy(&path, &copy).unwrap();
                let mut container = ProjectContainer::open(&copy).unwrap();
                let (document, _) = container
                    .load_document_migrated()
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
                container.save_document(&document).unwrap();
                let reread = container.load_document().unwrap();
                assert_eq!(reread.project.name, document.project.name, "{name}");
                assert_eq!(reread.schema_revision, SCHEMA_REVISION, "{name}");
            }
            ProjectFileFormat::LegacyJson => {
                let project =
                    Project::load_from_file(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
                assert!(!project.tracks.is_empty(), "{name} has no tracks");
            }
        }
    }
    assert!(
        seen >= 10,
        "found only {seen} demos in {}",
        assets.display()
    );
}

/// Writes `tests/compat/baseline.json` from the representative document.
/// Run once, by hand, when the baseline is first captured; never again.
#[test]
#[ignore = "captures the baseline once: FONIQ_CAPTURE_BASELINE=1 cargo test -p foniq-project --test format_freeze capture -- --ignored"]
fn capture_baseline() {
    if std::env::var_os("FONIQ_CAPTURE_BASELINE").is_none() {
        return;
    }
    assert!(
        !baseline_path().exists(),
        "the baseline is frozen; delete it by hand only to re-capture on purpose"
    );
    let mut value = serde_json::to_value(representative_document()).unwrap();
    value.as_object_mut().unwrap().remove(REVISION_KEY);
    fs::create_dir_all(baseline_path().parent().unwrap()).unwrap();
    fs::write(
        baseline_path(),
        serde_json::to_string_pretty(&value).unwrap(),
    )
    .unwrap();
}
