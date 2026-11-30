//! Tests that an unreadable ui.json loses as little as possible.

use super::*;

fn file(name: &str, contents: &str) -> PathBuf {
    let folder =
        std::env::temp_dir().join(format!("foniq-ui-recovery-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("ui.json");
    std::fs::write(&path, contents).unwrap();
    path
}

/// The saved defaults with `changes` applied.
fn saved_with(changes: &[(&str, serde_json::Value)]) -> String {
    let mut value = serde_json::to_value(UiSettings::default()).unwrap();
    for (name, change) in changes {
        value[*name] = change.clone();
    }
    value.to_string()
}

#[test]
fn one_unreadable_value_leaves_the_others_and_keeps_the_file() {
    let saved = saved_with(&[
        ("sample_browser_width", serde_json::json!(333.0)),
        ("audio_buffer_size", serde_json::json!("enormous")),
    ]);
    let path = file("value", &saved);

    let (settings, report) = UiSettings::read(&path);

    assert_eq!(settings.sample_browser_width, 333.0);
    assert!(report.unwrap().contains("ui.json.rejected"));
    let kept = path.with_file_name("ui.json.rejected");
    assert_eq!(std::fs::read_to_string(kept).unwrap(), saved);
}

#[test]
fn a_cut_off_file_is_kept_and_reported() {
    let path = file("cut", "{\"sample_browser_width\": 3");

    let (_, report) = UiSettings::read(&path);

    assert!(report.is_some());
    assert!(path.with_file_name("ui.json.rejected").is_file());
}

#[test]
fn a_shortcut_of_an_unknown_action_is_dropped_alone() {
    let combo = serde_json::json!([{ "key": "p", "ctrl": true }]);
    let saved = saved_with(&[(
        "shortcut_overrides",
        serde_json::json!({ "from-a-later-version": combo, "duplicate": combo }),
    )]);
    let path = file("action", &saved);

    let (settings, report) = UiSettings::read(&path);

    assert!(report.is_none());
    assert_eq!(settings.shortcut_overrides.len(), 1);
    assert!(settings
        .shortcut_overrides
        .contains_key(&crate::shortcuts::ShortcutAction::Duplicate));
}

#[test]
fn no_file_yet_is_nothing_to_report() {
    let path = file("none", "").with_file_name("absent.json");

    assert!(UiSettings::read(&path).1.is_none());
}
