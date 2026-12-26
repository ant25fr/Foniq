use crate::{open_project, OpenError, SourceFormat};
use foniq_project::Project;

#[test]
fn each_format_opens_through_one_reader() {
    let dir = tempfile::tempdir().unwrap();
    let container = dir.path().join("a.foniq");
    let project = Project {
        name: "Mine".into(),
        ..Project::default()
    };
    foniq_project_file::project_format_v1::save_project_v1(&container, None, project).unwrap();
    let opened = open_project(&container, 48_000).unwrap();
    assert_eq!(opened.format, SourceFormat::Container);
    assert_eq!(opened.project.name, "Mine");
    assert!(!opened.format.is_foreign());

    let legacy = dir.path().join("a.json");
    Project::default().save_to_file(&legacy).unwrap();
    assert_eq!(
        open_project(&legacy, 48_000).unwrap().format,
        SourceFormat::LegacyJson
    );

    let set = dir.path().join("a.als");
    std::fs::write(&set, "<Ableton><LiveSet><Tracks><MidiTrack><Name><UserName Value=\"Keys\"/></Name></MidiTrack></Tracks></LiveSet></Ableton>").unwrap();
    let opened = open_project(&set, 48_000).unwrap();
    assert_eq!(opened.format, SourceFormat::LiveSet);
    assert!(opened.format.is_foreign());
}

#[test]
fn a_missing_file_is_an_io_error_and_a_damaged_one_is_invalid() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(
        open_project(&dir.path().join("none.foniq"), 48_000),
        Err(OpenError::Io(_))
    ));
    let junk = dir.path().join("junk.mid");
    std::fs::write(&junk, b"not midi").unwrap();
    assert!(matches!(
        open_project(&junk, 48_000),
        Err(OpenError::Invalid(_))
    ));
    let junk = dir.path().join("junk.flp");
    std::fs::write(&junk, b"not flp").unwrap();
    assert!(matches!(
        open_project(&junk, 48_000),
        Err(OpenError::Invalid(_))
    ));
}
