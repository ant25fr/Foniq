//! Out-of-process plugin sandboxing.
//!
//! Each external plugin instance runs inside its own `foniq-plugin-bridge`
//! subprocess (see [`helper`]). The DAW controls it over framed stdin/stdout
//! (see [`protocol`]) through [`BridgeChild`], exchanges audio, notes and
//! parameter changes with it through shared memory (see `shm`), and
//! [`RemotePluginInstance`] adapts both to the in-process
//! [`crate::instance::PluginInstance`] trait, so the engine needs no changes.
//!
//! Nothing the audio thread calls locks, allocates or waits longer than the
//! block it plays. A plugin that segfaults, aborts or hangs only kills or
//! wedges its bridge process: its device is silenced and reported as a local
//! failure, and the DAW keeps running. Loading is sandboxed too — a crashing
//! plugin factory kills the bridge, not the app.
//!
//! If the helper binary is not next to the app executable, [`BridgeChild::spawn`]
//! returns [`BridgeError::HelperMissing`] and callers are expected to fall
//! back to in-process hosting (same policy as the sandboxed scanner).

pub mod child;
pub mod helper;
mod late_notes;
mod pipeline;
pub mod protocol;
pub mod remote_instance;
pub mod sandbox;
mod shm;
mod wait;
#[cfg(windows)]
mod wait_windows;
#[cfg(not(any(windows, target_os = "macos")))]
mod x_errors;

use std::sync::Arc;
use std::time::Duration;

pub use child::{BridgeChild, BridgeError};
pub use protocol::{BridgeRequest, BridgeResponse, ControlFrame, ParamDescriptorWire};
pub use remote_instance::{LoadedInfo, RemotePluginInstance};

use crate::format::PluginFormat;
use crate::info::PluginInfo;

/// Default block size handed to the bridge at load time; longer process calls
/// are cut to this size. The exchange adds no latency.
pub const BRIDGE_MAX_BUFFER: u32 = 4096;

const LOAD_TIMEOUT: Duration = Duration::from_secs(30);

/// How long an editor may take to open before its bridge is taken for hung.
/// A first opening builds caches and has taken over 20 s, and giving up ends
/// the bridge, hence the plugin's sound.
pub const GUI_OPEN_TIMEOUT: Duration = Duration::from_secs(60);

/// Spawn a bridge subprocess and load `info` into it.
///
/// Returns the ready-to-use remote instance plus the child handle (the UI
/// keeps the handle for GUI commands and state capture).
pub fn load_remote(
    info: &PluginInfo,
    is_instrument: bool,
    sample_rate: f64,
    saved_state: Option<Vec<u8>>,
) -> Result<(RemotePluginInstance, Arc<BridgeChild>), BridgeError> {
    load_remote_with_buffer(
        info,
        is_instrument,
        sample_rate,
        BRIDGE_MAX_BUFFER,
        saved_state,
    )
}

/// Same as [`load_remote`] with an explicit max buffer size.
pub fn load_remote_with_buffer(
    info: &PluginInfo,
    is_instrument: bool,
    sample_rate: f64,
    max_buffer_size: u32,
    saved_state: Option<Vec<u8>>,
) -> Result<(RemotePluginInstance, Arc<BridgeChild>), BridgeError> {
    let child = BridgeChild::spawn()?;
    log::info!(
        "loading {:?} plugin '{}' in sandbox bridge",
        info.format,
        info.name
    );
    let format = match info.format {
        PluginFormat::Clap => "clap",
        PluginFormat::Vst3 => "vst3",
    };
    let response = child.request(
        BridgeRequest::Load {
            format: format.to_string(),
            path: info.path.to_string_lossy().into_owned(),
            uid: info.id.uid.clone(),
            is_instrument_hint: is_instrument,
            sample_rate,
            max_buffer_size,
            state: saved_state,
        },
        LOAD_TIMEOUT,
    );
    match response {
        Ok(BridgeResponse::Loaded {
            name,
            is_instrument,
            has_gui,
            latency,
            descriptors,
            values,
            external_inputs,
        }) => {
            let loaded = LoadedInfo {
                name,
                is_instrument,
                has_gui,
                latency,
                descriptors,
                values,
                external_inputs,
                sample_rate,
                max_buffer_size,
            };
            let port = attach_audio(&child)?;
            Ok((
                RemotePluginInstance::new(Arc::clone(&child), port, &loaded),
                child,
            ))
        }
        Ok(_) => Err(BridgeError::Remote("unexpected load response".to_string())),
        Err(e) => Err(e),
    }
}

/// Creates the shared audio memory and has the bridge map it.
fn attach_audio(child: &BridgeChild) -> Result<shm::HostPort, BridgeError> {
    let port = shm::HostPort::create()
        .map_err(|error| BridgeError::Spawn(format!("shared audio memory: {error}")))?;
    child.request(
        BridgeRequest::AttachAudio {
            path: port.path().to_string_lossy().into_owned(),
        },
        LOAD_TIMEOUT,
    )?;
    // Both sides hold their mapping now; the name has served.
    port.unlink();
    Ok(port)
}
