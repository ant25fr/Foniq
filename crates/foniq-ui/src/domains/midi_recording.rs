//! Recording what is played on a hardware keyboard into an Arrange MIDI
//! track: which track is armed, and the take being recorded.
//!
//! Each key going down or up is placed where the engine says the song was as
//! it sounded, less the time the event and the output took.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use foniq_core::id::TrackId;
use foniq_core::midi_expression::{sort_controllers, ControllerEvent, MidiExpression};

use foniq_core::midi::MidiNote;
use serde::{Deserialize, Serialize};

use crate::domains::arrangement::visible_controllers;
use crate::state::UiNoteClip;

/// The shortest note a take keeps, in beats: a sixty-fourth.
/// Beats under which a moving wheel is written once.
const GESTURE_SPACING: f64 = 0.01;

const SHORTEST_NOTE: f64 = 1.0 / 16.0;
/// How long a stopped take waits for the engine to place its last keys.
const PLACE_TIMEOUT: Duration = Duration::from_millis(500);

/// The grid the notes of a take are moved onto, as Live's Record
/// Quantization offers it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecordGrid {
    Quarter,
    Eighth,
    EighthTriplet,
    #[default]
    Sixteenth,
    SixteenthTriplet,
    ThirtySecond,
}

impl RecordGrid {
    pub const ALL: [Self; 6] = [
        Self::Quarter,
        Self::Eighth,
        Self::EighthTriplet,
        Self::Sixteenth,
        Self::SixteenthTriplet,
        Self::ThirtySecond,
    ];

    /// The step of the grid, in beats.
    pub const fn beats(self) -> f64 {
        match self {
            Self::Quarter => 1.0,
            Self::Eighth => 0.5,
            Self::EighthTriplet => 1.0 / 3.0,
            Self::Sixteenth => 0.25,
            Self::SixteenthTriplet => 1.0 / 6.0,
            Self::ThirtySecond => 0.125,
        }
    }
}

impl std::fmt::Display for RecordGrid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Quarter => "1/4",
            Self::Eighth => "1/8",
            Self::EighthTriplet => "1/8T",
            Self::Sixteenth => "1/16",
            Self::SixteenthTriplet => "1/16T",
            Self::ThirtySecond => "1/32",
        })
    }
}

/// Moves each note's start to the nearest step of `grid`, counted from the
/// song's start, and keeps its length. A note drawn to the loop's end opens
/// the next pass; of two notes of a pitch the earlier stops where the later
/// starts, and two on one step become the longer.
fn quantize(notes: &mut Vec<MidiNote>, grid: RecordGrid, loop_region: Option<(f64, f64)>) {
    let step = grid.beats();
    for note in notes.iter_mut() {
        note.start_beat = ((note.start_beat / step).round() * step).max(0.0);
        if let Some((start, end)) = loop_region {
            if note.start_beat >= end - 1e-9 {
                note.start_beat = start;
            }
        }
    }
    notes.sort_by(|a, b| {
        a.pitch
            .cmp(&b.pitch)
            .then(a.start_beat.total_cmp(&b.start_beat))
            .then(b.duration_beats.total_cmp(&a.duration_beats))
    });
    notes.dedup_by(|later, first| {
        later.pitch == first.pitch && (later.start_beat - first.start_beat).abs() < 1e-9
    });
    for index in 1..notes.len() {
        let (pitch, start) = (notes[index].pitch, notes[index].start_beat);
        let earlier = &mut notes[index - 1];
        if earlier.pitch == pitch {
            earlier.duration_beats = earlier.duration_beats.min(start - earlier.start_beat);
        }
    }
}

/// What was played and is waiting to be placed.
#[derive(Debug, Clone, Copy)]
enum Heard {
    /// A key going down with its velocity; `None` for one coming up.
    Key { pitch: u8, velocity: Option<u8> },
    /// A wheel or the aftertouch.
    Gesture(MidiExpression),
}

/// Something played, waiting for the engine to say where it happened.
#[derive(Debug, Clone, Copy)]
struct Waiting {
    heard: Heard,
    /// Beats between the sound of the key and the position stamped.
    lead_beats: f64,
}

#[derive(Debug)]
struct Take {
    track: TrackId,
    start_beats: f64,
    loop_region: Option<(f64, f64)>,
    /// The notes closed so far, at song positions.
    notes: Vec<MidiNote>,
    /// The wheels and aftertouch, at song positions.
    controllers: Vec<ControllerEvent>,
    /// Where each gesture was last written.
    wrote_at: [Option<f64>; 3],
    /// Keys down: where each went down, and how hard.
    held: HashMap<u8, (f64, u8)>,
    waiting: HashMap<u32, Waiting>,
    /// Where the take ends, once stopped, and when that was asked.
    stopped: Option<(f64, Instant)>,
    /// A count-in came first: the song stood at the start while it ran.
    counted_in: bool,
}

impl Take {
    /// Keeps a gesture, a moving wheel at most once per hundredth of a
    /// beat. What an earlier pass of the loop wrote where the wheel now
    /// moves is replaced, as when Live overdubs a controller.
    fn write_gesture(&mut self, beat: f64, expression: MidiExpression) {
        let slot = expression.slot();
        let from = self.wrote_at[slot];
        let replaced = |at: f64| match from {
            Some(from) if from <= beat => at > from && at <= beat,
            // The loop turned between the two.
            Some(from) => at > from || at <= beat,
            None => false,
        };
        let held = from.and_then(|from| {
            self.controllers
                .iter()
                .rev()
                .find(|event| event.expression.slot() == slot && event.beat <= from)
                .map(|event| event.expression)
        });
        if held.unwrap_or(MidiExpression::AT_REST[slot]) == expression {
            return;
        }
        self.wrote_at[slot] = Some(beat);
        if let (Some(from), Some(last)) = (
            from,
            self.controllers
                .iter_mut()
                .rev()
                .find(|event| event.expression.slot() == slot),
        ) {
            if (0.0..GESTURE_SPACING).contains(&(beat - from)) && last.beat == from {
                last.expression = expression;
                self.wrote_at[slot] = Some(from);
                return;
            }
        }
        self.controllers
            .retain(|event| event.expression.slot() != slot || !replaced(event.beat));
        let at = self.controllers.partition_point(|event| event.beat <= beat);
        self.controllers
            .insert(at, ControllerEvent { beat, expression });
    }

    /// Ends the note `pitch` at `end`; one released in an earlier pass of
    /// the loop than it ends in lasts to the loop's end.
    fn close(&mut self, pitch: u8, end: f64) {
        let Some((start, velocity)) = self.held.remove(&pitch) else {
            return;
        };
        // Let go before the count-in was over: not part of the take.
        if self.counted_in && end <= self.start_beats && start <= self.start_beats {
            return;
        }
        let end = match self.loop_region {
            Some((_, loop_end)) if end < start => loop_end,
            _ => end,
        };
        self.notes.push(MidiNote {
            play: Default::default(),
            pitch,
            velocity,
            start_beat: start,
            duration_beats: (end - start).max(SHORTEST_NOTE),
        });
    }
}

/// A finished take, ready to join its track: one clip's place and notes, the
/// notes counted from the clip's start.
#[derive(Debug, PartialEq)]
pub struct Landing {
    pub track: TrackId,
    pub position_beats: f64,
    pub duration_beats: f64,
    pub notes: Vec<MidiNote>,
    /// The wheels and aftertouch, counted as the notes and in beat order.
    pub controllers: Vec<ControllerEvent>,
}

impl Landing {
    /// Grows the landing over `under`, taking in the notes those clips play,
    /// loop passes written out.
    pub fn take_in(&mut self, under: &[UiNoteClip]) {
        let mut start = self.position_beats;
        let mut end = start + self.duration_beats;
        for clip in under {
            start = start.min(clip.position_beats);
            end = end.max(clip.position_beats + clip.duration_beats);
        }
        let moved = self.position_beats - start;
        for note in &mut self.notes {
            note.start_beat += moved;
        }
        for event in &mut self.controllers {
            event.beat += moved;
        }
        // Where the take moved a wheel, its moves stand.
        let mut touched: [Option<(f64, f64)>; 3] = [None; 3];
        for event in &self.controllers {
            let span = &mut touched[event.expression.slot()];
            let (first, last) = span.unwrap_or((event.beat, event.beat));
            *span = Some((first.min(event.beat), last.max(event.beat)));
        }
        let mut below = Vec::new();
        for clip in under {
            below.extend(
                visible_controllers(clip, 0.0, clip.duration_beats)
                    .into_iter()
                    .map(|event| ControllerEvent {
                        beat: clip.position_beats + event.beat - start,
                        ..event
                    }),
            );
            for note in &clip.notes {
                for at in clip.note_occurrences(note.start_beat) {
                    if (0.0..clip.duration_beats).contains(&at) {
                        self.notes.push(MidiNote {
                            start_beat: clip.position_beats + at - start,
                            duration_beats: note.duration_beats.min(clip.duration_beats - at),
                            ..*note
                        });
                    }
                }
            }
        }
        below.retain(|event: &ControllerEvent| {
            touched[event.expression.slot()]
                .is_none_or(|(first, last)| event.beat < first || event.beat > last)
        });
        self.controllers.append(&mut below);
        self.notes.sort_by(|a, b| {
            a.start_beat
                .total_cmp(&b.start_beat)
                .then(a.pitch.cmp(&b.pitch))
        });
        sort_controllers(&mut self.controllers);
        self.position_beats = start;
        self.duration_beats = end - start;
    }
}

#[derive(Debug, Default)]
pub struct MidiRecordingState {
    /// The MIDI track the keyboards play and record into.
    pub armed: Option<TrackId>,
    /// The identity the take is drawn under while it is recorded.
    pub preview_id: foniq_core::id::ClipId,
    take: Option<Take>,
    next_token: u32,
}

impl MidiRecordingState {
    /// Whether a take is still taking keys.
    pub fn is_recording(&self) -> bool {
        self.take
            .as_ref()
            .is_some_and(|take| take.stopped.is_none())
    }

    /// Whether a take exists, stopped or not.
    pub fn is_busy(&self) -> bool {
        self.take.is_some()
    }

    /// Notes recorded or being held.
    pub fn note_count(&self) -> usize {
        self.take
            .as_ref()
            .map_or(0, |take| take.notes.len() + take.held.len())
    }

    /// The clip the take would make if it ended at `now_beats`, to be drawn
    /// while it is recorded.
    pub fn preview(&self, now_beats: f64) -> Option<Landing> {
        let take = self.take.as_ref()?;
        let mut notes = take.notes.clone();
        for (&pitch, &(start, velocity)) in &take.held {
            notes.push(MidiNote {
                play: Default::default(),
                pitch,
                velocity,
                start_beat: start,
                duration_beats: (now_beats - start).max(SHORTEST_NOTE),
            });
        }
        landing(Take {
            track: take.track,
            start_beats: take.start_beats,
            loop_region: take.loop_region,
            notes,
            controllers: take.controllers.clone(),
            wrote_at: [None; 3],
            held: HashMap::new(),
            waiting: HashMap::new(),
            stopped: None,
            counted_in: false,
        })
    }

    /// Starts a take on the armed track at `start_beats`.
    pub fn begin(&mut self, start_beats: f64, loop_region: Option<(f64, f64)>) -> bool {
        let Some(track) = self.armed.filter(|_| self.take.is_none()) else {
            return false;
        };
        self.take = Some(Take {
            track,
            start_beats,
            loop_region: loop_region.filter(|(start, end)| end > start),
            notes: Vec::new(),
            controllers: Vec::new(),
            wrote_at: [None; 3],
            held: HashMap::new(),
            waiting: HashMap::new(),
            stopped: None,
            counted_in: false,
        });
        true
    }

    /// The take just begun starts behind a count-in. Keys let go during it
    /// are left out; keys still down when it ends open the take.
    pub fn wait_for_count_in(&mut self) {
        if let Some(take) = &mut self.take {
            take.counted_in = true;
        }
    }

    /// Notes a key of the recorded track; the token to have it stamped with,
    /// `None` outside a take.
    pub fn expect(
        &mut self,
        track: TrackId,
        pitch: u8,
        velocity: Option<u8>,
        lead_beats: f64,
    ) -> Option<u32> {
        self.await_place(track, Heard::Key { pitch, velocity }, lead_beats)
    }

    /// As [`Self::expect`], for a wheel or the aftertouch.
    pub fn expect_gesture(
        &mut self,
        track: TrackId,
        expression: MidiExpression,
        lead_beats: f64,
    ) -> Option<u32> {
        self.await_place(track, Heard::Gesture(expression), lead_beats)
    }

    fn await_place(&mut self, track: TrackId, heard: Heard, lead_beats: f64) -> Option<u32> {
        let take = self
            .take
            .as_mut()
            .filter(|take| take.track == track && take.stopped.is_none())?;
        self.next_token = self.next_token.wrapping_add(1);
        take.waiting
            .insert(self.next_token, Waiting { heard, lead_beats });
        Some(self.next_token)
    }

    /// The engine places the key `token` was given to at `position_beats`.
    pub fn stamped(&mut self, token: u32, position_beats: f64) {
        let Some(take) = self.take.as_mut() else {
            return;
        };
        let Some(key) = take.waiting.remove(&token) else {
            return;
        };
        let mut beat = position_beats - key.lead_beats;
        // The song stands at the start during a count-in: a key heard then
        // belongs there, not to the end of a loop's earlier pass.
        let counting = take.counted_in && position_beats <= take.start_beats;
        match take.loop_region.filter(|_| !counting) {
            // Just after the loop turned, a key may belong to the end of the
            // pass before.
            Some((start, end)) if beat < start && position_beats >= start => beat += end - start,
            Some(_) => {}
            // A key played into the first moment counts from the start.
            None => beat = beat.max(take.start_beats),
        }
        let beat = beat.max(0.0);
        match key.heard {
            Heard::Key {
                pitch,
                velocity: Some(velocity),
            } => {
                take.close(pitch, beat);
                take.held.insert(pitch, (beat, velocity));
            }
            Heard::Key {
                pitch,
                velocity: None,
            } => take.close(pitch, beat),
            Heard::Gesture(expression) => take.write_gesture(beat, expression),
        }
    }

    /// Stops taking keys; those still down end at `end_beats`.
    pub fn stop(&mut self, end_beats: f64, now: Instant) {
        if let Some(take) = self.take.as_mut().filter(|take| take.stopped.is_none()) {
            take.stopped = Some((end_beats, now));
        }
    }

    /// Drops the take, as when its track is gone.
    pub fn discard(&mut self) {
        self.take = None;
    }

    /// The finished take once every key is placed, or has had its time;
    /// `Some(None)` for one nothing was played into.
    pub fn finish(&mut self, now: Instant, grid: Option<RecordGrid>) -> Option<Option<Landing>> {
        let ready = self.take.as_ref().is_some_and(|take| {
            take.stopped.is_some_and(|(_, since)| {
                take.waiting.is_empty() || now.saturating_duration_since(since) >= PLACE_TIMEOUT
            })
        });
        if !ready {
            return None;
        }
        let mut take = self.take.take()?;
        let end = take.stopped.map_or(take.start_beats, |(end, _)| end);
        let held: Vec<u8> = take.held.keys().copied().collect();
        for pitch in held {
            take.close(pitch, end);
        }
        if let Some(grid) = grid {
            quantize(&mut take.notes, grid, take.loop_region);
        }
        Some(landing(take))
    }
}

/// The clip a take's notes make: whole beats round the first and last.
fn landing(take: Take) -> Option<Landing> {
    let mut notes = take.notes;
    let mut controllers = take.controllers;
    // A take of wheel moves alone makes a clip too.
    let first = notes
        .iter()
        .map(|n| n.start_beat)
        .min_by(f64::total_cmp)
        .or_else(|| controllers.iter().map(|c| c.beat).min_by(f64::total_cmp))?;
    let last = notes
        .iter()
        .map(|n| n.start_beat + n.duration_beats)
        .chain(controllers.iter().map(|c| c.beat))
        .max_by(f64::total_cmp)?;
    let position = first.floor();
    let duration = (last.ceil() - position).max(1.0);
    for note in &mut notes {
        note.start_beat -= position;
    }
    notes.sort_by(|a, b| {
        a.start_beat
            .total_cmp(&b.start_beat)
            .then(a.pitch.cmp(&b.pitch))
    });
    for event in &mut controllers {
        event.beat = (event.beat - position).max(0.0);
    }
    controllers.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    Some(Landing {
        track: take.track,
        position_beats: position,
        duration_beats: duration,
        notes,
        controllers,
    })
}

#[cfg(test)]
#[path = "midi_recording_tests.rs"]
mod tests;
