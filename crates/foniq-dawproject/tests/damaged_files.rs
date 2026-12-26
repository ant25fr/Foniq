#![allow(clippy::unwrap_used)] // integration test: a failed unwrap is the test failing
//! A damaged `.dawproject` must come back as an error, never as a panic.

use std::io::Write;

#[path = "../../foniq-project-file/tests/fuzz_support/mod.rs"]
mod fuzz_support;
use fuzz_support::{damage_bytes, guard, report, rng_for, seed_count, seed_range};

fn dawproject_bytes(xml: &str) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("project.xml", options).unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
        zip.start_file("metadata.xml", options).unwrap();
        zip.write_all(b"<MetaData><Title>t</Title></MetaData>")
            .unwrap();
        zip.finish().unwrap();
    }
    cursor.into_inner()
}

const SAMPLE_XML: &str = r#"<Project version="1.0"><Application name="x" version="1"/>
<Transport><Tempo value="120" unit="bpm"/><TimeSignature numerator="4" denominator="4"/></Transport>
<Structure><Track contentType="audio" loaded="true" id="t1" name="One"><Channel role="regular" audioChannels="2" id="c1"><Volume value="0.7"/><Pan value="0.5"/></Channel></Track></Structure>
<Arrangement><Lanes timeUnit="beats"><Lanes track="t1"><Clips><Clip time="0" duration="4"><Notes><Note time="0" duration="1" key="60" vel="0.8"/></Notes></Clip></Clips></Lanes></Lanes></Arrangement></Project>"#;

#[test]
fn damaged_dawproject_archives_preview_as_errors() {
    let dir = tempfile::tempdir().unwrap();
    let seeds = seed_count() * 2;
    let failures: Vec<_> = seed_range(seeds)
        .filter_map(|seed| {
            let mut rng = rng_for(seed);
            // Half damage the archive, half the XML inside a sound archive.
            let bytes = if seed % 2 == 0 {
                damage_bytes(&dawproject_bytes(SAMPLE_XML), &mut rng)
            } else {
                let xml = damage_bytes(SAMPLE_XML.as_bytes(), &mut rng);
                dawproject_bytes(&String::from_utf8_lossy(&xml))
            };
            let path = dir.path().join(format!("damaged-{seed}.dawproject"));
            std::fs::write(&path, bytes).unwrap();
            let result = guard(seed, "dawproject", || {
                let _ = foniq_dawproject::preview(&path, 48_000);
            })
            .err();
            let _ = std::fs::remove_file(&path);
            result
        })
        .collect();
    report(failures, seeds);
}

/// The fuzz inputs start from a file that loads; otherwise the test above
/// would pass by failing at the first byte.
#[test]
fn the_undamaged_original_loads() {
    let dir = tempfile::tempdir().unwrap();
    let daw = dir.path().join("good.dawproject");
    std::fs::write(&daw, dawproject_bytes(SAMPLE_XML)).unwrap();
    let imported = foniq_dawproject::preview(&daw, 48_000).unwrap();
    assert_eq!(imported.project.tracks.len(), 1);
}
