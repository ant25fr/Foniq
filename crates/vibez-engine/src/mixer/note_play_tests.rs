//! Chance and repeats of Clip notes as the engine schedules them.

use super::groove::collect_timed_note_events;
use super::*;
use vibez_core::id::ClipId;
use vibez_core::midi::MidiNote;
use vibez_core::note_play::NotePlay;
use vibez_core::perform::GrooveGrid;

const SPB: f64 = 100.0;

/// A looping one-beat Clip holding one note that fills it.
fn clip(play: NotePlay) -> EngineNoteClip {
    let note = MidiNote {
        pitch: 60,
        velocity: 100,
        start_beat: 0.0,
        duration_beats: 1.0,
        play,
    };
    EngineNoteClip::new(
        ClipId::new(),
        0.0,
        1_000.0,
        vec![note],
        0.0,
        true,
        0.0,
        1.0,
        GrooveGrid::Off,
    )
}

/// Note-on and note-off positions over `beats`, block by block.
fn events(clip: EngineNoteClip, beats: u64) -> (Vec<u64>, Vec<u64>) {
    let clips = [clip];
    let (mut ons, mut offs) = (Vec::new(), Vec::new());
    for block in 0..beats * 10 {
        let pos = block * 10;
        let (mut note_ons, mut note_offs) = (Vec::new(), Vec::new());
        collect_timed_note_events(
            &clips,
            pos,
            10,
            SPB,
            SwingAmount::default(),
            &mut note_ons,
            &mut note_offs,
        );
        ons.extend(note_ons.iter().map(|event| pos + u64::from(event.0)));
        offs.extend(note_offs.iter().map(|event| pos + u64::from(event.0)));
    }
    (ons, offs)
}

#[test]
fn repeats_divide_a_note_into_equal_hits() {
    let (ons, offs) = events(clip(NotePlay::new(100, 4)), 1);
    assert_eq!(ons, [0, 25, 50, 75]);
    for off in [25, 50, 75] {
        assert!(offs.contains(&off));
    }
}

#[test]
fn chance_decides_each_pass_and_its_repeats_together() {
    assert!(events(clip(NotePlay::new(0, 4)), 50).0.is_empty());
    assert_eq!(events(clip(NotePlay::new(100, 1)), 50).0.len(), 50);
    let (ons, _) = events(clip(NotePlay::new(50, 2)), 200);
    // About half the passes, each with both of its hits.
    assert!((120..280).contains(&ons.len()), "{} hits", ons.len());
    for pair in ons.chunks(2) {
        assert_eq!(pair[1], pair[0] + 50);
    }
}
