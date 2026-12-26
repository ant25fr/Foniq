//! A project made into an engine to play live, from the same preparation the
//! offline render uses: what is heard playing is what is bounced.

use super::*;
use crate::engine::{AudioEngine, OfflineRoutingSetup};

/// The engine of a project and the rings that drive it.
pub struct LiveProject {
    pub engine: AudioEngine,
    pub commands: rtrb::Producer<crate::commands::EngineCommand>,
    pub events: rtrb::Consumer<crate::events::EngineEvent>,
    /// What the preparation left out (a plugin that was not loaded, a device
    /// that could not be built).
    pub warnings: Vec<String>,
}

/// Prepares every channel of `req` (its `mode` should be
/// [`BounceMode::Master`]) and returns the engine that plays them. Third party
/// plugins are not loaded: their channels play without them.
pub fn live_project(req: &BounceRequest) -> Result<LiveProject, String> {
    if req.sample_rate == 0 || !req.bpm.is_finite() || req.bpm <= 0.0 {
        return Err("Invalid sample rate or tempo".into());
    }
    let (dependencies, routing) = execute::prepare_routing(req, None)?;
    let (tracks, buses, master, warnings) = execute::prepare_channels(req, &dependencies, None);
    let (engine, commands, events) = AudioEngine::for_live_routing(OfflineRoutingSetup {
        sample_rate: req.sample_rate,
        bpm: req.bpm,
        swing: req.swing,
        tracks,
        buses,
        master,
        routing,
    });
    Ok(LiveProject {
        engine,
        commands,
        events,
        warnings,
    })
}
