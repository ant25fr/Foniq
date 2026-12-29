//! Standard MIDI Files read into beat-timed notes, one entry per track that plays.

use std::path::Path;

use crate::meter::{MeterMap, TimeSignature};
use crate::midi::{MidiNote, NOTE_CONTENT_END_BEATS};
use crate::midi_expression::{ControllerEvent, MidiExpression};

/// Extensions a file must carry to be offered as a MIDI file.
const MIDI_FILE_EXTENSIONS: &[&str] = &["mid", "midi"];

/// The General MIDI percussion channel (channel 10), zero-based.
const DRUM_CHANNEL: u8 = 9;

/// A MIDI file's notes, timed in beats from its own quarter-note resolution.
#[derive(Debug, Clone, PartialEq)]
pub struct MidiFile {
    /// The tracks that play notes, in file order.
    pub tracks: Vec<MidiFileTrack>,
    /// The file's last End of Track, or its last note's end if that is later.
    pub length_beats: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MidiFileTrack {
    pub name: Option<String>,
    /// Sorted by start, then pitch.
    pub notes: Vec<MidiNote>,
    /// Wheel and aftertouch moves, in beat order.
    pub controllers: Vec<ControllerEvent>,
    /// Every note sits on the General MIDI percussion channel.
    pub on_drum_channel: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MidiFileError {
    /// The bytes are not a Standard MIDI File.
    Malformed(String),
    /// Timed in SMPTE frames rather than beats.
    TimecodeTiming,
    /// A type 2 file, whose tracks are independent patterns.
    SequentialPatterns,
    NoNotes,
}

impl std::fmt::Display for MidiFileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Malformed(reason) => write!(f, "not a readable MIDI file ({reason})"),
            Self::TimecodeTiming => f.write_str("SMPTE-timed MIDI files are not supported"),
            Self::SequentialPatterns => {
                f.write_str("type 2 MIDI files of separate patterns are not supported")
            }
            Self::NoNotes => f.write_str("the MIDI file has no notes"),
        }
    }
}

impl std::error::Error for MidiFileError {}

/// Ticks a quarter note in written files.
const WRITE_TICKS_PER_BEAT: u16 = 960;

/// A track to write: its name, notes timed in beats, and whether it plays
/// drums (written on the General MIDI percussion channel).
pub struct MidiExportTrack {
    pub name: String,
    pub notes: Vec<MidiNote>,
    /// Wheel and aftertouch moves, on the timeline, in beat order.
    pub controllers: Vec<ControllerEvent>,
    pub drums: bool,
}

/// The wheel and aftertouch moves an Arrangement note clip plays, timed on
/// the timeline; each clip lets go of them where it ends.
pub fn timeline_controllers(clip: &crate::midi::NoteClipInfo) -> Vec<ControllerEvent> {
    let mut events = crate::midi_expression::played_controllers(
        &clip.controllers,
        crate::clip_timeline::BeatClipTimeline::new(
            clip.resolved_start_marker_beats(),
            clip.loop_start_beats,
            clip.loop_end_beats,
            clip.duration_beats,
            clip.loop_enabled,
        ),
        clip.loop_enabled.then_some(clip.loop_start_beats),
        0.0,
        clip.duration_beats,
    );
    let held = crate::midi_expression::controllers_at(&events, clip.duration_beats);
    events.extend(
        held.into_iter()
            .zip(MidiExpression::AT_REST)
            .filter(|(held, rest)| held != rest)
            .map(|(_, expression)| ControllerEvent {
                beat: clip.duration_beats,
                expression,
            }),
    );
    for event in &mut events {
        event.beat += clip.position_beats;
    }
    events
}

/// The notes an Arrangement note clip plays, timed on the timeline: loops
/// unrolled over the clip's length, repeats written out and notes cut where
/// the clip or loop stops them. Each pass draws its note's chance as the
/// engine does, so what is written is what was heard.
pub fn timeline_notes(clip: &crate::midi::NoteClipInfo) -> Vec<MidiNote> {
    let timeline = crate::clip_timeline::BeatClipTimeline::new(
        clip.resolved_start_marker_beats(),
        clip.loop_start_beats,
        clip.loop_end_beats,
        clip.duration_beats,
        clip.loop_enabled,
    );
    let mut notes = Vec::new();
    for note in &clip.notes {
        for at in timeline.occurrences_of(note.start_beat) {
            if !crate::note_play::sounds(
                clip.id.raw(),
                note.pitch,
                note.start_beat,
                at - note.start_beat,
                note.play.chance(),
            ) {
                continue;
            }
            let mut room = clip.duration_beats - at;
            if timeline.is_looping() {
                room = room.min(clip.loop_end_beats - note.start_beat);
            }
            for hit in note.hits() {
                let from = hit.start_beat - note.start_beat;
                let length = hit.duration_beats.min(room - from);
                if length > 0.0 {
                    notes.push(MidiNote {
                        start_beat: clip.position_beats + at + from,
                        duration_beats: length,
                        ..hit
                    });
                }
            }
        }
    }
    notes.sort_by(|a, b| {
        a.start_beat
            .total_cmp(&b.start_beat)
            .then(a.pitch.cmp(&b.pitch))
    });
    notes
}

/// A tempo as the file says it.
pub fn microseconds_per_beat(bpm: f64) -> u32 {
    ((60_000_000.0 / bpm.max(1.0)).round() as u32).min(0x00FF_FFFF)
}

/// A type 1 Standard MIDI File: a tempo track, then one track each.
pub fn write(tracks: &[MidiExportTrack], bpm: f64) -> Result<Vec<u8>, MidiFileError> {
    write_timed(tracks, &[(0.0, bpm)], &[(0.0, 4, 4)])
}

/// As [`write`], with every tempo as `(beat, bpm)` and every time signature
/// as `(beat, numerator, denominator)`, each list in beat order.
pub fn write_timed(
    tracks: &[MidiExportTrack],
    tempos: &[(f64, f64)],
    signatures: &[(f64, u8, u8)],
) -> Result<Vec<u8>, MidiFileError> {
    write_marked(tracks, tempos, signatures, &[])
}

/// As [`write_timed`], with named markers as `(beat, name)` written in the
/// tempo track, where other software lists them.
pub fn write_marked(
    tracks: &[MidiExportTrack],
    tempos: &[(f64, f64)],
    signatures: &[(f64, u8, u8)],
    markers: &[(f64, String)],
) -> Result<Vec<u8>, MidiFileError> {
    use midly::num::{u15, u24, u28, u4, u7};
    use midly::{
        Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind,
    };

    if tracks.iter().all(|track| track.notes.is_empty()) {
        return Err(MidiFileError::NoNotes);
    }
    let event = |delta: u32, kind| TrackEvent {
        delta: u28::new(delta),
        kind,
    };
    let end = || TrackEventKind::Meta(MetaMessage::EndOfTrack);
    let ticks = |beat: f64| (beat.max(0.0) * f64::from(WRITE_TICKS_PER_BEAT)).round() as u32;
    let mut smf = Smf::new(Header::new(
        Format::Parallel,
        Timing::Metrical(u15::new(WRITE_TICKS_PER_BEAT)),
    ));
    // Signatures before tempos where both fall on one tick.
    let mut changes: Vec<(u32, u8, TrackEventKind)> = signatures
        .iter()
        .map(|&(beat, numerator, denominator)| {
            // The file says the denominator as a power of two, and counts
            // 24 MIDI clocks to the quarter note.
            let power = denominator.max(1).ilog2() as u8;
            let clocks = (96 / u32::from(denominator.max(1))).max(1) as u8;
            let signature = MetaMessage::TimeSignature(numerator, power, clocks, 8);
            (ticks(beat), 0, TrackEventKind::Meta(signature))
        })
        .chain(tempos.iter().map(|&(beat, bpm)| {
            let tempo = u24::new(microseconds_per_beat(bpm));
            (
                ticks(beat),
                1,
                TrackEventKind::Meta(MetaMessage::Tempo(tempo)),
            )
        }))
        .chain(markers.iter().map(|(beat, name)| {
            (
                ticks(*beat),
                2,
                TrackEventKind::Meta(MetaMessage::Marker(name.as_bytes())),
            )
        }))
        .collect();
    changes.sort_by_key(|&(tick, order, _)| (tick, order));
    let mut last = 0;
    let mut map: Vec<TrackEvent> = changes
        .into_iter()
        .map(|(tick, _, kind)| {
            let delta = tick - last;
            last = tick;
            event(delta, kind)
        })
        .collect();
    map.push(event(0, end()));
    smf.tracks.push(map);
    for track in tracks.iter().filter(|track| !track.notes.is_empty()) {
        let channel = u4::new(if track.drums { DRUM_CHANNEL } else { 0 });
        // (tick, is a note-on, pitch, velocity): offs sort before ons.
        let mut edges: Vec<(u32, bool, u8, u8)> = Vec::new();
        let mut notes = track.notes.clone();
        notes.sort_by(|a, b| a.start_beat.total_cmp(&b.start_beat));
        for (index, note) in notes.iter().enumerate() {
            let start = ticks(note.start_beat);
            let mut stop = ticks(note.start_beat + note.duration_beats).max(start + 1);
            // A repeat of the same key ends the one before it.
            if let Some(next) = notes[index + 1..]
                .iter()
                .find(|next| next.pitch == note.pitch)
            {
                stop = stop.min(ticks(next.start_beat));
            }
            if stop > start {
                edges.push((
                    start,
                    true,
                    note.pitch.min(127),
                    note.velocity.clamp(1, 127),
                ));
                edges.push((stop, false, note.pitch.min(127), 0));
            }
        }
        edges.sort_unstable_by_key(|&(tick, on, pitch, _)| (tick, on, pitch));
        let mut events = vec![event(
            0,
            TrackEventKind::Meta(MetaMessage::TrackName(track.name.as_bytes())),
        )];
        // A gesture comes before the notes of its tick, which start with it.
        let mut messages: Vec<(u32, u8, MidiMessage)> = edges
            .into_iter()
            .map(|(tick, on, pitch, velocity)| {
                let (key, vel) = (u7::new(pitch), u7::new(velocity));
                if on {
                    (tick, 2, MidiMessage::NoteOn { key, vel })
                } else {
                    (tick, 0, MidiMessage::NoteOff { key, vel })
                }
            })
            .chain(
                track
                    .controllers
                    .iter()
                    .map(|gesture| (ticks(gesture.beat), 1, channel_message(gesture.expression))),
            )
            .collect();
        messages.sort_by_key(|&(tick, order, _)| (tick, order));
        let mut last = 0;
        for (tick, _, message) in messages {
            events.push(event(
                tick - last,
                TrackEventKind::Midi { channel, message },
            ));
            last = tick;
        }
        events.push(event(0, end()));
        smf.tracks.push(events);
    }
    let mut bytes = Vec::new();
    smf.write_std(&mut bytes)
        .map_err(|error| MidiFileError::Malformed(error.to_string()))?;
    Ok(bytes)
}

fn channel_message(expression: MidiExpression) -> midly::MidiMessage {
    use midly::num::u7;
    use midly::MidiMessage;
    match expression.clamped() {
        MidiExpression::PitchBend(value) => MidiMessage::PitchBend {
            bend: midly::PitchBend::from_int(value),
        },
        MidiExpression::ModWheel(value) => MidiMessage::Controller {
            controller: u7::new(crate::midi_expression::MODULATION_WHEEL_CC),
            value: u7::new(value),
        },
        MidiExpression::Pressure(value) => MidiMessage::ChannelAftertouch {
            vel: u7::new(value),
        },
    }
}

/// The gesture a file's channel message carries, if the instruments hear it.
fn expression_of(message: midly::MidiMessage) -> Option<MidiExpression> {
    use midly::MidiMessage;
    match message {
        MidiMessage::PitchBend { bend } => Some(MidiExpression::PitchBend(bend.as_int())),
        MidiMessage::Controller { controller, value }
            if controller.as_int() == crate::midi_expression::MODULATION_WHEEL_CC =>
        {
            Some(MidiExpression::ModWheel(value.as_int()))
        }
        MidiMessage::ChannelAftertouch { vel } => Some(MidiExpression::Pressure(vel.as_int())),
        _ => None,
    }
}

pub fn is_midi_file_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            MIDI_FILE_EXTENSIONS
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(extension))
        })
}

impl MidiFile {
    pub fn read(bytes: &[u8]) -> Result<Self, MidiFileError> {
        // SMPTE timing is refused anyway; checking it first keeps midly from
        // negating an `i8` of -128 (a panic in debug builds) on a corrupt
        // header.
        if bytes.starts_with(b"MThd") && bytes.get(12).is_some_and(|byte| byte & 0x80 != 0) {
            return Err(MidiFileError::TimecodeTiming);
        }
        // A file is outside data: whatever else the parser trips on is a
        // malformed file, never a crash.
        let smf = std::panic::catch_unwind(|| midly::Smf::parse(bytes))
            .map_err(|_| MidiFileError::Malformed("unreadable MIDI data".into()))?
            .map_err(|error| MidiFileError::Malformed(error.to_string()))?;
        let ticks_per_beat = match smf.header.timing {
            midly::Timing::Metrical(ticks) => f64::from(ticks.as_int().max(1)),
            midly::Timing::Timecode(..) => return Err(MidiFileError::TimecodeTiming),
        };
        if smf.header.format == midly::Format::Sequential {
            return Err(MidiFileError::SequentialPatterns);
        }
        // A corrupt delta can end a track hundreds of millions of beats on:
        // nothing is kept past what a note Clip can hold.
        let beats = |tick: u64| (tick as f64 / ticks_per_beat).min(NOTE_CONTENT_END_BEATS);
        let mut end_tick = 0;
        let mut tracks = Vec::new();
        let read: Vec<_> = smf
            .tracks
            .iter()
            .map(|events| TickTrack::read(events))
            .collect();
        // Wheels written on a track of their own belong to the notes of
        // their channel.
        let loose: Vec<_> = read
            .iter()
            .filter(|track| track.notes.is_empty())
            .flat_map(|track| track.controllers.iter().copied())
            .collect();
        for track in read {
            end_tick = end_tick.max(track.end_tick);
            if track.notes.is_empty() {
                continue;
            }
            let channels = track
                .notes
                .iter()
                .fold(0u16, |mask, note| mask | 1 << (note.channel & 0x0f));
            let mut notes: Vec<_> = track
                .notes
                .iter()
                .filter(|note| beats(note.start) < NOTE_CONTENT_END_BEATS)
                .map(|note| MidiNote {
                    pitch: note.pitch,
                    velocity: note.velocity,
                    start_beat: beats(note.start),
                    // A note ended on its own tick still sounds for one.
                    duration_beats: beats((note.end - note.start).max(1))
                        .min(NOTE_CONTENT_END_BEATS - beats(note.start)),
                    play: Default::default(),
                })
                .collect();
            MidiNote::sort(&mut notes);
            let mut controllers: Vec<_> = track
                .controllers
                .iter()
                .chain(
                    loose
                        .iter()
                        .filter(|(_, channel, _)| channels & (1 << (channel & 0x0f)) != 0),
                )
                .map(|&(tick, _, expression)| ControllerEvent {
                    beat: beats(tick),
                    expression,
                })
                .collect();
            crate::midi_expression::sort_controllers(&mut controllers);
            tracks.push(MidiFileTrack {
                controllers,
                name: track.name,
                on_drum_channel: track.notes.iter().all(|note| note.channel == DRUM_CHANNEL),
                notes,
            });
        }
        if tracks.is_empty() {
            return Err(MidiFileError::NoNotes);
        }
        let last_note_end = tracks
            .iter()
            .flat_map(|track| &track.notes)
            .map(MidiNote::end_beat)
            .fold(0.0, f64::max);
        Ok(Self {
            tracks,
            length_beats: beats(end_tick).max(last_note_end),
        })
    }

    /// The tempo a file opens at: its first Set Tempo, in beats per minute.
    /// `None` when it sets none, or one that makes no sense.
    pub fn read_tempo(bytes: &[u8]) -> Option<f64> {
        let smf = std::panic::catch_unwind(|| midly::Smf::parse(bytes))
            .ok()?
            .ok()?;
        let microseconds = smf
            .tracks
            .iter()
            .flatten()
            .find_map(|event| match event.kind {
                midly::TrackEventKind::Meta(midly::MetaMessage::Tempo(tempo)) => {
                    Some(tempo.as_int())
                }
                _ => None,
            })?;
        let bpm = 60_000_000.0 / f64::from(microseconds.max(1));
        (20.0..=999.0).contains(&bpm).then_some(bpm)
    }

    /// Every Set Tempo of a file as `(beat, bpm)`, in beat order. Of two on
    /// one tick the later wins, and a tempo that changes nothing is left out.
    /// Empty for a file with none that makes sense.
    pub fn read_tempo_changes(bytes: &[u8]) -> Vec<(f64, f64)> {
        let Some(smf) = std::panic::catch_unwind(|| midly::Smf::parse(bytes))
            .ok()
            .and_then(Result::ok)
        else {
            return Vec::new();
        };
        let midly::Timing::Metrical(ticks) = smf.header.timing else {
            return Vec::new();
        };
        let ticks_per_beat = f64::from(ticks.as_int().max(1));
        let mut found = Vec::new();
        for events in &smf.tracks {
            let mut tick = 0u64;
            for event in events {
                tick = tick.saturating_add(u64::from(event.delta.as_int()));
                if let midly::TrackEventKind::Meta(midly::MetaMessage::Tempo(tempo)) = event.kind {
                    let bpm = 60_000_000.0 / f64::from(tempo.as_int().max(1));
                    if (20.0..=999.0).contains(&bpm) {
                        let beat = (tick as f64 / ticks_per_beat).min(NOTE_CONTENT_END_BEATS);
                        found.push((beat, bpm));
                    }
                }
            }
        }
        // Stable: of two on one tick, the later in the file stays last.
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut changes: Vec<(f64, f64)> = Vec::with_capacity(found.len());
        for (beat, bpm) in found {
            if changes.last().is_some_and(|last| last.0 == beat) {
                changes.pop();
            }
            if changes.last().is_none_or(|last| last.1 != bpm) {
                changes.push((beat, bpm));
            }
        }
        changes
    }

    /// The time signatures of a file, on the bars they fall on. A change
    /// inside a bar moves to the nearest bar line; signatures Foniq cannot
    /// count are skipped, and 4/4 holds until the first one.
    pub fn read_signatures(bytes: &[u8]) -> MeterMap {
        let mut map = MeterMap::default();
        let Some(smf) = std::panic::catch_unwind(|| midly::Smf::parse(bytes))
            .ok()
            .and_then(Result::ok)
        else {
            return map;
        };
        let midly::Timing::Metrical(ticks) = smf.header.timing else {
            return map;
        };
        let ticks_per_beat = f64::from(ticks.as_int().max(1));
        let mut changes = Vec::new();
        for events in &smf.tracks {
            let mut tick = 0u64;
            for event in events {
                tick = tick.saturating_add(u64::from(event.delta.as_int()));
                if let midly::TrackEventKind::Meta(midly::MetaMessage::TimeSignature(
                    numerator,
                    power,
                    ..,
                )) = event.kind
                {
                    let signature = 1u8
                        .checked_shl(u32::from(power))
                        .and_then(|denominator| TimeSignature::new(numerator, denominator));
                    if let Some(signature) = signature {
                        let beat = (tick as f64 / ticks_per_beat).min(NOTE_CONTENT_END_BEATS);
                        changes.push((beat, signature));
                    }
                }
            }
        }
        // Stable: of two on one tick, the later in the file wins.
        changes.sort_by(|a, b| a.0.total_cmp(&b.0));
        // The bar and beat of the last change placed, and its bar length.
        let (mut bar, mut start, mut length) = (0u32, 0.0, TimeSignature::FOUR_FOUR.bar_length());
        for (beat, signature) in changes {
            let bars = ((beat - start) / length).round().max(0.0);
            bar = bar.saturating_add(bars as u32);
            start += bars * length;
            length = signature.bar_length();
            map.set_change(bar, signature);
        }
        map
    }

    /// Every track's notes as one sorted list, for a single Clip.
    pub fn merged_notes(&self) -> Vec<MidiNote> {
        let mut notes: Vec<_> = self
            .tracks
            .iter()
            .flat_map(|track| track.notes.iter().copied())
            .collect();
        MidiNote::sort(&mut notes);
        notes
    }

    /// Every track's gestures as one list in beat order, for a single Clip.
    pub fn merged_controllers(&self) -> Vec<ControllerEvent> {
        let mut controllers: Vec<_> = self
            .tracks
            .iter()
            .flat_map(|track| track.controllers.iter().copied())
            .collect();
        crate::midi_expression::sort_controllers(&mut controllers);
        controllers
    }

    /// Every track is on the drum channel.
    pub fn on_drum_channel(&self) -> bool {
        self.tracks.iter().all(|track| track.on_drum_channel)
    }
}

struct TickNote {
    channel: u8,
    pitch: u8,
    velocity: u8,
    start: u64,
    end: u64,
}

/// One track's name and notes in ticks, paired from its note-on and note-off
/// events, and the tick it ends on.
struct TickTrack {
    name: Option<String>,
    notes: Vec<TickNote>,
    /// Wheel and aftertouch moves with their ticks and channels.
    controllers: Vec<(u64, u8, MidiExpression)>,
    end_tick: u64,
}

impl TickTrack {
    fn read(events: &[midly::TrackEvent<'_>]) -> Self {
        let mut reader = Self {
            name: None,
            notes: Vec::new(),
            controllers: Vec::new(),
            end_tick: 0,
        };
        // Indices into `notes` still sounding, one queue per channel and key,
        // oldest first, so overlapping notes on one key end first in, first
        // out. A queue per key keeps a crowded file linear: a note-off never
        // scans the notes held on other keys.
        let mut sounding: Vec<std::collections::VecDeque<usize>> = (0..16 * 128)
            .map(|_| std::collections::VecDeque::new())
            .collect();
        let key_slot =
            |channel: u8, key: u8| usize::from(channel & 0x0f) * 128 + usize::from(key & 0x7f);
        let mut tick = 0;
        for event in events {
            tick += u64::from(event.delta.as_int());
            match event.kind {
                midly::TrackEventKind::Midi { channel, message } => {
                    let channel = channel.as_int();
                    match message {
                        midly::MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                            sounding[key_slot(channel, key.as_int())].push_back(reader.notes.len());
                            reader.notes.push(TickNote {
                                channel,
                                pitch: key.as_int(),
                                velocity: vel.as_int(),
                                start: tick,
                                end: tick,
                            });
                        }
                        midly::MidiMessage::NoteOn { key, .. }
                        | midly::MidiMessage::NoteOff { key, .. } => {
                            if let Some(index) =
                                sounding[key_slot(channel, key.as_int())].pop_front()
                            {
                                reader.notes[index].end = tick;
                            }
                        }
                        message => {
                            if let Some(expression) = expression_of(message) {
                                reader.controllers.push((tick, channel, expression));
                            }
                        }
                    }
                }
                // midly reads on to the end of the chunk; whatever follows
                // End of Track is not part of the track.
                midly::TrackEventKind::Meta(midly::MetaMessage::EndOfTrack) => break,
                midly::TrackEventKind::Meta(midly::MetaMessage::TrackName(name)) => {
                    let name: String = String::from_utf8_lossy(name)
                        .chars()
                        .filter(|c| !c.is_control())
                        .collect();
                    // A blank name is no name: the file's is used instead.
                    reader.name = Some(name.trim().to_string())
                        .filter(|name| !name.is_empty())
                        .filter(|name| !name.is_empty());
                }
                _ => {}
            }
        }
        reader.end_tick = tick;
        for index in sounding.into_iter().flatten() {
            reader.notes[index].end = tick;
        }
        reader
    }
}

#[cfg(test)]
#[path = "midi_file_tests.rs"]
mod tests;

#[cfg(test)]
mod export_tests {
    use super::*;
    use crate::id::{ClipId, TrackId};
    use crate::midi::NoteClipInfo;

    #[test]
    fn the_wheel_and_aftertouch_of_a_file_are_read_back() {
        let moves = [
            (0.0, MidiExpression::PitchBend(-4096)),
            (1.0, MidiExpression::ModWheel(90)),
            (1.5, MidiExpression::Pressure(40)),
            (2.0, MidiExpression::PitchBend(0)),
        ]
        .map(|(beat, expression)| ControllerEvent { beat, expression });
        let bytes = write(
            &[MidiExportTrack {
                name: "Lead".into(),
                notes: vec![note(60, 0.0, 2.0)],
                controllers: moves.to_vec(),
                drums: false,
            }],
            120.0,
        )
        .unwrap();
        let file = MidiFile::read(&bytes).unwrap();
        assert_eq!(file.tracks[0].controllers, moves);
        assert_eq!(file.merged_controllers(), moves);
    }

    fn note(pitch: u8, start_beat: f64, duration_beats: f64) -> MidiNote {
        MidiNote {
            pitch,
            velocity: 90,
            start_beat,
            duration_beats,
            play: Default::default(),
        }
    }

    #[test]
    fn repeated_notes_are_written_out_hit_by_hit() {
        let note = MidiNote {
            pitch: 60,
            velocity: 100,
            start_beat: 1.0,
            duration_beats: 2.0,
            play: crate::note_play::NotePlay::new(50, 4),
        };
        let hits: Vec<_> = note.hits().collect();
        let starts: Vec<_> = hits.iter().map(|hit| hit.start_beat).collect();
        assert_eq!(starts, [1.0, 1.5, 2.0, 2.5]);
        assert!(hits.iter().all(|hit| hit.duration_beats == 0.5
            && hit.play.repeats() == 1
            && hit.play.chance() == 50));
        // A clip ending inside the note keeps the hits it reaches.
        let clip: crate::midi::NoteClipInfo = serde_json::from_value(serde_json::json!({
            "id": crate::id::ClipId::new(),
            "track_id": crate::id::TrackId::new(),
            "name": "Roll",
            "position_beats": 8.0,
            "duration_beats": 2.25,
            "notes": [MidiNote { play: crate::note_play::NotePlay::new(100, 4), ..note }],
        }))
        .unwrap();
        let played: Vec<_> = timeline_notes(&clip)
            .iter()
            .map(|hit| (hit.start_beat, hit.duration_beats))
            .collect();
        assert_eq!(played, [(9.0, 0.5), (9.5, 0.5), (10.0, 0.25)]);
    }

    #[test]
    fn a_looped_clip_is_unrolled_and_reads_back() {
        let clip = NoteClipInfo {
            controllers: Default::default(),
            muted: false,
            id: ClipId::new(),
            track_id: TrackId::new(),
            name: "Loop".into(),
            position_beats: 4.0,
            duration_beats: 5.0,
            notes: vec![note(60, 0.0, 1.0), note(64, 1.5, 2.0)],
            start_marker_beats: None,
            loop_enabled: true,
            loop_start_beats: 0.0,
            loop_end_beats: 2.0,
            groove_grid: Default::default(),
            scale: None,
            color_index: None,
        };
        let notes = timeline_notes(&clip);
        let timed: Vec<_> = notes
            .iter()
            .map(|n| (n.pitch, n.start_beat, n.duration_beats))
            .collect();
        assert_eq!(
            timed,
            [
                (60, 4.0, 1.0),
                (64, 5.5, 0.5),
                (60, 6.0, 1.0),
                (64, 7.5, 0.5),
                (60, 8.0, 1.0),
            ]
        );
        let bytes = write(
            &[MidiExportTrack {
                controllers: Vec::new(),
                name: "Keys".into(),
                notes: notes.clone(),
                drums: false,
            }],
            100.0,
        )
        .unwrap();
        let read = MidiFile::read(&bytes).unwrap();
        assert_eq!(read.tracks.len(), 1);
        assert_eq!(read.tracks[0].name.as_deref(), Some("Keys"));
        assert_eq!(read.tracks[0].notes, notes);
    }

    #[test]
    fn a_clip_s_wheel_is_exported_and_let_go_at_its_end() {
        let at = |beat, expression| ControllerEvent { beat, expression };
        let clip = NoteClipInfo {
            controllers: vec![at(1.0, MidiExpression::ModWheel(80))],
            muted: false,
            id: ClipId::new(),
            track_id: TrackId::new(),
            name: "Wheel".into(),
            position_beats: 4.0,
            duration_beats: 4.0,
            notes: vec![note(60, 0.0, 1.0)],
            start_marker_beats: None,
            loop_enabled: false,
            loop_start_beats: 0.0,
            loop_end_beats: 0.0,
            groove_grid: Default::default(),
            scale: None,
            color_index: None,
        };
        let controllers = timeline_controllers(&clip);
        assert_eq!(
            controllers,
            [
                at(5.0, MidiExpression::ModWheel(80)),
                at(8.0, MidiExpression::ModWheel(0))
            ]
        );
        let bytes = write(
            &[MidiExportTrack {
                name: "Keys".into(),
                notes: timeline_notes(&clip),
                controllers,
                drums: false,
            }],
            120.0,
        )
        .unwrap();
        let smf = midly::Smf::parse(&bytes).unwrap();
        let wheel: Vec<u8> = smf.tracks[1]
            .iter()
            .filter_map(|event| match event.kind {
                midly::TrackEventKind::Midi {
                    message: midly::MidiMessage::Controller { value, .. },
                    ..
                } => Some(value.as_int()),
                _ => None,
            })
            .collect();
        assert_eq!(wheel, [80, 0]);
    }

    #[test]
    fn nothing_to_play_is_an_error() {
        assert_eq!(write(&[], 120.0), Err(MidiFileError::NoNotes));
    }

    #[test]
    fn a_pass_that_loses_its_draw_is_not_written() {
        let clip = NoteClipInfo {
            controllers: Default::default(),
            muted: false,
            id: ClipId::new(),
            track_id: TrackId::new(),
            name: "Dice".into(),
            position_beats: 0.0,
            duration_beats: 200.0,
            notes: vec![MidiNote {
                play: crate::note_play::NotePlay::new(50, 2),
                ..note(60, 0.0, 1.0)
            }],
            start_marker_beats: None,
            loop_enabled: true,
            loop_start_beats: 0.0,
            loop_end_beats: 1.0,
            groove_grid: Default::default(),
            scale: None,
            color_index: None,
        };
        let written: Vec<f64> = timeline_notes(&clip)
            .iter()
            .map(|hit| hit.start_beat)
            .collect();
        // Exactly the passes the engine's draw lets through, with both hits.
        let heard: Vec<f64> = (0..200)
            .filter(|&pass| crate::note_play::sounds(clip.id.raw(), 60, 0.0, f64::from(pass), 50))
            .flat_map(|pass| [f64::from(pass), f64::from(pass) + 0.5])
            .collect();
        assert_eq!(written, heard);
        assert!(heard.len() > 100 && heard.len() < 300);
    }
}

#[cfg(test)]
mod timed_export_tests {
    use super::*;
    use midly::{MetaMessage, Smf, TrackEventKind};

    #[test]
    fn every_tempo_and_signature_lands_on_its_beat() {
        let track = MidiExportTrack {
            controllers: Vec::new(),
            name: "Keys".into(),
            notes: vec![MidiNote {
                pitch: 60,
                velocity: 100,
                start_beat: 0.0,
                duration_beats: 1.0,
                play: Default::default(),
            }],
            drums: false,
        };

        let bytes = write_timed(
            &[track],
            &[(0.0, 120.0), (8.0, 60.0)],
            &[(0.0, 4, 4), (8.0, 7, 8)],
        )
        .unwrap();

        let smf = Smf::parse(&bytes).unwrap();
        let mut at = 0;
        let mut seen = Vec::new();
        for event in &smf.tracks[0] {
            at += event.delta.as_int();
            match event.kind {
                TrackEventKind::Meta(MetaMessage::Tempo(micros)) => {
                    seen.push((at, micros.as_int(), 0));
                }
                TrackEventKind::Meta(MetaMessage::TimeSignature(numerator, power, ..)) => {
                    seen.push((at, u32::from(numerator), power));
                }
                _ => {}
            }
        }
        let later = 8 * u32::from(WRITE_TICKS_PER_BEAT);
        assert_eq!(
            seen,
            [
                (0, 4, 2),
                (0, 500_000, 0),
                (later, 7, 3),
                (later, 1_000_000, 0)
            ]
        );
    }
}
