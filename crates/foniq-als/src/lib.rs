//! Ableton Live Set (`.als`) import, apart from the engine: it reads a file
//! into a [`Project`] and knows nothing of how the project is played.
//!
//! A Live Set is gzipped XML. This reads what another program can use: the
//! tempo and first time signature, the MIDI, audio, group and return tracks
//! with their name, colour, volume, pan, mute, solo and group, and the MIDI
//! Clips of the arrangement with their notes, loop and start marker. It does not read
//! audio Clips, Session View clips, devices or automation: they are counted in
//! [`Skipped`] so the producer is told what did not come across.
//!
//! The file is outside data. A set that is cut, not gzip, not XML or not a Live
//! Set is an error, never a panic.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use foniq_core::id::{ClipId, TrackId};
use foniq_core::meter::{MeterMap, TimeSignature};
use foniq_core::midi::{InstrumentKind, MidiNote, NoteClipInfo, TrackKind};
use foniq_core::track::TrackInfo;

use foniq_core::midi::finite_beats;
use foniq_project::Project;
use foniq_xml::XmlNode;

/// A decompressed set larger than this is refused: a gzip bomb, not a song.
const MAX_XML_BYTES: u64 = 512 * 1024 * 1024;

/// Palette entries a Live colour index is folded onto.
const COLORS: u8 = 8;

#[derive(Debug)]
pub enum AlsError {
    Io(std::io::Error),
    /// The file inflates to more than [`MAX_XML_BYTES`].
    TooLarge,
    Xml(String),
    Missing(&'static str),
}

impl std::fmt::Display for AlsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::TooLarge => write!(f, "the Live Set is too large to read"),
            Self::Xml(error) => write!(f, "not a Live Set: {error}"),
            Self::Missing(what) => write!(f, "not a Live Set: no {what}"),
        }
    }
}

impl std::error::Error for AlsError {}

impl From<std::io::Error> for AlsError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// What a Live Set holds that this import leaves out.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Skipped {
    pub audio_clips: usize,
    pub session_clips: usize,
    /// Instruments and effects, Live's own and plugins alike.
    pub devices: usize,
    /// Automation lanes that move something.
    pub automation: usize,
}

impl Skipped {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// One line for the status bar.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.audio_clips > 0 {
            parts.push(format!("{} audio clips", self.audio_clips));
        }
        if self.session_clips > 0 {
            parts.push(format!("{} Session clips", self.session_clips));
        }
        if self.devices > 0 {
            parts.push(format!("{} devices", self.devices));
        }
        if self.automation > 0 {
            parts.push(format!("{} automation lanes", self.automation));
        }
        format!("Not imported from the Live Set: {}", parts.join(", "))
    }
}

#[derive(Debug)]
pub struct AlsImport {
    pub project: Project,
    pub skipped: Skipped,
}

/// Whether `path` names a Live Set.
pub fn is_als(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("als"))
}

pub fn import(path: &Path, sample_rate: u32) -> Result<AlsImport, AlsError> {
    let bytes = std::fs::read(path)?;
    let name = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Live Set".into());
    import_bytes(&bytes, &name, sample_rate)
}

/// A Live Set's bytes, gzipped as Live writes them or plain XML.
pub fn import_bytes(bytes: &[u8], name: &str, sample_rate: u32) -> Result<AlsImport, AlsError> {
    let mut xml = String::new();
    if bytes.starts_with(&[0x1f, 0x8b]) {
        flate2::read::GzDecoder::new(bytes)
            .take(MAX_XML_BYTES + 1)
            .read_to_string(&mut xml)?;
    } else {
        xml = String::from_utf8_lossy(bytes).into_owned();
    }
    if xml.len() as u64 > MAX_XML_BYTES {
        return Err(AlsError::TooLarge);
    }
    let root = foniq_xml::parse(&xml).map_err(|error| AlsError::Xml(error.to_string()))?;
    if root.name != "Ableton" {
        return Err(AlsError::Missing("Ableton element"));
    }
    let set = root.child("LiveSet").ok_or(AlsError::Missing("LiveSet"))?;

    let mut project = Project {
        name: name.to_string(),
        sample_rate,
        ..Project::default()
    };
    let mut skipped = Skipped::default();

    let main = set.child("MainTrack").or_else(|| set.child("MasterTrack"));
    if let Some(mixer) = main
        .and_then(|track| track.child("DeviceChain"))
        .and_then(|chain| chain.child("Mixer"))
    {
        if let Some(bpm) = manual(mixer.child("Tempo")).filter(|bpm| (20.0..=999.0).contains(bpm)) {
            project.bpm = bpm;
        }
        let signature = mixer
            .child("TimeSignature")
            .and_then(|node| node.child("TimeSignatures"))
            .and_then(|node| node.child("RemoteableTimeSignature"))
            .and_then(|node| {
                let numerator = value(node.child("Numerator"))?;
                let denominator = value(node.child("Denominator"))?;
                TimeSignature::new(numerator as u8, denominator as u8)
            });
        if let Some(signature) = signature {
            project.time_signatures = MeterMap::uniform(signature);
        }
    }

    if let Some(main) = main {
        skipped.devices += devices(main);
        skipped.automation += automation_lanes(main);
    }

    let Some(tracks) = set.child("Tracks") else {
        return Err(AlsError::Missing("Tracks"));
    };
    // Live's group numbers, and the group each track names. They are joined
    // once all are read, so that a group listed after its track is found.
    let mut groups: HashMap<&str, TrackId> = HashMap::new();
    let mut wanted: Vec<(TrackId, &str)> = Vec::new();
    for node in &tracks.children {
        let (kind, is_return, is_group) = match node.name.as_str() {
            "MidiTrack" => (TrackKind::Midi, false, false),
            "AudioTrack" => (TrackKind::Audio, false, false),
            "GroupTrack" => (TrackKind::Audio, false, true),
            "ReturnTrack" => (TrackKind::Audio, true, false),
            _ => continue,
        };
        let mut track = TrackInfo::new(track_name(node));
        track.kind = kind;
        if kind == TrackKind::Midi {
            track.instrument = Some(InstrumentKind::SubtractiveSynth);
        }
        track.is_group = is_group;
        track.color_index =
            (value(node.child("Color")).unwrap_or(0.0).max(0.0) as u32 % u32::from(COLORS)) as u8;
        if let Some(mixer) = node
            .child("DeviceChain")
            .and_then(|chain| chain.child("Mixer"))
        {
            track.gain = manual(mixer.child("Volume")).unwrap_or(1.0).clamp(0.0, 2.0) as f32;
            track.pan =
                ((manual(mixer.child("Pan")).unwrap_or(0.0).clamp(-1.0, 1.0) + 1.0) / 2.0) as f32;
            // "Speaker" is the track's switch. "On" beside it is the mixer
            // device's own, on in every set.
            let active = mixer
                .child("Speaker")
                .or_else(|| mixer.child("On"))
                .and_then(|node| node.child("Manual"))
                .and_then(|manual| manual.attr("Value"));
            track.mute = active == Some("false");
            track.solo =
                mixer.child("SoloSink").and_then(|node| node.attr("Value")) == Some("true");
        }
        let id = track.id;
        // A return is never inside a group.
        if !is_return {
            let group = node
                .child("TrackGroupId")
                .and_then(|group| group.attr("Value"));
            wanted.extend(group.map(|group| (id, group)));
        }
        if let (true, Some(number)) = (is_group, node.attr("Id")) {
            groups.insert(number, id);
        }
        if kind == TrackKind::Midi {
            for clip in arrangement_clips(node, "MidiClip") {
                if let Some(clip) = midi_clip(clip, id) {
                    project.arrange.note_clips.push(clip);
                }
            }
        }
        skipped.audio_clips += arrangement_clips(node, "AudioClip").count();
        skipped.session_clips += session_clips(node);
        skipped.devices += devices(node);
        skipped.automation += automation_lanes(node);
        if is_return || is_group {
            project.buses.push(track);
        } else {
            project.tracks.push(track);
        }
    }
    join_groups(&mut project, &groups, &wanted);
    if project.tracks.is_empty() && project.buses.is_empty() {
        return Err(AlsError::Missing("tracks"));
    }
    Ok(AlsImport { project, skipped })
}

/// Puts each track in the group it names, unless that would make a group
/// hold itself, which a damaged file can ask for.
fn join_groups(project: &mut Project, groups: &HashMap<&str, TrackId>, wanted: &[(TrackId, &str)]) {
    let mut parents: HashMap<TrackId, TrackId> = HashMap::new();
    for &(id, number) in wanted {
        let Some(&group) = groups.get(number) else {
            continue;
        };
        // No loop is ever added, so the walk up from the group ends.
        let mut above = Some(group);
        while let Some(at) = above.filter(|at| *at != id) {
            above = parents.get(&at).copied();
        }
        if above.is_none() {
            parents.insert(id, group);
        }
    }
    for track in project.tracks.iter_mut().chain(&mut project.buses) {
        track.output = parents.get(&track.id).copied();
    }
}

/// `Value` of an element such as `<Tempo><Manual Value="120"/></Tempo>`.
fn manual(node: Option<&XmlNode>) -> Option<f64> {
    value(node?.child("Manual"))
}

fn value(node: Option<&XmlNode>) -> Option<f64> {
    node?.num("Value")
}

fn track_name(node: &XmlNode) -> String {
    let name = node.child("Name");
    ["UserName", "EffectiveName"]
        .iter()
        .filter_map(|key| name?.child(key)?.attr("Value"))
        .map(str::trim)
        .find(|text| !text.is_empty())
        .unwrap_or("Track")
        .to_string()
}

/// The clips named `kind` on a track's arrangement.
fn arrangement_clips<'a>(
    track: &'a XmlNode,
    kind: &'a str,
) -> impl Iterator<Item = &'a XmlNode> + 'a {
    track
        .child("DeviceChain")
        .and_then(|chain| chain.child("MainSequencer"))
        .into_iter()
        .flat_map(|sequencer| sequencer.children.iter())
        .filter_map(|part| part.child("ArrangerAutomation"))
        .filter_map(|automation| automation.child("Events"))
        .flat_map(move |events| events.all(kind))
}

/// How many instruments and effects the track holds.
fn devices(track: &XmlNode) -> usize {
    track
        .child("DeviceChain")
        .and_then(|chain| chain.child("DeviceChain"))
        .and_then(|chain| chain.child("Devices"))
        .map_or(0, |devices| devices.children.len())
}

/// How many of the track's automation envelopes move. Live writes an envelope
/// of one point for what is only held, the set's own tempo among them.
fn automation_lanes(track: &XmlNode) -> usize {
    track
        .child("AutomationEnvelopes")
        .and_then(|envelopes| envelopes.child("Envelopes"))
        .into_iter()
        .flat_map(|envelopes| envelopes.all("AutomationEnvelope"))
        .filter(|envelope| {
            envelope
                .child("Automation")
                .and_then(|automation| automation.child("Events"))
                .is_some_and(|events| events.children.len() > 1)
        })
        .count()
}

/// How many clips sit in the track's Session View slots.
fn session_clips(track: &XmlNode) -> usize {
    fn count(node: &XmlNode) -> usize {
        if matches!(node.name.as_str(), "MidiClip" | "AudioClip") {
            return 1;
        }
        node.children.iter().map(count).sum()
    }
    track
        .child("DeviceChain")
        .and_then(|chain| chain.child("MainSequencer"))
        .and_then(|sequencer| sequencer.child("ClipSlotList"))
        .map_or(0, count)
}

fn midi_clip(clip: &XmlNode, track_id: TrackId) -> Option<NoteClipInfo> {
    let start = value(clip.child("CurrentStart")).or_else(|| clip.num("Time"))?;
    let end = value(clip.child("CurrentEnd"))?;
    let length = finite_beats(end) - finite_beats(start);
    if length <= 0.0 {
        return None;
    }
    let mut notes = Vec::new();
    let key_tracks = clip
        .child("Notes")
        .and_then(|notes| notes.child("KeyTracks"))
        .into_iter()
        .flat_map(|tracks| tracks.all("KeyTrack"));
    for key_track in key_tracks {
        let Some(pitch) = value(key_track.child("MidiKey")) else {
            continue;
        };
        let events = key_track
            .child("Notes")
            .into_iter()
            .flat_map(|notes| notes.all("MidiNoteEvent"));
        for event in events {
            if event.attr("IsEnabled") == Some("false") {
                continue;
            }
            let (Some(time), Some(duration)) = (event.num("Time"), event.num("Duration")) else {
                continue;
            };
            if duration <= 0.0 || time < 0.0 {
                continue;
            }
            notes.push(MidiNote {
                pitch: pitch.clamp(0.0, 127.0) as u8,
                velocity: event
                    .num("Velocity")
                    .unwrap_or(100.0)
                    .round()
                    .clamp(1.0, 127.0) as u8,
                start_beat: finite_beats(time),
                duration_beats: finite_beats(duration),
                play: Default::default(),
            });
        }
    }
    MidiNote::sort(&mut notes);
    let looping = clip.child("Loop");
    let loop_start = finite_beats(value(looping.and_then(|l| l.child("LoopStart"))).unwrap_or(0.0));
    let loop_end = value(looping.and_then(|l| l.child("LoopEnd")))
        .map(finite_beats)
        .filter(|end| *end > loop_start);
    let marker = loop_start
        + value(looping.and_then(|l| l.child("StartRelative")))
            .unwrap_or(0.0)
            .max(0.0);
    Some(NoteClipInfo {
        id: ClipId::new(),
        track_id,
        name: clip
            .child("Name")
            .and_then(|name| name.attr("Value"))
            .unwrap_or("")
            .to_string(),
        position_beats: finite_beats(start),
        duration_beats: length,
        notes,
        controllers: Vec::new(),
        start_marker_beats: Some(finite_beats(marker)).filter(|m| *m > 0.0 || loop_start > 0.0),
        loop_enabled: looping
            .and_then(|l| l.child("LoopOn"))
            .and_then(|on| on.attr("Value"))
            == Some("true")
            && loop_end.is_some(),
        loop_start_beats: loop_start,
        loop_end_beats: loop_end.unwrap_or(0.0),
        groove_grid: Default::default(),
        scale: None,
        muted: clip.child("Disabled").and_then(|d| d.attr("Value")) == Some("true"),
        color_index: value(clip.child("Color"))
            .map(|c| (c.max(0.0) as u32 % u32::from(COLORS)) as u8),
    })
}

#[cfg(test)]
mod tests;
