use super::*;

fn event(id: u8, value: &[u8]) -> Vec<u8> {
    let mut out = vec![id];
    if id >= 192 {
        let mut length = value.len();
        loop {
            let low = (length & 0x7f) as u8;
            length >>= 7;
            if length == 0 {
                out.push(low);
                break;
            }
            out.push(low | 0x80);
        }
    }
    out.extend_from_slice(value);
    out
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn file(events: &[Vec<u8>]) -> Vec<u8> {
    let data: Vec<u8> = events.concat();
    let mut out = b"FLhd".to_vec();
    out.extend_from_slice(&6u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&96u16.to_le_bytes());
    out.extend_from_slice(b"FLdt");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

fn sample() -> Vec<u8> {
    file(&[
        event(199, b"20.8.4.2576\0"),
        event(194, &wide("Night Drive")),
        event(156, &128_000u32.to_le_bytes()),
        event(64, &7u16.to_le_bytes()),
        event(2, &[1]),
        event(224, &[0u8; 300]),
    ])
}

#[test]
fn the_header_version_title_and_tempo_are_read() {
    let info = inspect(&sample()).unwrap();
    assert_eq!((info.format, info.channels, info.ppq), (0, 4, 96));
    assert_eq!(info.version.as_deref(), Some("20.8.4.2576"));
    assert_eq!(info.title.as_deref(), Some("Night Drive"));
    assert_eq!(info.bpm, Some(128.0));
    assert_eq!(info.events, 6);
}

#[test]
fn the_import_holds_the_name_and_the_tempo_and_says_the_rest_is_left_out() {
    let imported = import(&sample(), "file", 48_000).unwrap();
    assert_eq!(imported.project.name, "Night Drive");
    assert_eq!(imported.project.bpm, 128.0);
    assert!(imported.project.tracks.is_empty());
    assert!(imported.skipped.everything_else);
    let untitled = import(
        &file(&[event(156, &90_000u32.to_le_bytes())]),
        "song",
        48_000,
    )
    .unwrap();
    assert_eq!(untitled.project.name, "song");
    assert_eq!(untitled.project.bpm, 90.0);
}

#[test]
fn a_tempo_that_makes_no_sense_leaves_the_default() {
    for raw in [0u32, 1, 5_000, 5_000_000, u32::MAX] {
        let info = inspect(&file(&[event(156, &raw.to_le_bytes())])).unwrap();
        assert_eq!(info.bpm, None, "{raw}");
    }
    let coarse = inspect(&file(&[event(66, &140u16.to_le_bytes())])).unwrap();
    assert_eq!(coarse.bpm, Some(140.0));
}

#[test]
fn what_is_not_an_flp_or_is_cut_is_an_error_never_a_panic() {
    assert_eq!(inspect(b""), Err(FlpError::NotFlp));
    assert_eq!(inspect(b"RIFF....WAVE"), Err(FlpError::NotFlp));
    let whole = sample();
    for end in 0..whole.len() {
        let _ = inspect(&whole[..end]);
    }
    // An event that claims more bytes than the file has.
    let lying = file(&[vec![199, 0xff, 0xff, 0xff, 0x7f, 1, 2, 3]]);
    assert_eq!(inspect(&lying), Err(FlpError::Truncated));
    // A length that never ends.
    let endless = file(&[vec![199, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80]]);
    assert_eq!(inspect(&endless), Err(FlpError::Truncated));
}

#[test]
fn a_title_beyond_latin_1_is_read() {
    let title = "\u{2019}t\u{e9} \u{591c}";
    let info = inspect(&file(&[event(194, &wide(title))])).unwrap();
    assert_eq!(info.title.as_deref(), Some(title));
}

#[test]
fn the_extension_is_recognised() {
    assert!(is_flp(Path::new("a.FLP")));
    assert!(!is_flp(Path::new("a.als")));
}
