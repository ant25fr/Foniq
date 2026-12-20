#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
//! End-to-end test of a REAL CLAP plugin inside the sandbox bridge:
//! load (Odin2), activate, note + audio processing, params, state save, quit.
//!
//! Skipped unless a CLAP bundle is available: set `FONIQ_TEST_CLAP` to a
//! `.clap` path, or have Odin2 installed in the standard CLAP folder.

#[path = "support/helper.rs"]
mod helper;

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use foniq_plugin_host::bridge::{load_remote_with_buffer, BridgeRequest};
use foniq_plugin_host::instance::PluginInstance;
use foniq_plugin_host::{PluginCategory, PluginFormat, PluginId, PluginInfo};

fn clap_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("FONIQ_TEST_CLAP") {
        let p = PathBuf::from(p);
        return p.is_file().then_some(p);
    }
    let candidates = [
        "/c/Program Files/Common Files/CLAP/Odin2.clap",
        "/usr/lib/clap/Odin2.clap",
        "/usr/local/lib/clap/Odin2.clap",
        "/Library/Audio/Plug-Ins/CLAP/Odin2.clap",
        "$HOME/.clap/Odin2.clap",
    ];
    for c in candidates {
        let p = PathBuf::from(c.replace("$HOME", &home()));
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn home() -> String {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default()
}

/// Ask the sandboxed scanner for the plugin id of `path`.
fn scan_uid(path: &std::path::Path) -> Option<String> {
    let out = Command::new(env!("CARGO_BIN_EXE_foniq-host-scan"))
        .arg("clap")
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let infos: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).ok()?;
    infos
        .first()?
        .get("id")?
        .get("uid")?
        .as_str()
        .map(|s| s.to_string())
}

#[test]
fn clap_plugin_loads_and_processes_inside_the_bridge() {
    let Some(path) = clap_path() else {
        eprintln!("no CLAP plugin available; skipping");
        return;
    };
    let Some(uid) = scan_uid(&path) else {
        eprintln!("scan helper did not report a uid for {}", path.display());
        return;
    };

    // The same path as the application: load, map the shared memory.
    helper::install();
    let info = PluginInfo {
        id: PluginId {
            format: PluginFormat::Clap,
            uid,
        },
        name: "Odin2".to_string(),
        vendor: String::new(),
        category: PluginCategory::Instrument,
        format: PluginFormat::Clap,
        path,
    };
    let (mut plugin, child) =
        load_remote_with_buffer(&info, true, 44_100.0, 512, None).expect("CLAP plugin loads");
    assert!(plugin.is_instrument(), "Odin2 is an instrument");
    assert!(plugin.param_count() > 0, "Odin2 exposes parameters");
    assert!(plugin.activate());
    // A render waits for the plugin, however slow the machine.
    child.set_offline(true);

    plugin.note_on(60, 100);
    let mut audio = vec![0.0; 1_024];
    plugin.process_audio(&mut audio, 2);
    assert_eq!(plugin.take_processing_error(), None);

    assert!(plugin.set_param(0, 0.5));
    assert_eq!(plugin.get_param(0), 0.5);

    let state = plugin.save_state().expect("a state blob");
    assert!(!state.is_empty());
    drop(plugin);
    let quit = child.request(BridgeRequest::Quit, Duration::from_secs(10));
    assert!(quit.is_ok());
}
