#![allow(clippy::unwrap_used)] // integration test: a failed unwrap is the test failing
//! A damaged MIDI file must come back as an error or a sound project, never as a panic.

#[path = "../../foniq-project-file/tests/fuzz_support/mod.rs"]
mod fuzz_support;
use fuzz_support::{damage_bytes, guard, report, rng_for, seed_count, seed_range};

/// A MIDI file opened as a project, damaged by bytes.
#[test]
fn damaged_midi_files_open_as_errors_or_sound_projects() {
    use foniq_core::midi::MidiNote;
    use foniq_core::midi_file::{write, MidiExportTrack};
    let original = write(
        &[MidiExportTrack {
            name: "Lead".into(),
            notes: (0..12)
                .map(|i| MidiNote {
                    pitch: 50 + i,
                    velocity: 90,
                    start_beat: f64::from(i) * 0.5,
                    duration_beats: 0.5,
                    play: Default::default(),
                })
                .collect(),
            controllers: Vec::new(),
            drums: false,
        }],
        110.0,
    )
    .unwrap();
    let seeds = seed_count() * 10;
    let failures: Vec<_> = seed_range(seeds)
        .filter_map(|seed| {
            let bytes = damage_bytes(&original, &mut rng_for(seed));
            guard(seed, "midi project", || {
                if let Ok(project) = foniq_midi_project::import_bytes(&bytes, "x", 48_000) {
                    for clip in &project.arrange.note_clips {
                        assert!(clip.duration_beats.is_finite() && clip.duration_beats > 0.0);
                    }
                    assert!((20.0..=999.0).contains(&project.bpm));
                }
            })
            .err()
        })
        .collect();
    report(failures, seeds);
}
