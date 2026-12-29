//! What FONIQ sends to hardware to keep it in time: MIDI clock, start, stop and
//! song position, and MIDI time code (MTC).
//!
//! Pure and allocation-free, so the audio thread can run it: [`MidiSync`] is
//! given each block's span on the timeline and reports the messages that fall
//! inside it, each at a frame offset. Where they go is not its business.
//!
//! The span is given in beats and in seconds, both at the block's two ends,
//! because under an automated tempo the two no longer follow each other
//! linearly across a project, only across one block.

use serde::{Deserialize, Serialize};

/// MIDI clock runs at 24 pulses per quarter note.
pub const CLOCKS_PER_BEAT: f64 = 24.0;
/// A song position unit is a sixteenth note, four to the beat.
pub const SONG_POSITIONS_PER_BEAT: f64 = 4.0;
/// Four quarter-frame messages per time code frame.
pub const QUARTER_FRAMES_PER_FRAME: f64 = 4.0;
/// The most bytes one message takes (a full-frame system exclusive).
pub const MAX_MESSAGE_BYTES: usize = 10;

/// The frame rates MTC can carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimecodeRate {
    Fps24,
    Fps25,
    /// 29.97 frames per second, with the frame numbers dropped that keep the
    /// label close to the clock on the wall.
    Fps2997Drop,
    Fps30,
}

impl TimecodeRate {
    pub const ALL: [TimecodeRate; 4] = [
        TimecodeRate::Fps24,
        TimecodeRate::Fps25,
        TimecodeRate::Fps2997Drop,
        TimecodeRate::Fps30,
    ];

    /// Real frames per second.
    pub fn frames_per_second(self) -> f64 {
        match self {
            Self::Fps24 => 24.0,
            Self::Fps25 => 25.0,
            Self::Fps2997Drop => 30_000.0 / 1001.0,
            Self::Fps30 => 30.0,
        }
    }

    /// The frame numbers counted in one labelled second.
    fn nominal(self) -> u64 {
        match self {
            Self::Fps24 => 24,
            Self::Fps25 => 25,
            Self::Fps2997Drop | Self::Fps30 => 30,
        }
    }

    /// The two bits the MTC messages carry.
    pub fn code(self) -> u8 {
        match self {
            Self::Fps24 => 0,
            Self::Fps25 => 1,
            Self::Fps2997Drop => 2,
            Self::Fps30 => 3,
        }
    }

    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Fps24),
            1 => Some(Self::Fps25),
            2 => Some(Self::Fps2997Drop),
            3 => Some(Self::Fps30),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Fps24 => "24 fps",
            Self::Fps25 => "25 fps",
            Self::Fps2997Drop => "29.97 fps drop",
            Self::Fps30 => "30 fps",
        }
    }
}

/// A position as hours, minutes, seconds and frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timecode {
    pub hours: u8,
    pub minutes: u8,
    pub seconds: u8,
    pub frames: u8,
}

/// The label of frame number `total` counted from zero, wrapping at 24 hours.
pub fn timecode_from_frames(total: u64, rate: TimecodeRate) -> Timecode {
    let nominal = rate.nominal();
    let labelled = if rate == TimecodeRate::Fps2997Drop {
        // Two frame numbers are skipped at the start of every minute, except
        // each tenth: 17 982 real frames make ten minutes.
        let ten_minutes = total / 17_982;
        let rest = total % 17_982;
        if rest < 2 {
            total + 18 * ten_minutes
        } else {
            total + 18 * ten_minutes + 2 * ((rest - 2) / 1_798)
        }
    } else {
        total
    };
    Timecode {
        frames: (labelled % nominal) as u8,
        seconds: ((labelled / nominal) % 60) as u8,
        minutes: ((labelled / (nominal * 60)) % 60) as u8,
        hours: ((labelled / (nominal * 3600)) % 24) as u8,
    }
}

/// Which message, with what it says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncMessage {
    Clock,
    Start,
    Continue,
    Stop,
    /// In sixteenth notes from the start, 14 bits.
    SongPosition(u16),
    /// One of the eight pieces of a time code, as the data byte sent.
    QuarterFrame(u8),
    /// The whole time code at once, sent when playback starts or jumps.
    FullFrame(Timecode, TimecodeRate),
}

impl SyncMessage {
    /// Writes the bytes into `out` and returns how many.
    pub fn encode(self, out: &mut [u8; MAX_MESSAGE_BYTES]) -> usize {
        match self {
            Self::Clock => {
                out[0] = 0xF8;
                1
            }
            Self::Start => {
                out[0] = 0xFA;
                1
            }
            Self::Continue => {
                out[0] = 0xFB;
                1
            }
            Self::Stop => {
                out[0] = 0xFC;
                1
            }
            Self::SongPosition(position) => {
                out[0] = 0xF2;
                out[1] = (position & 0x7F) as u8;
                out[2] = ((position >> 7) & 0x7F) as u8;
                3
            }
            Self::QuarterFrame(data) => {
                out[0] = 0xF1;
                out[1] = data & 0x7F;
                2
            }
            Self::FullFrame(time, rate) => {
                out[..5].copy_from_slice(&[0xF0, 0x7F, 0x7F, 0x01, 0x01]);
                out[5] = (rate.code() << 5) | time.hours;
                out[6] = time.minutes;
                out[7] = time.seconds;
                out[8] = time.frames;
                out[9] = 0xF7;
                10
            }
        }
    }
}

/// A message and the frame of its block it belongs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncEvent {
    pub frame: u32,
    pub message: SyncMessage,
}

/// What to send.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncSettings {
    /// 24 clock pulses per beat while playing.
    pub clock: bool,
    /// Start, continue, stop and song position.
    pub transport: bool,
    /// Time code at this rate, or none.
    pub mtc: Option<TimecodeRate>,
    /// The time code at the start of the project, in seconds (an hour is the
    /// convention for film and video).
    pub mtc_offset_seconds: f64,
}

impl Default for SyncSettings {
    fn default() -> Self {
        Self {
            clock: false,
            transport: false,
            mtc: None,
            mtc_offset_seconds: 0.0,
        }
    }
}

impl SyncSettings {
    pub fn is_silent(&self) -> bool {
        !self.clock && !self.transport && self.mtc.is_none()
    }
}

/// One block's span on the timeline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SyncBlock {
    pub frames: u32,
    pub playing: bool,
    pub start_beat: f64,
    pub end_beat: f64,
    pub start_seconds: f64,
    pub end_seconds: f64,
}

/// Where the last block ended and what is already said.
#[derive(Debug, Clone)]
pub struct MidiSync {
    settings: SyncSettings,
    running: bool,
    expected_beat: f64,
    next_clock: i64,
    next_quarter_frame: i64,
    /// Where a stopped device was last told the song is, in beats: moving the
    /// playhead while stopped tells it again (Song Position).
    told_beat: Option<f64>,
    /// The sixteenth a device waits at to be told to continue, when playback
    /// started between two: a Song Position counts in sixteenths only.
    continue_at: Option<f64>,
}

/// A jump bigger than this many beats from where the last block ended is a
/// locate, not the passing of time.
const LOCATE_TOLERANCE_BEATS: f64 = 1e-6 + 1.0 / 4096.0;

impl MidiSync {
    pub fn new(settings: SyncSettings) -> Self {
        Self {
            settings,
            running: false,
            expected_beat: 0.0,
            next_clock: 0,
            next_quarter_frame: 0,
            told_beat: None,
            continue_at: None,
        }
    }

    pub fn settings(&self) -> SyncSettings {
        self.settings
    }

    /// Whether it has said "start" and not yet "stop".
    pub fn is_running(&self) -> bool {
        self.running
    }

    /// Takes new settings. What is running keeps running: a device that was
    /// told to start is told to stop even if the setting was turned off, by
    /// the next block.
    pub fn set_settings(&mut self, settings: SyncSettings) {
        self.settings = settings;
    }

    /// The messages that fall in `block`, in the order they are to be sent.
    pub fn process(&mut self, block: SyncBlock, out: &mut impl FnMut(SyncEvent)) {
        let settings = self.settings;
        if !block.playing && !self.running {
            self.tell_stopped_position(block, settings, out);
        }
        if block.playing && !self.running {
            self.running = true;
            self.locate(block, false, settings, out);
        } else if !block.playing && self.running {
            self.running = false;
            self.continue_at = None;
            self.told_beat = Some(block.start_beat);
            if settings.transport {
                out(SyncEvent {
                    frame: 0,
                    message: SyncMessage::Stop,
                });
            }
        } else if block.playing
            && (block.start_beat - self.expected_beat).abs() > LOCATE_TOLERANCE_BEATS
        {
            self.locate(block, true, settings, out);
        }
        self.expected_beat = block.end_beat;
        if !block.playing || block.frames == 0 || block.end_beat <= block.start_beat {
            return;
        }
        if settings.clock {
            self.emit_clocks(block, out);
        }
        self.emit_continue(block, block.end_beat, out);
        if let Some(rate) = settings.mtc {
            self.emit_quarter_frames(block, rate, out);
        }
    }

    /// A device that is stopped is told where the playhead went: the Song
    /// Position of a stopped playhead that moved. The first stopped block only
    /// notes where it is, so nothing is sent just for being open.
    fn tell_stopped_position(
        &mut self,
        block: SyncBlock,
        settings: SyncSettings,
        out: &mut impl FnMut(SyncEvent),
    ) {
        if !settings.transport {
            self.told_beat = None;
            return;
        }
        match self.told_beat {
            Some(told) if (block.start_beat - told).abs() > LOCATE_TOLERANCE_BEATS => {
                let sixteenths = (block.start_beat * SONG_POSITIONS_PER_BEAT).floor();
                out(SyncEvent {
                    frame: 0,
                    message: SyncMessage::SongPosition(sixteenths.clamp(0.0, 16383.0) as u16),
                });
            }
            Some(_) => return,
            None => {}
        }
        self.told_beat = Some(block.start_beat);
    }

    /// Playback starts, or jumps, at the start of `block`.
    fn locate(
        &mut self,
        block: SyncBlock,
        was_running: bool,
        settings: SyncSettings,
        out: &mut impl FnMut(SyncEvent),
    ) {
        self.continue_at = None;
        if settings.transport {
            if was_running {
                out(SyncEvent {
                    frame: 0,
                    message: SyncMessage::Stop,
                });
            }
            if block.start_beat <= 1e-9 {
                out(SyncEvent {
                    frame: 0,
                    message: SyncMessage::Start,
                });
            } else {
                // The next sixteenth the playhead reaches: told the one
                // behind, the device would stay late by what lies between.
                let sixteenths = (block.start_beat * SONG_POSITIONS_PER_BEAT - 1e-6).ceil();
                out(SyncEvent {
                    frame: 0,
                    message: SyncMessage::SongPosition(sixteenths.clamp(0.0, 16383.0) as u16),
                });
                self.continue_at = Some(sixteenths / SONG_POSITIONS_PER_BEAT);
            }
        }
        self.next_clock = (block.start_beat * CLOCKS_PER_BEAT - 1e-6).ceil() as i64;
        if let Some(rate) = settings.mtc {
            let seconds = (block.start_seconds + settings.mtc_offset_seconds).max(0.0);
            let frames = (seconds * rate.frames_per_second()).floor() as u64;
            out(SyncEvent {
                frame: 0,
                message: SyncMessage::FullFrame(timecode_from_frames(frames, rate), rate),
            });
            // Time code starts on a whole cycle of eight pieces.
            let piece = seconds * rate.frames_per_second() * QUARTER_FRAMES_PER_FRAME;
            self.next_quarter_frame = ((piece / 8.0).ceil() as i64) * 8;
        }
    }

    fn emit_clocks(&mut self, block: SyncBlock, out: &mut impl FnMut(SyncEvent)) {
        let span = block.end_beat - block.start_beat;
        loop {
            let beat = self.next_clock as f64 / CLOCKS_PER_BEAT;
            if beat >= block.end_beat {
                break;
            }
            if beat >= block.start_beat - 1e-9 {
                // Continue goes ahead of the pulse of its own beat.
                self.emit_continue(block, beat + 1e-6, out);
                let along = ((beat - block.start_beat) / span).clamp(0.0, 1.0);
                out(SyncEvent {
                    frame: frame_in(block.frames, along),
                    message: SyncMessage::Clock,
                });
            }
            self.next_clock += 1;
        }
    }

    /// Says Continue once the awaited sixteenth falls before `until`.
    fn emit_continue(&mut self, block: SyncBlock, until: f64, out: &mut impl FnMut(SyncEvent)) {
        let Some(at) = self.continue_at.filter(|at| *at < until) else {
            return;
        };
        self.continue_at = None;
        let span = block.end_beat - block.start_beat;
        out(SyncEvent {
            frame: frame_in(
                block.frames,
                ((at - block.start_beat) / span).clamp(0.0, 1.0),
            ),
            message: SyncMessage::Continue,
        });
    }

    fn emit_quarter_frames(
        &mut self,
        block: SyncBlock,
        rate: TimecodeRate,
        out: &mut impl FnMut(SyncEvent),
    ) {
        let offset = self.settings.mtc_offset_seconds;
        let pieces_per_second = rate.frames_per_second() * QUARTER_FRAMES_PER_FRAME;
        let start = block.start_seconds + offset;
        let end = block.end_seconds + offset;
        let span = end - start;
        if span <= 0.0 {
            return;
        }
        loop {
            let at = self.next_quarter_frame as f64 / pieces_per_second;
            if at >= end {
                break;
            }
            if at >= start - 1e-9 {
                let piece = self.next_quarter_frame.rem_euclid(8) as u8;
                // The eight pieces of a cycle say the time of the first.
                let cycle_start = self.next_quarter_frame - i64::from(piece);
                let frame_number = (cycle_start / 4).max(0) as u64;
                let time = timecode_from_frames(frame_number, rate);
                out(SyncEvent {
                    frame: frame_in(block.frames, ((at - start) / span).clamp(0.0, 1.0)),
                    message: SyncMessage::QuarterFrame(quarter_frame_data(piece, time, rate)),
                });
            }
            self.next_quarter_frame += 1;
        }
    }
}

fn frame_in(frames: u32, along: f64) -> u32 {
    ((along * f64::from(frames)).round() as u32).min(frames.saturating_sub(1))
}

/// The data byte of piece `piece` (0 to 7) of `time`.
pub fn quarter_frame_data(piece: u8, time: Timecode, rate: TimecodeRate) -> u8 {
    let nibble = match piece {
        0 => time.frames & 0x0F,
        1 => time.frames >> 4,
        2 => time.seconds & 0x0F,
        3 => time.seconds >> 4,
        4 => time.minutes & 0x0F,
        5 => time.minutes >> 4,
        6 => time.hours & 0x0F,
        _ => (time.hours >> 4) | (rate.code() << 1),
    };
    ((piece & 7) << 4) | (nibble & 0x0F)
}

/// What a receiver makes of eight pieces: the time code and its rate, as sent
/// (a receiver adds the two frames that went by while it listened).
#[derive(Debug, Default, Clone, Copy)]
pub struct QuarterFrameReader {
    nibbles: [u8; 8],
    seen: u8,
}

impl QuarterFrameReader {
    /// Takes one data byte; returns the time when it was the last piece.
    pub fn push(&mut self, data: u8) -> Option<(Timecode, TimecodeRate)> {
        let piece = (data >> 4) & 7;
        self.nibbles[piece as usize] = data & 0x0F;
        self.seen = if piece == 0 {
            1
        } else {
            self.seen | (1 << piece)
        };
        if piece != 7 || self.seen != 0xFF {
            return None;
        }
        let n = &self.nibbles;
        let rate = TimecodeRate::from_code((n[7] >> 1) & 3)?;
        Some((
            Timecode {
                frames: n[0] | (n[1] << 4),
                seconds: n[2] | (n[3] << 4),
                minutes: n[4] | (n[5] << 4),
                hours: n[6] | ((n[7] & 1) << 4),
            },
            rate,
        ))
    }
}

#[cfg(test)]
#[path = "midi_sync_tests.rs"]
mod tests;
