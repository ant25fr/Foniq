//! Cold and seek history preserves continuous delayed musical coordinates.

use super::ChannelClock;
use foniq_core::id::TrackId;

#[test]
fn cold_history_extrapolates_from_the_source_origin_across_callbacks_and_seeks() {
    let mut clock = ChannelClock::prepare(TrackId::new(), 1000, 256).unwrap();
    for start in [10000u64, 500, 20000] {
        clock.clear();
        for block in 0..8 {
            let block_start = block * 256;
            clock.record(start + block_start, 256, true);
            for offset in 0..256 {
                let physical = block_start + offset as u64;
                assert_eq!(
                    clock.position(1000, offset),
                    (start + physical).saturating_sub(1000),
                    "start {start}, block {block}, offset {offset}"
                );
                assert_eq!(clock.has_context(1000, offset), physical >= 1000);
            }
        }
    }
}

#[test]
fn an_early_loop_wrap_does_not_rebase_unfilled_history_to_the_current_block() {
    let source_position = |physical: u64| {
        if physical < 768 {
            10000 + physical
        } else {
            (physical - 768) % 256
        }
    };
    let mut clock = ChannelClock::prepare(TrackId::new(), 1000, 256).unwrap();
    for block in 0..10 {
        let block_start = block * 256;
        clock.record(source_position(block_start), 256, true);
        for offset in 0..256 {
            let physical = block_start + offset as u64;
            let expected = if physical < 1000 {
                10000 - (1000 - physical)
            } else {
                source_position(physical - 1000)
            };
            assert_eq!(
                clock.position(1000, offset),
                expected,
                "block {block}, offset {offset}"
            );
            assert_eq!(clock.has_context(1000, offset), physical >= 1000);
        }
    }
}

#[test]
fn a_delay_beyond_retained_capacity_never_reads_an_overwritten_clock_slot() {
    let mut clock = ChannelClock::prepare(TrackId::new(), 2, 2).unwrap();
    for block in 0..5 {
        clock.record(block * 2, 2, true);
    }
    assert_eq!(clock.before_block(1), Some(9));
    assert_eq!(clock.before_block(5), Some(5));
    assert_eq!(clock.before_block(6), None);
    assert!(!clock.has_context(100, 0));
}

#[test]
fn empty_command_drain_has_no_recorded_audio_context() {
    let mut clock = ChannelClock::prepare(TrackId::new(), 0, 16).unwrap();
    clock.record(100, 0, true);
    assert!(!clock.has_context(0, 0));
    assert_eq!(clock.position(0, 0), 0);
    clock.record(100, 16, true);
    clock.record(116, 0, true);
    assert_eq!(clock.before_block(1), Some(115));
    assert!(!clock.has_context(0, 0));
    assert_eq!(clock.position(0, 0), 0);
}

#[test]
fn automation_preparation_checks_values_and_delay_together_before_allocation() {
    use super::PreparedAutomationControl;
    use foniq_core::automation::AutomationTarget;
    assert!(PreparedAutomationControl::prepare(
        TrackId::new(),
        AutomationTarget::TrackGain,
        0,
        3,
        8,
        10
    )
    .is_err());
    assert_eq!(
        PreparedAutomationControl::prepare(
            TrackId::new(),
            AutomationTarget::TrackGain,
            0,
            3,
            8,
            11
        )
        .unwrap()
        .storage_samples(),
        11
    );
    assert!(PreparedAutomationControl::required_samples(3, usize::MAX).is_err());
}

#[test]
fn context_segments_keep_held_clocks_whole_and_split_at_a_recorded_wrap() {
    let mut clock = ChannelClock::prepare(TrackId::new(), 8, 16).unwrap();
    clock.record(100, 8, false);
    assert_eq!(clock.segment_end(0, 0, 8), 8);
    clock.record(200, 8, true);
    assert_eq!(clock.segment_end(0, 0, 8), 8);
    clock.record(0, 8, true);
    assert_eq!(clock.segment_end(4, 0, 8), 4);
    assert_eq!(clock.segment_end(4, 4, 8), 8);
}

#[test]
fn delay_counts_output_frames_while_the_tempo_doubles_the_positions() {
    let mut clock = ChannelClock::prepare(TrackId::new(), 100, 64).unwrap();
    // Each block of 64 output frames covers 128 positions of the timeline.
    for block in 0..6u64 {
        clock.record_span(block * 128, 64, 128);
    }
    // The block starts at output frame 320, position 640.
    assert_eq!(clock.position(100, 0), 440);
    assert_eq!(clock.position(100, 63), 566);
    // Blocks that carry on are one run, so a device processes them whole.
    assert_eq!(clock.segment_end(100, 0, 64), 64);
}

#[test]
fn a_seek_splits_the_run_and_is_not_counted_back_through() {
    let mut clock = ChannelClock::prepare(TrackId::new(), 100, 64).unwrap();
    for block in 0..3u64 {
        clock.record_span(block * 128, 64, 128);
    }
    clock.record_span(9000, 64, 128);
    // Forty frames back is before the seek: the old audio is still sounding.
    assert_eq!(clock.position(40, 0), 304);
    assert_eq!(clock.segment_end(40, 0, 64), 40);
    assert_eq!(clock.position(40, 40), 9000);
    // The run before the seek and the one after are read apart.
    let run = clock.delayed_run(40, 0, 64, (128, 64));
    assert_eq!((run.end, run.played), (40, Some((304, 80))));
    let run = clock.delayed_run(40, 40, 64, (128, 64));
    assert_eq!((run.end, run.played), (64, Some((9000, 48))));
}

#[test]
fn delayed_frames_are_silent_where_nothing_was_playing() {
    let mut clock = ChannelClock::prepare(TrackId::new(), 100, 64).unwrap();
    // Standing, then started: nothing delayed from before the start is heard.
    clock.record_span(500, 64, 0);
    clock.record_span(500, 64, 64);
    let run = clock.delayed_run(40, 0, 64, (64, 64));
    assert_eq!((run.end, run.played), (40, None));
    let run = clock.delayed_run(40, 40, 64, (64, 64));
    assert_eq!((run.end, run.played), (64, Some((500, 24))));
    // Further back than the history goes, there is nothing either.
    assert_eq!(clock.delayed_run(100, 0, 64, (64, 64)).played, None);
}

#[test]
fn each_slice_of_the_tempo_is_read_at_its_own_rate() {
    let mut clock = ChannelClock::prepare(TrackId::new(), 100, 64).unwrap();
    clock.record_span(0, 64, 64);
    clock.record_span(64, 64, 128);
    // Thirty frames back: the end of the slow slice, then the fast one.
    clock.record_span(192, 64, 128);
    let run = clock.delayed_run(100, 0, 64, (128, 64));
    assert_eq!((run.end, run.played), (36, Some((28, 36))));
    let run = clock.delayed_run(100, 36, 64, (128, 64));
    assert_eq!((run.end, run.played), (64, Some((64, 56))));
}
