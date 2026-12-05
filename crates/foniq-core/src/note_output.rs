//! The notes a device played during one process call, held in fixed capacity for the audio thread.

/// One note edge at a frame offset inside the block that produced it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockNote {
    pub frame: u32,
    pub pitch: u8,
    pub velocity: u8,
    pub on: bool,
}

impl BlockNote {
    pub fn on(frame: u32, pitch: u8, velocity: u8) -> Self {
        Self {
            frame,
            pitch,
            velocity,
            on: true,
        }
    }

    pub fn off(frame: u32, pitch: u8) -> Self {
        Self {
            frame,
            pitch,
            velocity: 0,
            on: false,
        }
    }
}

/// Storage is reserved up front, so a full buffer drops and counts further
/// notes instead of growing on the audio thread.
#[derive(Debug)]
pub struct NoteOutput {
    notes: Vec<BlockNote>,
    dropped: u64,
}

impl Default for NoteOutput {
    fn default() -> Self {
        Self {
            notes: Vec::with_capacity(Self::CAPACITY),
            dropped: 0,
        }
    }
}

impl NoteOutput {
    /// Room for a dense arpeggio or drum fill in one block.
    pub const CAPACITY: usize = 1024;
    /// One release per MIDI pitch, so a block flooded with note-ons cannot
    /// strand the notes already sounding.
    const NOTE_OFF_RESERVE: usize = 128;
    const NOTE_ON_LIMIT: usize = Self::CAPACITY - Self::NOTE_OFF_RESERVE;

    pub fn clear(&mut self) {
        self.notes.clear();
    }

    /// False when the note was dropped.
    pub fn push(&mut self, note: BlockNote) -> bool {
        let limit = if note.on {
            Self::NOTE_ON_LIMIT
        } else {
            Self::CAPACITY
        };
        if self.notes.len() >= limit {
            self.dropped += 1;
            return false;
        }
        self.notes.push(note);
        true
    }

    pub fn notes(&self) -> &[BlockNote] {
        &self.notes
    }

    /// Notes lost to a full buffer over this output's lifetime.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Counts notes lost before they reached this output, as in the
    /// out-of-process plugin bridge.
    pub fn record_dropped(&mut self, count: u64) {
        self.dropped = self.dropped.saturating_add(count);
    }
}

/// Puts the notes waiting for a plugin in time order, keeping the order they
/// were queued in at one frame: a key pressed and let go within one block
/// arrives as an on then an off at the same frame, and must stay so, or the
/// key is released before it is pressed and sounds forever. Renderers queue a
/// release before a retrigger, which is kept the same way. Sorts in place,
/// without allocating, for the audio thread; the queue is short and mostly in
/// order already.
pub fn sort_by_frame(notes: &mut [BlockNote]) {
    for next in 1..notes.len() {
        let mut at = next;
        while at > 0 && notes[at - 1].frame > notes[at].frame {
            notes.swap(at - 1, at);
            at -= 1;
        }
    }
}

/// Adds `note` to a queue of notes waiting for a plugin, without growing it.
/// Once the queue is crowded no more notes start, and what room is left holds
/// one release for each pitch still held, so no key stays down. False when the
/// note was dropped.
pub fn queue_note(queue: &mut Vec<BlockNote>, note: BlockNote) -> bool {
    let reserve = NoteOutput::NOTE_OFF_RESERVE;
    if queue.len() >= queue.capacity().saturating_sub(reserve) {
        if note.on {
            return false;
        }
        // The newest edge of this pitch already releases it.
        let newest = queue.iter().rev().find(|held| held.pitch == note.pitch);
        if newest.is_some_and(|held| !held.on) {
            return true;
        }
    }
    if queue.len() == queue.capacity() {
        return false;
    }
    queue.push(note);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_tapped_within_one_block_is_pressed_before_it_is_let_go() {
        let mut notes = vec![BlockNote::on(0, 60, 100), BlockNote::off(0, 60)];
        sort_by_frame(&mut notes);
        assert_eq!(notes, [BlockNote::on(0, 60, 100), BlockNote::off(0, 60)]);
    }

    #[test]
    fn notes_go_in_time_order_keeping_their_queue_order_at_one_frame() {
        let mut notes = vec![
            BlockNote::off(40, 62),
            BlockNote::on(40, 62, 90),
            BlockNote::on(0, 60, 100),
            BlockNote::off(7, 60),
            BlockNote::on(7, 60, 80),
            BlockNote::off(0, 64),
        ];
        sort_by_frame(&mut notes);
        assert_eq!(
            notes,
            [
                BlockNote::on(0, 60, 100),
                BlockNote::off(0, 64),
                BlockNote::off(7, 60),
                BlockNote::on(7, 60, 80),
                BlockNote::off(40, 62),
                BlockNote::on(40, 62, 90),
            ]
        );
    }

    #[test]
    fn keeps_notes_in_push_order_until_cleared() {
        let mut output = NoteOutput::default();
        output.push(BlockNote::on(3, 60, 100));
        output.push(BlockNote::off(9, 60));

        assert_eq!(
            output.notes(),
            &[BlockNote::on(3, 60, 100), BlockNote::off(9, 60)]
        );
        output.clear();
        assert!(output.notes().is_empty());
    }

    #[test]
    fn a_full_output_drops_and_counts_notes_without_growing() {
        let mut output = NoteOutput::default();
        for frame in 0..NoteOutput::CAPACITY + 3 {
            output.push(BlockNote::off(frame as u32, 60));
        }

        assert_eq!(output.notes().len(), NoteOutput::CAPACITY);
        assert_eq!(output.notes()[0].frame, 0);
        assert_eq!(
            output.notes()[NoteOutput::CAPACITY - 1].frame as usize,
            NoteOutput::CAPACITY - 1
        );
        assert_eq!(output.dropped(), 3);
        output.clear();
        output.push(BlockNote::off(0, 60));
        assert_eq!(output.notes(), &[BlockNote::off(0, 60)]);
        assert_eq!(output.dropped(), 3);
    }

    #[test]
    fn note_ons_leave_room_to_release_every_pitch() {
        let mut output = NoteOutput::default();
        let accepted_ons = (0..NoteOutput::CAPACITY)
            .filter(|_| output.push(BlockNote::on(0, 60, 100)))
            .count();

        assert_eq!(accepted_ons, NoteOutput::NOTE_ON_LIMIT);
        assert!((0..NoteOutput::NOTE_OFF_RESERVE)
            .all(|pitch| output.push(BlockNote::off(1, pitch as u8))));
        assert!(!output.push(BlockNote::off(1, 0)));
        assert_eq!(output.dropped(), NoteOutput::NOTE_OFF_RESERVE as u64 + 1);
    }

    #[test]
    fn a_crowded_input_queue_still_releases_every_pitch() {
        let mut queue = Vec::with_capacity(512);
        let accepted = (0..1_000)
            .filter(|_| queue_note(&mut queue, BlockNote::on(0, 60, 100)))
            .count();
        assert_eq!(accepted, 512 - NoteOutput::NOTE_OFF_RESERVE);

        // Releases repeated for one pitch take one place between them.
        for _ in 0..1_000 {
            assert!(queue_note(&mut queue, BlockNote::off(0, 60)));
        }
        assert!((0..128).all(|pitch| queue_note(&mut queue, BlockNote::off(0, pitch))));

        assert_eq!(queue.capacity(), 512, "the queue never grows");
        for pitch in 0..128 {
            assert!(
                queue.iter().any(|note| !note.on && note.pitch == pitch),
                "{pitch}"
            );
        }
    }
}
