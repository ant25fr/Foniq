//! MPE (MIDI Polyphonic Expression): a controller that gives each held note
//! its own channel, so that the pitch wheel, pressure and slide of that
//! channel belong to that note alone.
//!
//! Foniq reads the lower zone: channel 1 is the master channel, whose
//! messages are for every note, and channels 2 to 16 are the members. A note
//! on a member channel is followed by the gestures of that channel until its
//! note off; gestures sent before the note on (as many controllers do) wait
//! for it.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use serde::{Deserialize, Serialize};

/// The slide controller (CC 74), the third dimension of an MPE note.
pub const SLIDE_CC: u8 = 74;
/// The pitch range of a member channel's wheel the MPE standard starts from.
pub const DEFAULT_MEMBER_BEND_SEMITONES: f32 = 48.0;
/// Where the slide rests, as controllers send it (the middle of CC 74).
pub const SLIDE_REST: f32 = 64.0 / 127.0;

/// What MPE asks of the input, saved with the preferences.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MpeSettings {
    pub enabled: bool,
    /// How far a member channel's pitch wheel bends its note at either end,
    /// in semitones (the controller's own setting: 48 is the standard's, 24
    /// is common).
    pub bend_semitones: f32,
}

impl Default for MpeSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            bend_semitones: DEFAULT_MEMBER_BEND_SEMITONES,
        }
    }
}

impl MpeSettings {
    /// The range brought into what a wheel can mean.
    pub fn clamped(self) -> Self {
        Self {
            enabled: self.enabled,
            bend_semitones: if self.bend_semitones.is_finite() {
                self.bend_semitones.clamp(1.0, 96.0)
            } else {
                DEFAULT_MEMBER_BEND_SEMITONES
            },
        }
    }
}

/// The settings as the driver's thread reads them while the interface may
/// change them.
#[derive(Debug)]
pub struct SharedMpe {
    enabled: AtomicBool,
    bend_bits: AtomicU32,
}

impl Default for SharedMpe {
    fn default() -> Self {
        Self::new(MpeSettings::default())
    }
}

impl SharedMpe {
    pub fn new(settings: MpeSettings) -> Self {
        let settings = settings.clamped();
        Self {
            enabled: AtomicBool::new(settings.enabled),
            bend_bits: AtomicU32::new(settings.bend_semitones.to_bits()),
        }
    }

    pub fn set(&self, settings: MpeSettings) {
        let settings = settings.clamped();
        self.bend_bits
            .store(settings.bend_semitones.to_bits(), Ordering::Relaxed);
        self.enabled.store(settings.enabled, Ordering::Relaxed);
    }

    pub fn get(&self) -> MpeSettings {
        MpeSettings {
            enabled: self.enabled.load(Ordering::Relaxed),
            bend_semitones: f32::from_bits(self.bend_bits.load(Ordering::Relaxed)),
        }
        .clamped()
    }
}

/// One gesture of one note.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NoteExpression {
    /// How far the note is bent from its pitch, in semitones.
    Bend(f32),
    /// The slide, from 0 to 1 (about 0.5 at rest).
    Slide(f32),
    /// The pressure on the key, from 0 to 1.
    Pressure(f32),
}

impl NoteExpression {
    /// The gesture at rest, as a note starts.
    pub const AT_REST: [NoteExpression; 3] = [
        NoteExpression::Bend(0.0),
        NoteExpression::Slide(SLIDE_REST),
        NoteExpression::Pressure(0.0),
    ];

    /// The gesture with its value brought into its range.
    pub fn clamped(self) -> Self {
        match self {
            Self::Bend(value) if value.is_finite() => Self::Bend(value.clamp(-96.0, 96.0)),
            Self::Slide(value) if value.is_finite() => Self::Slide(value.clamp(0.0, 1.0)),
            Self::Pressure(value) if value.is_finite() => Self::Pressure(value.clamp(0.0, 1.0)),
            Self::Bend(_) => Self::Bend(0.0),
            Self::Slide(_) => Self::Slide(SLIDE_REST),
            Self::Pressure(_) => Self::Pressure(0.0),
        }
    }
}

/// A gesture of the note held on a channel, with the pitch of that note.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoteGesture {
    pub pitch: u8,
    pub expression: NoteExpression,
}

#[derive(Debug, Clone, Copy, Default)]
struct Channel {
    pitch: Option<u8>,
    /// What the channel last said, kept for the note that comes next.
    bend: f32,
    slide: Option<f32>,
    pressure: f32,
}

/// Which note each member channel holds, and what each channel said.
#[derive(Debug, Clone, Default)]
pub struct MpeTracker {
    channels: [Channel; 16],
}

/// The gestures a note on starts with, at most one of each.
pub type Initial = [Option<NoteGesture>; 3];

impl MpeTracker {
    /// Whether `channel` (0 to 15) is a member channel of the lower zone.
    pub fn is_member(channel: u8) -> bool {
        (1..16).contains(&channel)
    }

    /// A note goes down on a member channel. The gestures the channel said
    /// before it, if any, come back to be applied to it. A channel that
    /// still holds a note (a controller that reuses it) hands it over.
    pub fn note_on(&mut self, channel: u8, pitch: u8) -> Initial {
        let Some(state) = self.channels.get_mut(usize::from(channel)) else {
            return [None; 3];
        };
        state.pitch = Some(pitch);
        let at = |expression| Some(NoteGesture { pitch, expression });
        [
            (state.bend != 0.0)
                .then_some(NoteExpression::Bend(state.bend))
                .and_then(at),
            state
                .slide
                .filter(|slide| (*slide - SLIDE_REST).abs() > 1e-6)
                .map(NoteExpression::Slide)
                .and_then(at),
            (state.pressure != 0.0)
                .then_some(NoteExpression::Pressure(state.pressure))
                .and_then(at),
        ]
    }

    /// The note `pitch` of `channel` goes up. The channel's gestures are
    /// forgotten with it: the next note starts at rest (unless the
    /// controller says otherwise before it). The release of an older note,
    /// whose channel a newer one has taken since, changes nothing.
    pub fn note_off(&mut self, channel: u8, pitch: u8) {
        if let Some(state) = self.channels.get_mut(usize::from(channel)) {
            if state.pitch.is_none_or(|held| held == pitch) {
                *state = Channel::default();
            }
        }
    }

    /// The pitch held on `channel`, if any.
    pub fn pitch_on(&self, channel: u8) -> Option<u8> {
        self.channels.get(usize::from(channel))?.pitch
    }

    /// The wheel of a member channel moved: `raw` is -8192..=8191.
    pub fn bend(&mut self, channel: u8, raw: i16, range: f32) -> Option<NoteGesture> {
        let full = if raw < 0 { 8192.0 } else { 8191.0 };
        let semitones = (f32::from(raw) / full * range).clamp(-96.0, 96.0);
        let state = self.channels.get_mut(usize::from(channel))?;
        state.bend = semitones;
        Self::gesture(state, NoteExpression::Bend(semitones))
    }

    /// CC 74 on a member channel, 0..=127.
    pub fn slide(&mut self, channel: u8, value: u8) -> Option<NoteGesture> {
        let slide = f32::from(value.min(127)) / 127.0;
        let state = self.channels.get_mut(usize::from(channel))?;
        state.slide = Some(slide);
        Self::gesture(state, NoteExpression::Slide(slide))
    }

    /// Channel pressure on a member channel, 0..=127.
    pub fn pressure(&mut self, channel: u8, value: u8) -> Option<NoteGesture> {
        let pressure = f32::from(value.min(127)) / 127.0;
        let state = self.channels.get_mut(usize::from(channel))?;
        state.pressure = pressure;
        Self::gesture(state, NoteExpression::Pressure(pressure))
    }

    fn gesture(state: &Channel, expression: NoteExpression) -> Option<NoteGesture> {
        Some(NoteGesture {
            pitch: state.pitch?,
            expression,
        })
    }

    /// Forgets every note, as when the input is closed.
    pub fn reset(&mut self) {
        self.channels = [Channel::default(); 16];
    }
}

#[cfg(test)]
#[path = "mpe_tests.rs"]
mod tests;
