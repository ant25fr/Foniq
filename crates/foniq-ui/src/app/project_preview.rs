//! Hearing a template or a project before opening it: the first seconds of
//! its Arrange, rendered offline in the background and played on the
//! Browser's audition bus, as Live's Browser previews a Set. The render is
//! `foniq_session::player`; this file says how much of it to play.

use std::path::Path;

#[cfg(test)]
use foniq_core::{audio_buffer::DecodedAudio, id::ClipId};
#[cfg(test)]
use foniq_engine::render::BounceRequest;
use foniq_project::Project;
#[cfg(test)]
use std::{collections::HashMap, sync::Arc};

#[cfg(test)]
use foniq_session::player::InstrumentAudio;
pub use foniq_session::player::Rendered as PreviewAudio;
#[cfg(test)]
use foniq_session::player::{as_loaded, read_media};

/// How much of the Arrange the preview plays.
pub(crate) const PREVIEW_SECONDS: f64 = 20.0;

#[cfg(test)]
/// The request that renders the first [`PREVIEW_SECONDS`] of `project`'s
/// Arrange, with its plugins left out; `None` when the Arrange is empty.
pub(crate) fn preview_request(
    project: &Project,
    clip_audio: HashMap<ClipId, Arc<DecodedAudio>>,
    instrument_audio: InstrumentAudio,
    left_out: &mut Vec<String>,
) -> Option<BounceRequest> {
    foniq_session::player::render_request(
        project,
        clip_audio,
        instrument_audio,
        left_out,
        Some(PREVIEW_SECONDS),
    )
}

/// Renders the preview of `project`, read from `path` when it is a file.
/// Runs off the interface thread: it reads media and renders.
pub(crate) fn render_preview(
    project: &Project,
    path: Option<&Path>,
) -> Result<PreviewAudio, String> {
    foniq_session::player::render_project(project, path, Some(PREVIEW_SECONDS))
}

#[cfg(test)]
#[path = "project_preview_tests.rs"]
mod tests;
