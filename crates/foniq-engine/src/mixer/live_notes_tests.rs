//! A hardware key placed inside its block sounds at that frame, on both
//! render paths and while the transport is stopped.

use std::sync::Arc;

use foniq_core::id::TrackId;
use foniq_core::note_output::BlockNote;
use foniq_core::perform::SwingAmount;
use foniq_core::time::TempoMap;

use super::{EngineTrack, InstrumentRenderContext};
use crate::test_support::{NoteLog, NoteLogProbe};

const BLOCK: usize = 64;

fn track(log: &NoteLog, batch: bool) -> EngineTrack {
    let mut track = EngineTrack::new(TrackId::new());
    track.instrument = Some(Box::new(NoteLogProbe {
        log: Arc::clone(log),
        batch,
    }));
    track
}

fn log() -> NoteLog {
    Arc::default()
}

fn render_playing(track: &mut EngineTrack) {
    let tempo_map = TempoMap::new(60.0, 100);
    track.render_instrument(InstrumentRenderContext {
        pos: 0,
        frames: BLOCK,
        positions: BLOCK,
        channels: 1,
        tempo_map: &tempo_map,
        project_swing: SwingAmount::STRAIGHT,
        loop_pass: 0,
    });
}

fn notes(log: &NoteLog) -> Vec<(u64, u8, bool)> {
    log.lock().unwrap().1.clone()
}

#[test]
fn a_placed_key_sounds_at_its_frame_on_both_render_paths() {
    for batch in [false, true] {
        let log = log();
        let mut track = track(&log, batch);
        assert!(track.queue_live_note(BlockNote::on(20, 60, 100)));
        assert!(track.queue_live_note(BlockNote::off(50, 60)));
        track.admit_live_notes(BLOCK as u32);
        render_playing(&mut track);
        assert_eq!(
            notes(&log),
            [(20, 60, true), (50, 60, false)],
            "batch {batch}"
        );
    }
}

#[test]
fn a_placed_key_sounds_at_its_frame_while_stopped() {
    for batch in [false, true] {
        let log = log();
        let mut track = track(&log, batch);
        assert!(track.queue_live_note(BlockNote::on(33, 64, 90)));
        track.admit_live_notes(BLOCK as u32);
        track.render_instrument_idle(BLOCK, 1);
        assert_eq!(notes(&log), [(33, 64, true)], "batch {batch}");
    }
}

#[test]
fn a_key_is_played_once_and_its_release_comes_in_a_later_block() {
    let log = log();
    let mut track = track(&log, false);
    assert!(track.queue_live_note(BlockNote::on(10, 60, 100)));
    track.admit_live_notes(BLOCK as u32);
    render_playing(&mut track);
    // The next block has nothing queued: the note is not played again.
    track.admit_live_notes(BLOCK as u32);
    render_playing(&mut track);
    assert_eq!(notes(&log), [(10, 60, true)]);
    assert!(track.queue_live_note(BlockNote::off(5, 60)));
    track.admit_live_notes(BLOCK as u32);
    render_playing(&mut track);
    assert_eq!(notes(&log).last(), Some(&(2 * BLOCK as u64 + 5, 60, false)));
}

#[test]
fn a_block_full_of_keys_refuses_one_more_and_forgetting_lets_go() {
    let log = log();
    let mut track = track(&log, false);
    for pitch in 0..super::LIVE_BLOCK_NOTES as u8 {
        assert!(track.queue_live_note(BlockNote::on(1, pitch, 90)));
    }
    assert!(!track.queue_live_note(BlockNote::on(1, 100, 90)));
    track.forget_live_notes();
    assert!(track.queue_live_note(BlockNote::on(1, 100, 90)));
}
