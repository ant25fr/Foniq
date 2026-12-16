//! Offline export and bounce render tasks.

use foniq_core::track::MediaSourceRef;
use foniq_core::wav_depth::{Dither, ExportFormat, ExportSettings, WavBitDepth};
use std::path::PathBuf;
use std::sync::Arc;

/// A bounce or freeze is played again inside the project, so it keeps levels
/// above full scale.
const BOUNCE_DEPTH: WavBitDepth = WavBitDepth::Float32;

pub(in crate::app) async fn export_async(
    request: foniq_engine::render::BounceRequest,
    plugins: foniq_engine::render::OfflinePlugins,
    path: PathBuf,
    samples: ExportSettings,
    progress: Arc<std::sync::atomic::AtomicU8>,
    plugin_return: std::sync::mpsc::Sender<foniq_engine::render::OfflinePlugins>,
) -> Result<PathBuf, String> {
    let destination = path.clone();
    // The destination's name says which file type to write.
    let format = ExportFormat::from_path(&path).unwrap_or_default();
    render_async(
        request,
        plugins,
        destination,
        (format, samples),
        progress,
        plugin_return,
    )
    .await?;
    Ok(path)
}

async fn render_async(
    request: foniq_engine::render::BounceRequest,
    mut plugins: foniq_engine::render::OfflinePlugins,
    path: PathBuf,
    (format, samples): (ExportFormat, ExportSettings),
    progress: Arc<std::sync::atomic::AtomicU8>,
    plugin_return: std::sync::mpsc::Sender<foniq_engine::render::OfflinePlugins>,
) -> Result<foniq_engine::render::BounceResult, String> {
    tokio::task::spawn_blocking(move || {
        use std::sync::atomic::Ordering;

        // A panic in the render still hands the plugins back below.
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let result = foniq_engine::render::render_offline_with_plugins(
                &request,
                &mut plugins,
                |percent| {
                    // Plugin preflight occupies 0–10%; audio rendering occupies
                    // 10–99%, with 100 reserved for the committed destination.
                    let scaled = 10 + ((percent as u16 * 89) / 100) as u8;
                    progress.store(scaled.min(99), Ordering::Relaxed);
                },
            )?;
            if !result.warnings.is_empty() {
                return Err(format!(
                    "render was incomplete: {}",
                    result.warnings.join("; ")
                ));
            }
            let temporary = temporary_export_path(&path);
            let written = foniq_audio_io::file_io::write_audio_file_dithered(
                &temporary,
                &result.audio,
                format,
                samples,
                &path
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            );
            let label = format.label();
            if let Err(error) = written {
                let _ = std::fs::remove_file(&temporary);
                return Err(format!("{label} write error: {error}"));
            }
            if let Err(error) = std::fs::rename(&temporary, &path) {
                let _ = std::fs::remove_file(&temporary);
                return Err(format!("could not commit destination {label}: {error}"));
            }
            progress.store(100, Ordering::Relaxed);
            Ok(result)
        }))
        .unwrap_or_else(|_| Err("the render stopped on an internal error".into()));
        // Plugin teardown is main-thread-affine for JUCE-based CLAP/VST3
        // devices. Return the instances to App; dropping them here would
        // violate the plugin contract after an otherwise successful export.
        let _ = plugin_return.send(plugins);
        outcome
    })
    .await
    .map_err(|err| format!("export task failed: {err}"))?
}

fn temporary_export_path(destination: &std::path::Path) -> PathBuf {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let file_name = destination
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "foniq-export.wav".to_string());
    // The added parts must not take a long name past the 255 bytes a file
    // name holds.
    let mut file_name = file_name;
    while file_name.len() > 220 {
        file_name.pop();
    }
    destination.with_file_name(format!(".{file_name}.{nonce}.part"))
}

pub(in crate::app) async fn bounce_async(
    request: foniq_engine::render::BounceRequest,
    plugins: foniq_engine::render::OfflinePlugins,
    wav_path: PathBuf,
    clip_name: String,
    insert_position_samples: u64,
    progress: Arc<std::sync::atomic::AtomicU8>,
    plugin_return: std::sync::mpsc::Sender<foniq_engine::render::OfflinePlugins>,
) -> Result<crate::message::BounceOutcome, String> {
    let result = render_async(
        request,
        plugins,
        wav_path.clone(),
        (ExportFormat::Wav, (BOUNCE_DEPTH, Dither::default()).into()),
        progress,
        plugin_return,
    )
    .await?;
    Ok(crate::message::BounceOutcome {
        audio: Arc::new(result.audio),
        source: MediaSourceRef::LocalFile {
            path: wav_path.clone(),
        },
        path: wav_path,
        clip_name,
        insert_position_samples,
    })
}

#[cfg(test)]
mod export_tests {
    #[test]
    fn the_part_file_of_a_long_name_is_still_a_file_name() {
        let long = std::path::PathBuf::from(format!("/tmp/{}.wav", "x".repeat(245)));
        let part = super::temporary_export_path(&long);
        assert!(part.file_name().unwrap().len() <= 255);
    }

    use super::*;
    use foniq_core::constants::{DEFAULT_TRACK_GAIN, DEFAULT_TRACK_PAN};
    use foniq_core::effect::PluginDeviceInfo;
    use foniq_core::id::TrackId;
    use foniq_core::midi::TrackKind;
    use foniq_core::track::TrackInfo;

    #[tokio::test]
    async fn a_bounce_is_written_in_32_bit_float() {
        let request = foniq_engine::render::BounceRequest {
            tracks: Vec::new(),
            master: None,
            buses: Vec::new(),
            audio_clips: Vec::new(),
            note_clips: Vec::new(),
            clip_audio: Default::default(),
            sampler_audio: Default::default(),
            drum_pad_audio: Default::default(),
            mode: foniq_engine::render::BounceMode::Master,
            range_samples: (0, 512),
            bpm: 120.0,
            sample_rate: 44_100,
            swing: foniq_core::perform::SwingAmount::STRAIGHT,
        };
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("bounce.wav");
        let (plugin_return, returned_plugins) = std::sync::mpsc::channel();

        bounce_async(
            request,
            foniq_engine::render::OfflinePlugins::default(),
            destination.clone(),
            "Bounce".into(),
            0,
            Arc::new(std::sync::atomic::AtomicU8::new(0)),
            plugin_return,
        )
        .await
        .unwrap();
        drop(returned_plugins.recv().unwrap());

        let bytes = std::fs::read(destination).unwrap();
        // Format 3 is IEEE float.
        assert_eq!(&bytes[20..22], &3u16.to_le_bytes());
        assert_eq!(&bytes[34..36], &32u16.to_le_bytes());
    }

    #[tokio::test]
    async fn failed_plugin_render_never_creates_the_destination_wav() {
        let track_id = TrackId::new();
        let track = TrackInfo {
            id: track_id,
            name: "Bass".into(),
            gain: DEFAULT_TRACK_GAIN,
            pan: DEFAULT_TRACK_PAN,
            mute: false,
            solo: false,
            audio_input_route: Default::default(),
            input_monitoring: Default::default(),
            swing_offset: None,
            track_delay_ms: 0.0,
            midi_output: None,
            effects: Vec::new(),
            kind: TrackKind::Midi,
            color_index: 0,
            instrument: None,
            native_instrument: None,
            plugin_instrument: Some(PluginDeviceInfo {
                format: "clap".into(),
                uid: "org.example.bass".into(),
                path: "/missing/Bass.clap".into(),
                name: "Bass Plugin".into(),
                state_b64: None,
            }),
            automation: Vec::new(),
            sends: Vec::new(),
            pre_fader_sends: Vec::new(),
            output: None,
            is_group: false,
            folded: false,
            frozen_clip: None,
            midi_effects: Default::default(),
            modulators: Vec::new(),
            midi_from: None,
        };
        let request = foniq_engine::render::BounceRequest {
            tracks: vec![track],
            master: None,
            buses: Vec::new(),
            audio_clips: Vec::new(),
            note_clips: Vec::new(),
            clip_audio: Default::default(),
            sampler_audio: Default::default(),
            drum_pad_audio: Default::default(),
            mode: foniq_engine::render::BounceMode::Master,
            range_samples: (0, 512),
            bpm: 120.0,
            sample_rate: 44_100,
            swing: foniq_core::perform::SwingAmount::STRAIGHT,
        };
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("must-not-exist.wav");
        let progress = Arc::new(std::sync::atomic::AtomicU8::new(0));
        let (plugin_return, returned_plugins) = std::sync::mpsc::channel();

        let error = export_async(
            request,
            foniq_engine::render::OfflinePlugins::default(),
            destination.clone(),
            (WavBitDepth::Int16, Dither::default()).into(),
            progress,
            plugin_return,
        )
        .await
        .unwrap_err();
        drop(returned_plugins.recv().unwrap());

        assert!(error.contains("Bass Plugin"));
        assert!(!destination.exists());
        assert_eq!(
            std::fs::read_dir(directory.path()).unwrap().count(),
            0,
            "failed export must clean up every temporary file"
        );
    }
    #[tokio::test]
    async fn missing_detector_media_fails_bounce_without_committing_audio() {
        use foniq_core::{
            effect::{EffectInfo, EffectType},
            id::{ClipId, EffectId},
            routing::{ExternalInputId, SidechainAssignment, SourceTap},
        };
        let kick = TrackId::new();
        let bass = TrackId::new();
        let channel = |id, name: &str| TrackInfo {
            id,
            name: name.into(),
            gain: DEFAULT_TRACK_GAIN,
            pan: DEFAULT_TRACK_PAN,
            mute: false,
            solo: false,
            audio_input_route: Default::default(),
            input_monitoring: Default::default(),
            swing_offset: None,
            track_delay_ms: 0.0,
            midi_output: None,
            effects: vec![],
            kind: TrackKind::Audio,
            color_index: 0,
            instrument: None,
            native_instrument: None,
            plugin_instrument: None,
            automation: vec![],
            sends: vec![],
            pre_fader_sends: Vec::new(),
            output: None,
            is_group: false,
            folded: false,
            frozen_clip: None,
            midi_effects: Default::default(),
            modulators: Vec::new(),
            midi_from: None,
        };
        let mut receiver = channel(bass, "Bass");
        receiver.effects.push(EffectInfo {
            grid: None,
            rack: None,
            id: EffectId::new(),
            effect_type: EffectType::Compressor,
            bypass: false,
            params: vec![],
            plugin: None,
            inactive_sidechains: vec![],
            sidechains: vec![SidechainAssignment {
                input_id: ExternalInputId(0),
                input_name: "Sidechain".into(),
                source: kick,
                source_name: "Kick".into(),
                tap: SourceTap::BeforeEffects,
            }],
        });
        let clip = serde_json::from_value(
            serde_json::json!({"id": ClipId::new(), "track_id": kick, "name": "Missing ghost kick",
            "position": 0, "source_offset": 0, "duration": 128, "file_path": "/missing/kick.wav"}),
        )
        .unwrap();
        let request = foniq_engine::render::BounceRequest {
            tracks: vec![channel(kick, "Kick"), receiver],
            master: None,
            buses: vec![],
            audio_clips: vec![clip],
            note_clips: vec![],
            clip_audio: Default::default(),
            sampler_audio: Default::default(),
            drum_pad_audio: Default::default(),
            mode: foniq_engine::render::BounceMode::Track(bass),
            range_samples: (0, 128),
            bpm: 120.0,
            sample_rate: 44_100,
            swing: foniq_core::perform::SwingAmount::STRAIGHT,
        };
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("missing-detector.wav");
        let (returned, rx) = std::sync::mpsc::channel();
        let error = bounce_async(
            request,
            Default::default(),
            path.clone(),
            "Bass".into(),
            0,
            Arc::new(std::sync::atomic::AtomicU8::new(0)),
            returned,
        )
        .await
        .unwrap_err();
        drop(rx.recv().unwrap());
        assert!(error.contains("Missing ghost kick"), "{error}");
        assert!(!path.exists());
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    }
}
