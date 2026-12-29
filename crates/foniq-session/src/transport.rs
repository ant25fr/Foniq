//! The transport: a project playing live through the engine.
//!
//! A [`Transport`] makes the engine of a project with the preparation the
//! offline render uses, so what plays is what bounces. It is driven by
//! commands (`play`, `stop`, `seek`, `loop`, `metronome`) and tells where the
//! playhead is. The engine runs in one of two ways:
//!
//! * **on a sound device** ([`Transport::open_device`]): the audio callback
//!   runs it; the transport sends commands and reads the playhead;
//! * **by hand** ([`Transport::pump`]): the caller asks for blocks of audio, as
//!   a test or a program with its own output does. No device is needed.
//!
//! Nothing here blocks the audio thread: commands go through the engine's
//! lock-free ring, and a full ring is an error, not a wait.

use std::path::Path;

use foniq_audio_io::audio_host::{AudioBackend, AudioHost};
use foniq_audio_io::audio_stream::AudioOutputStream;
use foniq_engine::commands::EngineCommand;
use foniq_engine::engine::{AudioEngine, AudioProcessBlock};
use foniq_engine::events::EngineEvent;
use foniq_project::Project;
use serde::{Deserialize, Serialize};

const BLOCK_FRAMES: usize = 512;
const CHANNELS: usize = 2;
/// The longest stretch `pump` renders in one call: about ten minutes.
const MAX_PUMP_FRAMES: usize = 48_000 * 600;
/// Furthest beat a seek or a loop reaches: 4096 bars.
const MAX_BEATS: f64 = 16_384.0;

/// A step on the transport. JSON form: `{"command":"seek","beats":16}`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum TransportCommand {
    Play,
    Stop,
    /// Moves the playhead, playing or not.
    Seek {
        beats: f64,
    },
    /// Plays the stretch from `start` to `end` over and over.
    SetLoop {
        start: f64,
        end: f64,
    },
    ClearLoop,
    Metronome {
        on: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    /// The text is not a transport command.
    NotACommand(String),
    /// A number that is not finite or not in range.
    OutOfRange(&'static str),
    /// The engine's command ring is full: try again.
    Busy,
    /// The project could not be made into an engine.
    Prepare(String),
    /// The sound device could not be used.
    Device(String),
    /// `pump` on a transport the sound device runs.
    NotByHand,
}

impl std::fmt::Display for TransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotACommand(why) => write!(f, "not a transport command: {why}"),
            Self::OutOfRange(what) => write!(f, "{what} is out of range"),
            Self::Busy => f.write_str("the engine is busy: try again"),
            Self::Prepare(why) | Self::Device(why) => f.write_str(why),
            Self::NotByHand => f.write_str("the sound device runs this transport"),
        }
    }
}

impl std::error::Error for TransportError {}

/// Where the playhead is and what it does.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TransportState {
    pub playing: bool,
    pub position_beats: f64,
    pub position_seconds: f64,
    pub looping: bool,
    pub metronome: bool,
}

enum Driver {
    /// The engine waits for `pump` or `open_device`.
    Held(Box<AudioEngine>),
    Device(Box<AudioOutputStream>),
}

impl std::fmt::Debug for Transport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Transport")
            .field("sample_rate", &self.sample_rate)
            .field("playing", &self.playing)
            .field("position", &self.position)
            .finish_non_exhaustive()
    }
}

pub struct Transport {
    driver: Option<Driver>,
    commands: rtrb::Producer<EngineCommand>,
    events: rtrb::Consumer<EngineEvent>,
    sample_rate: u32,
    bpm: f64,
    playing: bool,
    position: u64,
    looping: bool,
    /// The loop, in samples, to set again on a new engine.
    loop_region: (u64, u64),
    metronome: bool,
    warnings: Vec<String>,
}

impl Transport {
    /// The engine of `project`, read from `path` when it is a file, at
    /// `sample_rate`. Reads media, so call it off any interface thread.
    /// Third party plugins stay unloaded and are named in [`Self::warnings`].
    pub fn new(
        project: &Project,
        path: Option<&Path>,
        sample_rate: u32,
    ) -> Result<Self, TransportError> {
        if !(8_000..=384_000).contains(&sample_rate) {
            return Err(TransportError::OutOfRange("the sample rate"));
        }
        let (live, warnings, bpm) = engine_of(project, path, sample_rate)?;
        Ok(Self {
            driver: Some(Driver::Held(Box::new(live.engine))),
            commands: live.commands,
            events: live.events,
            sample_rate,
            bpm,
            playing: false,
            position: 0,
            looping: false,
            loop_region: (0, 0),
            metronome: false,
            warnings,
        })
    }

    /// The sample rate the default sound device runs at: a transport for that
    /// device is made at this rate.
    pub fn default_device_rate() -> Result<u32, TransportError> {
        let host = AudioHost::new(AudioBackend::System)
            .map_err(|error| TransportError::Device(error.to_string()))?;
        host.default_output_config()
            .map(|config| config.sample_rate().0)
            .map_err(|error| TransportError::Device(error.to_string()))
    }

    /// What the preparation left out, in words for the producer.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Hands the engine to the default sound device, which runs it from now on.
    /// The device must run at this transport's sample rate (see
    /// [`Self::default_device_rate`]); otherwise nothing changes.
    pub fn open_device(&mut self, buffer_frames: Option<u32>) -> Result<(), TransportError> {
        let rate = Self::default_device_rate()?;
        if rate != self.sample_rate {
            return Err(TransportError::Device(format!(
                "the sound device runs at {rate} Hz and this transport at {} Hz",
                self.sample_rate
            )));
        }
        let Some(Driver::Held(engine)) = self.driver.take() else {
            return Err(TransportError::NotByHand);
        };
        match AudioOutputStream::open(*engine, buffer_frames) {
            Ok(stream) => {
                self.driver = Some(Driver::Device(Box::new(stream)));
                Ok(())
            }
            // The engine went into the stream that failed: this transport can
            // no longer play.
            Err(error) => Err(TransportError::Device(error.to_string())),
        }
    }

    /// Whether a sound device runs the engine.
    pub fn has_device(&self) -> bool {
        matches!(self.driver, Some(Driver::Device(_)))
    }

    /// Dropouts the sound device reported since it opened.
    pub fn dropouts(&self) -> u32 {
        match &self.driver {
            Some(Driver::Device(stream)) => stream.dropouts(),
            _ => 0,
        }
    }

    fn push(&mut self, command: EngineCommand) -> Result<(), TransportError> {
        self.commands
            .push(command)
            .map_err(|_| TransportError::Busy)
    }

    fn samples_of(&self, beats: f64, what: &'static str) -> Result<u64, TransportError> {
        if !(beats.is_finite() && (0.0..=MAX_BEATS).contains(&beats)) {
            return Err(TransportError::OutOfRange(what));
        }
        Ok((beats * 60.0 / self.bpm * f64::from(self.sample_rate)).round() as u64)
    }

    pub fn apply_json(&mut self, json: &str) -> Result<TransportState, TransportError> {
        let command = serde_json::from_str(json)
            .map_err(|error| TransportError::NotACommand(error.to_string()))?;
        self.apply(command)
    }

    pub fn apply(&mut self, command: TransportCommand) -> Result<TransportState, TransportError> {
        match command {
            TransportCommand::Play => {
                self.push(EngineCommand::Play)?;
                self.playing = true;
            }
            TransportCommand::Stop => {
                self.push(EngineCommand::Stop)?;
                self.playing = false;
            }
            TransportCommand::Seek { beats } => {
                let position = self.samples_of(beats, "the position")?;
                self.push(EngineCommand::Seek(position))?;
                self.position = position;
            }
            TransportCommand::SetLoop { start, end } => {
                let (start_samples, end_samples) = (
                    self.samples_of(start, "the loop start")?,
                    self.samples_of(end, "the loop end")?,
                );
                if end_samples <= start_samples {
                    return Err(TransportError::OutOfRange("the loop length"));
                }
                self.push(EngineCommand::SetArrangementLoopRegion {
                    start: start_samples,
                    end: end_samples,
                })?;
                self.push(EngineCommand::SetArrangementLoop(true))?;
                self.looping = true;
                self.loop_region = (start_samples, end_samples);
            }
            TransportCommand::ClearLoop => {
                self.push(EngineCommand::SetArrangementLoop(false))?;
                self.looping = false;
            }
            TransportCommand::Metronome { on } => {
                self.push(EngineCommand::SetMetronome(on))?;
                self.metronome = on;
            }
        }
        Ok(self.state())
    }

    /// Takes in what the engine reported: where the playhead is. Retired
    /// buffers the engine hands back are dropped here, off the audio thread.
    pub fn poll(&mut self) {
        while let Ok(event) = self.events.pop() {
            if let EngineEvent::PlaybackPosition(position) = event {
                self.position = position;
            }
        }
    }

    pub fn state(&mut self) -> TransportState {
        self.poll();
        let seconds = self.position as f64 / f64::from(self.sample_rate);
        TransportState {
            playing: self.playing,
            position_beats: seconds * self.bpm / 60.0,
            position_seconds: seconds,
            looping: self.looping,
            metronome: self.metronome,
        }
    }

    /// Runs the engine by hand for `frames` frames and returns the interleaved
    /// stereo audio it made. For a transport no sound device runs.
    pub fn pump(&mut self, frames: usize) -> Result<Vec<f32>, TransportError> {
        if frames > MAX_PUMP_FRAMES {
            return Err(TransportError::OutOfRange("the length to pump"));
        }
        let Some(Driver::Held(engine)) = self.driver.as_mut() else {
            return Err(TransportError::NotByHand);
        };
        let mut audio = vec![0.0f32; frames * CHANNELS];
        for block in audio.chunks_mut(BLOCK_FRAMES * CHANNELS) {
            engine.process_block(AudioProcessBlock::new(block, CHANNELS));
        }
        self.poll();
        Ok(audio)
    }
}

/// The engine of `project` at `sample_rate`: what it left out, and its tempo.
fn engine_of(
    project: &Project,
    path: Option<&Path>,
    sample_rate: u32,
) -> Result<(foniq_engine::render::LiveProject, Vec<String>, f64), TransportError> {
    let mut project = project.clone();
    project.convert_sample_rate(sample_rate);
    let (request, mut warnings) = crate::player::prepare_request(&project, path, None)
        .or_else(|why| {
            // An empty Arrange still plays: the engine is made from an empty
            // request, ready for what is added.
            if why.starts_with("Nothing in Arrange") {
                crate::player::empty_request(&project).ok_or(why)
            } else {
                Err(why)
            }
        })
        .map_err(TransportError::Prepare)?;
    let mut live = foniq_engine::render::live_project(&request).map_err(TransportError::Prepare)?;
    warnings.append(&mut live.warnings);
    Ok((live, warnings, project.bpm))
}

impl Transport {
    /// Sends one engine command: a change that needs no new engine.
    pub fn send(&mut self, command: EngineCommand) -> Result<(), TransportError> {
        self.push(command)
    }

    /// Changes the tempo of the engine and of the beats this transport reports.
    pub fn set_tempo(&mut self, bpm: f64) -> Result<(), TransportError> {
        if !(bpm.is_finite() && bpm > 0.0) {
            return Err(TransportError::OutOfRange("the tempo"));
        }
        self.poll();
        // The loop and a stopped playhead are kept in samples here, and stay
        // on their beats. A playing one is moved by the engine.
        let ratio = self.bpm / bpm;
        let moved = |at: u64| (at as f64 * ratio).round() as u64;
        self.push(EngineCommand::SetBpm(bpm))?;
        self.bpm = bpm;
        self.loop_region = (moved(self.loop_region.0), moved(self.loop_region.1));
        if self.looping {
            self.push(EngineCommand::SetArrangementLoopRegion {
                start: self.loop_region.0,
                end: self.loop_region.1,
            })?;
        }
        if !self.playing {
            self.position = moved(self.position);
            self.push(EngineCommand::Seek(self.position))?;
        }
        Ok(())
    }

    /// Makes the engine again from `project` and puts it in the place of the
    /// old one, keeping the playhead, the loop, the metronome and whether it
    /// plays. For an edit no single command carries (a track added, a clip
    /// moved, an undo). Reads media, so it takes the time the project takes to
    /// load; a sound device hears one silent block at the swap.
    ///
    /// If the project cannot be made into an engine, nothing changes.
    pub fn rebuild(
        &mut self,
        project: &Project,
        path: Option<&Path>,
    ) -> Result<(), TransportError> {
        self.poll();
        let (mut live, warnings, bpm) = engine_of(project, path, self.sample_rate)?;
        // The playhead and the loop stay on their beats at a restored tempo.
        let ratio = self.bpm / bpm;
        let moved = |at: u64| (at as f64 * ratio).round() as u64;
        let position = moved(self.position);
        let loop_region = (moved(self.loop_region.0), moved(self.loop_region.1));
        let restore = |commands: &mut rtrb::Producer<EngineCommand>, this: &Self| {
            let mut all = vec![EngineCommand::Seek(position)];
            if this.looping {
                all.push(EngineCommand::SetArrangementLoopRegion {
                    start: loop_region.0,
                    end: loop_region.1,
                });
                all.push(EngineCommand::SetArrangementLoop(true));
            }
            if this.metronome {
                all.push(EngineCommand::SetMetronome(true));
            }
            if this.playing {
                all.push(EngineCommand::Play);
            }
            all.into_iter()
                .try_for_each(|command| commands.push(command).map_err(|_| TransportError::Busy))
        };
        restore(&mut live.commands, self)?;
        match self.driver.as_mut() {
            Some(Driver::Held(engine)) => **engine = live.engine,
            Some(Driver::Device(stream)) => drop(stream.replace_engine(live.engine)),
            None => return Err(TransportError::Device("the transport has no engine".into())),
        }
        self.commands = live.commands;
        self.events = live.events;
        self.bpm = bpm;
        self.position = position;
        self.loop_region = loop_region;
        self.warnings = warnings;
        Ok(())
    }
}
