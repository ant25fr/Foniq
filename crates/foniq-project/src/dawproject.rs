//! DAWproject (`.dawproject`) import and export.
//!
//! A DAWproject is a zip holding `metadata.xml`, `project.xml` and the audio
//! it references under `audio/`. This module maps the parts of a FONIQ
//! project that other DAWs can use: tempo, tracks (name, colour, volume, pan,
//! mute, solo, kind), MIDI note clips, audio clips and the Perform launcher
//! (scenes with their name, colour, tempo and signature, and the Clip in each
//! slot). Devices and automation are FONIQ specific and are not exported.
//!
//! Time in the file is in beats (`timeUnit="beats"`); audio clips carry their
//! source window in seconds.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use foniq_core::automation::AutomationLane;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::{MidiNote, NoteClipInfo, TrackKind, NOTE_CONTENT_END_BEATS};
use foniq_core::track::{ClipInfo, MediaSourceRef, TrackInfo};
use quick_xml::events::Event;
use quick_xml::Reader;

use crate::{ClipLaunchOverrides, LauncherClipInfo, LauncherSceneInfo, LauncherTrackInfo, Project};

/// What a launcher Clip's comment starts with when it holds launch options.
const LAUNCH_COMMENT: &str = "foniq-launch=";
/// What the comment of the Clip holding an audio file starts with when the
/// Clip has a gain envelope, which the format has no place for.
const GAIN_COMMENT: &str = "foniq-gain=";
/// What the comment of the master track starts with when it holds the
/// project's key, which the format has no place for.
const KEY_COMMENT: &str = "foniq-key=";

/// The project's swing and its groove profile, kept in the comment of the
/// tempo, which the format has no place for.
const SWING_COMMENT: &str = "foniq-swing=";

/// Settings of a track the format has no field for, kept in its comment.
const TRACK_COMMENT: &str = "foniq-track=";

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct TrackExtras {
    delay_ms: f64,
    swing_offset: Option<foniq_core::perform::SwingOffset>,
    midi_effects: foniq_core::midi_effects::MidiEffects,
    folded: bool,
    /// The track's Clip launch quantization and mode, off the defaults.
    launch: Option<(
        foniq_core::perform::MusicalBoundary,
        foniq_core::perform::ClipLaunchMode,
    )>,
}

/// The `comment` attribute that keeps `track`'s extras, if it has any.
fn track_comment(track: &TrackInfo, launcher: &[LauncherTrackInfo]) -> String {
    let launch = launcher
        .iter()
        .find(|options| options.track_id == track.id)
        .map(|options| (options.launch_quantization, options.launch_mode));
    if launch.is_none()
        && !track.folded
        && track.track_delay_ms == 0.0
        && track.swing_offset.is_none()
        && track.midi_effects.is_neutral()
    {
        return String::new();
    }
    let extras = TrackExtras {
        delay_ms: f64::from(track.track_delay_ms),
        swing_offset: track.swing_offset,
        midi_effects: track.midi_effects,
        folded: track.folded,
        launch,
    };
    serde_json::to_string(&extras)
        .map(|json| format!(" comment=\"{TRACK_COMMENT}{}\"", escape(&json)))
        .unwrap_or_default()
}

fn read_track_comment(
    node: &XmlNode,
    track: &mut TrackInfo,
    launcher: &mut Vec<LauncherTrackInfo>,
) {
    let Some(extras) = node
        .attr("comment")
        .and_then(|comment| comment.strip_prefix(TRACK_COMMENT))
        .and_then(|json| serde_json::from_str::<TrackExtras>(json).ok())
    else {
        return;
    };
    track.track_delay_ms = foniq_core::track::clamp_track_delay_ms(extras.delay_ms as _);
    track.swing_offset = extras.swing_offset;
    track.midi_effects = extras.midi_effects;
    track.folded = extras.folded;
    if let Some((launch_quantization, launch_mode)) = extras.launch {
        launcher.push(LauncherTrackInfo {
            track_id: track.id,
            launch_quantization,
            launch_mode,
        });
    }
}
/// The format's mark of a Clip switched off (`enable`, true by default).
const DISABLED: &str = " enable=\"false\"";

/// The most scenes read from a file, so a hostile one cannot fill memory.
const MAX_SCENES: usize = 512;

#[derive(Debug)]
pub enum DawProjectError {
    Io(std::io::Error),
    Zip(zip::result::ZipError),
    Xml(String),
    Missing(&'static str),
}

impl std::fmt::Display for DawProjectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::Zip(e) => write!(f, "not a valid .dawproject archive: {e}"),
            Self::Xml(e) => write!(f, "invalid project.xml: {e}"),
            Self::Missing(what) => write!(f, "the .dawproject has no {what}"),
        }
    }
}

impl std::error::Error for DawProjectError {}

impl From<std::io::Error> for DawProjectError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<zip::result::ZipError> for DawProjectError {
    fn from(e: zip::result::ZipError) -> Self {
        Self::Zip(e)
    }
}

/// Colours for the track palette indices, as `#rrggbb`.
/// The settings of a note clip the format has no field for, kept in the
/// comment of its notes.
const NOTES_COMMENT: &str = "foniq-notes=";

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct NotesExtras {
    groove_grid: foniq_core::perform::GrooveGrid,
    scale: Option<foniq_core::scale::Scale>,
    /// The wheel and aftertouch moves, on the beats of the notes.
    controllers: Vec<foniq_core::midi_expression::ControllerEvent>,
    drawn: Option<DrawnClip>,
}

/// A Clip with chances, as it was before being written pass by pass.
#[derive(serde::Serialize, serde::Deserialize)]
struct DrawnClip {
    notes: Vec<foniq_core::midi::MidiNote>,
    loop_enabled: bool,
    loop_start_beats: f64,
    loop_end_beats: f64,
    start_marker_beats: Option<f64>,
    /// What the file was given, to tell whether another program has edited
    /// the notes since.
    written: (usize, f64),
}

fn fingerprint(notes: &[foniq_core::midi::MidiNote]) -> (usize, f64) {
    let sum = notes
        .iter()
        .map(|note| note.start_beat + note.duration_beats + f64::from(note.pitch))
        .sum();
    (notes.len(), sum)
}

fn notes_comment(
    clip: &NoteClipInfo,
    drawn: bool,
    written: &[foniq_core::midi::MidiNote],
) -> String {
    if !drawn
        && clip.groove_grid == Default::default()
        && clip.scale.is_none()
        && clip.controllers.is_empty()
    {
        return String::new();
    }
    serde_json::to_string(&NotesExtras {
        groove_grid: clip.groove_grid,
        scale: clip.scale,
        controllers: clip.controllers.clone(),
        drawn: drawn.then(|| DrawnClip {
            notes: clip.notes.clone(),
            loop_enabled: clip.loop_enabled,
            loop_start_beats: clip.loop_start_beats,
            loop_end_beats: clip.loop_end_beats,
            start_marker_beats: clip.start_marker_beats,
            written: fingerprint(written),
        }),
    })
    .map(|json| format!(" comment=\"{NOTES_COMMENT}{}\"", escape(&json)))
    .unwrap_or_default()
}

/// The `color` attribute of a Clip given one of its own.
fn clip_color(index: Option<u8>) -> String {
    index.map_or_else(String::new, |index| {
        format!(" color=\"{}\"", PALETTE[usize::from(index) % PALETTE.len()])
    })
}

const PALETTE: [&str; 8] = [
    "#e5484d", "#f76b15", "#f5d90a", "#46a758", "#12a594", "#0091ff", "#6e56cf", "#d6409f",
];

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // A reader folds a raw line break or tab in an attribute into a
            // space: written as references, they come back as they were.
            '\n' => out.push_str("&#10;"),
            '\t' => out.push_str("&#9;"),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

fn beats_per_sample(bpm: f64, sample_rate: u32) -> f64 {
    bpm / 60.0 / f64::from(sample_rate.max(1))
}

/// A WAV file's rate, channel count and frame count, when `bytes` is one.
/// The tempo lane as straight segments: its points, and each curved segment
/// followed every quarter beat.
fn tempo_points(lane: &AutomationLane, project_bpm: f64) -> Vec<(f64, f64)> {
    let lanes = std::slice::from_ref(lane);
    let at = |beat: f64| (beat, foniq_core::tempo::bpm_at(lanes, beat, project_bpm));
    let mut points = Vec::new();
    for pair in lane.points.windows(2) {
        points.push(at(pair[0].beat));
        if pair[0].curve != 0.0 {
            let mut beat = pair[0].beat + 0.25;
            while beat < pair[1].beat - 1e-6 {
                points.push(at(beat));
                beat += 0.25;
            }
        }
    }
    points.extend(lane.points.last().map(|point| at(point.beat)));
    points
}

/// The tempo lane and the changes of time signature, the signature of the
/// transport being the one the song starts in.
fn read_tempo_and_signatures(root: &XmlNode, project: &mut Project) {
    use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};
    use foniq_core::meter::TimeSignature;
    let signature = |node: &XmlNode| {
        TimeSignature::new(
            node.attr("numerator")?.parse().ok()?,
            node.attr("denominator")?.parse().ok()?,
        )
    };
    if let Some(first) = root
        .child("Transport")
        .and_then(|t| t.child("TimeSignature"))
        .and_then(signature)
    {
        project.time_signatures.set_change(0, first);
    }
    let Some(arrangement) = root.child("Arrangement") else {
        return;
    };
    let changes = arrangement
        .child("TimeSignatureAutomation")
        .into_iter()
        .flat_map(|lane| lane.all("TimeSignaturePoint"));
    let (mut bar, mut beat) = (0_u32, 0.0);
    for point in changes {
        let (Some(at), Some(next)) = (point.num("time"), signature(point)) else {
            continue;
        };
        let length = project.time_signatures.signature_at_bar(bar).bar_length();
        let bars = ((at - beat) / length).round().clamp(0.0, 1e6) as u32;
        bar = bar.saturating_add(bars);
        beat += f64::from(bars) * length;
        project.time_signatures.set_change(bar, next);
    }

    let Some(tempo) = arrangement.child("TempoAutomation") else {
        return;
    };
    let per_beat = if tempo.attr("timeUnit") == Some("seconds") {
        project.bpm / 60.0
    } else {
        1.0
    };
    let mut points: Vec<AutomationPoint> = Vec::new();
    let mut held = None;
    for point in tempo.all("RealPoint") {
        let (Some(time), Some(bpm)) = (point.num("time"), point.num("value")) else {
            continue;
        };
        let beat = time * per_beat;
        if !beat.is_finite() || beat < 0.0 || !bpm.is_finite() {
            continue;
        }
        // A held tempo stays until the next point.
        if let Some(value) = held {
            points.push(AutomationPoint {
                beat,
                value,
                curve: 0.0,
            });
        }
        let value = foniq_core::tempo::normalized_from_bpm(bpm);
        held = (point.attr("interpolation") != Some("linear")).then_some(value);
        points.push(AutomationPoint {
            beat,
            value,
            curve: 0.0,
        });
    }
    if points.is_empty() {
        return;
    }
    points.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    let mut lane = AutomationLane::new(AutomationTarget::Tempo);
    lane.points = points;
    project
        .arrange
        .automation
        .push(crate::TimelineAutomationInfo {
            track_id: TrackId::MASTER,
            lanes: vec![lane],
        });
}

fn wav_format(bytes: &[u8]) -> Option<(u32, u16, u64)> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut at = 12;
    let (mut rate, mut channels, mut bits, mut data) = (0, 0, 0, None);
    while at + 8 <= bytes.len() {
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().ok()?) as usize;
        let body = at + 8;
        match &bytes[at..at + 4] {
            b"fmt " if body + 16 <= bytes.len() => {
                channels = u16::from_le_bytes(bytes[body + 2..body + 4].try_into().ok()?);
                rate = u32::from_le_bytes(bytes[body + 4..body + 8].try_into().ok()?);
                bits = u16::from_le_bytes(bytes[body + 14..body + 16].try_into().ok()?);
            }
            b"data" => {
                data = Some(size.min(bytes.len().saturating_sub(body)));
                break;
            }
            _ => {}
        }
        at = body + size + (size & 1);
    }
    let frame_bytes = u64::from(channels) * u64::from(bits / 8);
    (rate > 0 && frame_bytes > 0).then(|| (rate, channels, data.unwrap_or(0) as u64 / frame_bytes))
}

fn read_source(source: &MediaSourceRef, container: Option<&Path>) -> Option<Vec<u8>> {
    match source {
        MediaSourceRef::LocalFile { path } => std::fs::read(path).ok(),
        MediaSourceRef::StagedProjectMedia { staging_path, .. }
        | MediaSourceRef::StagedRemoteProjectMedia { staging_path, .. } => {
            std::fs::read(staging_path).ok()
        }
        MediaSourceRef::ProjectMedia { id, .. } => {
            let container = crate::project_format_v1::ProjectContainer::open(container?).ok()?;
            container.read_media(id).ok()
        }
        MediaSourceRef::DropboxFile { .. } => None,
    }
}

struct Ids(u32);

impl Ids {
    fn next(&mut self) -> String {
        self.0 += 1;
        format!("id{}", self.0)
    }
}

/// The rate, channels and frames of a media file.
pub type MediaFormat = (u32, u16, u64);

/// Reads a media file's format from its bytes and extension.
pub type ProbeMedia = fn(&[u8], &str) -> Option<MediaFormat>;

/// What the caller can say of the audio that this crate cannot work out.
#[derive(Default)]
pub struct ExportMedia {
    /// Audio Clips written as the audio they are heard as, a WAV each: those
    /// whose Warp, stretch, Transpose, reverse, gain or fades the file has no
    /// faithful way to say.
    pub rendered: HashMap<ClipId, Vec<u8>>,
    /// Reads the format of a media file that is not a WAV, from its bytes and
    /// extension.
    pub probe: Option<ProbeMedia>,
}

/// An imported project plus the audio files it needs, by path in the archive.
pub struct Imported {
    pub project: Project,
    /// Audio clips whose media was missing from the archive.
    pub missing_media: Vec<String>,
}

#[derive(Default, Clone)]
struct XmlNode {
    name: String,
    attrs: HashMap<String, String>,
    children: Vec<XmlNode>,
}

/// Whether a Clip is switched off.
fn disabled(clip: &XmlNode) -> bool {
    clip.attr("enable") == Some("false")
}

impl XmlNode {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.get(key).map(String::as_str)
    }
    /// A number the file writes. "NaN" and "inf" parse as numbers and are
    /// no measure of anything, so they read as absent.
    fn num(&self, key: &str) -> Option<f64> {
        self.attr(key)?
            .parse()
            .ok()
            .filter(|value: &f64| value.is_finite())
    }
    fn child(&self, name: &str) -> Option<&XmlNode> {
        self.children.iter().find(|c| c.name == name)
    }
    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a XmlNode> + 'a {
        self.children.iter().filter(move |c| c.name == name)
    }
}

fn parse_xml(text: &str) -> Result<XmlNode, DawProjectError> {
    let mut reader = Reader::from_str(text);
    let mut stack = vec![XmlNode::default()];
    let node_of = |e: &quick_xml::events::BytesStart| -> Result<XmlNode, DawProjectError> {
        let mut node = XmlNode {
            name: String::from_utf8_lossy(e.name().as_ref()).into_owned(),
            ..Default::default()
        };
        for attr in e.attributes() {
            let attr = attr.map_err(|e| DawProjectError::Xml(e.to_string()))?;
            let value = attr
                .unescape_value()
                .map_err(|e| DawProjectError::Xml(e.to_string()))?;
            node.attrs.insert(
                String::from_utf8_lossy(attr.key.as_ref()).into_owned(),
                value.into_owned(),
            );
        }
        Ok(node)
    };
    loop {
        match reader
            .read_event()
            .map_err(|e| DawProjectError::Xml(e.to_string()))?
        {
            Event::Start(e) => stack.push(node_of(&e)?),
            Event::Empty(e) => {
                let node = node_of(&e)?;
                stack
                    .last_mut()
                    .ok_or(DawProjectError::Xml("unbalanced tags".into()))?
                    .children
                    .push(node);
            }
            Event::End(_) => {
                let node = stack
                    .pop()
                    .ok_or(DawProjectError::Xml("unbalanced tags".into()))?;
                stack
                    .last_mut()
                    .ok_or(DawProjectError::Xml("unbalanced tags".into()))?
                    .children
                    .push(node);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let root = stack.pop().ok_or(DawProjectError::Xml("empty".into()))?;
    if !stack.is_empty() {
        return Err(DawProjectError::Xml("unclosed tag".into()));
    }
    root.children
        .into_iter()
        .next()
        .ok_or(DawProjectError::Missing("project element"))
}

/// A level as a linear gain: other programs may write it in decibels, and
/// silence as minus infinity.
fn gain_of(node: Option<&XmlNode>, default: f64) -> f64 {
    let Some(node) = node else {
        return default;
    };
    let decibels = node.attr("unit") == Some("decibel");
    // Read from the text: `num` takes infinity for no measure, but a fader
    // at the bottom is exactly that.
    let value = node
        .attr("value")
        .and_then(|text| text.trim().parse::<f64>().ok());
    match value {
        Some(value) if decibels && value == f64::NEG_INFINITY => 0.0,
        Some(value) if decibels && value.is_finite() => 10f64.powf(value / 20.0),
        Some(value) if value.is_finite() => value,
        _ => default,
    }
}

/// A pan from 0 (left) to 1 (right), whatever range the file counts it in.
fn pan_of(node: Option<&XmlNode>) -> f64 {
    let range = node.and_then(|n| Some((n.num("min")?, n.num("max")?)));
    let (min, max) = range
        .filter(|(min, max)| min.is_finite() && max.is_finite() && max > min)
        .unwrap_or((0.0, 1.0));
    (value_of(node, f64::midpoint(min, max)) - min) / (max - min)
}

fn parse_color(hex: &str) -> u8 {
    let hex = hex.trim_start_matches('#');
    let Ok(value) = u32::from_str_radix(hex, 16) else {
        return 0;
    };
    let (r, g, b) = (
        i32::from((value >> 16) as u8),
        i32::from((value >> 8) as u8),
        i32::from(value as u8),
    );
    PALETTE
        .iter()
        .enumerate()
        .min_by_key(|(_, p)| {
            let v = u32::from_str_radix(&p[1..], 16).unwrap_or(0);
            let (pr, pg, pb) = (
                i32::from((v >> 16) as u8),
                i32::from((v >> 8) as u8),
                i32::from(v as u8),
            );
            (r - pr).pow(2) + (g - pg).pow(2) + (b - pb).pow(2)
        })
        .map_or(0, |(i, _)| i as u8)
}

/// Whether `group` plays, through the groups it plays into, into `member`:
/// then `member` playing into `group` would close a circle.
fn leads_back(buses: &[TrackInfo], group: TrackId, member: TrackId) -> bool {
    let mut at = Some(group);
    for _ in 0..=buses.len() {
        let Some(id) = at else {
            return false;
        };
        if id == member {
            return true;
        }
        at = buses
            .iter()
            .find(|bus| bus.id == id)
            .and_then(|bus| bus.output);
    }
    // A longer walk than there are groups is a circle already.
    true
}

/// A time in beats a file gave, as one the project can hold.
fn finite_beats(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, NOTE_CONTENT_END_BEATS)
    } else {
        0.0
    }
}

fn value_of(node: Option<&XmlNode>, default: f64) -> f64 {
    // "NaN" and "inf" read as numbers, and no clamp takes a NaN back.
    node.and_then(|n| n.num("value"))
        .filter(|value| value.is_finite())
        .unwrap_or(default)
}

/// Whether `path` names a DAWproject file.
pub fn is_dawproject(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("dawproject"))
}

/// Staging for imported audio: content-addressed copies owned by FONIQ.
pub fn stage_imported_audio(archive: &Path, name: &str, bytes: &[u8]) -> Option<MediaSourceRef> {
    let file_name = Path::new(name).file_name()?.to_string_lossy().into_owned();
    crate::project_format_v1::stage_local_content(&PathBuf::from(archive), &file_name, bytes).ok()
}

#[cfg(test)]
mod tests;

mod export;
mod import;
pub use export::{export, export_with};
pub use import::{import, preview, read_entry};
