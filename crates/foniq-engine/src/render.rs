//! Offline rendering (bounce / resample).
//!
//! Builds a fresh set of [`EngineTrack`]s from a project snapshot, drives them
//! block-by-block without an audio I/O stream, and returns a
//! [`DecodedAudio`] buffer. The same mixer and instrument paths that run on
//! the audio thread are used, so what you bounce matches what you hear.
//!
//! Third-party plugin instances are prepared by the UI (their main-thread
//! initialization cannot happen in this crate) and supplied to
//! [`render_offline_with_plugins`]. A declared plugin is never silently
//! substituted or skipped by that strict export path.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::id::{ClipId, EffectId, TrackId};
use foniq_core::midi::NoteClipInfo;
use foniq_core::track::{ClipInfo, InstrumentStateInfo, TrackInfo};

use crate::mixer::{EffectSlot, EngineTrack};

/// What to render offline.
#[derive(Debug, Clone, Copy)]
pub enum BounceMode {
    /// Sum of all non-muted / soloed tracks. Mute and solo rules mirror live
    /// playback.
    Master,
    /// Render one track post-effects with its gain/pan. Mute/solo on the
    /// target are ignored so you always hear the thing you asked for.
    Track(TrackId),
    /// Render a single clip on one track. Other clips on the same track and
    /// all other tracks are excluded.
    Clip {
        track_id: TrackId,
        clip_id: ClipId,
        is_note_clip: bool,
    },
}

/// The samples of a Sampler in a render: the main one and, aligned with the
/// zones of its saved state, those of a multisample (`None` for a zone whose
/// file could not be read).
#[derive(Clone, Default)]
pub struct SamplerMedia {
    pub main: Option<(Arc<DecodedAudio>, String)>,
    pub zones: Vec<Option<(Arc<DecodedAudio>, String)>>,
}

impl SamplerMedia {
    pub fn of_main(audio: Arc<DecodedAudio>, name: String) -> Self {
        Self {
            main: Some((audio, name)),
            zones: Vec::new(),
        }
    }
}

/// Snapshot of the parts of a project needed to render offline, plus the
/// decoded audio for every asset referenced by the snapshot. The live Audition
/// Bus is intentionally absent, so exports, stems, and resampling cannot capture
/// Browser playback.
pub struct BounceRequest {
    pub tracks: Vec<TrackInfo>,
    /// Master bus (gain + effect chain), applied to the summed mix
    /// in [`BounceMode::Master`] renders.
    pub master: Option<TrackInfo>,
    /// Return buses; fed by track sends in [`BounceMode::Master`].
    pub buses: Vec<TrackInfo>,
    pub audio_clips: Vec<ClipInfo>,
    pub note_clips: Vec<NoteClipInfo>,
    pub clip_audio: HashMap<ClipId, Arc<DecodedAudio>>,
    pub sampler_audio: HashMap<TrackId, SamplerMedia>,
    pub drum_pad_audio: HashMap<(TrackId, usize), (Arc<DecodedAudio>, String)>,
    pub mode: BounceMode,
    /// Render window in absolute samples: `[start, end)` at `sample_rate`.
    pub range_samples: (u64, u64),
    pub bpm: f64,
    pub sample_rate: u32,
    pub swing: foniq_core::perform::SwingAmount,
}

pub struct BounceResult {
    pub audio: DecodedAudio,
    pub warnings: Vec<String>,
}

/// Isolated third-party devices prepared for one offline render.
///
/// Keys are project identities; only devices required by the selected output
/// and its active dependencies enter processing.
#[derive(Default)]
pub struct OfflinePlugins {
    pub instruments: HashMap<TrackId, Box<dyn foniq_instruments::Instrument>>,
    pub effects: HashMap<EffectId, Box<dyn foniq_dsp::effect::AudioEffect>>,
    pub failures: HashMap<EffectId, String>,
    pub instrument_failures: HashMap<TrackId, String>,
}

const BLOCK_FRAMES: usize = 512;
const CHANNELS: usize = 2;

/// Render the request and return interleaved stereo [`DecodedAudio`] at the
/// project's sample rate.
pub fn render_offline(req: &BounceRequest) -> BounceResult {
    render_offline_inner(req, None, |_| {}).unwrap_or_else(|error| BounceResult {
        // An invalid graph or render range renders silence and says why.
        audio: DecodedAudio {
            channels: vec![Vec::new(); CHANNELS],
            sample_rate: req.sample_rate,
        },
        warnings: vec![error],
    })
}

/// Strict production renderer used by project export.
///
/// Every required plugin must have a matching isolated instance in `plugins`. `progress` receives monotonic percentages from
/// 0 through 100.
pub fn render_offline_with_plugins(
    req: &BounceRequest,
    plugins: &mut OfflinePlugins,
    progress: impl FnMut(u8),
) -> Result<BounceResult, String> {
    render_offline_inner(req, Some(plugins), progress)
}

/// Each stem's channel and audio.
pub type Stems = Vec<(TrackId, DecodedAudio)>;

/// Stems: the post-fader signal of each channel of `stems`, rendered
/// together in one pass of the whole mix, each aligned to the timeline.
/// `req` should be a [`BounceMode::Master`] request.
pub fn render_stems_with_plugins(
    req: &BounceRequest,
    plugins: &mut OfflinePlugins,
    stems: &[TrackId],
    progress: impl FnMut(u8),
) -> Result<(Stems, Vec<String>), String> {
    execute::render_with_stems(req, Some(plugins), stems, progress, None)
        .map(|(mix, stems)| (stems, mix.warnings))
}

/// What one render costs while playing and once stopped: a probe for the
/// load of a stopped project (`docs/BUGS.md`), not used by the application.
#[doc(hidden)]
#[derive(Debug, Default, Clone, Copy)]
pub struct StopLoad {
    /// Time spent rendering the request's range, played.
    pub playing: std::time::Duration,
    pub played_frames: u64,
    /// Time spent rendering `stopped_frames` once stopped, in blocks of
    /// [`BLOCK_FRAMES`] (the blocks themselves, without the stop).
    pub stopped: std::time::Duration,
    pub stopped_frames: u64,
    /// The part of `stopped` spent on the last quarter of `stopped_frames`,
    /// once the tails have died out.
    pub stopped_last_quarter: std::time::Duration,
    /// Time spent rendering a quarter of `stopped_frames` stopped before
    /// playing.
    pub before: std::time::Duration,
    /// The same with the stop and the note releases.
    pub stopped_wall: std::time::Duration,
}

/// Renders `req` played, then `stopped_frames` with the transport stopped,
/// and times both.
#[doc(hidden)]
pub fn measure_stop_load(req: &BounceRequest, stopped_frames: u64) -> Result<StopLoad, String> {
    let mut load = StopLoad {
        stopped_frames,
        ..StopLoad::default()
    };
    execute::render_with_stems(req, None, &[], |_| {}, Some(&mut load))?;
    Ok(load)
}

#[path = "render_dependencies.rs"]
mod dependencies;
#[path = "render_prepare.rs"]
mod prepare;
pub use dependencies::potential_dependency_ids;
#[path = "render_execute.rs"]
mod execute;
#[path = "render_live.rs"]
mod live;
use execute::render_offline_inner;
pub use live::{live_project, LiveProject};
#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;
