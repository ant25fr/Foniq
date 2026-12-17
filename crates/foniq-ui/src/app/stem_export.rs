//! Exporting the project's parts: stems (one file per track and return) and
//! the Arrangement's notes as a Standard MIDI File.

use std::collections::HashSet;

use foniq_core::id::TrackId;
use foniq_core::midi::InstrumentKind;
use foniq_core::midi_file::{timeline_controllers, timeline_notes, MidiExportTrack};
use foniq_core::wav_depth::{ExportFormat, ExportSettings};
use foniq_engine::render::{BounceMode, BounceRequest, OfflinePlugins};

use super::*;

pub(super) fn pick_stem_folder() -> Task<Message> {
    Task::perform(
        async {
            rfd::AsyncFileDialog::new()
                .set_title("Export Stems into a folder")
                .pick_folder()
                .await
                .map(|folder| folder.path().to_path_buf())
        },
        Message::StemFolderSelected,
    )
}

/// `name` as part of a file name on every platform.
fn file_stem(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    // A file name holds 255 bytes; a long track name must not make the
    // export fail, so keep well inside that (room for the number and copy).
    let mut cleaned: String = cleaned.trim().chars().take(100).collect();
    // Counted in bytes: 100 Japanese characters are 300 of them.
    while cleaned.len() > 220 {
        cleaned.pop();
    }
    let cleaned = cleaned.trim_end().trim_end_matches('.').to_string();
    if cleaned.is_empty() {
        "Track".into()
    } else {
        cleaned
    }
}

/// A path in `folder` for `name` as a `format` file that overwrites nothing.
fn free_path(folder: &std::path::Path, name: &str, format: ExportFormat) -> PathBuf {
    let extension = format.extension();
    let mut path = folder.join(format!("{name}.{extension}"));
    let mut copy = 2;
    while path.exists() {
        path = folder.join(format!("{name} ({copy}).{extension}"));
        copy += 1;
    }
    path
}

/// The channels a stem export writes, numbered in mixer order. Muted
/// channels are silent in the mix and are left out.
fn stem_list(request: &BounceRequest) -> Vec<(TrackId, String)> {
    request
        .tracks
        .iter()
        .chain(request.buses.iter())
        .enumerate()
        .filter(|(_, channel)| !channel.mute)
        .map(|(index, channel)| {
            (
                channel.id,
                format!("{:02} {}", index + 1, file_stem(&channel.name)),
            )
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn stems_async(
    request: BounceRequest,
    mut plugins: OfflinePlugins,
    folder: PathBuf,
    stems: Vec<(TrackId, String)>,
    format: ExportFormat,
    samples: ExportSettings,
    progress: Arc<std::sync::atomic::AtomicU8>,
    plugin_return: std::sync::mpsc::Sender<OfflinePlugins>,
) -> Result<PathBuf, String> {
    tokio::task::spawn_blocking(move || {
        use std::sync::atomic::Ordering;

        // A panic in the render still hands the plugins back below.
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let ids: Vec<TrackId> = stems.iter().map(|(id, _)| *id).collect();
            let (rendered, warnings) = foniq_engine::render::render_stems_with_plugins(
                &request,
                &mut plugins,
                &ids,
                |percent| {
                    let scaled = 10 + ((u16::from(percent) * 80) / 100) as u8;
                    progress.store(scaled.min(90), Ordering::Relaxed);
                },
            )?;
            if !warnings.is_empty() {
                return Err(format!("render was incomplete: {}", warnings.join("; ")));
            }
            for (id, audio) in rendered {
                let Some((_, name)) = stems.iter().find(|(stem, _)| *stem == id) else {
                    continue;
                };
                foniq_audio_io::file_io::write_audio_file_dithered(
                    &free_path(&folder, name, format),
                    &audio,
                    format,
                    samples.clone(),
                    name,
                )
                .map_err(|error| format!("could not write stem {name}: {error}"))?;
            }
            progress.store(100, Ordering::Relaxed);
            Ok(folder)
        }))
        .unwrap_or_else(|_| Err("the render stopped on an internal error".into()));
        // Plugins are torn down on the main thread.
        let _ = plugin_return.send(plugins);
        outcome
    })
    .await
    .map_err(|error| format!("export task failed: {error}"))?
}

/// A MIDI file's tempos as `(beat, bpm)` and its time signatures as
/// `(beat, numerator, denominator)`.
type MidiTiming = (Vec<(f64, f64)>, Vec<(f64, u8, u8)>);

impl App {
    pub(super) fn export_stems(&mut self, folder: Option<PathBuf>) -> Task<Message> {
        let Some(folder) = folder else {
            return Task::none();
        };
        if self.export_job.is_some() || self.export_render_progress.is_some() {
            self.state.status_text = "An export is already in progress".into();
            return Task::none();
        }
        let total = self.state.total_duration_samples();
        if total == 0 {
            self.state.status_text = "Nothing to export: project is empty".into();
            return Task::none();
        }
        let mut request = self.offline_render_request(BounceMode::Master, (0, total));
        // Solo is for listening: every stem is written.
        for channel in request.tracks.iter_mut().chain(request.buses.iter_mut()) {
            channel.solo = false;
        }
        let stems = stem_list(&request);
        if stems.is_empty() {
            self.state.status_text = "Nothing to export: every channel is muted".into();
            return Task::none();
        }
        let task = self.start_offline_render(request, folder, None);
        if let Some(job) = self.export_job.as_mut() {
            job.stems = Some(stems);
        }
        task
    }

    /// The Arrangement's note tracks, as they play.
    fn midi_export_tracks(&self) -> Vec<MidiExportTrack> {
        let project = self.project_for_save();
        let mut seen = HashSet::new();
        project
            .tracks
            .iter()
            .filter(|track| seen.insert(track.id))
            .filter_map(|track| {
                let notes: Vec<_> = project
                    .arrange
                    .note_clips
                    .iter()
                    // A Clip switched off is silent in the file too.
                    .filter(|clip| clip.track_id == track.id && !clip.muted)
                    .flat_map(timeline_notes)
                    .collect();
                let mut controllers: Vec<_> = project
                    .arrange
                    .note_clips
                    .iter()
                    .filter(|clip| clip.track_id == track.id && !clip.muted)
                    .flat_map(timeline_controllers)
                    .collect();
                foniq_core::midi_expression::sort_controllers(&mut controllers);
                (!notes.is_empty()).then(|| MidiExportTrack {
                    name: track.name.clone(),
                    notes,
                    controllers,
                    drums: matches!(
                        track.instrument,
                        Some(InstrumentKind::DrumRack | InstrumentKind::AnalogDrums)
                    ),
                })
            })
            .collect()
    }

    /// The tempo and time signatures over the exported notes. An automated
    /// tempo is written in the steps playback takes through it, so the file
    /// times every note as FONIQ plays it.
    fn midi_export_timing(&self, tracks: &[MidiExportTrack]) -> MidiTiming {
        let meter = self.state.transport.meter;
        let signatures = meter
            .changes()
            .iter()
            .map(|change| {
                (
                    meter.bar_start(change.bar),
                    change.signature.numerator(),
                    change.signature.denominator(),
                )
            })
            .collect();
        let project_bpm = self.state.transport.bpm;
        let lanes = self
            .state
            .arrangement
            .timeline
            .get(foniq_core::id::TrackId::MASTER)
            .map_or(&[][..], |content| &content.automation[..]);
        let Some(lane) = foniq_core::tempo::tempo_lane(lanes) else {
            return (vec![(0.0, project_bpm)], signatures);
        };
        let notes_end = tracks
            .iter()
            .flat_map(|track| &track.notes)
            .map(|note| note.start_beat + note.duration_beats)
            .fold(0.0, f64::max);
        let end = lane
            .points
            .iter()
            .map(|point| point.beat)
            .fold(notes_end, f64::max);
        // The steps playback takes, so each note lands where it is heard; a
        // tempo the file cannot tell from the one before is not repeated.
        let micros = foniq_core::midi_file::microseconds_per_beat;
        let mut tempos: Vec<(f64, f64)> = Vec::new();
        for (beat, bpm) in foniq_core::tempo::tempo_steps(lanes, end, project_bpm) {
            if tempos
                .last()
                .is_none_or(|&(_, last)| micros(last) != micros(bpm))
            {
                tempos.push((beat, bpm));
            }
        }
        (tempos, signatures)
    }

    pub(super) fn pick_midi_export_path(&mut self) -> Task<Message> {
        if self.midi_export_tracks().is_empty() {
            self.state.status_text = "Nothing to export: the Arrangement has no notes".into();
            return Task::none();
        }
        let default_name = self
            .state
            .project
            .current_path
            .as_ref()
            .and_then(|path| path.file_stem())
            .map_or_else(
                || "foniq-export.mid".to_string(),
                |name| format!("{}.mid", name.to_string_lossy()),
            );
        Task::perform(
            async move {
                rfd::AsyncFileDialog::new()
                    .set_title("Export MIDI")
                    .set_file_name(&default_name)
                    .add_filter("MIDI", &["mid"])
                    .save_file()
                    .await
                    .map(|file| file.path().to_path_buf())
            },
            Message::MidiExportPathSelected,
        )
    }

    pub(super) fn pick_scene_midi_export_path(&mut self) -> Task<Message> {
        if super::scene_midi::scene_midi(&self.project_for_save())
            .tracks
            .is_empty()
        {
            self.state.status_text = "Nothing to export: no Perform scene holds notes".into();
            return Task::none();
        }
        let default_name = self
            .state
            .project
            .current_path
            .as_ref()
            .and_then(|path| path.file_stem())
            .map_or_else(
                || "foniq-scenes.mid".to_string(),
                |name| format!("{} scenes.mid", name.to_string_lossy()),
            );
        Task::perform(
            async move {
                rfd::AsyncFileDialog::new()
                    .set_title("Export Scenes as MIDI")
                    .set_file_name(&default_name)
                    .add_filter("MIDI", &["mid"])
                    .save_file()
                    .await
                    .map(|file| file.path().to_path_buf())
            },
            Message::SceneMidiExportPathSelected,
        )
    }

    pub(super) fn export_scene_midi(&mut self, path: Option<PathBuf>) {
        let Some(mut path) = path else {
            return;
        };
        if !foniq_core::midi_file::is_midi_file_path(&path) {
            path = foniq_core::saved_file::with_file_extension(path, "mid", &[]);
        }
        let file = super::scene_midi::scene_midi(&self.project_for_save());
        let written = foniq_core::midi_file::write_marked(
            &file.tracks,
            &file.tempos,
            &file.signatures,
            &file.markers,
        )
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            foniq_core::saved_file::replace_file(&path, &bytes).map_err(|e| e.to_string())
        });
        self.state.status_text = match written {
            Ok(()) => format!("Exported scenes as MIDI: {}", path.display()),
            Err(error) => format!("Scene MIDI export failed: {error}"),
        };
    }

    pub(super) fn export_midi(&mut self, path: Option<PathBuf>) {
        let Some(mut path) = path else {
            return;
        };
        if !foniq_core::midi_file::is_midi_file_path(&path) {
            path = foniq_core::saved_file::with_file_extension(path, "mid", &[]);
        }
        let tracks = self.midi_export_tracks();
        let (tempos, signatures) = self.midi_export_timing(&tracks);
        let written = foniq_core::midi_file::write_timed(&tracks, &tempos, &signatures)
            .map_err(|error| error.to_string())
            .and_then(|bytes| {
                foniq_core::saved_file::replace_file(&path, &bytes).map_err(|e| e.to_string())
            });
        self.state.status_text = match written {
            Ok(()) => format!("Exported MIDI: {}", path.display()),
            Err(error) => format!("MIDI export failed: {error}"),
        };
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_long_name_in_wide_characters_stays_a_file_name() {
        let stem = super::file_stem(&"夜".repeat(200));
        assert!(!stem.is_empty() && stem.len() <= 220, "{}", stem.len());
    }

    use super::*;

    #[test]
    fn the_midi_file_leaves_out_a_clip_switched_off() {
        let mut app = crate::app::test_support::app();
        let mut track =
            crate::state::ProjectTrack::new(foniq_core::id::TrackId::new(), "Lead".into(), 0);
        track.kind = foniq_core::midi::TrackKind::Midi;
        let track_id = track.id;
        std::sync::Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
        let mut clip = crate::state::UiNoteClip {
            controllers: Default::default(),
            muted: true,
            id: foniq_core::id::ClipId::new(),
            name: "Pattern".into(),
            position_beats: 0.0,
            duration_beats: 4.0,
            notes: vec![foniq_core::midi::MidiNote {
                pitch: 60,
                velocity: 100,
                start_beat: 0.0,
                duration_beats: 1.0,
                play: Default::default(),
            }],
            selected_notes: Default::default(),
            start_marker_beats: 0.0,
            loop_enabled: false,
            loop_start_beats: 0.0,
            loop_end_beats: 0.0,
            groove_grid: foniq_core::perform::GrooveGrid::Off,
            scale: None,
            color_index: None,
        };
        app.state
            .arrange_content_mut(track_id)
            .note_clips
            .push(clip.clone());
        assert!(app.midi_export_tracks().is_empty());
        clip.muted = false;
        clip.id = foniq_core::id::ClipId::new();
        clip.position_beats = 4.0;
        app.state
            .arrange_content_mut(track_id)
            .note_clips
            .push(clip);
        let tracks = app.midi_export_tracks();
        assert_eq!(tracks[0].notes.len(), 1);
        assert_eq!(tracks[0].notes[0].start_beat, 4.0);
    }

    #[test]
    fn stem_files_have_safe_names_and_never_overwrite() {
        assert_eq!(file_stem("Kick/Snare: A?"), "Kick_Snare_ A_");
        assert_eq!(file_stem("  .. "), "Track");
        let long = file_stem(&"é".repeat(300));
        assert_eq!(long.chars().count(), 100);
        assert!(long.len() < 240);
        let folder = std::env::temp_dir().join(format!("foniq-stems-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let first = free_path(&folder, "01 Bass", ExportFormat::Wav);
        std::fs::write(&first, b"x").unwrap();
        assert_eq!(
            free_path(&folder, "01 Bass", ExportFormat::Wav),
            folder.join("01 Bass (2).wav")
        );
        assert_eq!(
            free_path(&folder, "01 Bass", ExportFormat::Flac),
            folder.join("01 Bass.flac")
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
