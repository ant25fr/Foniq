//! The title and artist an exported file carries: an ID3v2.3 tag ahead of an
//! MP3's frames, and a Vorbis comment among a FLAC's metadata blocks.

/// What a file says of itself; an empty text is left out.
#[derive(Debug, Clone, Copy, Default)]
pub struct Tags<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    /// The year of the export, when known.
    pub year: Option<i32>,
}

/// One ID3v2.3 text frame: Latin-1 where the text allows, UTF-16 otherwise.
fn id3_frame(tag: &mut Vec<u8>, name: &[u8; 4], text: &str) {
    let mut body = Vec::new();
    if text.chars().all(|c| u32::from(c) <= 0xFF) {
        body.push(0);
        body.extend(text.chars().map(|c| u32::from(c) as u8));
    } else {
        body.extend([1, 0xFF, 0xFE]);
        body.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    }
    tag.extend_from_slice(name);
    tag.extend((body.len() as u32).to_be_bytes());
    tag.extend([0, 0]);
    tag.extend(body);
}

/// `mp3` behind its tag, or as it is when there is nothing to say.
pub fn tag_mp3(mp3: Vec<u8>, tags: Tags<'_>) -> Vec<u8> {
    if tags.title.is_empty() && tags.artist.is_empty() {
        return mp3;
    }
    let mut frames = Vec::new();
    for (name, text) in [(b"TIT2", tags.title), (b"TPE1", tags.artist)] {
        if !text.is_empty() {
            id3_frame(&mut frames, name, text);
        }
    }
    if let Some(year) = tags.year {
        id3_frame(&mut frames, b"TYER", &year.to_string());
    }
    let size = frames.len() as u32;
    let mut tagged = b"ID3\x03\x00\x00".to_vec();
    // Seven bits to a byte, so no size looks like an MP3 frame's start.
    tagged.extend([21, 14, 7, 0].map(|shift| ((size >> shift) & 0x7F) as u8));
    tagged.extend(frames);
    tagged.extend(mp3);
    tagged
}

/// Bytes ahead of a FLAC's first metadata block after its stream information:
/// the marker, that block's header and its 34 bytes.
const FLAC_STREAM_INFO_END: usize = 4 + 4 + 34;
const VORBIS_COMMENT: u8 = 4;
const LAST_BLOCK: u8 = 0x80;

/// `flac` with a Vorbis comment after its stream information.
pub fn tag_flac(mut flac: Vec<u8>, tags: Tags<'_>) -> Vec<u8> {
    if (tags.title.is_empty() && tags.artist.is_empty())
        || flac.len() < FLAC_STREAM_INFO_END
        || !flac.starts_with(b"fLaC")
    {
        return flac;
    }
    let mut comments = Vec::new();
    for (key, text) in [("TITLE", tags.title), ("ARTIST", tags.artist)] {
        if !text.is_empty() {
            comments.push(format!("{key}={text}"));
        }
    }
    if let Some(year) = tags.year {
        comments.push(format!("DATE={year}"));
    }
    let mut body = Vec::new();
    let mut put = |text: &str| {
        body.extend((text.len() as u32).to_le_bytes());
        body.extend(text.as_bytes());
    };
    put("vibez");
    body.extend((comments.len() as u32).to_le_bytes());
    for comment in &comments {
        body.extend((comment.len() as u32).to_le_bytes());
        body.extend(comment.as_bytes());
    }
    // The comment takes the stream information's place as last block, if it
    // had it.
    let last = flac[4] & LAST_BLOCK;
    flac[4] &= !LAST_BLOCK;
    let mut block = vec![last | VORBIS_COMMENT];
    block.extend(&(body.len() as u32).to_be_bytes()[1..]);
    block.extend(body);
    flac.splice(FLAC_STREAM_INFO_END..FLAC_STREAM_INFO_END, block);
    flac
}

/// The year `seconds` after the start of 1970 falls in.
pub fn year_of(seconds: u64) -> i32 {
    // Days counted from March of the year 0, in cycles of 400 years.
    let days = (seconds / 86_400) as i64 + 719_468;
    let cycle = days.div_euclid(146_097);
    let day = days.rem_euclid(146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day_of_year = day - (365 * year + year / 4 - year / 100);
    // January and February close a year counted from March.
    (year + cycle * 400 + i64::from(day_of_year >= 306)) as i32
}

#[cfg(test)]
#[path = "export_tags_tests.rs"]
mod tests;
