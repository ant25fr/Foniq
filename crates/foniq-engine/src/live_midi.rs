//! Notes played on a hardware keyboard, sent to the engine from the thread of
//! the MIDI driver without going through the interface: the note is heard at
//! the next audio block, not at the next frame of the interface.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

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
    /// Where in the block the key went down or up, in frames from its start;
    /// `0` for a note with no stamp, played at the start.
    pub frame: u32,
}

impl LiveNote {
    /// The same key edge, placed `frame` frames into the block.
    pub fn at(self, frame: u32) -> Self {
        Self { frame, ..self }
    }

    pub fn on(track_id: TrackId, pitch: u8, velocity: u8) -> Self {
        Self {
            track_id,
            pitch,
            velocity: velocity.clamp(1, 127),
            frame: 0,
        }
    }

    pub fn off(track_id: TrackId, pitch: u8) -> Self {
        Self {
            track_id,
            pitch,
            velocity: 0,
            frame: 0,
        }
    }
}

/// Where the block being rendered started, as the MIDI driver's thread reads
/// it to place a key inside the block that follows: the note keeps the
/// distance it arrived at from the start of its block, so the delay between
/// the key and the sound is one block for every note instead of anything up
/// to one block more or less.
#[derive(Debug)]
pub struct LiveClock {
    epoch: Instant,
    started_ns: AtomicU64,
    frames: AtomicU32,
    sample_rate: AtomicU32,
}

impl LiveClock {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            epoch: Instant::now(),
            started_ns: AtomicU64::new(0),
            frames: AtomicU32::new(0),
            sample_rate: AtomicU32::new(0),
        })
    }

    /// Called by the audio thread once a block's keys are taken: the block
    /// that starts at `started` is `frames` long. Allocates and locks nothing.
    pub fn stamp(&self, started: Instant, frames: usize, sample_rate: u32) {
        let ns = started.saturating_duration_since(self.epoch).as_nanos();
        self.started_ns
            .store(u64::try_from(ns).unwrap_or(u64::MAX), Ordering::Relaxed);
        self.frames
            .store(u32::try_from(frames).unwrap_or(u32::MAX), Ordering::Relaxed);
        self.sample_rate.store(sample_rate, Ordering::Relaxed);
    }

    /// The frame of the block a key that arrived at `at` takes: how far into
    /// the last stamped block it came, never past the block's last frame.
    pub fn frame_for(&self, at: Instant) -> u32 {
        let frames = u64::from(self.frames.load(Ordering::Relaxed));
        let rate = u64::from(self.sample_rate.load(Ordering::Relaxed));
        if frames == 0 || rate == 0 {
            return 0;
        }
        let at_ns = at.saturating_duration_since(self.epoch).as_nanos();
        let since = at_ns.saturating_sub(u128::from(self.started_ns.load(Ordering::Relaxed)));
        let into = since.saturating_mul(u128::from(rate)) / 1_000_000_000;
        u32::try_from(into.min(u128::from(frames - 1))).unwrap_or(0)
    }
}

/// The sending side, for the MIDI driver's thread.
pub type LiveNoteSender = Producer<LiveNote>;

pub fn live_note_ring() -> (LiveNoteSender, Consumer<LiveNote>) {
    RingBuffer::new(LIVE_NOTE_CAPACITY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_key_takes_the_frame_it_arrived_at_inside_the_stamped_block() {
        let clock = LiveClock::new();
        let start = Instant::now();
        clock.stamp(start, 256, 48_000);
        // 1 ms is 48 frames at 48 kHz.
        assert_eq!(clock.frame_for(start + Duration::from_millis(1)), 48);
        assert_eq!(clock.frame_for(start), 0);
        // Before the stamp, or long after the block: the nearest edge.
        assert_eq!(clock.frame_for(start - Duration::from_millis(1)), 0);
        assert_eq!(clock.frame_for(start + Duration::from_secs(1)), 255);
    }

    #[test]
    fn with_nothing_stamped_a_key_is_played_at_the_start() {
        let clock = LiveClock::new();
        assert_eq!(clock.frame_for(Instant::now()), 0);
        clock.stamp(Instant::now(), 0, 48_000);
        assert_eq!(clock.frame_for(Instant::now()), 0);
    }
}
