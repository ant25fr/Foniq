use super::*;

fn wav(frames: u32) -> Vec<u8> {
    let data = frames * 4;
    let mut v = Vec::new();
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&48_000u32.to_le_bytes());
    v.extend_from_slice(&(48_000u32 * 4).to_le_bytes());
    v.extend_from_slice(&4u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data.to_le_bytes());
    v.resize(v.len() + data as usize, 0);
    v
}

fn project_xml(path: &Path) -> String {
    let mut xml = String::new();
    zip::ZipArchive::new(std::fs::File::open(path).unwrap())
        .unwrap()
        .by_name("project.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

fn launcher_note_clip(track: TrackId, name: &str) -> NoteClipInfo {
    NoteClipInfo {
        controllers: Default::default(),
        muted: false,
        id: ClipId::new(),
        track_id: track,
        name: name.into(),
        position_beats: 0.0,
        duration_beats: 4.0,
        notes: vec![MidiNote {
            pitch: 64,
            velocity: 90,
            start_beat: 1.0,
            duration_beats: 0.5,
            play: Default::default(),
        }],
        start_marker_beats: None,
        loop_enabled: true,
        loop_start_beats: 0.0,
        loop_end_beats: 4.0,
        groove_grid: Default::default(),
        scale: None,
        color_index: None,
    }
}

/// The Arrange of a file written by another program.
fn read_foreign(channel: &str, clips: &str) -> Project {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("foreign.dawproject");
    let xml = format!(
        r#"<Project><Structure><Track id="t" name="T" contentType="notes">
        <Channel>{channel}</Channel></Track></Structure>
        <Arrangement><Lanes><Lanes track="t"><Clips>{clips}</Clips></Lanes></Lanes></Arrangement>
        </Project>"#
    );
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("project.xml", options).unwrap();
    std::io::Write::write_all(&mut zip, xml.as_bytes()).unwrap();
    zip.start_file("a.wav", options).unwrap();
    std::io::Write::write_all(&mut zip, &wav(48_000)).unwrap();
    zip.finish().unwrap();
    import(&path, 48_000, |_, _| {
        Some(MediaSourceRef::LocalFile {
            path: "a.wav".into(),
        })
    })
    .unwrap()
    .project
}

#[path = "tests_round_trips.rs"]
mod round_trips;

#[path = "tests_launcher_and_markers.rs"]
mod launcher_and_markers;

#[path = "tests_foreign_files.rs"]
mod foreign_files;
