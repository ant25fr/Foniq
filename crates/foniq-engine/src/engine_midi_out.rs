//! What a block sends to MIDI hardware: the notes of tracks that have an
//! output port, the wheels and aftertouch their clips write, and the clock,
//! transport messages and time code of the project (`foniq_core::midi_sync`).
//!
//! Everything here runs on the audio thread: it writes to a ring of fixed
//! capacity and never waits, allocates or talks to a driver.

use super::*;
use foniq_core::midi_expression::MidiExpression;
use foniq_core::midi_sync::{SyncBlock, MAX_MESSAGE_BYTES};
use foniq_core::note_output::BlockNote;
use foniq_core::track::TrackMidiOutput;

/// The part of a callback that just played, as the sync needs it.
pub(super) struct SyncSpan {
    pub playing: bool,
    /// Timeline position at its start, in samples at the project tempo.
    pub start_position: u64,
    /// How far the timeline moved, in the same samples.
    pub advance: u64,
    /// Output frames it spans.
    pub frames: u32,
    /// Output frames of the callback before it.
    pub offset: u32,
}

/// A jump bigger than this many beats from where the last block ended is a
/// locate: time code is read again from the timeline.
const LOCATE_BEATS: f64 = 1.0 / 2048.0;

impl AudioEngine {
    /// Writes the notes this block gave the tracks that have an output port.
    pub(super) fn emit_hardware_notes(&mut self) {
        let base = self.hardware_frame_base;
        let started = self.block_started;
        let rate = self.sample_rate;
        for track in &mut self.tracks {
            let Some(output) = track.midi_output else {
                track.hardware_notes.clear();
                track.hardware_held = 0;
                track.hardware_release_pending = false;
                track.hardware_controllers = MidiExpression::AT_REST;
                continue;
            };
            if std::mem::take(&mut track.hardware_release_pending) {
                release_held(
                    &mut self.midi_out,
                    output,
                    &mut track.hardware_held,
                    base,
                    started,
                    rate,
                );
            }
            // Ahead of the notes: a bend is there when its note starts.
            write_gestures(
                &mut self.midi_out,
                output,
                &mut track.hardware_controllers,
                track.written_controllers,
                base,
                started,
                rate,
            );
            // A release before a strike on the same frame.
            track
                .hardware_notes
                .sort_unstable_by_key(|note| (note.frame, note.on));
            for &note in track.hardware_notes.iter() {
                write_note(&mut self.midi_out, output, note, base, started, rate);
                let bit = 1u128 << (note.pitch & 127);
                if note.on {
                    track.hardware_held |= bit;
                } else {
                    track.hardware_held &= !bit;
                }
            }
            track.hardware_notes.clear();
        }
    }

    /// The track's notes go to another port, or none: what the old one holds
    /// ends first.
    pub(super) fn set_track_midi_output(
        &mut self,
        id: foniq_core::id::TrackId,
        output: Option<TrackMidiOutput>,
    ) {
        let started = self.block_started;
        let rate = self.sample_rate;
        let Some(track) = self.tracks.iter_mut().find(|track| track.id == id) else {
            return;
        };
        if track.midi_output == output {
            return;
        }
        if let Some(old) = track.midi_output {
            release_held(
                &mut self.midi_out,
                old,
                &mut track.hardware_held,
                0,
                started,
                rate,
            );
            write_gestures(
                &mut self.midi_out,
                old,
                &mut track.hardware_controllers,
                MidiExpression::AT_REST,
                0,
                started,
                rate,
            );
        }
        track.hardware_notes.clear();
        track.hardware_release_pending = false;
        track.midi_output = output;
    }

    /// Sends the clock, transport messages and time code the block calls for.
    pub(super) fn emit_midi_sync(&mut self, span: SyncSpan) {
        if self.midi_sync.settings().is_silent() && !self.midi_sync.is_running() {
            return;
        }
        let bpm = self.transport.bpm();
        if bpm <= 0.0 || span.frames == 0 {
            return;
        }
        let samples_per_beat = f64::from(self.sample_rate) * 60.0 / bpm;
        let start_beat = span.start_position as f64 / samples_per_beat;
        let end_beat = start_beat + span.advance as f64 / samples_per_beat;
        let seconds = f64::from(span.frames) / f64::from(self.sample_rate);
        let continuing =
            self.midi_sync.is_running() && (start_beat - self.midi_sync_beat).abs() <= LOCATE_BEATS;
        let start_seconds = if continuing {
            self.midi_sync_seconds
        } else if self.clock_domain == ClockDomain::Arrange {
            foniq_core::tempo::seconds_at(&self.master.playback_source.automation, start_beat, bpm)
        } else {
            start_beat * 60.0 / bpm
        };
        self.midi_sync_seconds = start_seconds + seconds;
        self.midi_sync_beat = end_beat;
        let block = SyncBlock {
            frames: span.frames,
            playing: span.playing,
            start_beat,
            end_beat,
            start_seconds,
            end_seconds: start_seconds + seconds,
        };
        let slots = self.midi_sync_slots;
        let (started, rate, offset) = (self.block_started, self.sample_rate, span.offset);
        let writer = &mut self.midi_out;
        self.midi_sync.process(block, &mut |event| {
            let mut bytes = [0u8; MAX_MESSAGE_BYTES];
            let length = event.message.encode(&mut bytes);
            for slot in 0..crate::midi_out::MIDI_OUT_SLOTS as u8 {
                if slots & (1 << slot) != 0 {
                    writer.write(slot, &bytes[..length], offset + event.frame, started, rate);
                }
            }
        });
    }
}

fn write_note(
    writer: &mut crate::midi_out::MidiOutWriter,
    output: TrackMidiOutput,
    note: BlockNote,
    base: u32,
    started: std::time::Instant,
    rate: u32,
) {
    let channel = output.channel & 15;
    let bytes = if note.on {
        [
            0x90 | channel,
            note.pitch & 127,
            note.velocity.clamp(1, 127),
        ]
    } else {
        [0x80 | channel, note.pitch & 127, 0]
    };
    writer.write(output.slot, &bytes, base + note.frame, started, rate);
}

/// Sends the gestures that differ from the ones the port last had.
fn write_gestures(
    writer: &mut crate::midi_out::MidiOutWriter,
    output: TrackMidiOutput,
    held: &mut [MidiExpression; 3],
    wanted: [MidiExpression; 3],
    frame: u32,
    started: std::time::Instant,
    rate: u32,
) {
    for (gesture, held) in wanted.into_iter().zip(held) {
        if gesture == *held {
            continue;
        }
        *held = gesture;
        let mut bytes = gesture.bytes();
        bytes[0] |= output.channel & 15;
        // Channel aftertouch has one data byte.
        let length = if matches!(gesture, MidiExpression::Pressure(_)) {
            2
        } else {
            3
        };
        writer.write(output.slot, &bytes[..length], frame, started, rate);
    }
}

/// Ends every note the hardware was told to hold, and says all notes off.
fn release_held(
    writer: &mut crate::midi_out::MidiOutWriter,
    output: TrackMidiOutput,
    held: &mut u128,
    frame: u32,
    started: std::time::Instant,
    rate: u32,
) {
    if *held == 0 {
        return;
    }
    let channel = output.channel & 15;
    for pitch in 0..128u8 {
        if *held & (1u128 << pitch) != 0 {
            writer.write(
                output.slot,
                &[0x80 | channel, pitch, 0],
                frame,
                started,
                rate,
            );
        }
    }
    // Controller 123: all notes off, for a synth that lost count.
    writer.write(output.slot, &[0xB0 | channel, 123, 0], frame, started, rate);
    *held = 0;
}
