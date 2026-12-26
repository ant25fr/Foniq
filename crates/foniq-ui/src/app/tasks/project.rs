//! Project save, load, source hydration, and load-error classification tasks.

use crate::message::{
    LoadedClipData, LoadedDrumRackPadData, LoadedSamplerData, ProjectLoadResult, ProjectSaveResult,
};
use foniq_audio_io::file_io;
use foniq_core::track::{ClipInfo, InstrumentStateInfo, MediaSourceRef};
use foniq_project::Project;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(in crate::app) async fn save_project_async(
    path: PathBuf,
    source_path: Option<PathBuf>,
    project: Project,
) -> Result<ProjectSaveResult, String> {
    tokio::task::spawn_blocking(move || {
        let is_v1_destination = foniq_project_file::is_container_path(&path);
        if is_v1_destination {
            let v1_source = source_path.as_deref().filter(|source| {
                foniq_project_file::project_format_v1::detect_project_format(source).is_ok_and(
                    |format| format == foniq_project_file::project_format_v1::ProjectFileFormat::V1,
                )
            });
            let saved =
                foniq_project_file::project_format_v1::save_project_v1(&path, v1_source, project)
                    .map_err(|error| error.to_string())?;
            Ok(ProjectSaveResult {
                path,
                project: saved.project,
                observation: Some(saved.observation),
            })
        } else {
            // Legacy JSON has no Project Media table; transient staging
            // references must resolve back to durable Source Storage
            // identity or they dangle once the staging cache is swept.
            project
                .validate_legacy_save()
                .map_err(|error| error.to_string())?;
            let mut project = project;
            foniq_project_file::project_format_v1::preserve_generated_media_for_legacy(
                &path,
                &mut project,
            )
            .map_err(|error| error.to_string())?;
            foniq_project_file::project_format_v1::strip_staged_sources(&mut project);
            project
                .save_to_file(&path)
                .map_err(|error| error.to_string())?;
            Ok(ProjectSaveResult {
                path,
                project,
                observation: None,
            })
        }
    })
    .await
    .map_err(|err| format!("save task failed: {err}"))?
}

/// Finish a decoded clip for project load. The project file stores
/// the raw source reference, but a warped clip's geometry (duration /
/// offsets / loop bounds) is saved in warped-sample units, so the
/// deterministic stretch is re-applied here; otherwise every warped
/// clip reloads at its raw tempo and the whole project plays out of
/// sync. The stretch runs on a blocking thread (WSOLA over a whole
/// clip is CPU-heavy).
pub(in crate::app) async fn finish_loaded_clip(
    info: ClipInfo,
    source: MediaSourceRef,
    raw: Arc<foniq_core::audio_buffer::DecodedAudio>,
) -> LoadedClipData {
    let transpose = info.transpose.semitones();
    let stretch = info.stretch;
    if info.warped {
        if let (Some(clip_bpm), Some(warped_to_bpm)) = (info.original_bpm, info.warped_to_bpm) {
            let stretch_src = Arc::clone(&raw);
            let warped = tokio::task::spawn_blocking(move || {
                crate::warp::rewarp_for_load(
                    &stretch_src,
                    clip_bpm,
                    warped_to_bpm,
                    transpose,
                    stretch,
                )
            })
            .await
            .unwrap_or(None);
            if let Some(warped) = warped {
                return LoadedClipData {
                    info,
                    source,
                    audio: warped,
                    original_audio: Some(raw),
                };
            }
        }
    }
    if transpose != 0 || !stretch.is_neutral() {
        let unpitched = Arc::clone(&raw);
        let rendered = tokio::task::spawn_blocking(move || {
            let (rendered, _) = foniq_dsp::stretch_modes::render_stretch(
                &unpitched,
                stretch.frames(unpitched.num_frames()),
                f32::from(transpose),
                stretch.mode(),
            );
            Arc::new(rendered)
        })
        .await
        .unwrap_or_else(|_| Arc::clone(&raw));
        return LoadedClipData {
            info,
            source,
            audio: rendered,
            original_audio: Some(raw),
        };
    }
    LoadedClipData {
        info,
        source,
        audio: raw,
        original_audio: None,
    }
}

/// Run CPU-bound work on the tokio blocking pool, labelling join failures.
/// Every off-UI-thread hop in the app routes through here so the idiom (and
/// its error shape) exists exactly once.
/// One rule for what counts as a missing project: only a confirmed
/// `NotFound` io error prunes a Recent Projects entry; everything else is
/// treated as transient.
fn classify_load_error(
    io_error: Option<&std::io::Error>,
    message: String,
) -> crate::message::ProjectLoadError {
    if io_error.is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) {
        crate::message::ProjectLoadError::missing_project(message)
    } else {
        crate::message::ProjectLoadError::other(message)
    }
}

pub(in crate::app) async fn load_project_async(
    path: PathBuf,
    sample_rate: u32,
) -> Result<ProjectLoadResult, crate::message::ProjectLoadError> {
    let (project, container_path, notes) =
        read_project_with_notes_async(path.clone(), sample_rate).await?;
    let mut loaded = hydrate_project_async(path, project, container_path, sample_rate).await;
    loaded.warnings.extend(notes);
    Ok(loaded)
}

/// The project written in `path`, with the container holding its media, before
/// any audio is decoded.
pub(in crate::app) async fn read_project_async(
    path: PathBuf,
    sample_rate: u32,
) -> Result<(Project, Option<PathBuf>), crate::message::ProjectLoadError> {
    let (project, container, _) = read_project_with_notes_async(path, sample_rate).await?;
    Ok((project, container))
}

/// [`read_project_async`], with what the file held that did not come across
/// (an Ableton Live Set's audio Clips, for one).
pub(in crate::app) async fn read_project_with_notes_async(
    path: PathBuf,
    sample_rate: u32,
) -> Result<(Project, Option<PathBuf>, Vec<String>), crate::message::ProjectLoadError> {
    let load_path = path;
    let read = tokio::task::spawn_blocking(move || {
        let opened = foniq_session::open_project(&load_path, sample_rate).map_err(|error| {
            let io_error = match &error {
                foniq_session::OpenError::Io(io_error) => Some(io_error),
                foniq_session::OpenError::Invalid(_) => None,
            };
            classify_load_error(io_error, error.to_string())
        })?;
        Ok::<_, crate::message::ProjectLoadError>((opened.project, opened.container, opened.notes))
    })
    .await
    .map_err(|err| crate::message::ProjectLoadError::other(format!("load task failed: {err}")))??;
    Ok(read)
}

/// Converts `project` to `sample_rate` and decodes every clip and device
/// sample it names, from `container_path` when it has Project Media.
pub(in crate::app) async fn hydrate_project_async(
    path: PathBuf,
    mut project: Project,
    container_path: Option<PathBuf>,
    sample_rate: u32,
) -> ProjectLoadResult {
    project.convert_sample_rate(sample_rate);

    let mut clips = Vec::new();
    let mut unresolved_clips = Vec::new();
    let mut sampler_samples = Vec::new();
    let mut sampler_zones = Vec::new();
    let mut drum_rack_pad_samples = Vec::new();
    let mut warnings = Vec::new();

    for (location, timeline) in project.timelines() {
        for clip in &timeline.clips {
            match clip.resolved_source().cloned() {
                Some(source) => match hydrate_saved_source(
                    container_path.as_ref(),
                    &source,
                    &clip.name,
                    sample_rate,
                )
                .await
                {
                    Ok(audio) => clips.push(crate::message::LoadedTimelineClip {
                        location,
                        clip: finish_loaded_clip(clip.clone(), source, Arc::new(audio)).await,
                    }),
                    Err(err) => {
                        warnings.push(format!(
                            "Clip '{}' unavailable, kept for relink ({})",
                            clip.name, err
                        ));
                        unresolved_clips.push(crate::message::UnresolvedTimelineClip {
                            location,
                            info: clip.clone(),
                        });
                    }
                },
                None => {
                    warnings.push(format!(
                        "Clip '{}' has no saved audio; kept so saving does not remove it",
                        clip.name
                    ));
                    unresolved_clips.push(crate::message::UnresolvedTimelineClip {
                        location,
                        info: clip.clone(),
                    });
                }
            }
        }
    }

    for track in &project.tracks {
        if let Some(native) = &track.native_instrument {
            match native {
                InstrumentStateInfo::HybridSynth {
                    table: Some(source),
                    ..
                } => {
                    // A wavetable is read by cycles of samples, not by time:
                    // converting its rate would cut the cycles elsewhere.
                    match decode_saved_source(container_path.as_ref(), source, &track.name)
                        .await
                        .and_then(|audio| {
                            foniq_instruments::hybrid::table_audio(&audio)
                                .ok_or_else(|| "it holds no wavetable".into())
                        }) {
                        Ok(audio) => sampler_samples.push(LoadedSamplerData {
                            track_id: track.id,
                            source: source.clone(),
                            audio: Arc::new(audio),
                            name: source.display_name(),
                        }),
                        Err(err) => warnings
                            .push(format!("Skipped wavetable on '{}' ({})", track.name, err)),
                    }
                }
                InstrumentStateInfo::Sampler { source, zones, .. } => {
                    if let Some(source) = source {
                        match hydrate_saved_source(
                            container_path.as_ref(),
                            source,
                            &track.name,
                            sample_rate,
                        )
                        .await
                        {
                            Ok(audio) => sampler_samples.push(LoadedSamplerData {
                                track_id: track.id,
                                source: source.clone(),
                                audio: Arc::new(audio),
                                name: source.display_name(),
                            }),
                            Err(err) => warnings.push(format!(
                                "Skipped sampler source on '{}' ({})",
                                track.name, err
                            )),
                        }
                    }
                    for zone in zones {
                        match hydrate_saved_source(
                            container_path.as_ref(),
                            &zone.source,
                            &track.name,
                            sample_rate,
                        )
                        .await
                        {
                            Ok(audio) => sampler_zones.push(crate::message::LoadedSamplerZone {
                                track_id: track.id,
                                source: zone.source.clone(),
                                audio: Arc::new(audio),
                                name: zone.source.display_name(),
                                spec: crate::state::UiSampleZone::spec_of(zone),
                            }),
                            Err(err) => warnings.push(format!(
                                "Skipped multisample zone {} on '{}' ({})",
                                zone.source.display_name(),
                                track.name,
                                err
                            )),
                        }
                    }
                }
                InstrumentStateInfo::DrumRack { pads } => {
                    for (pad_index, pad) in pads.iter().enumerate() {
                        let Some(source) = &pad.source else {
                            continue;
                        };
                        let label = format!("drum pad {} on '{}'", pad_index + 1, track.name);
                        match hydrate_saved_source(
                            container_path.as_ref(),
                            source,
                            &label,
                            sample_rate,
                        )
                        .await
                        {
                            Ok(audio) => drum_rack_pad_samples.push(LoadedDrumRackPadData {
                                track_id: track.id,
                                pad_index,
                                source: source.clone(),
                                audio: Arc::new(audio),
                                name: pad.name.clone().unwrap_or_else(|| source.display_name()),
                                state: pad.clone(),
                            }),
                            Err(err) => warnings.push(format!("Skipped {label} ({err})")),
                        }
                    }
                }
                _ => {}
            }
        }
    }

    // A Grid Sampler's sound goes back into its patch.
    let channels = project
        .tracks
        .iter_mut()
        .chain(project.buses.iter_mut())
        .chain(project.master.iter_mut());
    for track in channels {
        let name = track.name.clone();
        for sample in track.grid_samples_mut() {
            match hydrate_saved_source(container_path.as_ref(), &sample.source, &name, sample_rate)
                .await
            {
                Ok(audio) => {
                    sample.audio = Some(foniq_core::grid::SampleAudio::new(Arc::new(audio)));
                }
                Err(err) => warnings.push(format!("Skipped Grid sample on '{name}' ({err})")),
            }
        }
    }

    ProjectLoadResult {
        path,
        project,
        clips,
        unresolved_clips,
        sampler_samples,
        sampler_zones,
        drum_rack_pad_samples,
        warnings,
    }
}

pub(in crate::app) async fn hydrate_saved_source(
    container_path: Option<&PathBuf>,
    source: &MediaSourceRef,
    label: &str,
    sample_rate: u32,
) -> Result<foniq_core::audio_buffer::DecodedAudio, String> {
    let audio = decode_saved_source(container_path, source, label).await?;
    super::at_engine_rate(audio, sample_rate).await
}

/// The saved media at its file's own rate.
async fn decode_saved_source(
    container_path: Option<&PathBuf>,
    source: &MediaSourceRef,
    label: &str,
) -> Result<foniq_core::audio_buffer::DecodedAudio, String> {
    match source {
        MediaSourceRef::LocalFile { path }
        | MediaSourceRef::StagedProjectMedia {
            staging_path: path, ..
        }
        | MediaSourceRef::StagedRemoteProjectMedia {
            staging_path: path, ..
        } => decode_blocking(path.clone()).await,
        MediaSourceRef::ProjectMedia { id, file_name, .. } => {
            let container_path = container_path
                .cloned()
                .ok_or_else(|| format!("{label} has Project Media without a V1 container"))?;
            let id = id.clone();
            let extension = Path::new(file_name)
                .extension()
                .map(|value| value.to_string_lossy().into_owned());
            tokio::task::spawn_blocking(move || {
                let container =
                    foniq_project_file::project_format_v1::ProjectContainer::open(container_path)
                        .map_err(|error| error.to_string())?;
                let bytes = container
                    .read_media(&id)
                    .map_err(|error| error.to_string())?;
                foniq_audio_io::file_io::decode_audio_cursor(
                    std::io::Cursor::new(bytes),
                    extension.as_deref(),
                )
                .map_err(|error| error.to_string())
            })
            .await
            .map_err(|error| format!("Project Media decode task failed: {error}"))?
        }
        MediaSourceRef::DropboxFile { display_path, .. } => Err(format!(
            "Skipped '{label}' ('{display_path}' lives on a remote cloud connection that is no longer available)"
        )),
    }
}

pub(in crate::app) async fn decode_blocking(
    path: PathBuf,
) -> Result<foniq_core::audio_buffer::DecodedAudio, String> {
    tokio::task::spawn_blocking(move || {
        file_io::decode_audio_file(&path).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("decode task failed: {e}"))?
}

/// The open project, counted at the rate it was playing at, bound for `sample_rate`.
pub(in crate::app) struct SampleRateConversion {
    pub(in crate::app) project: Project,
    pub(in crate::app) path: Option<PathBuf>,
    pub(in crate::app) dirty: bool,
    pub(in crate::app) sample_rate: u32,
}

pub(in crate::app) async fn convert_project_sample_rate_async(
    conversion: SampleRateConversion,
) -> crate::message::ConvertedProject {
    let SampleRateConversion {
        project,
        path,
        dirty,
        sample_rate,
    } = conversion;
    let loaded = hydrate_project_async(
        path.clone().unwrap_or_default(),
        project,
        path.clone(),
        sample_rate,
    )
    .await;
    crate::message::ConvertedProject {
        loaded,
        path,
        dirty,
    }
}

#[cfg(test)]
mod project_load_error_tests {
    use super::*;

    #[tokio::test]
    async fn a_missing_top_level_project_is_classified_for_recent_path_pruning() {
        let directory = tempfile::tempdir().unwrap();
        let missing = directory.path().join("removed.foniq");

        let error = load_project_async(missing, foniq_core::constants::DEFAULT_SAMPLE_RATE)
            .await
            .unwrap_err();

        assert!(matches!(
            error,
            crate::message::ProjectLoadError::MissingProject(_)
        ));
    }

    #[tokio::test]
    async fn an_existing_but_invalid_project_is_not_classified_as_missing() {
        let directory = tempfile::tempdir().unwrap();
        let invalid = directory.path().join("invalid.foniq");
        std::fs::write(&invalid, "not a FONIQ project").unwrap();

        let error = load_project_async(invalid, foniq_core::constants::DEFAULT_SAMPLE_RATE)
            .await
            .unwrap_err();

        assert!(matches!(error, crate::message::ProjectLoadError::Other(_)));
    }
}
