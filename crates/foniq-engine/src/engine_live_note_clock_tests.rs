//! Live notes keep their place while an automated tempo makes a block cover
//! twice as many positions as it has output frames.

use super::LiveNoteClock;
use crate::compensation_clock::{PresentationHistory, PresentationPosition};

/// A block of 64 frames covering 128 positions, after one of the same.
fn clock(presentation: &PresentationHistory) -> LiveNoteClock<'_> {
    LiveNoteClock {
        arrange: 128,
        local: 128,
        perform: 1128,
        section: None,
        presentation,
        omitted: 16,
        path: 8,
        performing: false,
        continuous_sample: 500,
        positions: 128,
        frames: 64,
    }
}

fn history_of_one_block() -> PresentationHistory {
    let mut history = PresentationHistory::prepare(64).unwrap();
    let first = PresentationPosition {
        arrange: 0,
        perform: 1000,
        ..Default::default()
    };
    history.record_span(first, 64, 128, 128);
    history
}

#[test]
fn a_note_is_due_after_the_output_frames_before_it() {
    let history = history_of_one_block();
    // Sixty-four positions into the block are thirty-two frames.
    assert_eq!(clock(&history).due(1128 + 64), 500 + 32 + 8);
    assert_eq!(clock(&history).due(1128), 508);
}

#[test]
fn a_note_is_heard_at_the_position_leaving_the_speakers() {
    let history = history_of_one_block();
    // Thirty-two frames in, less sixteen of latency, is thirty-two positions.
    let heard = clock(&history).heard(1128 + 64, 1128 + 64);
    assert_eq!(heard.effective_at_samples, 128 + 32);
    // Eight frames in, the latency reaches eight frames into the last block.
    let heard = clock(&history).heard(1128 + 16, 1128 + 16);
    assert_eq!(heard.effective_at_samples, 112);
}

#[test]
fn without_history_the_latency_still_counts_in_output_frames() {
    let history = PresentationHistory::prepare(64).unwrap();
    // The note sits before the block, further back than anything recorded:
    // sixteen frames of latency are thirty-two positions.
    let heard = clock(&history).heard(1128, 1128);
    assert_eq!(heard.effective_at_samples, 1128 - 32);
}
