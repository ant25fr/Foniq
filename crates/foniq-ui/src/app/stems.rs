//! "Separate Stems to New Tracks", as Live 12.3 offers it on an Audio Clip:
//! the Clip's drums, bass, vocals and the rest each go to a new audio track
//! below it, and the Clip is muted so the stems play in its place.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::TrackKind;
use foniq_core::track::MediaSourceRef;
use foniq_dsp::stems::{self, Stem};
use foniq_engine::commands::EngineCommand;

use crate::message::Message;
use crate::state::{ArrangementSelection, TrackPlace, UiClip};

use super::*;

/// One stem written to disk.
pub type StemFile = (PathBuf, Arc<DecodedAudio>);

/// What a separation stopped on request says instead of its stems.
pub(crate) const CANCELLED: &str = "cancelled";

/// A separation running away from the interface: how far it has gone, and
/// whether it was asked to stop. The status bar reads it at every tick.
#[derive(Debug, Default)]
pub struct StemJob {
    /// The share done, in thousandths.
    done: AtomicU16,
    cancel: AtomicBool,
    /// The Clip being separated, for the status bar.
    pub clip: String,
    /// The Clip as it was heard when the separation started.
    heard: Option<UiClip>,
}

impl StemJob {
    pub fn new(clip: String) -> Self {
        Self {
            clip,
            ..Self::default()
        }
    }

    /// The share done, 0 to 1; never goes back.
    pub fn set(&self, done: f32) {
        let done = (done.clamp(0.0, 1.0) * 1000.0) as u16;
        self.done.fetch_max(done, Ordering::Relaxed);
    }

    pub fn percent(&self) -> u8 {
        (self.done.load(Ordering::Relaxed) / 10).min(100) as u8
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// `heard` separated pair of channels by pair (and a last odd channel
/// alone) with `separate`, which hears each part and where its share of the
/// work starts and how wide it is. Every stem is as long as `heard`.
fn by_pairs(
    heard: &DecodedAudio,
    mut separate: impl FnMut(&DecodedAudio, f32, f32) -> Result<[DecodedAudio; 4], String>,
) -> Result<[DecodedAudio; 4], String> {
    let count = heard.channels.len().max(1);
    let frames = heard.num_frames();
    let pairs: Vec<std::ops::Range<usize>> = (0..count)
        .step_by(2)
        .map(|first| first..(first + 2).min(count))
        .collect();
    let mut stems: [Vec<Vec<f32>>; 4] = std::array::from_fn(|_| Vec::with_capacity(count));
    for (index, pair) in pairs.iter().enumerate() {
        let part = DecodedAudio {
            channels: heard
                .channels
                .get(pair.clone())
                .unwrap_or_default()
                .to_vec(),
            sample_rate: heard.sample_rate,
        };
        let share = 1.0 / pairs.len() as f32;
        let separated = separate(&part, index as f32 * share, share)?;
        for (stem, mut part_stem) in stems.iter_mut().zip(separated) {
            // A mono part comes back from a stereo model in two channels.
            part_stem.channels.truncate(pair.len());
            while part_stem.channels.len() < pair.len() {
                let last = part_stem.channels.last().cloned().unwrap_or_default();
                part_stem.channels.push(last);
            }
            for mut channel in part_stem.channels {
                channel.resize(frames, 0.0);
                stem.push(channel);
            }
        }
    }
    Ok(stems.map(|channels| DecodedAudio {
        channels,
        sample_rate: heard.sample_rate,
    }))
}

/// The built-in separation of `heard`, which `job` follows and can stop.
pub(crate) fn separate_built_in(
    heard: &DecodedAudio,
    job: &StemJob,
) -> Result<[DecodedAudio; 4], String> {
    let settings = stems::Settings::for_rate(heard.sample_rate);
    stems::separate_until(heard, settings, |done| {
        job.set(done);
        !job.cancelled()
    })
    .ok_or_else(|| CANCELLED.to_string())
}

/// The stems of a clip, and a word on how they were separated.
#[derive(Debug, Clone)]
pub struct Separated {
    pub files: Vec<StemFile>,
    /// Said after the result: the model used, or why it was not.
    pub method: String,
}

/// The `foniq-stem-worker` helper: where `FONIQ_STEM_WORKER` says, else next
/// to FONIQ (or one folder up, as in a build's `deps`), as the plugin bridge
/// is found.
pub(crate) fn stem_worker() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("FONIQ_STEM_WORKER").map(PathBuf::from) {
        return path.is_file().then_some(path);
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let name = format!("foniq-stem-worker{}", std::env::consts::EXE_SUFFIX);
    [Some(dir.to_path_buf()), dir.parent().map(Path::to_path_buf)]
        .into_iter()
        .flatten()
        .map(|folder| folder.join(&name))
        .find(|path| path.is_file())
}

/// Separates `heard` with `model` in the worker, in `folder`, a pair of
/// channels at a time; the stems in FONIQ's order. `job` hears the worker's
/// progress and stops it.
pub(crate) fn run_stem_worker(
    worker: &Path,
    model: &Path,
    heard: &DecodedAudio,
    folder: &Path,
    job: &StemJob,
) -> Result<[DecodedAudio; 4], String> {
    by_pairs(heard, |part, from, share| {
        run_stem_worker_once(worker, model, part, folder, &|done| {
            job.set(from + done * share);
            !job.cancelled()
        })
    })
}

/// One run of the worker on one or two channels. `progress` hears its
/// share done and answers whether to go on.
fn run_stem_worker_once(
    worker: &Path,
    model: &Path,
    heard: &DecodedAudio,
    folder: &Path,
    progress: &dyn Fn(f32) -> bool,
) -> Result<[DecodedAudio; 4], String> {
    let work = folder.join("model");
    std::fs::create_dir_all(&work).map_err(|error| error.to_string())?;
    let input = work.join("mix.wav");
    foniq_audio_io::wav_encode::write_wav_file_as(
        &input,
        heard,
        foniq_core::wav_depth::WavBitDepth::Float32,
    )
    .map_err(|error| error.to_string())?;
    let run = watch_worker(
        std::process::Command::new(worker)
            .arg("--model")
            .arg(model)
            .arg("--input")
            .arg(&input)
            .arg("--output")
            .arg(&work),
        progress,
    );
    let stems = run.and_then(|_| {
        let read = |name: &str| {
            foniq_audio_io::file_io::decode_audio_file(&work.join(format!("{name}.wav")))
                .map_err(|error| error.to_string())
        };
        Ok([
            read("drums")?,
            read("bass")?,
            read("vocals")?,
            read("other")?,
        ])
    });
    // The worker's files are only a way through.
    let _ = std::fs::remove_dir_all(&work);
    stems
}

/// Runs the worker, passing on its `progress 0.42` lines, and kills it as
/// soon as `progress` answers `false`. The last line it wrote to stderr is
/// the error of a failed run.
fn watch_worker(
    command: &mut std::process::Command,
    progress: &dyn Fn(f32) -> bool,
) -> Result<(), String> {
    use std::io::BufRead;
    use std::process::Stdio;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    // Both pipes are read on their own threads, so a full one never blocks
    // the worker.
    let done = Arc::new(AtomicU16::new(0));
    let stdout = child.stdout.take().map(|out| {
        let done = Arc::clone(&done);
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                if let Some(share) = line
                    .strip_prefix("progress ")
                    .and_then(|share| share.trim().parse::<f32>().ok())
                    .filter(|share| share.is_finite())
                {
                    done.store((share.clamp(0.0, 1.0) * 1000.0) as u16, Ordering::Relaxed);
                }
            }
        })
    });
    let stderr = child.stderr.take().map(|err| {
        std::thread::spawn(move || {
            let mut said = String::new();
            let _ = std::io::Read::read_to_string(&mut std::io::BufReader::new(err), &mut said);
            said
        })
    });
    let status = loop {
        let share = f32::from(done.load(Ordering::Relaxed)) / 1000.0;
        if !progress(share) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(CANCELLED.into());
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(50)),
            Err(error) => {
                let _ = child.kill();
                return Err(error.to_string());
            }
        }
    };
    if let Some(thread) = stdout {
        let _ = thread.join();
    }
    let said = stderr
        .and_then(|thread| thread.join().ok())
        .unwrap_or_default();
    if status.success() {
        Ok(())
    } else {
        Err(said
            .lines()
            .last()
            .unwrap_or("the model stopped")
            .to_string())
    }
}

/// A name safe for a file, from a Clip's.
fn file_stem(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    // Stays inside a file name's 255 bytes with the stem's suffix.
    let mut safe: String = safe.trim().chars().take(100).collect();
    // Counted in bytes: 100 Japanese characters are 300 of them.
    while safe.len() > 220 {
        safe.pop();
    }
    let safe = safe.trim();
    if safe.is_empty() {
        "Clip".into()
    } else {
        safe.into()
    }
}

/// Whether `now` still sounds as `then` did, wherever it was moved to.
fn sounds_alike(then: &UiClip, now: &UiClip) -> bool {
    let mut then = then.clone();
    then.position = now.position;
    then.name = now.name.clone();
    then.color_index = now.color_index;
    then.muted = now.muted;
    then == *now
}

impl App {
    /// Separates an Arrange Audio Clip, away from the interface.
    pub(super) fn separate_stems(&mut self, track_id: TrackId, clip_id: ClipId) -> Task<Message> {
        if let Some(job) = &self.stem_job {
            self.state.status_text = format!(
                "The stems of '{}' are being separated: wait for them or cancel",
                job.clip
            );
            return Task::none();
        }
        let Some(clip) = self
            .state
            .arrange_content(track_id)
            .and_then(|content| content.clips.iter().find(|clip| clip.id == clip_id))
            .cloned()
        else {
            self.state.status_text = "Separate Stems works on an Audio Clip in Arrange".into();
            return Task::none();
        };
        let folder = self
            .next_bounce_path()
            .with_extension("")
            .to_string_lossy()
            .replace("bounce-", "stems-");
        let folder = PathBuf::from(folder);
        let base = file_stem(&clip.name);
        // The chosen model, when it can be fed and its worker is here.
        let model = self
            .state
            .stem_model
            .usable()
            .then(|| self.state.stem_model.path.clone())
            .flatten();
        let model_name = self.state.stem_model.name().unwrap_or_default();
        let worker = model.as_ref().and_then(|_| stem_worker());
        self.state.status_text = match &model {
            Some(_) => format!("Separating the stems of '{}' with {model_name}…", clip.name),
            None => format!("Separating the stems of '{}'…", clip.name),
        };
        let source = Arc::clone(&clip.audio);
        let mut job = StemJob::new(clip.name.clone());
        job.heard = Some(clip.clone());
        let job = Arc::new(job);
        self.stem_job = Some(Arc::clone(&job));
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || -> Result<Separated, String> {
                    // What the Clip is heard as: loop, warp, gain and fades in.
                    let heard = crate::played_audio::heard_audio(&clip);
                    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
                    let separated = match (&model, &worker) {
                        (Some(model), Some(worker)) => {
                            match run_stem_worker(worker, model, &heard, &folder, &job) {
                                Ok(stems) => Ok((stems, format!(" · with {model_name}"))),
                                Err(error) if error == CANCELLED => Err(error),
                                Err(error) => separate_built_in(&heard, &job).map(|stems| {
                                    (
                                        stems,
                                        format!(
                                            " · {model_name} failed ({error}): built-in separation"
                                        ),
                                    )
                                }),
                            }
                        }
                        (Some(_), None) => separate_built_in(&heard, &job).map(|stems| {
                            (
                                stems,
                                " · foniq-stem-worker is missing: built-in separation".to_string(),
                            )
                        }),
                        (None, _) => {
                            separate_built_in(&heard, &job).map(|stems| (stems, String::new()))
                        }
                    };
                    let (separated, method) = match separated {
                        Ok(separated) => separated,
                        Err(error) => {
                            // Nothing of a stopped separation is kept.
                            let _ = std::fs::remove_dir_all(&folder);
                            return Err(error);
                        }
                    };
                    let files = Stem::ALL
                        .into_iter()
                        .zip(separated)
                        .map(|(stem, audio)| {
                            let path = folder.join(format!("{base} {}.wav", stem.name()));
                            foniq_audio_io::file_io::write_wav_file(&path, &audio)
                                .map_err(|error| error.to_string())?;
                            Ok((path, Arc::new(audio)))
                        })
                        .collect::<Result<Vec<_>, String>>()?;
                    Ok(Separated { files, method })
                })
                .await
                .map_err(|error| error.to_string())
                .and_then(|stems| stems)
            },
            move |stems| Message::StemsSeparated {
                track_id,
                clip_id,
                source: source.clone(),
                stems,
            },
        )
    }

    /// The stems are written: each goes to a new audio track below the
    /// Clip's, in one undo step, and the Clip is muted.
    pub(super) fn on_stems_separated(
        &mut self,
        track_id: TrackId,
        clip_id: ClipId,
        source: &Arc<DecodedAudio>,
        stems: Result<Separated, String>,
    ) {
        let job = self.stem_job.take();
        let Separated {
            files: stems,
            method,
        } = match stems {
            Ok(stems) => stems,
            Err(error) if error == CANCELLED => {
                self.state.status_text = "Separate Stems cancelled: nothing was changed".into();
                return;
            }
            Err(error) => {
                self.state.status_text = format!("Separate Stems failed: {error}");
                return;
            }
        };
        let Some(clip) = self
            .state
            .arrange_content(track_id)
            .and_then(|content| content.clips.iter().find(|clip| clip.id == clip_id))
            .filter(|clip| Arc::ptr_eq(&clip.audio, source))
            // Trimmed or reshaped since, its stems would not line up.
            .filter(|clip| {
                job.as_ref()
                    .and_then(|job| job.heard.as_ref())
                    .is_none_or(|heard| sounds_alike(heard, clip))
            })
        else {
            self.state.status_text = "The Clip changed: nothing was separated".into();
            return;
        };
        let (name, position, source_clip) = (clip.name.clone(), clip.position, clip_id);
        if !self.state.project_tracks.has_room_for(stems.len()) {
            self.state.status_text = crate::domains::arrangement::PROJECT_TRACKS_FULL.into();
            return;
        }
        self.push_undo_snapshot(None);
        self.mark_project_dirty();

        let mut made = Vec::with_capacity(stems.len());
        for (stem, (path, audio)) in Stem::ALL.into_iter().zip(stems) {
            let new_track = {
                let mut engine = crate::domains::EngineTx(&mut self.cmd_tx);
                let project = Arc::make_mut(&mut self.state.project_tracks);
                // Room for every stem was checked above.
                let Some(id) = project.add_numbered_track("Audio", TrackKind::Audio, &mut engine)
                else {
                    continue;
                };
                if let Some(track) = project.find_mut(id) {
                    track.name = format!("{name} {}", stem.name());
                }
                id
            };
            let clip_id = ClipId::new();
            let duration = audio.num_frames() as u64;
            self.send_command(EngineCommand::AddClip {
                gain_envelope: Default::default(),
                insertion: foniq_engine::clip_insertion::PreparedClipInsertion::new(),
                track_id: new_track,
                clip_id,
                audio: Arc::clone(&audio),
                position,
                source_offset: 0,
                start_marker: 0,
                duration,
                loop_enabled: false,
                loop_start: 0,
                loop_end: 0,
                linear_gain: 1.0,
                fades: Default::default(),
                playback_direction: Default::default(),
                warp_markers: Default::default(),
            });
            self.state
                .arrange_content_mut(new_track)
                .clips
                .push(UiClip {
                    gain_envelope: Default::default(),
                    muted: false,
                    stretch: Default::default(),
                    color_index: None,
                    id: clip_id,
                    name: format!("{name} {}", stem.name()),
                    audio,
                    source: MediaSourceRef::LocalFile { path },
                    position,
                    source_offset: 0,
                    start_marker: 0,
                    duration,
                    loop_enabled: false,
                    loop_start: 0,
                    loop_end: 0,
                    gain_db: Default::default(),
                    fades: Default::default(),
                    playback_direction: Default::default(),
                    transient_markers: Default::default(),
                    warp_markers: Default::default(),
                    transpose: Default::default(),
                    original_bpm: None,
                    warped: false,
                    warped_to_bpm: None,
                    original_audio: None,
                });
            made.push((new_track, clip_id));
        }
        let tracks: Vec<TrackId> = made.iter().map(|(track, _)| *track).collect();
        let project = Arc::make_mut(&mut self.state.project_tracks);
        if let Some(placement) = project.placement(&tracks, TrackPlace::After(track_id)) {
            if project.place(&tracks, placement) {
                let order = project.tracks.iter().map(|track| track.id).collect();
                self.send_command(EngineCommand::ReorderTracks(order));
            }
        }
        // The stems add up to the Clip, which would double them. The rest of
        // its track keeps playing.
        if let Some(clip) = self
            .state
            .arrange_content_mut(track_id)
            .clips
            .iter_mut()
            .find(|clip| clip.id == source_clip)
        {
            clip.muted = true;
        }
        self.send_command(EngineCommand::SetClipMuted {
            track_id,
            clip_id: source_clip,
            muted: true,
        });
        self.state
            .perform
            .sync_project_tracks(&self.state.project_tracks.tracks);

        let arrangement = &mut self.state.arrangement;
        arrangement.selected_track = tracks.first().copied();
        arrangement.selected_channels = tracks.clone();
        arrangement.selected_clips = made
            .iter()
            .map(|(track_id, clip_id)| ArrangementSelection::AudioClip {
                track_id: *track_id,
                clip_id: *clip_id,
            })
            .collect();
        self.state.status_text = format!(
            "'{name}' separated into Drums, Bass, Vocals and Other · the clip is muted · one undo step{method}"
        );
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
    use crate::state::ProjectTrack;

    #[test]
    fn the_stems_land_on_four_tracks_below_the_clip_in_one_undo_step() {
        let mut app = crate::app::test_support::app();
        let tracks = ["Loop", "Keys"].map(|name| ProjectTrack::new(TrackId::new(), name.into(), 0));
        let [source, other] = [tracks[0].id, tracks[1].id];
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .extend(tracks);
        let beat = app.state.transport.samples_per_beat() as u64;
        let clip = UiClip::test_clip(4 * beat, 8 * beat);
        Arc::make_mut(&mut app.state.arrangement.timeline)
            .ensure(source)
            .clips
            .push(clip.clone());
        let undo_before = app.state.project.history.undo.len();
        let stems: Vec<StemFile> = Stem::ALL
            .iter()
            .map(|stem| {
                let audio = DecodedAudio {
                    channels: vec![vec![0.1; 1_000]; 2],
                    sample_rate: 44_100,
                };
                (
                    PathBuf::from(format!("{}.wav", stem.name())),
                    Arc::new(audio),
                )
            })
            .collect();

        let separated = Separated {
            files: stems,
            method: " · with test.onnx".into(),
        };
        app.on_stems_separated(source, clip.id, &clip.audio, Ok(separated));

        let order: Vec<TrackId> = app
            .state
            .project_tracks
            .tracks
            .iter()
            .map(|track| track.id)
            .collect();
        assert_eq!(order.len(), 6);
        assert_eq!(order[0], source);
        assert_eq!(order[5], other);
        for (index, stem) in Stem::ALL.iter().enumerate() {
            let track = app.state.find_track(order[index + 1]).unwrap();
            assert_eq!(track.name, format!("{} {}", clip.name, stem.name()));
            let made = &app.state.arrange_content(track.id).unwrap().clips[0];
            assert_eq!(made.position, clip.position);
        }
        assert!(!app.state.find_track(source).unwrap().mute);
        assert!(app.state.arrange_content(source).unwrap().clips[0].muted);
        assert!(app.state.status_text.ends_with(" · with test.onnx"));
        assert_eq!(app.state.project.history.undo.len(), undo_before + 1);

        let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
        assert_eq!(app.state.project_tracks.tracks.len(), 2);
        assert!(!app.state.arrange_content(source).unwrap().clips[0].muted);
    }

    #[test]
    fn only_a_move_leaves_a_clip_sounding_alike() {
        let then = UiClip::test_clip(0, 1_000);
        let mut now = then.clone();
        now.position = 500;
        assert!(sounds_alike(&then, &now));
        now.duration = 800;
        assert!(!sounds_alike(&then, &now));
    }

    #[test]
    fn a_clip_that_changed_meanwhile_is_left_alone() {
        let mut app = crate::app::test_support::app();
        let track = ProjectTrack::new(TrackId::new(), "Loop".into(), 0);
        let source = track.id;
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
        let clip = UiClip::test_clip(0, 1_000);
        Arc::make_mut(&mut app.state.arrangement.timeline)
            .ensure(source)
            .clips
            .push(clip.clone());
        let other_audio = Arc::new(DecodedAudio {
            channels: vec![vec![0.0; 10]],
            sample_rate: 44_100,
        });

        let nothing = Separated {
            files: Vec::new(),
            method: String::new(),
        };
        app.on_stems_separated(source, clip.id, &other_audio, Ok(nothing));

        assert_eq!(app.state.project_tracks.tracks.len(), 1);
        assert!(!app.state.find_track(source).unwrap().mute);
    }

    #[test]
    fn a_worker_that_cannot_run_is_reported_and_leaves_no_files() {
        let folder = tempfile::tempdir().unwrap();
        let heard = DecodedAudio {
            channels: vec![vec![0.1; 4_800]; 2],
            sample_rate: 48_000,
        };
        let missing = folder.path().join("no-such-worker");
        let result = run_stem_worker(
            &missing,
            Path::new("model.onnx"),
            &heard,
            folder.path(),
            &StemJob::default(),
        );
        assert!(result.is_err());
        assert!(!folder.path().join("model").exists());
    }

    #[test]
    fn a_cancelled_separation_changes_nothing_and_frees_the_next() {
        let mut app = crate::app::test_support::app();
        let track = ProjectTrack::new(TrackId::new(), "Loop".into(), 0);
        let source = track.id;
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
        let clip = UiClip::test_clip(0, 1_000);
        Arc::make_mut(&mut app.state.arrangement.timeline)
            .ensure(source)
            .clips
            .push(clip.clone());
        let job = Arc::new(StemJob::new(clip.name.clone()));
        app.stem_job = Some(Arc::clone(&job));
        // A second request waits for the first.
        let _ = app.separate_stems(source, clip.id);
        assert!(app.state.status_text.contains("being separated"));
        let _ = app.update(Message::CancelStems);
        assert!(job.cancelled());
        app.on_stems_separated(source, clip.id, &clip.audio, Err(CANCELLED.into()));
        assert!(app.stem_job.is_none());
        assert_eq!(app.state.project_tracks.tracks.len(), 1);
        assert!(app.state.status_text.contains("cancelled"));
        let _ = app.view();
    }

    #[test]
    fn the_built_in_separation_stops_and_reports_its_progress() {
        let heard = DecodedAudio {
            channels: vec![(0..48_000).map(|i| (i as f32 * 0.03).sin() * 0.3).collect(); 2],
            sample_rate: 48_000,
        };
        let job = StemJob::default();
        assert!(separate_built_in(&heard, &job).is_ok());
        assert_eq!(job.percent(), 100);
        let stopped = StemJob::default();
        stopped.cancel();
        assert_eq!(separate_built_in(&heard, &stopped).unwrap_err(), CANCELLED);
    }

    #[test]
    fn a_model_hears_each_pair_of_channels_and_every_stem_keeps_them_all() {
        let heard = DecodedAudio {
            channels: (0..3).map(|c| vec![c as f32; 100]).collect(),
            sample_rate: 48_000,
        };
        let mut parts = Vec::new();
        let stems = by_pairs(&heard, |part, from, share| {
            parts.push((part.channels.len(), from, share));
            // A stereo model: a mono part comes back in two channels, a
            // little short.
            let stem = DecodedAudio {
                channels: vec![part.channels[0][..90].to_vec(); 2],
                sample_rate: part.sample_rate,
            };
            Ok(std::array::from_fn(|_| stem.clone()))
        })
        .unwrap();
        assert_eq!(parts, vec![(2, 0.0, 0.5), (1, 0.5, 0.5)]);
        for stem in &stems {
            assert_eq!(stem.channels.len(), 3);
            assert!(stem.channels.iter().all(|channel| channel.len() == 100));
            assert_eq!(stem.channels[2][0], 2.0);
        }
    }

    #[test]
    #[ignore = "needs FONIQ_STEM_WORKER and FONIQ_TEST_MODEL"]
    fn the_real_worker_separates_for_foniq() {
        let worker = stem_worker().expect("build foniq-stem-worker first");
        let model = PathBuf::from(std::env::var("FONIQ_TEST_MODEL").unwrap());
        let folder = tempfile::tempdir().unwrap();
        let heard = DecodedAudio {
            channels: vec![
                (0..48_000).map(|i| (i as f32 * 0.03).sin() * 0.4).collect(),
                (0..48_000).map(|i| (i as f32 * 0.05).sin() * 0.4).collect(),
            ],
            sample_rate: 48_000,
        };
        let stems =
            run_stem_worker(&worker, &model, &heard, folder.path(), &StemJob::default()).unwrap();
        for stem in &stems {
            assert_eq!(stem.sample_rate, 48_000);
            assert_eq!(stem.channels.len(), 2);
            assert!(stem.num_frames().abs_diff(48_000) < 64);
            assert!((stem.channels[0][24_000] - heard.channels[0][24_000]).abs() < 0.03);
        }
        assert!(!folder.path().join("model").exists());
        println!("worker {} ok", worker.display());
    }
}
