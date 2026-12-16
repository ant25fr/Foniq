//! Browser-domain update tests. Split from domains/browser.rs.

use std::sync::Arc;

use super::*;

fn analysed(
    audio: Arc<foniq_core::audio_buffer::DecodedAudio>,
    loop_fit: Option<crate::warp::LoopGridFit>,
) -> crate::message::AnalysedBrowserAudio {
    crate::message::AnalysedBrowserAudio { audio, loop_fit }
}

fn dragging() -> BrowserState {
    BrowserState {
        drag_source: Some(MediaSourceRef::LocalFile {
            path: PathBuf::from("/tmp/kick.wav"),
        }),
        ..BrowserState::default()
    }
}

#[path = "browser_tests_layout_and_audition.rs"]
mod layout_and_audition;

#[path = "browser_tests_catalog_and_drops.rs"]
mod catalog_and_drops;
