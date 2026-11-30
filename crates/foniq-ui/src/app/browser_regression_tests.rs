//! Browser selection, search, tags and scans staying where the producer
//! left them.

use std::path::PathBuf;

use foniq_core::track::MediaSourceRef;

use crate::domains::browser::BrowserMsg;
use crate::message::{Message, SampleLibraryScanResult};
use crate::state::{BrowserCategory, SampleBrowserEntry, SpecialPlace};

fn entry(name: &str) -> SampleBrowserEntry {
    let root_path = PathBuf::from("/a");
    let relative_path = PathBuf::from(name);
    SampleBrowserEntry {
        source: MediaSourceRef::LocalFile {
            path: root_path.join(name),
        },
        name: name.into(),
        root_path,
        search_text: name.to_lowercase(),
        relative_path,
        format: "WAV".into(),
        duration_seconds: None,
        channels: None,
        sample_rate: None,
        file_size: Some(1),
        modified: None,
    }
}

fn app(names: &[&str]) -> super::App {
    let mut app = super::test_support::app();
    app.state.browser.roots = vec!["/a".into(), "/b".into()];
    app.state.browser.current_folder = Some("/a".into());
    app.state.browser.entries = names.iter().map(|name| entry(name)).collect();
    app.state.browser.bump_catalog_revision();
    app
}

fn sources(app: &super::App) -> Vec<MediaSourceRef> {
    let entries = &app.state.browser.entries;
    entries.iter().map(|entry| entry.source.clone()).collect()
}

/// Finishes a scan of root `/a` that finds `names`.
fn scanned(app: &mut super::App, names: &[&str]) {
    let root = PathBuf::from("/a");
    let revision = app.state.browser.begin_root_scan(&root, true);
    app.state
        .browser
        .update(BrowserMsg::LocalRootCatalogReconciled {
            root,
            revision,
            result: Ok(SampleLibraryScanResult {
                entries: names.iter().map(|name| entry(name)).collect(),
                folders: Vec::new(),
                warnings: Vec::new(),
            }),
        });
}

#[test]
fn untagging_updates_a_list_filtered_by_that_tag() {
    let mut app = app(&["kick.wav"]);
    let source = sources(&app)[0].clone();
    app.state.browser.toggle_item_tag(&source, 1);
    app.state.browser.tag_filters = vec![1];
    assert_eq!(app.state.browser.local_results("kick").entries.len(), 1);

    app.state.browser.toggle_item_tag(&source, 1);

    assert!(app.state.browser.local_results("kick").entries.is_empty());
}

#[test]
fn scanning_one_root_leaves_another_root_s_folder_and_the_category() {
    let mut app = app(&["kick.wav"]);
    app.state.browser.current_folder = Some("/b/Drums".into());
    app.state.browser.category = Some(BrowserCategory::Instruments);

    scanned(&mut app, &["kick.wav"]);

    assert_eq!(app.state.browser.current_folder, Some("/b/Drums".into()));
    assert!(app.state.browser.category.is_some());
}

#[test]
fn a_scan_drops_only_the_selected_files_that_vanished_from_it() {
    let mut app = app(&["a.wav", "b.wav"]);
    let outside = MediaSourceRef::LocalFile {
        path: "/elsewhere/x.wav".into(),
    };
    app.state
        .browser
        .select_special_place(Some(SpecialPlace::Recent));
    app.state.browser.selected_source = Some(outside.clone());
    let listed = sources(&app);
    app.state.browser.selected_extra.extend(listed.clone());

    scanned(&mut app, &["a.wav"]);

    assert_eq!(app.state.browser.selected_source, Some(outside));
    assert!(app.state.browser.selected_extra.contains(&listed[0]));
    assert!(!app.state.browser.selected_extra.contains(&listed[1]));
}

#[test]
fn a_plain_click_selects_one_row() {
    let mut app = app(&["a.wav", "b.wav", "c.wav"]);
    let listed = sources(&app);
    app.state.browser.selected_source = Some(listed[0].clone());
    app.state.browser.selected_extra.insert(listed[1].clone());

    let _ = app.update(Message::BrowserEntryReleased {
        source: listed[2].clone(),
        ctrl: false,
        shift: false,
    });

    assert_eq!(app.state.browser.selection_count(), 1);
}

#[test]
fn removing_the_primary_row_promotes_the_next_one_listed() {
    let mut app = app(&["a.wav", "b.wav", "c.wav"]);
    let listed = sources(&app);
    app.state.browser.selected_source = Some(listed[0].clone());
    app.state
        .browser
        .selected_extra
        .extend([listed[2].clone(), listed[1].clone()]);

    let _ = app.update(Message::BrowserEntryReleased {
        source: listed[0].clone(),
        ctrl: true,
        shift: false,
    });

    assert_eq!(app.state.browser.selected_source, Some(listed[1].clone()));
    assert!(app.state.browser.waveform_loading);
    assert_eq!(app.state.browser.waveform_source, None);
}

#[test]
fn the_keyboard_finds_what_an_accented_search_lists() {
    let mut app = app(&["Éclat.wav"]);
    app.state.browser.search = "É".into();

    assert_eq!(app.visible_browser_results().len(), 1);
}

#[test]
fn only_a_local_file_shows_as_loading() {
    let mut app = app(&[]);
    let cloud = MediaSourceRef::DropboxFile {
        path_lower: "/x.wav".into(),
        display_path: "/x.wav".into(),
        rev: None,
    };

    let _ = app.update(Message::Browser(BrowserMsg::SelectSampleBrowserEntry(
        cloud,
    )));

    assert!(!app.state.browser.waveform_loading);
}

#[test]
fn a_tag_for_a_missing_folder_is_not_kept() {
    let mut app = app(&[]);
    let before = app.state.browser.tags.len();

    assert!(app.state.browser.make_tag_in(Some(999), "Lost", 0).is_err());
    assert_eq!(app.state.browser.tags.len(), before);
}

#[test]
fn a_tag_place_lists_its_files_by_name() {
    let mut app = app(&["b.wav", "C.wav", "a.wav"]);
    for source in sources(&app) {
        app.state.browser.toggle_item_tag(&source, 1);
    }

    let names: Vec<String> = app
        .state
        .browser
        .items_with_any_tags(&[1])
        .iter()
        .map(MediaSourceRef::display_name)
        .collect();

    assert_eq!(names, ["a.wav", "b.wav", "C.wav"]);
}
