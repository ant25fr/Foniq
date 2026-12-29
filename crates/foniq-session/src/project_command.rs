//! The commands that drive a project, as data, and the session that runs them.
//!
//! The same JSON a button would send: `{"command":"set_bpm","bpm":128}`.
//! Three kinds:
//!
//! * **edits** change the project and are undoable, one step each;
//! * **history** (`undo`, `redo`);
//! * **files** (`save`, `save_as`, `render`) leave the project as it is.
//!
//! A command that makes no sense (a track that is not there, a tempo that is
//! not a number) is an error and leaves the project as it was.
//! Tracks, clips, effects and notes are named by their position in the
//! project's lists, counted from 0, as a script reads them in `--info`.

use std::path::{Path, PathBuf};

use foniq_core::effect::{EffectInfo, EffectType};
use foniq_core::id::{ClipId, EffectId};
use foniq_core::melody_generator::{generate, scale_for, GeneratorKind, GeneratorSettings};
use foniq_core::midi::TrackKind;
use foniq_core::midi::{finite_beats, InstrumentKind, MidiNote, NoteClipInfo};
use foniq_core::track::TrackInfo;
use foniq_project::Project;
use serde::{Deserialize, Serialize};

use crate::reader::{open_project, OpenError, SourceFormat};
use crate::{HistoryCommand, HistoryOutcome, UndoHistory};

pub const MIN_BPM: f64 = 20.0;
pub const MAX_BPM: f64 = 999.0;
/// Most tracks a command can add: a script in a loop is not a way to exhaust memory.
pub const MAX_TRACKS: usize = 512;
pub const MAX_EFFECTS_PER_TRACK: usize = 64;
pub const MAX_NOTE_CLIPS: usize = 4096;
pub const MAX_NOTES_PER_CLIP: usize = 100_000;
/// The longest render a command asks for.
pub const MAX_RENDER_SECONDS: f64 = 3600.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum ProjectCommand {
    // History.
    Undo,
    Redo,
    // The project.
    SetName {
        name: String,
    },
    SetBpm {
        bpm: f64,
    },
    // Tracks.
    AddTrack {
        name: String,
    },
    /// A MIDI track with the subtractive synth, ready for note clips.
    AddMidiTrack {
        name: String,
    },
    RemoveTrack {
        index: usize,
    },
    RenameTrack {
        index: usize,
        name: String,
    },
    /// Linear gain, 0 to 4.
    SetTrackGain {
        index: usize,
        gain: f32,
    },
    /// 0 is left, 0.5 the middle, 1 right.
    SetTrackPan {
        index: usize,
        pan: f32,
    },
    SetTrackMute {
        index: usize,
        mute: bool,
    },
    SetTrackSolo {
        index: usize,
        solo: bool,
    },
    MoveTrack {
        from: usize,
        to: usize,
    },
    SetTrackInstrument {
        index: usize,
        instrument: InstrumentKind,
    },
    /// One control of the track's instrument, by its number in the instrument's
    /// parameter list. The instrument starts from its defaults if it has none yet.
    SetInstrumentParam {
        index: usize,
        param: usize,
        value: f32,
    },
    /// Makes the track a Sampler playing the audio file `path` (`.wav`, `.flac`,
    /// `.mp3`), tuned so that note `root_note` plays it as recorded. Its other
    /// controls start from their defaults and are set with
    /// `set_instrument_param`.
    SetSamplerSource {
        index: usize,
        path: PathBuf,
        root_note: u8,
    },
    /// Puts the audio file `path` on a pad of the track's Drum Rack, which
    /// plays it on note 36 + `pad` at `gain` (linear, 0 to 4). The track
    /// becomes a Drum Rack if it is not one.
    SetDrumPad {
        index: usize,
        pad: usize,
        path: PathBuf,
        gain: f32,
    },
    // Effects.
    AddEffect {
        index: usize,
        effect: EffectType,
    },
    RemoveEffect {
        index: usize,
        effect_index: usize,
    },
    SetEffectParam {
        index: usize,
        effect_index: usize,
        param: usize,
        value: f32,
    },
    SetEffectBypass {
        index: usize,
        effect_index: usize,
        bypass: bool,
    },
    // The master chain: the effects every track passes through last.
    AddMasterEffect {
        effect: EffectType,
    },
    SetMasterEffectParam {
        effect_index: usize,
        param: usize,
        value: f32,
    },
    // Note clips and notes; `clip` counts the Arrange's note clips.
    AddNoteClip {
        index: usize,
        name: String,
        position_beats: f64,
        duration_beats: f64,
    },
    RemoveNoteClip {
        clip: usize,
    },
    AddNote {
        clip: usize,
        pitch: u8,
        velocity: u8,
        start_beat: f64,
        duration_beats: f64,
    },
    RemoveNote {
        clip: usize,
        note: usize,
    },
    ClearNotes {
        clip: usize,
    },
    /// Replaces the clip's notes with a melody or a bass line in its scale
    /// (or the project's key). The same `seed` gives the same notes.
    GenerateNotes {
        clip: usize,
        kind: GeneratorKind,
        seed: u64,
    },
    // Files.
    /// Writes the project to the file it was opened from, or to `save_as`'s.
    Save,
    SaveAs {
        path: PathBuf,
    },
    /// Renders the Arrange (or its first `seconds`) to an audio file: `.wav`,
    /// `.flac` or `.mp3`.
    Render {
        path: PathBuf,
        seconds: Option<f64>,
    },
}

impl ProjectCommand {
    /// Whether the command changes the project, so it is one undo step.
    fn is_edit(&self) -> bool {
        !matches!(
            self,
            Self::Undo | Self::Redo | Self::Save | Self::SaveAs { .. } | Self::Render { .. }
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandError {
    /// The text is not a command.
    NotACommand(String),
    NoSuchTrack(usize),
    /// The track holds audio: it takes neither instrument nor notes.
    NotAMidiTrack(usize),
    NoSuchEffect(usize),
    NoSuchNoteClip(usize),
    NoSuchNote(usize),
    /// A number that is not finite or not in range.
    OutOfRange(&'static str),
    /// A list that is full.
    TooMany(&'static str),
    /// The tempo cannot move, for the reason given.
    TempoLocked(&'static str),
    /// There is nothing to undo or redo.
    NothingToDo,
    /// `save` of a project that was never given a file.
    NoFile,
    /// A file that could not be written, or an audio file type that is not one.
    File(String),
    /// The render could not be made.
    Render(String),
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotACommand(why) => write!(f, "not a project command: {why}"),
            Self::NoSuchTrack(index) => write!(f, "there is no track {index}"),
            Self::NotAMidiTrack(index) => write!(
                f,
                "track {index} is an audio track: only MIDI tracks take instruments and notes"
            ),
            Self::NoSuchEffect(index) => write!(f, "there is no effect {index}"),
            Self::NoSuchNoteClip(index) => write!(f, "there is no note clip {index}"),
            Self::NoSuchNote(index) => write!(f, "there is no note {index}"),
            Self::OutOfRange(what) => write!(f, "{what} is out of range"),
            Self::TooMany(what) => write!(f, "there are too many {what}"),
            Self::TempoLocked(why) => write!(f, "the tempo cannot change: {why}"),
            Self::NothingToDo => f.write_str("nothing to undo or redo"),
            Self::NoFile => f.write_str("the project has no file yet: use save_as"),
            Self::File(why) | Self::Render(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for CommandError {}

/// What a command did, for the one who sent it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Reply {
    pub name: String,
    pub bpm: f64,
    pub tracks: usize,
    pub note_clips: usize,
    pub can_undo: bool,
    pub can_redo: bool,
    pub dirty: bool,
    /// What a file command wrote or left out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// An open project, the history of the edits made to it and the file it
/// lives in.
#[derive(Debug, Default)]
pub struct ProjectSession {
    pub project: Project,
    history: UndoHistory<Project>,
    dirty: bool,
    path: Option<PathBuf>,
    format: Option<SourceFormat>,
    notes: Vec<String>,
}

impl ProjectSession {
    /// A new, empty, unsaved project.
    pub fn new(project: Project) -> Self {
        Self {
            project,
            ..Self::default()
        }
    }

    /// The project in `path`, in any format. A project from another program is
    /// a new project with no file of its own yet.
    pub fn open(path: &Path, sample_rate: u32) -> Result<Self, OpenError> {
        let opened = open_project(path, sample_rate)?;
        let foreign = opened.format.is_foreign();
        Ok(Self {
            project: opened.project,
            history: UndoHistory::default(),
            dirty: foreign,
            path: opened.container.clone(),
            format: Some(opened.format),
            notes: opened.notes,
        })
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn format(&self) -> Option<SourceFormat> {
        self.format
    }

    /// What opening the file left out, in words for the producer.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// Whether the project changed since it was opened or last saved.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Records that the project was written to disk by the caller, so it no
    /// longer counts as changed.
    pub fn mark_saved(&mut self) {
        self.dirty = false;
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Reads a command from JSON and runs it.
    pub fn apply_json(&mut self, json: &str) -> Result<Reply, CommandError> {
        let command = serde_json::from_str(json)
            .map_err(|error| CommandError::NotACommand(error.to_string()))?;
        self.apply(command)
    }

    pub fn apply(&mut self, command: ProjectCommand) -> Result<Reply, CommandError> {
        let mut detail = None;
        match command {
            ProjectCommand::Undo => self.step(HistoryCommand::Undo)?,
            ProjectCommand::Redo => self.step(HistoryCommand::Redo)?,
            ProjectCommand::Save => detail = Some(self.save(None)?),
            ProjectCommand::SaveAs { path } => detail = Some(self.save(Some(path))?),
            ProjectCommand::Render { path, seconds } => detail = Some(self.render(&path, seconds)?),
            edit => {
                debug_assert!(edit.is_edit());
                // Run on a copy: a refused command leaves nothing half done.
                let mut next = self.project.clone();
                edit_project(&mut next, edit)?;
                let before = std::mem::replace(&mut self.project, next);
                self.history.push_edit(before, None);
                self.dirty = true;
            }
        }
        Ok(self.reply(detail))
    }

    fn step(&mut self, command: HistoryCommand) -> Result<(), CommandError> {
        match self.history.run(command, self.project.clone()) {
            HistoryOutcome::Restored(project) => {
                self.project = project;
                self.dirty = true;
                Ok(())
            }
            HistoryOutcome::NothingToDo | HistoryOutcome::Busy => Err(CommandError::NothingToDo),
        }
    }

    /// Saves as a `.foniq` container, to `destination` or the file the project
    /// came from. A destination named for another kind of file is not written
    /// over: as in the interface, the project's extension is added to it.
    fn save(&mut self, destination: Option<PathBuf>) -> Result<String, CommandError> {
        let destination = destination
            .map(|path| {
                foniq_core::saved_file::with_file_extension(
                    path,
                    foniq_project_file::PROJECT_EXTENSION,
                    &foniq_project_file::OPENABLE_PROJECT_EXTENSIONS,
                )
            })
            .or_else(|| self.path.clone())
            .ok_or(CommandError::NoFile)?;
        // The version written over is kept, as the interface keeps it. A
        // project that cannot be backed up is still saved.
        let not_backed_up =
            foniq_project_file::backup::back_up(&destination, std::time::SystemTime::now()).err();
        let saved = foniq_project_file::project_format_v1::save_project_v1(
            &destination,
            self.path.as_deref(),
            self.project.clone(),
        )
        .map_err(|error| {
            CommandError::File(format!("cannot save {}: {error}", destination.display()))
        })?;
        // Saving settles the media: the project now names what the file holds.
        self.project = saved.project;
        self.path = Some(destination.clone());
        self.dirty = false;
        let mut detail = format!("saved {}", destination.display());
        if let Some(error) = not_backed_up {
            detail.push_str(&format!(" (the previous version was not kept: {error})"));
        }
        Ok(detail)
    }

    fn render(&self, path: &Path, seconds: Option<f64>) -> Result<String, CommandError> {
        use foniq_core::wav_depth::{ExportFormat, ExportSettings, WavBitDepth};
        if let Some(seconds) = seconds {
            if !(seconds.is_finite() && seconds > 0.0 && seconds <= MAX_RENDER_SECONDS) {
                return Err(CommandError::OutOfRange("the render length"));
            }
        }
        let format = ExportFormat::from_path(path).ok_or_else(|| {
            CommandError::File("the file name must end in .wav, .flac or .mp3".into())
        })?;
        // Without a length, the Arrange's own: past the limit it would ask
        // for more memory than the machine has.
        let whole = crate::player::arrange_end_samples(&self.project) as f64
            / f64::from(self.project.sample_rate.max(1));
        if seconds.is_none() && whole > MAX_RENDER_SECONDS {
            return Err(CommandError::OutOfRange("the render length"));
        }
        let rendered = crate::player::render_project(&self.project, self.path.as_deref(), seconds)
            .map_err(CommandError::Render)?;
        let settings = ExportSettings {
            depth: WavBitDepth::Int24,
            ..ExportSettings::default()
        };
        let title = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        foniq_audio_io::file_io::write_audio_file_dithered(
            path,
            &rendered.audio,
            format,
            settings,
            &title,
        )
        .map_err(|error| CommandError::File(format!("cannot write {}: {error}", path.display())))?;
        let frames = rendered.audio.channels.first().map_or(0, Vec::len);
        let mut detail = format!(
            "rendered {:.2} s to {}",
            frames as f64 / f64::from(rendered.audio.sample_rate.max(1)),
            path.display()
        );
        if !rendered.left_out.is_empty() {
            detail.push_str(&format!(" ({})", rendered.left_out.join(", ")));
        }
        Ok(detail)
    }

    fn reply(&self, detail: Option<String>) -> Reply {
        Reply {
            name: self.project.name.clone(),
            bpm: self.project.bpm,
            tracks: self.project.tracks.len(),
            note_clips: self.project.arrange.note_clips.len(),
            can_undo: self.history.can_undo(),
            can_redo: self.history.can_redo(),
            dirty: self.dirty,
            detail,
        }
    }
}

fn track(project: &mut Project, index: usize) -> Result<&mut TrackInfo, CommandError> {
    project
        .tracks
        .get_mut(index)
        .ok_or(CommandError::NoSuchTrack(index))
}

/// The track, if it is one that takes an instrument and note clips. The
/// engine plays an audio track's instrument in place of its clips.
fn midi_track(project: &mut Project, index: usize) -> Result<&mut TrackInfo, CommandError> {
    let found = track(project, index)?;
    if found.kind.is_midi() {
        Ok(found)
    } else {
        Err(CommandError::NotAMidiTrack(index))
    }
}

/// Writes one control of a built-in effect. Controls its saved list does not
/// reach keep the value they play at: their default.
fn set_effect_value(effect: &mut EffectInfo, param: usize, value: f32) -> Result<(), CommandError> {
    let descriptors = foniq_dsp::factory::param_descriptors(effect.effect_type);
    let descriptor = descriptors
        .get(param)
        .ok_or(CommandError::OutOfRange("the parameter number"))?;
    let value = within(value, descriptor.min, descriptor.max, "the parameter")?;
    while effect.params.len() <= param {
        let missing = descriptors[effect.params.len()].default;
        effect.params.push(missing);
    }
    effect.params[param] = value;
    Ok(())
}

fn note_clip(project: &mut Project, clip: usize) -> Result<&mut NoteClipInfo, CommandError> {
    project
        .arrange
        .note_clips
        .get_mut(clip)
        .ok_or(CommandError::NoSuchNoteClip(clip))
}

fn within(value: f32, low: f32, high: f32, what: &'static str) -> Result<f32, CommandError> {
    if value.is_finite() && (low..=high).contains(&value) {
        Ok(value)
    } else {
        Err(CommandError::OutOfRange(what))
    }
}

/// A time in beats, finite and within what a clip can reach.
fn beats(value: f64, what: &'static str) -> Result<f64, CommandError> {
    if value.is_finite() && value >= 0.0 {
        Ok(finite_beats(value))
    } else {
        Err(CommandError::OutOfRange(what))
    }
}

/// `path` if it is a file that is there: a sample that is missing would
/// play as silence, and the producer would not know why.
fn existing_audio_file(path: PathBuf) -> Result<PathBuf, CommandError> {
    if path.is_file() {
        Ok(path)
    } else {
        Err(CommandError::File(format!(
            "there is no audio file {}",
            path.display()
        )))
    }
}

/// Takes out everything that names a removed track, so that a saved project
/// holds no clip or route of a track that is gone.
fn forget_track(project: &mut Project, id: foniq_core::id::TrackId) {
    use foniq_core::track::{AudioInputRoute, InputMonitoring};
    project.armed_midi_track = project.armed_midi_track.filter(|armed| *armed != id);
    project.launcher_clips.retain(|clip| clip.track_id != id);
    project.launcher_tracks.retain(|track| track.track_id != id);
    for (_, timeline) in project.timelines_mut() {
        timeline.clips.retain(|clip| clip.track_id != id);
        timeline.note_clips.retain(|clip| clip.track_id != id);
        timeline.automation.retain(|lanes| lanes.track_id != id);
        timeline.take_lanes.retain(|lane| lane.track_id != id);
    }
    project
        .midi_mappings
        .retain(|mapping| mapping.track_id != id);
    project.pitch_view.retain(|(track, _)| *track != id);
    project.track_heights.retain(|(track, _)| *track != id);
    project.removed_channel_eqs.retain(|track| *track != id);
    for track in &mut project.tracks {
        if track.audio_input_route.resample_source() == Some(id) {
            track.audio_input_route = AudioInputRoute::default();
            track.input_monitoring = InputMonitoring::Off;
        }
        if track.midi_from.map(foniq_core::midi_from::MidiFrom::source) == Some(id) {
            track.midi_from = None;
        }
    }
    let channels = project.tracks.iter_mut().chain(&mut project.buses);
    for channel in channels.chain(&mut project.master) {
        for effect in &mut channel.effects {
            effect
                .sidechains
                .retain(|assignment| assignment.source != id);
        }
    }
}

/// Keeps the warped clips on their beats as the tempo moves to `bpm`, as the
/// interface does: each starts on the same beat, and its stretch and the
/// geometry counted in stretched samples are made for the new tempo.
fn follow_tempo(project: &mut Project, bpm: f64) {
    let old_bpm = project.bpm;
    let scaled = |frames: u64, ratio: f64| (frames as f64 * ratio).round() as u64;
    let timelines = project.timelines_mut();
    for clip in timelines.flat_map(|(_, timeline)| &mut timeline.clips) {
        let (true, Some(stretched_for)) = (clip.warped, clip.warped_to_bpm) else {
            continue;
        };
        let ratio = stretched_for / bpm;
        if clip.original_bpm.is_none() || !(ratio.is_finite() && ratio > 0.0) {
            continue;
        }
        clip.position = scaled(clip.position, old_bpm / bpm);
        let duration = scaled(clip.duration, ratio).max(1);
        clip.fades = clip.fades.scaled(clip.duration, duration);
        clip.duration = duration;
        clip.source_offset = scaled(clip.source_offset, ratio);
        clip.start_marker = clip.start_marker.map(|at| scaled(at, ratio));
        clip.loop_start = scaled(clip.loop_start, ratio);
        clip.loop_end = scaled(clip.loop_end, ratio);
        clip.warp_markers
            .scale_frames(ratio, ratio, u64::MAX, duration);
        clip.transient_markers.scale_source_frames(ratio, u64::MAX);
        clip.warped_to_bpm = Some(bpm);
    }
}

fn edit_project(project: &mut Project, command: ProjectCommand) -> Result<(), CommandError> {
    match command {
        ProjectCommand::Undo
        | ProjectCommand::Redo
        | ProjectCommand::Save
        | ProjectCommand::SaveAs { .. }
        | ProjectCommand::Render { .. } => {}
        ProjectCommand::SetName { name } => project.name = name,
        ProjectCommand::SetBpm { bpm } => {
            if !(bpm.is_finite() && (MIN_BPM..=MAX_BPM).contains(&bpm)) {
                return Err(CommandError::OutOfRange("the tempo"));
            }
            // As in the interface: a frozen track was rendered at this tempo,
            // and a tempo lane decides it over the project's.
            if project
                .tracks
                .iter()
                .any(|track| track.frozen_clip.is_some())
            {
                return Err(CommandError::TempoLocked("a track is frozen"));
            }
            let automated = project.arrange.automation.iter().any(|saved| {
                saved.track_id == foniq_core::id::TrackId::MASTER
                    && foniq_core::tempo::tempo_lane(&saved.lanes).is_some()
            });
            if automated {
                return Err(CommandError::TempoLocked("it is automated"));
            }
            follow_tempo(project, bpm);
            project.bpm = bpm;
        }
        ProjectCommand::AddTrack { name } => {
            if project.tracks.len() >= MAX_TRACKS {
                return Err(CommandError::TooMany("tracks"));
            }
            project.tracks.push(TrackInfo::new(name));
        }
        ProjectCommand::AddMidiTrack { name } => {
            if project.tracks.len() >= MAX_TRACKS {
                return Err(CommandError::TooMany("tracks"));
            }
            let mut track = TrackInfo::new(name);
            track.kind = TrackKind::Midi;
            track.instrument = Some(InstrumentKind::SubtractiveSynth);
            project.tracks.push(track);
        }
        ProjectCommand::RemoveTrack { index } => {
            let id = track(project, index)?.id;
            project.tracks.remove(index);
            forget_track(project, id);
        }
        ProjectCommand::RenameTrack { index, name } => track(project, index)?.name = name,
        ProjectCommand::SetTrackGain { index, gain } => {
            track(project, index)?.gain = within(gain, 0.0, 4.0, "the gain")?;
        }
        ProjectCommand::SetTrackPan { index, pan } => {
            track(project, index)?.pan = within(pan, 0.0, 1.0, "the pan")?;
        }
        ProjectCommand::SetTrackMute { index, mute } => track(project, index)?.mute = mute,
        ProjectCommand::SetTrackSolo { index, solo } => track(project, index)?.solo = solo,
        ProjectCommand::MoveTrack { from, to } => {
            track(project, from)?;
            if to >= project.tracks.len() {
                return Err(CommandError::NoSuchTrack(to));
            }
            let moved = project.tracks.remove(from);
            project.tracks.insert(to, moved);
        }
        ProjectCommand::SetTrackInstrument { index, instrument } => {
            let track = midi_track(project, index)?;
            track.instrument = Some(instrument);
            // The new instrument starts from its own defaults, and takes the
            // place of a plugin, which would otherwise load over it.
            track.native_instrument = None;
            track.plugin_instrument = None;
        }
        ProjectCommand::SetInstrumentParam {
            index,
            param,
            value,
        } => {
            use foniq_core::track::InstrumentStateInfo as State;
            let track = track(project, index)?;
            let kind = track
                .instrument
                .ok_or(CommandError::OutOfRange("the instrument"))?;
            let descriptors = foniq_instruments::descriptors_for(kind);
            let descriptor = descriptors
                .get(param)
                .ok_or(CommandError::OutOfRange("the parameter number"))?;
            let value = within(value, descriptor.min, descriptor.max, "the parameter")?;
            if track.native_instrument.is_none() {
                let defaults: Vec<f32> = descriptors.iter().map(|d| d.default).collect();
                track.native_instrument = Some(match kind {
                    InstrumentKind::SubtractiveSynth => {
                        State::SubtractiveSynth { params: defaults }
                    }
                    InstrumentKind::WavetableSynth => State::WavetableSynth { params: defaults },
                    InstrumentKind::FmSynth => State::FmSynth { params: defaults },
                    InstrumentKind::PluckedString => State::PluckedString { params: defaults },
                    InstrumentKind::AnalogDrums => State::AnalogDrums { params: defaults },
                    InstrumentKind::Mallets => State::Mallets { params: defaults },
                    InstrumentKind::HybridSynth => State::HybridSynth {
                        params: defaults,
                        table: None,
                    },
                    InstrumentKind::GranularSynth => State::GranularSynth { params: defaults },
                    InstrumentKind::Sampler => State::Sampler {
                        params: defaults,
                        source: None,
                        zones: Vec::new(),
                        cuts: None,
                    },
                    _ => return Err(CommandError::OutOfRange("the instrument")),
                });
            }
            let params = match track.native_instrument.as_mut() {
                Some(
                    State::SubtractiveSynth { params }
                    | State::WavetableSynth { params }
                    | State::FmSynth { params }
                    | State::PluckedString { params }
                    | State::AnalogDrums { params }
                    | State::Mallets { params }
                    | State::HybridSynth { params, .. }
                    | State::GranularSynth { params }
                    | State::Sampler { params, .. },
                ) => params,
                _ => return Err(CommandError::OutOfRange("the instrument")),
            };
            if params.len() < descriptors.len() {
                let missing = descriptors[params.len()..].iter().map(|d| d.default);
                params.extend(missing);
            }
            params[param] = value;
        }
        ProjectCommand::SetSamplerSource {
            index,
            path,
            root_note,
        } => {
            use foniq_core::track::{InstrumentStateInfo as State, MediaSourceRef};
            if root_note > 127 {
                return Err(CommandError::OutOfRange("the root note"));
            }
            let path = existing_audio_file(path)?;
            let track = midi_track(project, index)?;
            let mut params = foniq_instruments::sampler::default_params().to_vec();
            params[foniq_instruments::sampler_params::param::ROOT_NOTE] = f32::from(root_note);
            track.instrument = Some(InstrumentKind::Sampler);
            track.plugin_instrument = None;
            track.native_instrument = Some(State::Sampler {
                params,
                source: Some(MediaSourceRef::LocalFile { path }),
                zones: Vec::new(),
                cuts: None,
            });
        }
        ProjectCommand::SetDrumPad {
            index,
            pad,
            path,
            gain,
        } => {
            use foniq_core::track::{
                DrumPadState, InstrumentStateInfo as State, MediaSourceRef, DRUM_RACK_PAD_COUNT,
            };
            if pad >= DRUM_RACK_PAD_COUNT {
                return Err(CommandError::OutOfRange("the pad number"));
            }
            let gain = within(gain, 0.0, 4.0, "the gain")?;
            let path = existing_audio_file(path)?;
            let track = midi_track(project, index)?;
            track.instrument = Some(InstrumentKind::DrumRack);
            track.plugin_instrument = None;
            if !matches!(track.native_instrument, Some(State::DrumRack { .. })) {
                track.native_instrument = Some(State::DrumRack {
                    pads: vec![DrumPadState::default(); DRUM_RACK_PAD_COUNT],
                });
            }
            if let Some(State::DrumRack { pads }) = track.native_instrument.as_mut() {
                if pads.len() < DRUM_RACK_PAD_COUNT {
                    pads.resize(DRUM_RACK_PAD_COUNT, DrumPadState::default());
                }
                pads[pad].source = Some(MediaSourceRef::LocalFile { path });
                pads[pad].gain = gain;
            }
        }
        ProjectCommand::AddMasterEffect { effect } => {
            // The engine finds the master by its own id.
            let master = project.master.get_or_insert_with(|| {
                let mut master = TrackInfo::new("Master");
                master.id = foniq_core::id::TrackId::MASTER;
                master
            });
            if master.effects.len() >= MAX_EFFECTS_PER_TRACK {
                return Err(CommandError::TooMany("effects on the master"));
            }
            let params = foniq_dsp::factory::param_descriptors(effect)
                .iter()
                .map(|descriptor| descriptor.default)
                .collect();
            master.effects.push(EffectInfo {
                id: EffectId::new(),
                effect_type: effect,
                bypass: false,
                params,
                plugin: None,
                sidechains: Vec::new(),
                inactive_sidechains: Default::default(),
                rack: None,
                grid: None,
            });
        }
        ProjectCommand::SetMasterEffectParam {
            effect_index,
            param,
            value,
        } => {
            let effect = project
                .master
                .as_mut()
                .and_then(|master| master.effects.get_mut(effect_index))
                .ok_or(CommandError::NoSuchEffect(effect_index))?;
            set_effect_value(effect, param, value)?;
        }
        ProjectCommand::AddEffect { index, effect } => {
            let track = track(project, index)?;
            if track.effects.len() >= MAX_EFFECTS_PER_TRACK {
                return Err(CommandError::TooMany("effects on the track"));
            }
            let params = foniq_dsp::factory::param_descriptors(effect)
                .iter()
                .map(|descriptor| descriptor.default)
                .collect();
            track.effects.push(EffectInfo {
                id: EffectId::new(),
                effect_type: effect,
                bypass: false,
                params,
                plugin: None,
                sidechains: Vec::new(),
                inactive_sidechains: Default::default(),
                rack: None,
                grid: None,
            });
        }
        ProjectCommand::RemoveEffect {
            index,
            effect_index,
        } => {
            let effects = &mut track(project, index)?.effects;
            if effect_index >= effects.len() {
                return Err(CommandError::NoSuchEffect(effect_index));
            }
            effects.remove(effect_index);
        }
        ProjectCommand::SetEffectParam {
            index,
            effect_index,
            param,
            value,
        } => {
            let effect = track(project, index)?
                .effects
                .get_mut(effect_index)
                .ok_or(CommandError::NoSuchEffect(effect_index))?;
            set_effect_value(effect, param, value)?;
        }
        ProjectCommand::SetEffectBypass {
            index,
            effect_index,
            bypass,
        } => {
            track(project, index)?
                .effects
                .get_mut(effect_index)
                .ok_or(CommandError::NoSuchEffect(effect_index))?
                .bypass = bypass;
        }
        ProjectCommand::AddNoteClip {
            index,
            name,
            position_beats,
            duration_beats,
        } => {
            let track_id = midi_track(project, index)?.id;
            if project.arrange.note_clips.len() >= MAX_NOTE_CLIPS {
                return Err(CommandError::TooMany("note clips"));
            }
            let position = beats(position_beats, "the position")?;
            let duration = beats(duration_beats, "the length")?;
            if duration <= 0.0 {
                return Err(CommandError::OutOfRange("the length"));
            }
            project.arrange.note_clips.push(NoteClipInfo {
                id: ClipId::new(),
                track_id,
                name,
                position_beats: position,
                duration_beats: duration,
                notes: Vec::new(),
                controllers: Vec::new(),
                start_marker_beats: None,
                loop_enabled: false,
                loop_start_beats: 0.0,
                loop_end_beats: 0.0,
                groove_grid: Default::default(),
                scale: None,
                muted: false,
                color_index: None,
            });
        }
        ProjectCommand::RemoveNoteClip { clip } => {
            note_clip(project, clip)?;
            project.arrange.note_clips.remove(clip);
        }
        ProjectCommand::AddNote {
            clip,
            pitch,
            velocity,
            start_beat,
            duration_beats,
        } => {
            if pitch > 127 || !(1..=127).contains(&velocity) {
                return Err(CommandError::OutOfRange("the pitch or the velocity"));
            }
            let start = beats(start_beat, "the start")?;
            let duration = beats(duration_beats, "the length")?;
            if duration <= 0.0 {
                return Err(CommandError::OutOfRange("the length"));
            }
            let clip = note_clip(project, clip)?;
            if clip.notes.len() >= MAX_NOTES_PER_CLIP {
                return Err(CommandError::TooMany("notes in the clip"));
            }
            clip.notes.push(MidiNote {
                pitch,
                velocity,
                start_beat: start,
                duration_beats: duration,
                play: Default::default(),
            });
            clip.notes
                .sort_by(|a, b| a.start_beat.total_cmp(&b.start_beat));
        }
        ProjectCommand::RemoveNote { clip, note } => {
            let clip = note_clip(project, clip)?;
            if note >= clip.notes.len() {
                return Err(CommandError::NoSuchNote(note));
            }
            clip.notes.remove(note);
        }
        ProjectCommand::ClearNotes { clip } => note_clip(project, clip)?.notes.clear(),
        ProjectCommand::GenerateNotes { clip, kind, seed } => {
            let key = project.key;
            let meter = project.time_signatures;
            let clip = note_clip(project, clip)?;
            clip.notes = generate(&GeneratorSettings {
                kind,
                scale: scale_for(clip.scale, key),
                length_beats: clip.duration_beats,
                bar_beats: meter.bar_length_at(clip.position_beats),
                density: 0.55,
                seed,
            });
        }
    }
    Ok(())
}
