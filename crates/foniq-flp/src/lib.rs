//! FL Studio projects (`.flp`), read apart from the engine.
//!
//! An `.flp` is a header chunk (`FLhd`: format, channel count, PPQ) and one
//! data chunk (`FLdt`) of events. An event is an id byte and a value whose size
//! the id says: one, two or four bytes below 192, and above that a length
//! (seven bits at a time) and that many bytes.
//!
//! **What this reads:** the structure, the FL Studio version, the title and
//! the tempo. **What it does not read yet:** channels, patterns, notes,
//! playlist and mixer. [`import`] therefore makes a project that holds the
//! name and the tempo and nothing else, and says so in [`Skipped`]; the
//! interface does not offer `.flp` in Open until the notes come across.
//!
//! The tempo is read from the DWORD event 156 (thousandths of a beat per
//! minute) and, failing that, the WORD event 66; both ids are from what other
//! readers of the format document, and no real FL Studio file has been
//! checked against them here.
//!
//! The file is outside data: every read is bounds-checked, and a file that is
//! cut or lies about a size is an error, never a panic.

use std::path::Path;

use foniq_project::Project;

const HEADER_TAG: &[u8; 4] = b"FLhd";
const DATA_TAG: &[u8; 4] = b"FLdt";

/// More events than any real project holds: a lying length stops here.
const MAX_EVENTS: usize = 8_000_000;

const EVENT_TEMPO_COARSE: u8 = 66;
const EVENT_TEMPO: u8 = 156;
const EVENT_TITLE: u8 = 194;
const EVENT_VERSION: u8 = 199;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlpError {
    /// The bytes do not start with an FL Studio header.
    NotFlp,
    /// The file ends inside a chunk or an event.
    Truncated,
    /// More events than a project can hold.
    TooManyEvents,
}

impl std::fmt::Display for FlpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotFlp => "not an FL Studio project",
            Self::Truncated => "the FL Studio project is cut short",
            Self::TooManyEvents => "the FL Studio project holds too many events to read",
        })
    }
}

impl std::error::Error for FlpError {}

/// What the file says about itself.
#[derive(Debug, Clone, PartialEq)]
pub struct FlpInfo {
    pub format: u16,
    pub channels: u16,
    /// Ticks per beat.
    pub ppq: u16,
    pub version: Option<String>,
    pub title: Option<String>,
    pub bpm: Option<f64>,
    pub events: usize,
}

/// Whether `path` names an FL Studio project.
pub fn is_flp(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("flp"))
}

struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], FlpError> {
        let end = self.at.checked_add(count).ok_or(FlpError::Truncated)?;
        let slice = self.bytes.get(self.at..end).ok_or(FlpError::Truncated)?;
        self.at = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, FlpError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, FlpError> {
        let bytes = self.take(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32, FlpError> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// A length written seven bits at a time, low bits first.
    fn varint(&mut self) -> Result<usize, FlpError> {
        let mut value = 0usize;
        for shift in (0..35).step_by(7) {
            let byte = self.u8()?;
            value |= usize::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(FlpError::Truncated)
    }
}

/// A text event: UTF-16 in recent versions, bytes before, ending in a zero.
fn text(data: &[u8]) -> String {
    // UTF-16 ends in two zeros, the older byte strings in one. Looking for
    // zero high bytes would miss any title that is not Latin-1.
    let wide = data.len().is_multiple_of(2) && data.ends_with(&[0, 0]);
    let text = if wide {
        let units: Vec<u16> = data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(data).into_owned()
    };
    text.trim_end_matches('\0').trim().to_string()
}

/// The header and the settings of the project, without reading its content.
pub fn inspect(bytes: &[u8]) -> Result<FlpInfo, FlpError> {
    let mut cursor = Cursor { bytes, at: 0 };
    if cursor.take(4).map_err(|_| FlpError::NotFlp)? != HEADER_TAG {
        return Err(FlpError::NotFlp);
    }
    let header_length = cursor.u32()? as usize;
    if header_length < 6 {
        return Err(FlpError::NotFlp);
    }
    let format = cursor.u16()?;
    let channels = cursor.u16()?;
    let ppq = cursor.u16()?;
    cursor.take(header_length - 6)?;
    if cursor.take(4)? != DATA_TAG {
        return Err(FlpError::NotFlp);
    }
    let data_length = cursor.u32()? as usize;
    // A length longer than the file is cut short, not a reason to stop reading.
    let data = cursor.take(data_length.min(bytes.len().saturating_sub(cursor.at)))?;

    let mut events = Cursor { bytes: data, at: 0 };
    let mut info = FlpInfo {
        format,
        channels,
        ppq,
        version: None,
        title: None,
        bpm: None,
        events: 0,
    };
    let mut coarse = None;
    while events.at < data.len() {
        if info.events >= MAX_EVENTS {
            return Err(FlpError::TooManyEvents);
        }
        let id = events.u8()?;
        let value = match id {
            0..=63 => u32::from(events.u8()?),
            64..=127 => u32::from(events.u16()?),
            128..=191 => events.u32()?,
            _ => {
                let length = events.varint()?;
                let payload = events.take(length)?;
                match id {
                    EVENT_TITLE => info.title = Some(text(payload)).filter(|t| !t.is_empty()),
                    EVENT_VERSION => info.version = Some(text(payload)).filter(|t| !t.is_empty()),
                    _ => {}
                }
                info.events += 1;
                continue;
            }
        };
        match id {
            EVENT_TEMPO => {
                info.bpm = Some(f64::from(value) / 1000.0).filter(|b| (20.0..=999.0).contains(b));
            }
            EVENT_TEMPO_COARSE => coarse = Some(f64::from(value)),
            _ => {}
        }
        info.events += 1;
    }
    if info.bpm.is_none() {
        info.bpm = coarse.filter(|b| (20.0..=999.0).contains(b));
    }
    Ok(info)
}

/// What an FL Studio project holds that the import leaves out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Skipped {
    /// Everything but the name and the tempo, for now.
    pub everything_else: bool,
}

#[derive(Debug)]
pub struct FlpImport {
    pub project: Project,
    pub info: FlpInfo,
    pub skipped: Skipped,
}

/// A project with the name and the tempo of the file. See the module notes.
pub fn import(bytes: &[u8], name: &str, sample_rate: u32) -> Result<FlpImport, FlpError> {
    let info = inspect(bytes)?;
    let mut project = Project {
        name: info.title.clone().unwrap_or_else(|| name.to_string()),
        sample_rate,
        ..Project::default()
    };
    if let Some(bpm) = info.bpm {
        project.bpm = bpm;
    }
    Ok(FlpImport {
        project,
        info,
        skipped: Skipped {
            everything_else: true,
        },
    })
}

#[cfg(test)]
mod tests;
