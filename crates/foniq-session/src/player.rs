//! The player: a project rendered offline through the engine's own mixer and
//! instruments, with no audio device and no window.
//!
//! Warped, stretched or transposed clips are stretched as the project load
//! stretches them, and Sampler and Drum Rack samples are read, so the render
//! plays what the opened project plays. What it cannot render plays as
//! silence rather than wrong, and is named in `left_out`: third party plugins
//! (they would have to be loaded) and media that cannot be read.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::id::ClipId;
use foniq_core::track::{ClipInfo, MediaSourceRef};
use foniq_engine::render::{BounceMode, BounceRequest, OfflinePlugins};
use foniq_project::Project;

/// What a render gives: the audio, and what it had to leave out.
#[derive(Debug, Clone)]
pub struct Rendered {
    pub audio: Arc<DecodedAudio>,
    pub left_out: Vec<String>,
}

/// Where the Arrange's last clip ends, in samples at the project's rate.
pub fn arrange_end_samples(project: &Project) -> u64 {
    let rate = f64::from(project.sample_rate.max(1));
    let samples_per_beat = rate * 60.0 / project.bpm.max(1.0);
    let audio = project
        .arrange
        .clips
        .iter()
        .filter(|clip| clip.take_lane.is_none())
        .map(ClipInfo::end_position)
        .max()
        .unwrap_or(0);
    let notes = project
        .arrange
        .note_clips
        .iter()
        .map(|clip| {
            ((clip.position_beats + clip.duration_beats).max(0.0) * samples_per_beat) as u64
        })
        .max()
        .unwrap_or(0);
    audio.max(notes)
}

/// The audio `clip` plays from its media `raw`: warped, stretched or
/// transposed the way the project load makes it (`finish_loaded_clip`), so
/// the preview and the opened project sound the same.
pub fn as_loaded(clip: &ClipInfo, raw: &Arc<DecodedAudio>) -> Arc<DecodedAudio> {
    let transpose = clip.transpose.semitones();
    let stretch = clip.stretch;
    if clip.warped {
        if let (Some(clip_bpm), Some(warped_to_bpm)) = (clip.original_bpm, clip.warped_to_bpm) {
            if let Some(warped) =
                foniq_dsp::rewarp::rewarp_for_load(raw, clip_bpm, warped_to_bpm, transpose, stretch)
            {
                return warped;
            }
        }
    }
    if transpose != 0 || !stretch.is_neutral() {
        let (rendered, _) = foniq_dsp::stretch_modes::render_stretch(
            raw,
            stretch.frames(raw.num_frames()),
            f32::from(transpose),
            stretch.mode(),
        );
        return Arc::new(rendered);
    }
    Arc::clone(raw)
}

/// The Sampler and Drum Rack samples of `project`'s tracks, read and
/// converted to its rate; a sample that cannot be read is left out.
fn instrument_samples(
    project: &Project,
    read: &mut impl FnMut(&MediaSourceRef) -> Option<Arc<DecodedAudio>>,
) -> InstrumentAudio {
    use foniq_core::track::InstrumentStateInfo;
    let mut samplers = HashMap::new();
    let mut pads = HashMap::new();
    for track in &project.tracks {
        match &track.native_instrument {
            Some(InstrumentStateInfo::Sampler { source, zones, .. }) => {
                let main = source
                    .as_ref()
                    .and_then(|source| read(source).map(|audio| (audio, source.display_name())));
                let zones = zones
                    .iter()
                    .map(|zone| read(&zone.source).map(|audio| (audio, zone.source.display_name())))
                    .collect();
                samplers.insert(track.id, foniq_engine::render::SamplerMedia { main, zones });
            }
            Some(InstrumentStateInfo::HybridSynth {
                table: Some(source),
                ..
            }) => {
                let main = read(source).map(|audio| (audio, source.display_name()));
                let zones = Vec::new();
                samplers.insert(track.id, foniq_engine::render::SamplerMedia { main, zones });
            }
            Some(InstrumentStateInfo::DrumRack { pads: states }) => {
                for (index, pad) in states.iter().enumerate() {
                    let Some(source) = &pad.source else {
                        continue;
                    };
                    if let Some(audio) = read(source) {
                        let name = pad.name.clone().unwrap_or_else(|| source.display_name());
                        pads.insert((track.id, index), (audio, name));
                    }
                }
            }
            _ => {}
        }
    }
    (samplers, pads)
}

/// Decodes `bytes` of a file named like `name`.
fn decode_bytes(bytes: Vec<u8>, name: &Path) -> Option<DecodedAudio> {
    let extension = name
        .extension()
        .map(|extension| extension.to_string_lossy().into_owned());
    foniq_audio_io::file_io::decode_audio_cursor(std::io::Cursor::new(bytes), extension.as_deref())
        .ok()
}

/// The media of `source`, read from the project at `path` when it holds it.
pub fn read_media(source: &MediaSourceRef, path: Option<&Path>) -> Option<DecodedAudio> {
    match source {
        MediaSourceRef::LocalFile { path: file } => {
            foniq_audio_io::file_io::decode_audio_file(file)
                .ok()
                .or_else(|| {
                    // A DAWproject preview points its clips inside the archive.
                    let archive = path.filter(|path| foniq_dawproject::is_dawproject(path))?;
                    let bytes = foniq_dawproject::read_entry(archive, &file.to_string_lossy())?;
                    decode_bytes(bytes, file)
                })
        }
        MediaSourceRef::StagedProjectMedia { staging_path, .. }
        | MediaSourceRef::StagedRemoteProjectMedia { staging_path, .. } => {
            foniq_audio_io::file_io::decode_audio_file(staging_path).ok()
        }
        MediaSourceRef::ProjectMedia { id, file_name, .. } => {
            let container =
                foniq_project_file::project_format_v1::ProjectContainer::open(path?).ok()?;
            let bytes = container.read_media(id).ok()?;
            decode_bytes(bytes, Path::new(file_name))
        }
        MediaSourceRef::DropboxFile { .. } => None,
    }
}

/// The samples of the Samplers, by track, and of the Drum Rack pads, by
/// track and pad.
pub type InstrumentAudio = (
    HashMap<foniq_core::id::TrackId, foniq_engine::render::SamplerMedia>,
    HashMap<(foniq_core::id::TrackId, usize), (Arc<DecodedAudio>, String)>,
);

/// The request that renders `project`'s Arrange, or its first `limit_seconds`,
/// with its plugins left out; `None` when the Arrange is empty.
pub fn render_request(
    project: &Project,
    clip_audio: HashMap<ClipId, Arc<DecodedAudio>>,
    instrument_audio: InstrumentAudio,
    left_out: &mut Vec<String>,
    limit_seconds: Option<f64>,
) -> Option<BounceRequest> {
    build_request(
        project,
        clip_audio,
        instrument_audio,
        left_out,
        limit_seconds,
        false,
    )
}

/// Gives each channel the Arrange's automation of it: a project keeps the
/// lanes with its timeline, and the engine reads them from the channel.
fn attach_automation(
    project: &Project,
    tracks: &mut [foniq_core::track::TrackInfo],
    buses: &mut [foniq_core::track::TrackInfo],
    master: &mut Option<foniq_core::track::TrackInfo>,
) {
    for saved in &project.arrange.automation {
        if let Some(channel) = tracks
            .iter_mut()
            .chain(buses.iter_mut())
            .chain(master.iter_mut())
            .find(|channel| channel.id == saved.track_id)
        {
            channel.automation = saved.lanes.clone();
        }
    }
}

/// The request of a project with nothing in its Arrange: its channels, ready
/// to play what is added. `None` when the project has no sample rate.
pub fn empty_request(project: &Project) -> Option<(BounceRequest, Vec<String>)> {
    let mut left_out = Vec::new();
    build_request(
        project,
        HashMap::new(),
        Default::default(),
        &mut left_out,
        None,
        true,
    )
    .map(|request| (request, left_out))
}

fn build_request(
    project: &Project,
    clip_audio: HashMap<ClipId, Arc<DecodedAudio>>,
    instrument_audio: InstrumentAudio,
    left_out: &mut Vec<String>,
    limit_seconds: Option<f64>,
    allow_empty: bool,
) -> Option<BounceRequest> {
    let limit = limit_seconds.map_or(u64::MAX, |seconds| {
        (seconds.max(0.0) * f64::from(project.sample_rate)) as u64
    });
    let end = arrange_end_samples(project).min(limit);
    if (end == 0 && !allow_empty) || project.sample_rate == 0 {
        return None;
    }
    let mut plugins = 0usize;
    let mut strip = |channel: &mut foniq_core::track::TrackInfo| {
        if channel.plugin_instrument.take().is_some() {
            plugins += 1;
        }
        let before = channel.effects.len();
        channel.effects.retain(|effect| effect.plugin.is_none());
        plugins += before - channel.effects.len();
    };
    let mut tracks = project.tracks.clone();
    // As in playback and export: a Scale effect following the key takes it.
    for track in &mut tracks {
        track.midi_effects = track.midi_effects.in_key(project.key);
    }
    let mut buses = project.buses.clone();
    let mut master = project.master.clone();
    attach_automation(project, &mut tracks, &mut buses, &mut master);
    tracks
        .iter_mut()
        .chain(buses.iter_mut())
        .chain(master.iter_mut())
        .for_each(&mut strip);
    if plugins > 0 {
        left_out.push(format!(
            "{plugins} plugin{} silent",
            if plugins == 1 { "" } else { "s" }
        ));
    }
    let audio_clips: Vec<ClipInfo> = project
        .arrange
        .clips
        .iter()
        .filter(|clip| clip_audio.contains_key(&clip.id))
        .cloned()
        .collect();
    let silent = project
        .arrange
        .clips
        .iter()
        .filter(|clip| {
            clip.take_lane.is_none() && clip.position < end && !clip_audio.contains_key(&clip.id)
        })
        .count();
    if silent > 0 {
        left_out.push(format!(
            "{silent} audio clip{} silent",
            if silent == 1 { "" } else { "s" }
        ));
    }
    Some(BounceRequest {
        tracks,
        master,
        buses,
        audio_clips,
        note_clips: project.arrange.note_clips.clone(),
        clip_audio,
        sampler_audio: instrument_audio.0,
        drum_pad_audio: instrument_audio.1,
        mode: BounceMode::Master,
        range_samples: (0, end),
        bpm: project.bpm,
        sample_rate: project.sample_rate,
        swing: project.swing,
    })
}

/// Reads what `project` plays (clips, samples, Grid samples) and makes the
/// request that renders or plays its Arrange, or its first `limit_seconds`.
/// Reads media: call it off any interface thread.
pub fn prepare_request(
    project: &Project,
    path: Option<&Path>,
    limit_seconds: Option<f64>,
) -> Result<(BounceRequest, Vec<String>), String> {
    let mut clip_audio = HashMap::new();
    let mut cache: HashMap<MediaSourceRef, Option<Arc<DecodedAudio>>> = HashMap::new();
    let mut read = |source: &MediaSourceRef| {
        cache
            .entry(source.clone())
            .or_insert_with(|| {
                let audio = read_media(source, path)?;
                foniq_audio_io::file_io::into_sample_rate(audio, project.sample_rate)
                    .ok()
                    .map(Arc::new)
            })
            .clone()
    };
    // Clips past what the preview plays are neither read nor stretched.
    let heard = limit_seconds.map_or(u64::MAX, |seconds| {
        (seconds.max(0.0) * f64::from(project.sample_rate)) as u64
    });
    for clip in &project.arrange.clips {
        if clip.take_lane.is_some() || clip.position >= heard {
            continue;
        }
        let Some(source) = clip.source.clone().or_else(|| {
            clip.file_path
                .clone()
                .map(|path| MediaSourceRef::LocalFile { path })
        }) else {
            continue;
        };
        if let Some(raw) = read(&source) {
            clip_audio.insert(clip.id, as_loaded(clip, &raw));
        }
    }
    let instrument_audio = instrument_samples(project, &mut read);
    let mut left_out = Vec::new();
    let mut request = render_request(
        project,
        clip_audio,
        instrument_audio,
        &mut left_out,
        limit_seconds,
    )
    .ok_or_else(|| "Nothing in Arrange to play".to_string())?;
    let channels = request
        .tracks
        .iter_mut()
        .chain(request.buses.iter_mut())
        .chain(request.master.iter_mut());
    for sample in channels.flat_map(|channel| channel.grid_samples_mut()) {
        sample.audio = read(&sample.source).map(foniq_core::grid::SampleAudio::new);
    }
    Ok((request, left_out))
}

/// Renders `project`, read from `path` when it is a file, to the end of its
/// Arrange or the first `limit_seconds`. Reads media and renders: call it off
/// any interface thread.
pub fn render_project(
    project: &Project,
    path: Option<&Path>,
    limit_seconds: Option<f64>,
) -> Result<Rendered, String> {
    let (request, left_out) = prepare_request(project, path, limit_seconds)?;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        foniq_engine::render::render_offline_with_plugins(
            &request,
            &mut OfflinePlugins::default(),
            |_| {},
        )
    }))
    .map_err(|_| "The preview could not be rendered".to_string())??;
    if result
        .audio
        .channels
        .iter()
        .all(|channel| channel.iter().all(|s| *s == 0.0))
    {
        return Err(match limit_seconds {
            Some(_) => "The start of the Arrange is silent",
            None => "The Arrange is silent: there is nothing to write",
        }
        .into());
    }
    Ok(Rendered {
        audio: Arc::new(result.audio),
        left_out,
    })
}
