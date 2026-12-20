//! MIDI sent to hardware: the engine writes what a block plays, the thread of
//! the MIDI output driver (`foniq-audio-io`) sends it.
//!
//! The audio thread never talks to a driver. It writes messages, each with the
//! frame of its block it belongs on, to a ring of fixed capacity; a full ring
//! drops the message and counts it, never grows or waits.

use std::time::Instant;

use foniq_core::midi_sync::MAX_MESSAGE_BYTES;
use rtrb::{Consumer, Producer, RingBuffer};

/// Room for a few blocks of clock, time code and a busy drum track.
pub const MIDI_OUT_CAPACITY: usize = 8192;

/// How many output ports a project can name. A message names its port by the
/// place it holds in the list the interface keeps.
pub const MIDI_OUT_SLOTS: usize = 8;

/// One message, on its way to a port.
#[derive(Debug, Clone, Copy)]
pub struct MidiOutMessage {
    /// Which of the [`MIDI_OUT_SLOTS`] ports.
    pub slot: u8,
    pub len: u8,
    pub bytes: [u8; MAX_MESSAGE_BYTES],
    /// When the block that holds it was rendered.
    pub block_start: Instant,
    /// How many frames after the start of that block it falls.
    pub frame: u32,
    /// The sample rate the frames count in.
    pub sample_rate: u32,
}

impl MidiOutMessage {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..usize::from(self.len).min(MAX_MESSAGE_BYTES)]
    }

    /// When it is due, after the output delay.
    pub fn due(&self, delay: std::time::Duration) -> Instant {
        let rate = u64::from(self.sample_rate.max(1));
        let offset = std::time::Duration::from_nanos(u64::from(self.frame) * 1_000_000_000 / rate);
        self.block_start + offset + delay
    }
}

pub type MidiOutSender = Producer<MidiOutMessage>;
pub type MidiOutReceiver = Consumer<MidiOutMessage>;

pub fn midi_out_ring() -> (MidiOutSender, MidiOutReceiver) {
    RingBuffer::new(MIDI_OUT_CAPACITY)
}

/// The writing end, with a count of what did not fit.
pub struct MidiOutWriter {
    sender: Option<MidiOutSender>,
    dropped: u64,
}

impl MidiOutWriter {
    pub fn new(sender: MidiOutSender) -> Self {
        Self {
            sender: Some(sender),
            dropped: 0,
        }
    }

    /// A writer with nowhere to write: every message is dropped uncounted.
    pub fn detached() -> Self {
        Self {
            sender: None,
            dropped: 0,
        }
    }

    pub fn is_attached(&self) -> bool {
        self.sender.is_some()
    }

    /// Messages lost to a full ring.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Writes a short message (a note, a controller) at `frame` of the block
    /// rendered at `block_start`.
    pub fn write(
        &mut self,
        slot: u8,
        bytes: &[u8],
        frame: u32,
        block_start: Instant,
        sample_rate: u32,
    ) {
        let Some(sender) = self.sender.as_mut() else {
            return;
        };
        if bytes.is_empty() || bytes.len() > MAX_MESSAGE_BYTES {
            return;
        }
        let mut message = MidiOutMessage {
            slot,
            len: bytes.len() as u8,
            bytes: [0; MAX_MESSAGE_BYTES],
            block_start,
            frame,
            sample_rate,
        };
        message.bytes[..bytes.len()].copy_from_slice(bytes);
        if sender.push(message).is_err() {
            self.dropped += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_message_is_due_at_its_frame_after_the_delay() {
        let (tx, mut rx) = midi_out_ring();
        let mut writer = MidiOutWriter::new(tx);
        let start = Instant::now();
        writer.write(2, &[0x90, 60, 100], 480, start, 48_000);
        let message = rx.pop().unwrap();
        assert_eq!(message.slot, 2);
        assert_eq!(message.bytes(), &[0x90, 60, 100]);
        // 480 frames at 48 kHz are 10 ms.
        assert_eq!(
            message.due(Duration::from_millis(5)),
            start + Duration::from_millis(15)
        );
    }

    #[test]
    fn a_full_ring_drops_and_counts_instead_of_growing() {
        let (tx, _rx) = midi_out_ring();
        let mut writer = MidiOutWriter::new(tx);
        let start = Instant::now();
        for _ in 0..MIDI_OUT_CAPACITY + 10 {
            writer.write(0, &[0xF8], 0, start, 48_000);
        }
        assert_eq!(writer.dropped(), 10);
    }

    #[test]
    fn a_detached_writer_and_a_bad_length_write_nothing() {
        let mut detached = MidiOutWriter::detached();
        detached.write(0, &[0xF8], 0, Instant::now(), 48_000);
        assert_eq!(detached.dropped(), 0);
        assert!(!detached.is_attached());
        let (tx, mut rx) = midi_out_ring();
        let mut writer = MidiOutWriter::new(tx);
        writer.write(0, &[], 0, Instant::now(), 48_000);
        writer.write(0, &[0; MAX_MESSAGE_BYTES + 1], 0, Instant::now(), 48_000);
        assert!(rx.pop().is_err());
    }
}
