//! Notes meant for a later block than the one being processed.
//!
//! The host stamps notes with their frame in its whole callback, then hands a
//! callback longer than one block over in several. A note past the end of a
//! block waits here for the block its frame falls in.

use super::shm::Event;

/// The most notes that can wait: as many as the event ring holds.
const CAPACITY: usize = 4_096;

pub(super) struct LateNotes {
    waiting: Vec<Event>,
    /// The notes being looked at again, kept to reuse its room.
    due: Vec<Event>,
}

impl Default for LateNotes {
    fn default() -> Self {
        Self {
            waiting: Vec::with_capacity(CAPACITY),
            due: Vec::with_capacity(CAPACITY),
        }
    }
}

impl LateNotes {
    /// Begins a block of `frames`, handing `apply` the waiting notes that fall
    /// in it, in the order they came.
    pub(super) fn start(&mut self, frames: u32, mut apply: impl FnMut(Event)) {
        std::mem::swap(&mut self.waiting, &mut self.due);
        for index in 0..self.due.len() {
            let event = self.due[index];
            self.hear(event, frames, &mut apply);
        }
        self.due.clear();
    }

    /// Hands `event` to `apply`, or keeps a note past a block of `frames`.
    pub(super) fn hear(&mut self, event: Event, frames: u32, mut apply: impl FnMut(Event)) {
        let later = match event {
            Event::NoteOn {
                pitch,
                velocity,
                frame,
            } if frame >= frames => Event::NoteOn {
                pitch,
                velocity,
                frame: frame - frames,
            },
            Event::NoteOff { pitch, frame } if frame >= frames => Event::NoteOff {
                pitch,
                frame: frame - frames,
            },
            // What was waiting belongs to before the reset.
            Event::Reset => {
                self.waiting.clear();
                return apply(event);
            }
            event => return apply(event),
        };
        if self.waiting.len() < CAPACITY {
            self.waiting.push(later);
        } else {
            apply(event);
        }
    }

    /// Forgets the waiting notes.
    pub(super) fn clear(&mut self) {
        self.waiting.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(pitch: u8, frame: u32) -> Event {
        Event::NoteOn {
            pitch,
            velocity: 100,
            frame,
        }
    }

    #[test]
    fn a_note_waits_for_the_block_its_frame_falls_in() {
        let mut late = LateNotes::default();
        let mut heard = Vec::new();
        // A callback of 10 000 frames handed over as 4096, 4096 and 1808.
        late.start(4_096, |event| heard.push((0, event)));
        for event in [
            on(60, 10),
            on(61, 4_096),
            Event::NoteOff {
                pitch: 61,
                frame: 9_000,
            },
        ] {
            late.hear(event, 4_096, |event| heard.push((0, event)));
        }
        late.start(4_096, |event| heard.push((1, event)));
        late.start(1_808, |event| heard.push((2, event)));
        assert_eq!(
            heard,
            [
                (0, on(60, 10)),
                (1, on(61, 0)),
                (
                    2,
                    Event::NoteOff {
                        pitch: 61,
                        frame: 808
                    }
                ),
            ]
        );
    }

    #[test]
    fn a_reset_drops_what_waited() {
        let mut late = LateNotes::default();
        let mut heard = Vec::new();
        late.hear(on(60, 600), 256, |event| heard.push(event));
        late.hear(Event::Reset, 256, |event| heard.push(event));
        late.start(1_024, |event| heard.push(event));
        assert_eq!(heard, [Event::Reset]);
    }
}
