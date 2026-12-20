#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
//! A VST3 installed as one library file, as many Windows plugins are: it is
//! found in an added folder and loads.
#![cfg(windows)]

mod support;

use foniq_plugin_host::vst3_host::instance::Vst3PluginInstance;
use foniq_plugin_host::{scan_plugins, PluginFormat, PluginSettings};

#[test]
fn a_single_file_vst3_is_scanned_and_loaded() {
    let fixture = support::Fixture::new();
    let folder = fixture.root.join("Added folder");
    std::fs::create_dir_all(&folder).unwrap();
    let single = folder.join("Single.vst3");
    std::fs::copy(&fixture.module, &single).unwrap();

    let found = scan_plugins(&PluginSettings {
        extra_scan_paths: vec![folder],
        scan_default_paths: false,
        ..Default::default()
    });

    let plugin = found.first().expect("the single file is scanned");
    assert!(found.iter().all(|info| info.format == PluginFormat::Vst3));
    assert!(found.iter().all(|info| info.path == single));
    Vst3PluginInstance::load(&single, &plugin.id.uid, false, 48_000.0, 64)
        .expect("the single file loads");
}
