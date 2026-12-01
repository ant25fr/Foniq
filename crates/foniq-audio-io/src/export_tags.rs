//! The title and artist an exported file carries: an ID3v2.3 tag ahead of an
//! MP3's frames, a Vorbis comment among a FLAC's metadata blocks and an
//! `INFO` list ahead of a WAV's audio.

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

/// Where the chunk `name` of a RIFF file starts.
fn riff_chunk(riff: &[u8], name: &[u8; 4]) -> Option<usize> {
    let mut at = 12;
    while let Some(header) = riff.get(at..at + 8) {
        if header.starts_with(name) {
            return Some(at);
        }
        let size = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        at += 8 + size + size % 2;
    }
    None
}

/// `wav` with an `INFO` list ahead of its audio, where readers that stop at
/// the audio still find it. Its texts are written in UTF-8, which the format
/// leaves unstated.
pub fn tag_wav(mut wav: Vec<u8>, tags: Tags<'_>) -> Vec<u8> {
    if (tags.title.is_empty() && tags.artist.is_empty()) || !wav.starts_with(b"RIFF") {
        return wav;
    }
    let Some(audio) = riff_chunk(&wav, b"data") else {
        return wav;
    };
    let year = tags.year.map(|year| year.to_string()).unwrap_or_default();
    let mut list = b"INFO".to_vec();
    for (key, text) in [
        (b"INAM", tags.title),
        (b"IART", tags.artist),
        (b"ICRD", year.as_str()),
    ] {
        if !text.is_empty() {
            // Texts end with a zero, and chunks start on even offsets.
            list.extend_from_slice(key);
            list.extend((text.len() as u32 + 1).to_le_bytes());
            list.extend_from_slice(text.as_bytes());
            list.push(0);
            if list.len() % 2 == 1 {
                list.push(0);
            }
        }
    }
    let size = u64::from(u32::from_le_bytes([wav[4], wav[5], wav[6], wav[7]]));
    // A file with no room left in its 32-bit size stays untagged.
    let Ok(size) = u32::try_from(size + 8 + list.len() as u64) else {
        return wav;
    };
    wav[4..8].copy_from_slice(&size.to_le_bytes());
    let mut chunk = b"LIST".to_vec();
    chunk.extend((list.len() as u32).to_le_bytes());
    chunk.extend(list);
    wav.splice(audio..audio, chunk);
    wav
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
    put("FONIQ");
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
