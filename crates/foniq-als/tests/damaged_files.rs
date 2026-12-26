#![allow(clippy::unwrap_used)] // integration test: a failed unwrap is the test failing
//! A damaged Live Set must come back as an error, never as a panic.

use std::io::Write;

use foniq_project::Project;

#[path = "../../foniq-project-file/tests/fuzz_support/mod.rs"]
mod fuzz_support;
use fuzz_support::{damage_bytes, guard, report, rng_for, seed_count, seed_range};

const SAMPLE_SET: &str = r#"<Ableton><LiveSet><Tracks>
<MidiTrack><Name><UserName Value="Keys"/></Name><Color Value="3"/><DeviceChain>
<Mixer><On><Manual Value="true"/></On><Volume><Manual Value="0.8"/></Volume><Pan><Manual Value="0.25"/></Pan></Mixer>
<MainSequencer><S><ArrangerAutomation><Events><MidiClip><CurrentStart Value="0"/><CurrentEnd Value="4"/>
<Loop><LoopStart Value="0"/><LoopEnd Value="4"/><StartRelative Value="0"/><LoopOn Value="true"/></Loop>
<Notes><KeyTracks><KeyTrack><Notes><MidiNoteEvent Time="0" Duration="1" Velocity="100" IsEnabled="true"/></Notes><MidiKey Value="60"/></KeyTrack></KeyTracks></Notes>
</MidiClip></Events></ArrangerAutomation></S></MainSequencer></DeviceChain></MidiTrack>
</Tracks><MainTrack><DeviceChain><Mixer><Tempo><Manual Value="120"/></Tempo></Mixer></DeviceChain></MainTrack></LiveSet></Ableton>"#;

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = flate2::write::GzEncoder::new(&mut out, flate2::Compression::fast());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap();
    out
}

/// A Live Set cut, flipped or given wild values, as gzip and as plain XML.
#[test]
fn damaged_live_sets_import_as_errors() {
    let seeds = seed_count() * 4;
    let failures: Vec<_> = seed_range(seeds)
        .filter_map(|seed| {
            let mut rng = rng_for(seed);
            let bytes = match seed % 3 {
                0 => damage_bytes(&gzip(SAMPLE_SET.as_bytes()), &mut rng),
                1 => damage_bytes(SAMPLE_SET.as_bytes(), &mut rng),
                _ => gzip(&damage_bytes(SAMPLE_SET.as_bytes(), &mut rng)),
            };
            guard(seed, "live set", || {
                if let Ok(imported) = foniq_als::import_bytes(&bytes, "x", 48_000) {
                    // Whatever came across can be saved and read back.
                    let json = serde_json::to_vec(&imported.project).unwrap();
                    let _: Project = serde_json::from_slice(&json).unwrap();
                }
            })
            .err()
        })
        .collect();
    report(failures, seeds);
}

#[test]
fn the_undamaged_original_loads() {
    let imported = foniq_als::import_bytes(SAMPLE_SET.as_bytes(), "x", 48_000).unwrap();
    assert_eq!(imported.project.tracks.len(), 1);
    assert_eq!(imported.project.arrange.note_clips.len(), 1);
}
