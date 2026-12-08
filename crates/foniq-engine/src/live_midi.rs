//! Notes played on a hardware keyboard, sent to the engine from the thread of
//! the MIDI driver without going through the interface: the note is heard at
//! the next audio block, not at the next frame of the interface.

use foniq_core::id::TrackId;
use rtrb::{Consumer, Producer, RingBuffer};

/// Room for the notes of a few blocks, played with all ten fingers.
pub const LIVE_NOTE_CAPACITY: usize = 256;

/// A key going down or up on a Track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveNote {
    pub track_id: TrackId,
    pub pitch: u8,
    /// `0` is the key going up: a key goes down with a velocity of 1 or more.
    pub velocity: u8,
}

impl LiveNote {
    pub fn on(track_id: TrackId, pitch: u8, velocity: u8) -> Self {
        Self {
            track_id,
            pitch,
            velocity: velocity.clamp(1, 127),
        }
    }

    pub fn off(track_id: TrackId, pitch: u8) -> Self {
        Self {
            track_id,
            pitch,
            velocity: 0,
        }
    }
}

/// The sending side, for the MIDI driver's thread.
pub type LiveNoteSender = Producer<LiveNote>;

pub fn live_note_ring() -> (LiveNoteSender, Consumer<LiveNote>) {
    RingBuffer::new(LIVE_NOTE_CAPACITY)
}
