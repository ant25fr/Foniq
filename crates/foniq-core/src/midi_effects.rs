//! A track's MIDI effects, ahead of its instrument: Chord, then Scale, then
//! the Arpeggiator, then Velocity and the Humanizer on every note sent on.
//! [`MidiProcessor`] runs them without allocating.

use serde::{Deserialize, Serialize};

use crate::scale::{ChordKind, Scale, CHORD_NOTES};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ArpRate {
    Quarter,
    Eighth,
    #[default]
    Sixteenth,
    SixteenthTriplet,
    ThirtySecond,
}

impl ArpRate {
    pub const ALL: [ArpRate; 5] = [
        ArpRate::Quarter,
        ArpRate::Eighth,
        ArpRate::Sixteenth,
        ArpRate::SixteenthTriplet,
        ArpRate::ThirtySecond,
    ];

    pub fn beats(self) -> f64 {
        match self {
            Self::Quarter => 1.0,
            Self::Eighth => 0.5,
            Self::Sixteenth => 0.25,
            Self::SixteenthTriplet => 1.0 / 6.0,
            Self::ThirtySecond => 0.125,
        }
    }
}

impl std::fmt::Display for ArpRate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Quarter => "1/4",
            Self::Eighth => "1/8",
            Self::Sixteenth => "1/16",
            Self::SixteenthTriplet => "1/16T",
            Self::ThirtySecond => "1/32",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ArpPattern {
    #[default]
    Up,
    Down,
    UpDown,
    Random,
}

impl ArpPattern {
    pub const ALL: [ArpPattern; 4] = [
        ArpPattern::Up,
        ArpPattern::Down,
        ArpPattern::UpDown,
        ArpPattern::Random,
    ];
}

impl std::fmt::Display for ArpPattern {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Up => "Up",
            Self::Down => "Down",
            Self::UpDown => "Up / down",
            Self::Random => "Random",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Arpeggiator {
    pub rate: ArpRate,
    pub pattern: ArpPattern,
    /// Octaves the held notes are walked over, 1 to 4.
    pub octaves: u8,
    /// Each step's note length as a percentage of the step, 1 to 100.
    pub gate: u8,
}

impl Default for Arpeggiator {
    fn default() -> Self {
        Self {
            rate: ArpRate::default(),
            pattern: ArpPattern::default(),
            octaves: 1,
            gate: 50,
        }
    }
}

/// Live's Velocity device: a curve, an output range and some randomness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VelocityShape {
    /// Bends the curve: above zero soft playing comes out louder, below it
    /// quieter. -100 to 100.
    pub drive: i8,
    /// The velocities the curve is laid between, 1 to 127.
    pub low: u8,
    pub high: u8,
    /// At most this much is added or taken at random, 0 to 64.
    pub random: u8,
}

impl Default for VelocityShape {
    fn default() -> Self {
        Self {
            drive: 0,
            low: 1,
            high: 127,
            random: 0,
        }
    }
}

impl VelocityShape {
    /// The velocity sent on for `velocity`, `noise` being uniform in -1..1.
    pub fn apply(self, velocity: u8, noise: f32) -> u8 {
        if self == Self::default() {
            return velocity;
        }
        let x = f32::from(velocity.min(127)) / 127.0;
        let bent = x.powf(2f32.powf(-f32::from(self.drive.clamp(-100, 100)) / 50.0));
        let (low, high) = (
            f32::from(self.low.clamp(1, 127)),
            f32::from(self.high.clamp(1, 127)),
        );
        let shaped = low + bent * (high - low) + noise * f32::from(self.random.min(64));
        shaped.round().clamp(1.0, 127.0) as u8
    }
}

/// Small random shifts in the time and the force of each note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Humanize {
    /// A note comes up to this late, 0 to 60 ms; it never comes early.
    pub timing_ms: u8,
    /// At most this much is added or taken from its velocity, 0 to 40.
    pub velocity: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MidiEffects {
    #[serde(default)]
    pub chord: ChordKind,
    #[serde(default)]
    pub scale: Option<Scale>,
    /// The Scale effect takes the project's key in place of its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow_key: bool,
    #[serde(default)]
    pub arpeggiator: Option<Arpeggiator>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub velocity: VelocityShape,
    #[serde(default, skip_serializing_if = "is_default")]
    pub humanize: Humanize,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// Events the Humanizer holds back at once: a note on and off for every
/// key. Past it, the one due soonest goes out early to make room, so a note
/// off never overtakes its note on.
const DELAYED: usize = 512;

/// What Velocity and the Humanizer do to the notes sent on.
#[derive(Debug, Clone)]
struct Shaper {
    /// Notes held back: frames to wait, and the note.
    queue: [(u32, MidiOut); DELAYED],
    len: usize,
    /// How late each pitch's last note on went, so its note off follows it.
    delay: [u32; 128],
    random: u32,
}

impl Default for Shaper {
    fn default() -> Self {
        Self {
            queue: [(0, MidiOut::Off { pitch: 0 }); DELAYED],
            len: 0,
            delay: [0; 128],
            random: 0x9E37_79B9,
        }
    }
}

impl Shaper {
    fn next_random(&mut self) -> u32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 17;
        self.random ^= self.random << 5;
        self.random
    }

    /// Uniform in -1..1.
    fn noise(&mut self) -> f32 {
        self.next_random() as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// Sends `event` on, `offset` frames into the block, or holds it back.
    fn pass(
        &mut self,
        event: MidiOut,
        offset: u32,
        settings: MidiEffects,
        sample_rate: f32,
        out: &mut impl FnMut(MidiOut),
    ) {
        let delay = match event {
            MidiOut::On { pitch, velocity } => {
                let noise = self.noise();
                let mut velocity = settings.velocity.apply(velocity, noise);
                if settings.humanize.velocity > 0 {
                    let spread = f32::from(settings.humanize.velocity.min(40));
                    velocity = (f32::from(velocity) + self.noise() * spread)
                        .round()
                        .clamp(1.0, 127.0) as u8;
                }
                let most = (f32::from(settings.humanize.timing_ms.min(60)) / 1000.0 * sample_rate)
                    .round() as u32;
                let random = if most > 0 {
                    self.next_random() % (most + 1)
                } else {
                    0
                };
                // Never ahead of what this key still holds back (the note
                // off of a key played again quickly).
                let after = self.queue[..self.len]
                    .iter()
                    .filter(|(_, held)| held.pitch() == pitch)
                    .map(|(left, _)| left.saturating_sub(offset))
                    .max()
                    .unwrap_or(0);
                let delay = random.max(after);
                self.delay[usize::from(pitch.min(127))] = delay;
                return self.send(MidiOut::On { pitch, velocity }, offset, delay, out);
            }
            MidiOut::Off { pitch } => {
                // Never ahead of this key's note on, still held back when
                // the key is let go in a hurry: the note off would come
                // first and the note would sound for good.
                let pending = self.queue[..self.len]
                    .iter()
                    .filter(|(_, held)| held.pitch() == pitch)
                    .map(|(left, _)| left.saturating_sub(offset))
                    .max()
                    .unwrap_or(0);
                self.delay[usize::from(pitch.min(127))].max(pending)
            }
        };
        self.send(event, offset, delay, out);
    }

    fn send(&mut self, event: MidiOut, offset: u32, delay: u32, out: &mut impl FnMut(MidiOut)) {
        if delay == 0 {
            out(event);
            return;
        }
        if self.len == DELAYED {
            // The first of those due soonest: an earlier event of the same
            // key is never due later, so the order of each key is kept.
            let mut soonest = 0;
            for index in 1..self.len {
                if self.queue[index].0 < self.queue[soonest].0 {
                    soonest = index;
                }
            }
            out(self.queue[soonest].1);
            self.queue.copy_within(soonest + 1..self.len, soonest);
            self.len -= 1;
        }
        self.queue[self.len] = (offset + delay, event);
        self.len += 1;
    }

    fn frames_to_event(&self) -> Option<u32> {
        self.queue[..self.len].iter().map(|(left, _)| *left).min()
    }

    fn advance(&mut self, frames: u32) {
        for (left, _) in &mut self.queue[..self.len] {
            *left = left.saturating_sub(frames);
        }
    }

    /// Sends what is due, in the order it was held back.
    fn fire(&mut self, out: &mut impl FnMut(MidiOut)) {
        let mut kept = 0;
        for index in 0..self.len {
            let (left, event) = self.queue[index];
            if left == 0 {
                out(event);
            } else {
                self.queue[kept] = (left, event);
                kept += 1;
            }
        }
        self.len = kept;
    }

    /// Lets go: notes still held back are dropped, their note offs sent.
    fn release(&mut self, out: &mut impl FnMut(MidiOut)) {
        for &(_, event) in &self.queue[..self.len] {
            if let MidiOut::Off { .. } = event {
                out(event);
            }
        }
        self.len = 0;
        self.delay = [0; 128];
    }
}

impl MidiEffects {
    /// What the engine plays: the project's key in place of the effect's own
    /// scale when it follows the key.
    pub fn in_key(self, key: Option<Scale>) -> Self {
        if self.follow_key {
            Self { scale: key, ..self }
        } else {
            self
        }
    }

    /// Whether notes pass through untouched.
    pub fn is_neutral(&self) -> bool {
        *self == Self::default()
    }
}

/// What the effects send on to the instrument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiOut {
    On { pitch: u8, velocity: u8 },
    Off { pitch: u8 },
}

impl MidiOut {
    pub fn pitch(self) -> u8 {
        match self {
            MidiOut::On { pitch, .. } | MidiOut::Off { pitch } => pitch,
        }
    }
}

/// The running state of one track's [`MidiEffects`].
#[derive(Debug, Clone)]
pub struct MidiProcessor {
    settings: MidiEffects,
    /// The notes each held input key stands for.
    held: [([u8; CHORD_NOTES], u8); 128],
    /// How many held keys ask for each note, and the latest velocity.
    wanted: [(u8, u8); 128],
    /// Arpeggiator: frames to the next step and to the sounding note's end.
    next_step: Option<u32>,
    note_end: Option<u32>,
    sounding: Option<u8>,
    step: u32,
    random: u32,
    sample_rate: f32,
    bpm: f64,
    /// The song position in samples while the transport plays.
    position: Option<u64>,
    shaper: Shaper,
}

impl Default for MidiProcessor {
    fn default() -> Self {
        Self {
            settings: MidiEffects::default(),
            held: [([0; CHORD_NOTES], 0); 128],
            wanted: [(0, 0); 128],
            next_step: None,
            note_end: None,
            sounding: None,
            step: 0,
            random: 0x2545_F491,
            sample_rate: 48_000.0,
            bpm: 120.0,
            position: None,
            shaper: Shaper::default(),
        }
    }
}

impl MidiProcessor {
    pub fn settings(&self) -> MidiEffects {
        self.settings
    }

    /// Whether the arpeggiator times notes itself.
    pub fn arpeggiating(&self) -> bool {
        self.settings.arpeggiator.is_some()
    }

    /// Whether notes come at times of their own, from the arpeggiator or the
    /// Humanizer: the instrument then renders up to each of them.
    pub fn timed(&self) -> bool {
        self.arpeggiating() || self.settings.humanize.timing_ms > 0 || self.shaper.len > 0
    }

    /// Runs `raw` with its notes sent through Velocity and the Humanizer.
    fn shaped<R>(
        &mut self,
        offset: u32,
        out: &mut impl FnMut(MidiOut),
        raw: impl FnOnce(&mut Self, &mut dyn FnMut(MidiOut)) -> R,
    ) -> R {
        let mut shaper = std::mem::take(&mut self.shaper);
        let (settings, sample_rate) = (self.settings, self.sample_rate);
        let result = raw(self, &mut |event| {
            shaper.pass(event, offset, settings, sample_rate, out)
        });
        self.shaper = shaper;
        result
    }

    pub fn set_clock(&mut self, sample_rate: f32, bpm: f64) {
        if sample_rate > 0.0 && bpm > 0.0 {
            self.sample_rate = sample_rate;
            self.bpm = bpm;
        }
    }

    /// Where the song is as the next frames render, or `None` while it is
    /// stopped. Steps then fall on the song's grid.
    pub fn set_position(&mut self, position: Option<u64>) {
        self.position = position;
    }

    /// Frames from the song position to the next step of `rate`: zero on the
    /// grid, `None` while stopped.
    fn frames_to_grid(&self, rate: ArpRate) -> Option<u32> {
        let position = self.position? as f64;
        let step = self.step_frames(rate);
        let past = position % step;
        // Within a sample of a line counts as on it.
        Some(if past < 1.0 || step - past < 1.0 {
            0
        } else {
            (step - past).round() as u32
        })
    }

    fn step_frames(&self, rate: ArpRate) -> f64 {
        (rate.beats() * 60.0 / self.bpm * f64::from(self.sample_rate)).max(1.0)
    }

    /// New settings. Everything sounding is released first, so no note is
    /// left to a key-up that would now mean something else.
    pub fn set(&mut self, settings: MidiEffects, out: &mut impl FnMut(MidiOut)) {
        if settings != self.settings {
            self.release_all(out);
            self.settings = settings;
        }
    }

    pub fn release_all(&mut self, out: &mut impl FnMut(MidiOut)) {
        self.shaper.release(out);
        self.shaped(0, out, |midi, out| midi.release_held(out));
        self.shaper.release(out);
    }

    fn release_held(&mut self, out: &mut dyn FnMut(MidiOut)) {
        if self.arpeggiating() {
            if let Some(pitch) = self.sounding {
                out(MidiOut::Off { pitch });
            }
        } else {
            for (pitch, (count, _)) in self.wanted.iter().enumerate() {
                if *count > 0 {
                    out(MidiOut::Off { pitch: pitch as u8 });
                }
            }
        }
        self.clear();
    }

    /// Forgets every note without a word, as the instrument resets.
    pub fn clear(&mut self) {
        self.shaper.len = 0;
        self.shaper.delay = [0; 128];
        self.held = [([0; CHORD_NOTES], 0); 128];
        self.wanted = [(0, 0); 128];
        self.next_step = None;
        self.note_end = None;
        self.sounding = None;
        self.step = 0;
    }

    pub fn note_on(&mut self, pitch: u8, velocity: u8, out: &mut impl FnMut(MidiOut)) {
        self.note_on_at(pitch, velocity, 0, out);
    }

    /// A key down `offset` frames into the block about to render: notes sent
    /// at once are the caller's to place there; notes held back count it.
    pub fn note_on_at(
        &mut self,
        pitch: u8,
        velocity: u8,
        offset: u32,
        out: &mut impl FnMut(MidiOut),
    ) {
        self.shaped(offset, out, |midi, out| midi.key_down(pitch, velocity, out));
    }

    pub fn note_off(&mut self, pitch: u8, out: &mut impl FnMut(MidiOut)) {
        self.note_off_at(pitch, 0, out);
    }

    pub fn note_off_at(&mut self, pitch: u8, offset: u32, out: &mut impl FnMut(MidiOut)) {
        self.shaped(offset, out, |midi, out| midi.key_up(pitch, out));
    }

    fn key_down(&mut self, pitch: u8, velocity: u8, out: &mut dyn FnMut(MidiOut)) {
        let pitch = pitch.min(127);
        if velocity == 0 {
            return self.key_up(pitch, out);
        }
        if self.held[usize::from(pitch)].1 > 0 {
            self.key_up(pitch, out);
        }
        let (mut notes, count) = self.settings.chord.notes(pitch, self.settings.scale);
        if let Some(scale) = self.settings.scale {
            for note in &mut notes[..count] {
                *note = scale.snap(*note);
            }
        }
        self.held[usize::from(pitch)] = (notes, count as u8);
        let arpeggiating = self.arpeggiating();
        for &note in &notes[..count] {
            let entry = &mut self.wanted[usize::from(note)];
            entry.0 = entry.0.saturating_add(1);
            entry.1 = velocity;
            if !arpeggiating {
                out(MidiOut::On {
                    pitch: note,
                    velocity,
                });
            }
        }
        if let Some(arp) = self.settings.arpeggiator {
            if self.next_step.is_none() {
                self.next_step = Some(self.frames_to_grid(arp.rate).unwrap_or(0));
                self.step = 0;
            }
        }
    }

    fn key_up(&mut self, pitch: u8, out: &mut dyn FnMut(MidiOut)) {
        let (notes, count) = std::mem::take(&mut self.held[usize::from(pitch.min(127))]);
        for &note in &notes[..usize::from(count)] {
            let entry = &mut self.wanted[usize::from(note)];
            entry.0 = entry.0.saturating_sub(1);
            if entry.0 == 0 && !self.arpeggiating() {
                out(MidiOut::Off { pitch: note });
            }
        }
        // The sounding step ends on its own; no new one starts.
        if self.arpeggiating() && self.wanted.iter().all(|(count, _)| *count == 0) {
            self.next_step = None;
        }
    }

    /// Frames until the arpeggiator or a note held back has something to do.
    pub fn frames_to_event(&self) -> Option<u32> {
        [self.next_step, self.note_end, self.shaper.frames_to_event()]
            .into_iter()
            .flatten()
            .min()
    }

    /// Moves time on by `frames`, at most [`Self::frames_to_event`].
    pub fn advance(&mut self, frames: u32) {
        if let Some(position) = &mut self.position {
            *position += u64::from(frames);
        }
        for left in [&mut self.next_step, &mut self.note_end]
            .into_iter()
            .flatten()
        {
            *left = left.saturating_sub(frames);
        }
        self.shaper.advance(frames);
    }

    /// Plays what is due now.
    pub fn fire(&mut self, out: &mut impl FnMut(MidiOut)) {
        self.shaper.fire(out);
        self.shaped(0, out, |midi, out| midi.step(out));
        self.shaper.fire(out);
    }

    fn step(&mut self, out: &mut dyn FnMut(MidiOut)) {
        let Some(settings) = self.settings.arpeggiator else {
            return;
        };
        if self.note_end == Some(0) || self.next_step == Some(0) {
            if let Some(pitch) = self.sounding.take() {
                out(MidiOut::Off { pitch });
            }
            self.note_end = None;
        }
        if self.next_step != Some(0) {
            return;
        }
        let Some((pitch, velocity)) = self.pick(settings) else {
            self.next_step = None;
            return;
        };
        out(MidiOut::On { pitch, velocity });
        self.sounding = Some(pitch);
        // To the next grid line while playing, so steps never drift off it.
        let whole = self.step_frames(settings.rate);
        let step = match self.position {
            Some(position) => {
                let next = ((position as f64 + 1.0) / whole).floor() + 1.0;
                (next * whole - position as f64).round().max(1.0) as u32
            }
            None => whole.round() as u32,
        };
        let gate = u64::from(step) * u64::from(settings.gate.clamp(1, 100)) / 100;
        self.note_end = Some((gate as u32).max(1));
        self.next_step = Some(step);
        self.step = self.step.wrapping_add(1);
    }

    /// The note of the current step, walking the held notes over the octaves.
    fn pick(&mut self, settings: Arpeggiator) -> Option<(u8, u8)> {
        let count = self.wanted.iter().filter(|(count, _)| *count > 0).count() as u32;
        if count == 0 {
            return None;
        }
        let total = count * u32::from(settings.octaves.clamp(1, 4));
        let index = match settings.pattern {
            ArpPattern::Up => self.step % total,
            ArpPattern::Down => total - 1 - self.step % total,
            ArpPattern::UpDown => {
                let period = (2 * total).saturating_sub(2).max(1);
                let at = self.step % period;
                at.min(period - at)
            }
            ArpPattern::Random => {
                self.random ^= self.random << 13;
                self.random ^= self.random >> 17;
                self.random ^= self.random << 5;
                self.random % total
            }
        };
        let (pitch, &(_, velocity)) = self
            .wanted
            .iter()
            .enumerate()
            .filter(|(_, (count, _))| *count > 0)
            .nth((index % count) as usize)?;
        let pitch = pitch as u32 + 12 * (index / count);
        Some((pitch.min(127) as u8, velocity))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scale::ScaleKind;

    #[test]
    fn velocity_bends_soft_notes_up_and_keeps_its_range() {
        let shape = VelocityShape {
            drive: 50,
            low: 20,
            high: 110,
            random: 0,
        };
        assert_eq!(shape.apply(127, 0.0), 110);
        assert_eq!(shape.apply(0, 0.0), 20);
        // Half way up the keys, more than half way up the range.
        assert!(shape.apply(64, 0.0) > 65);
        assert_eq!(VelocityShape::default().apply(37, 1.0), 37);
        let random = VelocityShape {
            random: 10,
            ..Default::default()
        };
        assert_eq!(random.apply(100, 1.0), 110);
        assert_eq!(random.apply(1, -1.0), 1);
    }

    /// Plays one key `length` frames long through `midi`, and returns when
    /// its note on and note off were heard, counted from the key.
    fn humanized_key(midi: &mut MidiProcessor, length: u32) -> Vec<(u32, MidiOut)> {
        let mut heard = Vec::new();
        let mut frame = 0;
        midi.note_on(60, 100, &mut |event| heard.push((0, event)));
        midi.note_off_at(60, length, &mut |event| heard.push((length, event)));
        while let Some(wait) = midi.frames_to_event() {
            frame += wait;
            midi.advance(wait);
            midi.fire(&mut |event| heard.push((frame, event)));
        }
        heard
    }

    #[test]
    fn a_humanized_note_comes_late_and_its_note_off_follows_it() {
        let mut midi = MidiProcessor::default();
        midi.set_clock(1_000.0, 120.0);
        let settings = MidiEffects {
            humanize: Humanize {
                timing_ms: 50,
                velocity: 0,
            },
            ..Default::default()
        };
        midi.set(settings, &mut |_| {});
        assert!(midi.timed());
        let mut starts = Vec::new();
        for _ in 0..20 {
            let heard = humanized_key(&mut midi, 10);
            assert_eq!(heard.len(), 2, "{heard:?}");
            let (on, off) = (heard[0].0, heard[1].0);
            assert!(matches!(heard[0].1, MidiOut::On { .. }));
            assert!(on <= 50);
            assert_eq!(off - on, 10, "{heard:?}");
            starts.push(on);
        }
        assert!(starts.iter().any(|on| *on != starts[0]), "{starts:?}");
    }

    /// Every key down then up, `rounds` times a frame apart, through a
    /// Humanizer of 60 ms: when each event was heard, from the first key.
    fn crowd(rounds: u32) -> Vec<(u32, MidiOut)> {
        let mut midi = MidiProcessor::default();
        midi.set_clock(1_000.0, 120.0);
        let settings = MidiEffects {
            humanize: Humanize {
                timing_ms: 60,
                velocity: 0,
            },
            ..Default::default()
        };
        midi.set(settings, &mut |_| {});
        let mut heard: Vec<(u32, MidiOut)> = Vec::new();
        for round in 0..rounds {
            for pitch in 0..128u8 {
                midi.note_on_at(pitch, 100, round * 2, &mut |event| heard.push((0, event)));
            }
            for pitch in 0..128u8 {
                midi.note_off_at(pitch, round * 2 + 1, &mut |event| heard.push((0, event)));
            }
        }
        let mut frame = 0;
        while let Some(wait) = midi.frames_to_event() {
            frame += wait;
            midi.advance(wait);
            midi.fire(&mut |event| heard.push((frame, event)));
        }
        heard
    }

    /// Each key's events, in the order heard: true for a note on.
    fn key_order(heard: &[(u32, MidiOut)], pitch: u8) -> Vec<bool> {
        heard
            .iter()
            .filter(|(_, event)| event.pitch() == pitch)
            .map(|(_, event)| matches!(event, MidiOut::On { .. }))
            .collect()
    }

    #[test]
    fn every_key_at_once_is_humanized_past_the_old_64_notes() {
        let heard = crowd(1);
        for pitch in 0..128u8 {
            assert_eq!(key_order(&heard, pitch), [true, false], "{pitch}");
        }
        // Each waits its own random delay; at most 1 in 61 draws none.
        let late = heard.iter().filter(|(at, _)| *at > 0).count();
        assert!(late * 10 > heard.len() * 9, "{late} of {}", heard.len());
    }

    #[test]
    fn a_crowd_past_the_queue_never_leaves_a_note_on_behind_its_note_off() {
        // Three times what the queue holds, each key played again 2 ms on.
        let heard = crowd(3);
        for pitch in 0..128u8 {
            assert_eq!(
                key_order(&heard, pitch),
                [true, false, true, false, true, false],
                "{pitch}"
            );
        }
    }

    #[test]
    fn letting_go_drops_notes_held_back_and_ends_those_sounding() {
        let mut midi = MidiProcessor::default();
        midi.set_clock(1_000.0, 120.0);
        let settings = MidiEffects {
            humanize: Humanize {
                timing_ms: 60,
                velocity: 0,
            },
            ..Default::default()
        };
        let mut events = Vec::new();
        midi.set(settings, &mut |event| events.push(event));
        for pitch in 60..70 {
            midi.note_on(pitch, 100, &mut |event| events.push(event));
        }
        midi.release_all(&mut |event| events.push(event));
        assert_eq!(midi.frames_to_event(), None);
        for event in &events {
            if let MidiOut::On { pitch, .. } = event {
                assert!(
                    events.contains(&MidiOut::Off { pitch: *pitch }),
                    "{events:?}"
                );
            }
        }
    }

    fn collect(run: impl FnOnce(&mut dyn FnMut(MidiOut))) -> Vec<MidiOut> {
        let mut events = Vec::new();
        run(&mut |event| events.push(event));
        events
    }

    fn on(pitch: u8) -> MidiOut {
        MidiOut::On {
            pitch,
            velocity: 100,
        }
    }

    fn off(pitch: u8) -> MidiOut {
        MidiOut::Off { pitch }
    }

    #[test]
    fn shared_chord_notes_stop_with_their_last_key() {
        let mut midi = MidiProcessor::default();
        let settings = MidiEffects {
            chord: ChordKind::Fifth,
            ..Default::default()
        };
        let events = collect(|mut out| {
            midi.set(settings, &mut out);
            midi.note_on(60, 100, &mut out);
            midi.note_on(67, 100, &mut out);
            midi.note_off(60, &mut out);
            midi.note_off(67, &mut out);
        });
        assert_eq!(
            events,
            [on(60), on(67), on(67), on(74), off(60), off(67), off(74)]
        );
    }

    #[test]
    fn the_scale_moves_notes_and_their_release() {
        let mut midi = MidiProcessor::default();
        let settings = MidiEffects {
            scale: Some(Scale {
                root: 0,
                kind: ScaleKind::Major,
            }),
            ..Default::default()
        };
        let events = collect(|mut out| {
            midi.set(settings, &mut out);
            midi.note_on(61, 100, &mut out);
            midi.note_off(61, &mut out);
        });
        assert_eq!(events, [on(60), off(60)]);
    }

    #[test]
    fn a_key_pressed_between_steps_waits_for_the_song_grid() {
        let mut midi = MidiProcessor::default();
        midi.set_clock(48_000.0, 120.0);
        midi.set(
            MidiEffects {
                arpeggiator: Some(Arpeggiator::default()),
                ..Default::default()
            },
            &mut |_| {},
        );
        midi.set_position(Some(4_000));
        midi.note_on(60, 100, &mut |_| {});
        // The next sixteenth is at 6000.
        assert_eq!(midi.frames_to_event(), Some(2_000));
        midi.advance(2_000);
        let first = collect(|mut out| midi.fire(&mut out));
        assert_eq!(first, [on(60)]);
        midi.advance(3_000);
        midi.fire(&mut |_| {});
        // And the one after at 12000, wherever the key came.
        assert_eq!(midi.frames_to_event(), Some(3_000));
    }

    #[test]
    fn the_arpeggiator_steps_through_held_notes_at_its_rate() {
        let mut midi = MidiProcessor::default();
        midi.set_clock(48_000.0, 120.0);
        let mut events = Vec::new();
        midi.set(
            MidiEffects {
                arpeggiator: Some(Arpeggiator::default()),
                ..Default::default()
            },
            &mut |_| {},
        );
        midi.note_on(64, 100, &mut |event| events.push((0, event)));
        midi.note_on(60, 100, &mut |event| events.push((0, event)));
        // A sixteenth at 120 BPM is 6000 frames, half of it sounding.
        let mut time = 0;
        while let Some(wait) = midi.frames_to_event() {
            if time + wait >= 13_000 {
                break;
            }
            midi.advance(wait);
            time += wait;
            midi.fire(&mut |event| events.push((time, event)));
        }
        assert_eq!(
            events,
            [
                (0, on(60)),
                (3_000, off(60)),
                (6_000, on(64)),
                (9_000, off(64)),
                (12_000, on(60)),
            ]
        );
        midi.note_off(60, &mut |_| {});
        midi.note_off(64, &mut |_| {});
        let wait = midi.frames_to_event().unwrap();
        midi.advance(wait);
        let tail = collect(|mut out| midi.fire(&mut out));
        assert_eq!(tail, [off(60)]);
        assert_eq!(midi.frames_to_event(), None);
    }

    #[test]
    fn a_key_let_go_before_its_humanized_note_on_sounds_never_leaves_the_note_hanging() {
        let mut midi = MidiProcessor::default();
        midi.set(
            MidiEffects {
                humanize: Humanize {
                    timing_ms: 10,
                    velocity: 0,
                },
                ..MidiEffects::default()
            },
            &mut |_| {},
        );
        // Over many keys, so the draws cover short and long delays.
        for pitch in 40..100 {
            let mut sounding = false;
            let mut seen = Vec::new();
            let mut take = |event: MidiOut| {
                sounding = matches!(event, MidiOut::On { .. });
                seen.push(event);
            };
            midi.note_on_at(pitch, 90, 14, &mut take);
            midi.note_off(pitch, &mut take);
            for _ in 0..8 {
                let wait = midi.frames_to_event().unwrap_or(0);
                midi.advance(wait);
                midi.fire(&mut take);
            }
            assert!(!sounding, "pitch {pitch} left on: {seen:?}");
        }
    }
}
