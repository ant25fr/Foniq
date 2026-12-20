#![allow(clippy::unwrap_used)]
//! A sandboxed plugin that hangs never freezes the interface: its state is
//! read from what was last fetched, and fetching happens off the thread.

use std::path::Path;
use std::time::{Duration, Instant};

use foniq_plugin_host::bridge::BridgeChild;
use foniq_plugin_host::PluginGuiKey;

use crate::message::AfterRemoteStates;

/// A bridge stand-in that never answers (cmd waiting on ping).
fn hung_bridge() -> std::sync::Arc<BridgeChild> {
    BridgeChild::spawn_command(Path::new("cmd"), &["/c", "ping -n 30 127.0.0.1 >nul"]).unwrap()
}

#[test]
fn capturing_a_device_state_never_asks_a_hung_bridge() {
    let mut app = super::test_support::app();
    let key = PluginGuiKey::Instrument {
        track_id: foniq_core::id::TrackId::new(),
    };
    app.plugin_remote_handles.insert(key, hung_bridge());
    let started = Instant::now();
    assert_eq!(app.capture_device_state(key), None);
    app.remote_plugin_states.insert(key, "c3RhdGU=".into());
    assert_eq!(app.capture_device_state(key).as_deref(), Some("c3RhdGU="));
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "the interface thread waited on the bridge"
    );
}

#[test]
fn a_save_reads_the_states_first_and_only_once_while_it_waits() {
    let mut app = super::test_support::app();
    let key = PluginGuiKey::Instrument {
        track_id: foniq_core::id::TrackId::new(),
    };
    // Without a sandboxed plugin a save goes straight on.
    assert!(app
        .refresh_remote_states_first(AfterRemoteStates::Save)
        .is_none());
    app.plugin_remote_handles.insert(key, hung_bridge());
    let started = Instant::now();
    assert!(app
        .refresh_remote_states_first(AfterRemoteStates::Save)
        .is_some());
    assert!(app.remote_states_pending);
    // The tick asking again does not start another read.
    assert!(app
        .refresh_remote_states_first(AfterRemoteStates::AutoSave)
        .is_some());
    // Resuming a save lets it through once, and the flags come back down.
    let _ = app.route_remote_states_captured(crate::message::RemoteStatesCaptured {
        states: vec![(key, Some("c3RhdGU=".into()))],
        then: AfterRemoteStates::SaveTo(None),
    });
    assert!(!app.remote_states_pending && !app.remote_states_ready);
    assert_eq!(app.capture_device_state(key).as_deref(), Some("c3RhdGU="));
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn the_states_are_refreshed_in_the_background_now_and_then_without_blocking_a_save() {
    let mut app = super::test_support::app();
    let key = PluginGuiKey::Instrument {
        track_id: foniq_core::id::TrackId::new(),
    };
    let start = Instant::now();
    // Nothing sandboxed: nothing to read.
    let _ = app.refresh_remote_states_in_background(start);
    assert!(!app.remote_states_refreshing);
    app.plugin_remote_handles.insert(key, hung_bridge());
    let _ = app.refresh_remote_states_in_background(start);
    assert!(app.remote_states_refreshing);
    // A read already out, or one too recent, starts no other.
    app.remote_states_refreshing = false;
    let _ = app.refresh_remote_states_in_background(start + Duration::from_secs(5));
    assert!(!app.remote_states_refreshing);
    let _ = app.refresh_remote_states_in_background(start + Duration::from_secs(16));
    assert!(app.remote_states_refreshing);
    // A save still goes through its own read meanwhile.
    assert!(app
        .refresh_remote_states_first(AfterRemoteStates::Save)
        .is_some());
    assert!(app.remote_states_pending);
    // The result lands in the cache, and ends the read; a removed device is not brought back.
    let gone = PluginGuiKey::Instrument {
        track_id: foniq_core::id::TrackId::new(),
    };
    let _ = app.route_remote_states_captured(crate::message::RemoteStatesCaptured {
        states: vec![(key, Some("bmV3".into())), (gone, Some("eA==".into()))],
        then: AfterRemoteStates::Nothing,
    });
    assert!(!app.remote_states_refreshing);
    assert!(
        app.remote_states_pending,
        "a save's read is not ended by the periodic one"
    );
    assert_eq!(app.capture_device_state(key).as_deref(), Some("bmV3"));
    assert_eq!(app.capture_device_state(gone), None);
}
