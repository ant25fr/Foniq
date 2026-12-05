//! Chance and repeats of Clip notes as the engine schedules them.

use super::groove::collect_timed_note_events;
use super::*;
use foniq_core::id::ClipId;
use foniq_core::midi::MidiNote;
use foniq_core::note_play::NotePlay;
use foniq_core::perform::GrooveGrid;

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

/// Which of `count` one-beat passes of a Clip with no loop of its own
/// sound, as the Arrangement loop's pass `pass` plays them.
fn arrange_pass(id: ClipId, pass: u32, count: u64) -> Vec<bool> {
    let notes = (0..count)
        .map(|beat| MidiNote {
            pitch: 60,
            velocity: 100,
            start_beat: beat as f64,
            duration_beats: 0.5,
            play: NotePlay::new(50, 1),
        })
        .collect();
    let clip = EngineNoteClip::new(
        id,
        0.0,
        count as f64,
        notes,
        0.0,
        false,
        0.0,
        count as f64,
        GrooveGrid::Off,
    );
    clip.set_loop_pass(pass);
    let clips = [clip];
    let mut sounding = vec![false; count as usize];
    for block in 0..count * 10 {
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
        for event in note_ons {
            sounding[((pos + u64::from(event.0)) as f64 / SPB) as usize] = true;
        }
    }
    sounding
}

#[test]
fn each_pass_of_the_arrangement_loop_draws_anew_and_the_first_as_an_export() {
    let id = ClipId::new();
    let first = arrange_pass(id, 0, 64);
    assert_eq!(
        first,
        arrange_pass(id, 0, 64),
        "a pass draws the same each time"
    );
    assert_ne!(
        first,
        arrange_pass(id, 1, 64),
        "the next pass draws its own"
    );
    assert_ne!(arrange_pass(id, 1, 64), arrange_pass(id, 2, 64));
    // The first pass is what an export without the loop plays.
    let exported: Vec<bool> = (0..64)
        .map(|beat| foniq_core::note_play::sounds(id.raw(), 60, beat as f64, 0.0, 50))
        .collect();
    assert_eq!(first, exported);
}
