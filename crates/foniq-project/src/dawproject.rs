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

use crate::{ClipLaunchOverrides, LauncherClipInfo, LauncherSceneInfo, Project};

/// What a launcher Clip's comment starts with when it holds launch options.
const LAUNCH_COMMENT: &str = "foniq-launch=";
/// What the comment of the Clip holding an audio file starts with when the
/// Clip has a gain envelope, which the format has no place for.
const GAIN_COMMENT: &str = "foniq-gain=";
/// What the comment of the master track starts with when it holds the
/// project's key, which the format has no place for.
const KEY_COMMENT: &str = "foniq-key=";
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

/// [`export_with`] for a project whose audio is all WAV, played as it is.
pub fn export(
    project: &Project,
    container: Option<&Path>,
    out: &Path,
) -> Result<Vec<String>, DawProjectError> {
    export_with(project, container, out, &ExportMedia::default())
}

/// Writes `project` to `out` as a `.dawproject`. `container` is the `.foniq`
/// the project was opened from, used to fetch its embedded media. Returns
/// the names of audio clips whose media could not be read and were skipped.
pub fn export_with(
    project: &Project,
    container: Option<&Path>,
    out: &Path,
    media: &ExportMedia,
) -> Result<Vec<String>, DawProjectError> {
    let mut skipped = Vec::new();
    let mut ids = Ids(0);
    let mut audio_files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut file_for_source: HashMap<MediaSourceRef, Option<(String, u32, u16, u64)>> =
        HashMap::new();
    let bps = beats_per_sample(project.bpm, project.sample_rate);

    let master_id = ids.next();
    let mut structure = String::new();
    let mut track_ids: HashMap<TrackId, String> = HashMap::new();
    let mut channel_ids: HashMap<TrackId, String> = HashMap::new();
    for track in &project.tracks {
        let id = ids.next();
        let channel = ids.next();
        track_ids.insert(track.id, id.clone());
        channel_ids.insert(track.id, channel.clone());
    }
    let mut bus_ids: HashMap<TrackId, String> = HashMap::new();
    for bus in &project.buses {
        bus_ids.insert(bus.id, ids.next());
    }
    let mut bus_channels: HashMap<TrackId, String> = HashMap::new();
    for bus in &project.buses {
        bus_channels.insert(bus.id, ids.next());
    }

    let channel_xml = |track: &TrackInfo, channel_id: &str, role: &str, dest: Option<&str>| {
        let mut s = String::new();
        let _ = write!(
            s,
            "<Channel audioChannels=\"2\" role=\"{role}\" solo=\"{}\" id=\"{channel_id}\"",
            track.solo
        );
        if let Some(dest) = dest {
            let _ = write!(s, " destination=\"{dest}\"");
        }
        s.push('>');
        let _ = write!(
            s,
            "<Volume max=\"2\" min=\"0\" unit=\"linear\" value=\"{}\"/>\
             <Pan max=\"1\" min=\"0\" unit=\"normalized\" value=\"{}\"/>\
             <Mute value=\"{}\"/>",
            if track.gain.is_finite() {
                track.gain.clamp(0.0, 2.0)
            } else {
                1.0
            },
            if track.pan.is_finite() {
                track.pan.clamp(0.0, 1.0)
            } else {
                0.5
            },
            track.mute
        );
        let sends: Vec<_> = track
            .sends
            .iter()
            .filter_map(|(bus, amount)| Some((bus, bus_channels.get(bus)?, amount)))
            .collect();
        if !sends.is_empty() {
            s.push_str("<Sends>");
            for (bus, destination, amount) in sends {
                let kind = if track.pre_fader_sends.contains(bus) {
                    "pre"
                } else {
                    "post"
                };
                let _ = write!(
                    s,
                    "<Send destination=\"{destination}\" type=\"{kind}\">\
                     <Volume max=\"1\" min=\"0\" unit=\"linear\" value=\"{}\"/></Send>",
                    amount.clamp(0.0, 1.0)
                );
            }
            s.push_str("</Sends>");
        }
        s.push_str("</Channel>");
        s
    };

    for track in &project.tracks {
        let content = match track.kind {
            TrackKind::Audio => "audio",
            TrackKind::Instrument(_) | TrackKind::Midi => "notes",
        };
        let color = PALETTE[usize::from(track.color_index) % PALETTE.len()];
        let channel_id = &channel_ids[&track.id];
        let _ = write!(
            structure,
            "<Track contentType=\"{content}\" loaded=\"true\" id=\"{}\" name=\"{}\" color=\"{color}\">{}</Track>",
            track_ids[&track.id],
            escape(&track.name),
            // A member of a group plays into the group's channel.
            channel_xml(
                track,
                channel_id,
                "regular",
                Some(
                    track
                        .output
                        .and_then(|group| bus_channels.get(&group))
                        .unwrap_or(&master_id)
                ),
            ),
        );
    }
    for bus in &project.buses {
        let color = PALETTE[usize::from(bus.color_index) % PALETTE.len()];
        let _ = write!(
            structure,
            "<Track contentType=\"audio\" loaded=\"true\" id=\"{}\" name=\"{}\" color=\"{color}\">{}</Track>",
            bus_ids[&bus.id],
            escape(&bus.name),
            channel_xml(
                bus,
                &bus_channels[&bus.id],
                if bus.is_group { "submix" } else { "effect" },
                // A nested group plays into the group around it.
                Some(
                    bus.output
                        .and_then(|group| bus_channels.get(&group))
                        .unwrap_or(&master_id)
                ),
            ),
        );
    }
    let key = project
        .key
        .and_then(|key| serde_json::to_string(&key).ok())
        .map(|json| format!(" comment=\"{KEY_COMMENT}{}\"", escape(&json)))
        .unwrap_or_default();
    if let Some(master) = &project.master {
        let _ = write!(
            structure,
            "<Track contentType=\"audio notes\" loaded=\"true\" id=\"{}\" name=\"Master\"{key}>{}</Track>",
            ids.next(),
            channel_xml(master, &master_id, "master", None),
        );
    } else {
        let _ = write!(
            structure,
            "<Track contentType=\"audio notes\" loaded=\"true\" id=\"{}\" name=\"Master\"{key}>\
             <Channel audioChannels=\"2\" role=\"master\" id=\"{master_id}\"/></Track>",
            ids.next(),
        );
    }

    // The Clips one timeline holds for a track, as the format writes them.
    let mut clips_of = |timeline: &crate::TimelineInfo, track_id: TrackId| -> String {
        let mut clips = String::new();
        for clip in timeline
            .note_clips
            .iter()
            .filter(|c| c.track_id == track_id)
        {
            // A loop cannot say which pass a chance note sounds in: such a
            // Clip is written pass by pass, as it plays.
            let drawn = clip
                .notes
                .iter()
                .any(|note| note.play.chance() < foniq_core::note_play::MAX_CHANCE);
            let _ = write!(
                clips,
                "<Clip time=\"{}\" duration=\"{}\" name=\"{}\"",
                clip.position_beats,
                clip.duration_beats,
                escape(&clip.name)
            );
            // Written pass by pass, a drawn Clip already starts where it
            // plays from.
            if let Some(start) = clip.start_marker_beats.filter(|_| !drawn) {
                let _ = write!(clips, " playStart=\"{start}\"");
            }
            if clip.muted {
                clips.push_str(DISABLED);
            }
            if clip.loop_enabled && !drawn {
                let _ = write!(
                    clips,
                    " loopStart=\"{}\" loopEnd=\"{}\"",
                    clip.loop_start_beats, clip.loop_end_beats
                );
            }
            clips.push_str("><Notes>");
            // The format has no repeats: each hit is written as a note.
            let written: Vec<_> = if drawn {
                foniq_core::midi_file::timeline_notes(clip)
                    .into_iter()
                    .map(|mut note| {
                        note.start_beat -= clip.position_beats;
                        note
                    })
                    .collect()
            } else {
                clip.notes.iter().flat_map(|note| note.hits()).collect()
            };
            for note in written {
                let vel = f64::from(note.velocity) / 127.0;
                let _ = write!(
                    clips,
                    "<Note time=\"{}\" duration=\"{}\" channel=\"0\" key=\"{}\" vel=\"{vel}\" rel=\"{vel}\"/>",
                    note.start_beat, note.duration_beats, note.pitch
                );
            }
            clips.push_str("</Notes></Clip>");
        }
        // Takes stay in the project: only the comp is exported.
        for clip in timeline
            .clips
            .iter()
            .filter(|c| c.track_id == track_id && c.take_lane.is_none())
        {
            let seconds = |samples: u64| samples as f64 / f64::from(project.sample_rate.max(1));
            // The file's path, rate, channels and frames, then where the
            // Clip starts in it and its loop.
            let (path, rate, channels, frames, play_start, loop_attributes) = if let Some(bytes) =
                media.rendered.get(&clip.id)
            {
                let (rate, channels, frames) =
                    wav_format(bytes).unwrap_or((project.sample_rate, 2, clip.duration));
                let path = format!(
                    "audio/{}-{}.wav",
                    audio_files.len() + 1,
                    sanitize(&clip.name)
                );
                audio_files.push((path.clone(), bytes.clone()));
                // Rendered from its first frame to its last, loop included.
                (path, rate, channels, frames, 0.0, String::new())
            } else {
                let Some(source) = clip.resolved_source() else {
                    skipped.push(clip.name.clone());
                    continue;
                };
                if !file_for_source.contains_key(source) {
                    let entry = read_source(source, container).map(|bytes| {
                        let name = source.display_name();
                        let ext = Path::new(&name)
                            .extension()
                            .map(|e| e.to_string_lossy().to_lowercase())
                            .unwrap_or_else(|| "wav".into());
                        let (rate, channels, frames) = wav_format(&bytes)
                            .or_else(|| media.probe.and_then(|probe| probe(&bytes, &ext)))
                            .unwrap_or((
                                project.sample_rate,
                                2,
                                clip.source_offset + clip.duration,
                            ));
                        let path =
                            format!("audio/{}-{}.{ext}", audio_files.len() + 1, sanitize(&name));
                        audio_files.push((path.clone(), bytes));
                        (path, rate, channels, frames)
                    });
                    file_for_source.insert(source.clone(), entry);
                }
                let Some((path, rate, channels, frames)) = file_for_source[source].clone() else {
                    skipped.push(clip.name.clone());
                    continue;
                };
                let loop_attributes = if clip.loop_enabled && clip.loop_end > clip.loop_start {
                    format!(
                        " loopStart=\"{}\" loopEnd=\"{}\"",
                        seconds(clip.loop_start),
                        seconds(clip.loop_end)
                    )
                } else {
                    String::new()
                };
                let play_start = seconds(clip.start_marker.unwrap_or(clip.source_offset));
                // A rendered file already carries the envelope; the others
                // keep it in the comment of the Clip that holds them.
                let loop_attributes = match serde_json::to_string(&clip.gain_envelope) {
                    Ok(json) if !clip.gain_envelope.points().is_empty() => format!(
                        "{loop_attributes} comment=\"{GAIN_COMMENT}{}\"",
                        escape(&json)
                    ),
                    _ => loop_attributes,
                };
                (path, rate, channels, frames, play_start, loop_attributes)
            };
            let enable = if clip.muted { DISABLED } else { "" };
            let _ = write!(
                clips,
                "<Clip time=\"{}\" duration=\"{}\" name=\"{}\"{enable}>\
                 <Clips><Clip time=\"0\" duration=\"{}\" contentTimeUnit=\"seconds\" playStart=\"{}\"{loop_attributes}>\
                 <Audio algorithm=\"raw\" channels=\"{channels}\" duration=\"{}\" sampleRate=\"{rate}\">\
                 <File path=\"{}\"/></Audio></Clip></Clips></Clip>",
                clip.position as f64 * bps,
                clip.duration as f64 * bps,
                escape(&clip.name),
                // The window onto the file, in the beats of the timeline.
                clip.duration as f64 * bps,
                play_start,
                frames as f64 / f64::from(rate),
                escape(&path),
            );
        }
        clips
    };

    let mut arrangement = String::new();
    for track in &project.tracks {
        let clips = clips_of(&project.arrange, track.id);
        if !clips.is_empty() {
            let _ = write!(
                arrangement,
                "<Lanes track=\"{}\"><Clips>{clips}</Clips></Lanes>",
                track_ids[&track.id]
            );
        }
    }

    // The launcher: a Scene per row, holding a slot per track whose Clip
    // sits in that row. A slot holds one Clip, as the launcher does.
    let mut scenes = String::new();
    // Every row up to the last in use is written, empty ones included, so
    // the others keep their place.
    let last_row = project
        .launcher_clips
        .iter()
        .map(|clip| clip.row)
        .chain(project.launcher_scenes.iter().map(|scene| scene.row))
        .max();
    let rows = last_row.map_or(0..0, |last| 0..(last + 1).min(MAX_SCENES as u32));
    for row in rows {
        let settings = project
            .launcher_scenes
            .iter()
            .find(|scene| scene.row == row);
        let name = settings
            .filter(|scene| !scene.name.is_empty())
            .map_or_else(|| format!("Scene {}", row + 1), |scene| scene.name.clone());
        let _ = write!(
            scenes,
            "<Scene id=\"{}\" name=\"{}\"",
            ids.next(),
            escape(&name)
        );
        if let Some(index) = settings.and_then(|scene| scene.color_index) {
            let _ = write!(
                scenes,
                " color=\"{}\"",
                PALETTE[usize::from(index) % PALETTE.len()]
            );
        }
        // The format has no tempo or signature for a scene: they travel in
        // its comment, which FONIQ reads back.
        if let Some(settings) = settings {
            let mut comment = Vec::new();
            if let Some(tempo) = settings.tempo {
                comment.push(format!("foniq-tempo={tempo}"));
            }
            if let Some(signature) = settings.signature {
                comment.push(format!(
                    "foniq-signature={}/{}",
                    signature.numerator(),
                    signature.denominator()
                ));
            }
            if !comment.is_empty() {
                let _ = write!(scenes, " comment=\"{}\"", comment.join(";"));
            }
        }
        scenes.push_str("><Lanes>");
        for track in &project.tracks {
            let Some(launched) = project
                .launcher_clips
                .iter()
                .find(|clip| clip.row == row && clip.track_id == track.id)
            else {
                continue;
            };
            // One part per slot: the audio Clip if any, else the notes.
            let mut one = launched.timeline.clone();
            one.clips.retain(|c| c.track_id == track.id);
            one.note_clips.retain(|c| c.track_id == track.id);
            if !one.clips.is_empty() {
                one.clips.truncate(1);
                one.note_clips.clear();
            } else {
                one.note_clips.truncate(1);
            }
            let clips = clips_of(&one, track.id);
            if clips.is_empty() {
                continue;
            }
            // The format has no launch options for a Clip: they travel in
            // its comment, which FONIQ reads back.
            let clips = if launched.launch == ClipLaunchOverrides::default() {
                clips
            } else {
                serde_json::to_string(&launched.launch).map_or(clips.clone(), |json| {
                    clips.replacen(
                        "<Clip ",
                        &format!("<Clip comment=\"{}{}\" ", LAUNCH_COMMENT, escape(&json)),
                        1,
                    )
                })
            };
            let _ = write!(
                scenes,
                "<ClipSlot track=\"{}\" hasStop=\"true\">{clips}</ClipSlot>",
                track_ids[&track.id]
            );
        }
        scenes.push_str("</Lanes></Scene>");
    }
    let scenes = if scenes.is_empty() {
        String::new()
    } else {
        format!("<Scenes>{scenes}</Scenes>")
    };

    let tempo_id = ids.next();
    let signature_id = ids.next();
    // Markers, then the tempo and signature changes the transport cannot hold.
    let mut song = String::new();
    if !project.cue_markers.is_empty() {
        let _ = write!(song, "<Markers id=\"{}\">", ids.next());
        for marker in project.cue_markers.as_slice() {
            let _ = write!(
                song,
                "<Marker time=\"{}\" name=\"{}\"/>",
                marker.beat,
                escape(&marker.name)
            );
        }
        song.push_str("</Markers>");
    }
    let master_lanes = project
        .arrange
        .automation
        .iter()
        .find(|automation| automation.track_id == TrackId::MASTER)
        .map_or(&[][..], |automation| &automation.lanes[..]);
    if let Some(lane) = foniq_core::tempo::tempo_lane(master_lanes) {
        let _ = write!(
            song,
            "<TempoAutomation unit=\"bpm\" id=\"{}\"><Target parameter=\"{tempo_id}\"/>",
            ids.next()
        );
        for (beat, bpm) in tempo_points(lane, project.bpm) {
            let _ = write!(
                song,
                "<RealPoint time=\"{beat}\" value=\"{bpm}\" interpolation=\"linear\"/>"
            );
        }
        song.push_str("</TempoAutomation>");
    }
    let changes = project.time_signatures.changes();
    if changes.len() > 1 {
        let _ = write!(
            song,
            "<TimeSignatureAutomation id=\"{}\"><Target parameter=\"{signature_id}\"/>",
            ids.next()
        );
        for change in changes {
            let _ = write!(
                song,
                "<TimeSignaturePoint time=\"{}\" numerator=\"{}\" denominator=\"{}\"/>",
                project.time_signatures.bar_start(change.bar),
                change.signature.numerator(),
                change.signature.denominator()
            );
        }
        song.push_str("</TimeSignatureAutomation>");
    }
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n\
         <Project version=\"1.0\"><Application name=\"FONIQ\" version=\"{}\"/>\
         <Transport><Tempo max=\"999\" min=\"20\" unit=\"bpm\" value=\"{}\" id=\"{tempo_id}\"/>\
         <TimeSignature denominator=\"{}\" numerator=\"{}\" id=\"{signature_id}\"/></Transport>\
         <Structure>{structure}</Structure>\
         <Arrangement><Lanes timeUnit=\"beats\">{arrangement}</Lanes>{song}</Arrangement>{scenes}</Project>",
        env!("CARGO_PKG_VERSION"),
        project.bpm,
        // The transport holds the first signature; changes follow below.
        project.time_signatures.signature_at_bar(0).denominator(),
        project.time_signatures.signature_at_bar(0).numerator(),
    );
    let metadata = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n\
         <MetaData><Title>{}</Title></MetaData>",
        escape(&project.name)
    );

    let mut buffer = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buffer);
        let deflate = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        zip.start_file("metadata.xml", deflate)?;
        zip.write_all(metadata.as_bytes())?;
        zip.start_file("project.xml", deflate)?;
        zip.write_all(xml.as_bytes())?;
        for (path, bytes) in &audio_files {
            zip.start_file(path, stored)?;
            zip.write_all(bytes)?;
        }
        zip.finish()?;
    }
    // Write beside the target and rename, so a failure leaves no half file.
    let temporary = out.with_extension("dawproject.part");
    std::fs::write(&temporary, buffer.into_inner())?;
    std::fs::rename(&temporary, out)?;
    Ok(skipped)
}

fn sanitize(name: &str) -> String {
    let stem = Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "audio".into());
    stem.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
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
    fn num(&self, key: &str) -> Option<f64> {
        self.attr(key)?.parse().ok()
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
                stack.last_mut().expect("root").children.push(node);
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

/// Reads a `.dawproject`. Audio is handed to `stage` (archive path, file
/// name, bytes) which returns the media reference the clip will use.
pub fn import(
    path: &Path,
    sample_rate: u32,
    stage: impl FnMut(&str, &[u8]) -> Option<MediaSourceRef>,
) -> Result<Imported, DawProjectError> {
    import_with(path, sample_rate, true, stage)
}

/// Reads a `.dawproject`'s structure only, to show what it holds: its audio
/// is neither read nor written anywhere, and each audio clip points at its
/// path inside the archive.
pub fn preview(path: &Path, sample_rate: u32) -> Result<Imported, DawProjectError> {
    import_with(path, sample_rate, false, |file, _| {
        Some(MediaSourceRef::LocalFile {
            path: PathBuf::from(file),
        })
    })
}

/// The bytes of the file `name` inside the `.dawproject` at `path`, as
/// [`preview`] points audio clips at it; `None` when it is not there.
pub fn read_entry(path: &Path, name: &str) -> Option<Vec<u8>> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    let mut bytes = Vec::new();
    archive
        .by_name(name)
        .ok()?
        .take(2 * 1024 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

fn import_with(
    path: &Path,
    sample_rate: u32,
    read_audio: bool,
    mut stage: impl FnMut(&str, &[u8]) -> Option<MediaSourceRef>,
) -> Result<Imported, DawProjectError> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(path)?)?;
    let mut xml = String::new();
    archive
        .by_name("project.xml")
        .map_err(|_| DawProjectError::Missing("project.xml"))?
        .take(256 * 1024 * 1024)
        .read_to_string(&mut xml)?;
    let root = parse_xml(&xml)?;
    if root.name != "Project" {
        return Err(DawProjectError::Missing("Project element"));
    }

    let mut project = Project {
        name: path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Imported".into()),
        sample_rate,
        ..Project::default()
    };
    if let Some(tempo) = root.child("Transport").and_then(|t| t.child("Tempo")) {
        if let Some(bpm) = tempo.num("value").filter(|b| (20.0..=999.0).contains(b)) {
            project.bpm = bpm;
        }
    }

    // Tracks, flattened from the structure tree; groups and effect/master
    // tracks are skipped, their audio is not representable here.
    let mut by_id: HashMap<String, TrackId> = HashMap::new();
    fn walk<'a>(node: &'a XmlNode, out: &mut Vec<&'a XmlNode>) {
        for child in node.all("Track") {
            out.push(child);
            walk(child, out);
        }
    }
    let mut tracks = Vec::new();
    if let Some(structure) = root.child("Structure") {
        walk(structure, &mut tracks);
    }
    // Channel ids of the returns, and the sends to resolve once all are read.
    let mut bus_by_channel: HashMap<String, TrackId> = HashMap::new();
    let mut pending_sends: Vec<(TrackId, String, f32, bool)> = Vec::new();
    // The channel each track plays into, to find its group.
    let mut destinations: Vec<(TrackId, String)> = Vec::new();
    for node in tracks {
        let channel = node.child("Channel");
        let role = channel.and_then(|c| c.attr("role")).unwrap_or("regular");
        if role == "master" {
            project.key = node
                .attr("comment")
                .and_then(|comment| comment.strip_prefix(KEY_COMMENT))
                .and_then(|json| serde_json::from_str(json).ok());
            if let Some(channel) = channel {
                let mut master = TrackInfo::new("Master");
                master.gain = value_of(channel.child("Volume"), 1.0).clamp(0.0, 2.0) as f32;
                master.pan = value_of(channel.child("Pan"), 0.5).clamp(0.0, 1.0) as f32;
                // The master's mute is written with its volume: it is read too.
                master.mute = channel
                    .child("Mute")
                    .and_then(|m| m.attr("value"))
                    .is_some_and(|v| v == "true");
                project.master = Some(master);
            }
            continue;
        }
        if channel.is_none() {
            continue;
        }
        let mut track = TrackInfo::new(node.attr("name").unwrap_or("Track"));
        let content = node.attr("contentType").unwrap_or("audio");
        track.kind = if content.contains("notes") && !content.contains("audio") {
            TrackKind::Midi
        } else {
            TrackKind::Audio
        };
        if let Some(channel) = channel {
            track.gain = value_of(channel.child("Volume"), 1.0).clamp(0.0, 2.0) as f32;
            track.pan = value_of(channel.child("Pan"), 0.5).clamp(0.0, 1.0) as f32;
            track.mute = channel
                .child("Mute")
                .and_then(|m| m.attr("value"))
                .is_some_and(|v| v == "true");
            track.solo = channel.attr("solo") == Some("true");
        }
        if let Some(color) = node.attr("color") {
            track.color_index = parse_color(color);
        }
        if let Some(channel) = channel {
            for send in channel.child("Sends").iter().flat_map(|s| s.all("Send")) {
                if let Some(destination) = send.attr("destination") {
                    pending_sends.push((
                        track.id,
                        destination.to_string(),
                        value_of(send.child("Volume"), 0.0).clamp(0.0, 1.0) as f32,
                        send.attr("type") == Some("pre"),
                    ));
                }
            }
        }
        if let Some(destination) = channel.and_then(|c| c.attr("destination")) {
            destinations.push((track.id, destination.to_string()));
        }
        if role == "effect" || role == "submix" {
            track.is_group = role == "submix";
            if let Some(id) = channel.and_then(|c| c.attr("id")) {
                bus_by_channel.insert(id.to_string(), track.id);
            }
            project.buses.push(track);
            continue;
        }
        if let Some(id) = node.attr("id") {
            by_id.insert(id.to_string(), track.id);
        }
        project.tracks.push(track);
    }
    if project.tracks.is_empty() {
        return Err(DawProjectError::Missing("tracks"));
    }
    for (member, destination) in destinations {
        let Some(&group) = bus_by_channel.get(&destination) else {
            continue;
        };
        if !project
            .buses
            .iter()
            .any(|bus| bus.id == group && bus.is_group)
        {
            continue;
        }
        // Groups that play into each other in a circle lose the link that
        // would close it, as the returns do.
        if leads_back(&project.buses, group, member) {
            continue;
        }
        if let Some(channel) = project
            .tracks
            .iter_mut()
            .chain(project.buses.iter_mut().filter(|bus| bus.is_group))
            .find(|channel| channel.id == member && channel.id != group)
        {
            channel.output = Some(group);
        }
    }
    for (from, destination, amount, pre_fader) in pending_sends {
        let Some(&bus) = bus_by_channel.get(&destination) else {
            continue;
        };
        // A file whose returns feed each other in a circle loses the send
        // that would close it.
        let mut pending = vec![bus];
        let mut seen = Vec::new();
        let mut loops = false;
        while let Some(id) = pending.pop() {
            loops |= id == from;
            if !loops && !seen.contains(&id) {
                seen.push(id);
                if let Some(next) = project.buses.iter().find(|b| b.id == id) {
                    pending.extend(next.sends.iter().map(|(target, _)| *target));
                }
            }
        }
        if loops {
            continue;
        }
        if let Some(channel) = project
            .tracks
            .iter_mut()
            .chain(project.buses.iter_mut())
            .find(|channel| channel.id == from)
        {
            channel.sends.push((bus, amount));
            if pre_fader {
                channel.pre_fader_sends.push(bus);
            }
        }
    }

    let seconds_to_samples = |s: f64| (s.max(0.0) * f64::from(sample_rate)).round() as u64;
    let beats_to_samples = |b: f64| seconds_to_samples(b * 60.0 / project.bpm);
    let mut missing = Vec::new();
    let mut staged: HashMap<String, Option<MediaSourceRef>> = HashMap::new();

    // Each track's lane with whether its times are in seconds, a unit lanes
    // inherit from the ones around them.
    fn lanes<'a>(node: &'a XmlNode, seconds: bool, out: &mut Vec<(&'a XmlNode, bool)>) {
        for lane in node.all("Lanes") {
            let seconds = lane
                .attr("timeUnit")
                .map_or(seconds, |unit| unit == "seconds");
            if lane.attr("track").is_some() {
                out.push((lane, seconds));
            }
            lanes(lane, seconds, out);
        }
    }
    let mut track_lanes = Vec::new();
    if let Some(arrangement) = root.child("Arrangement") {
        lanes(arrangement, false, &mut track_lanes);
    }
    let beats_per_second = project.bpm / 60.0;
    // What to read: the Clips of each arrangement lane, then the Clip of
    // each launcher slot with the row of its scene.
    let mut sources: Vec<(Option<u32>, TrackId, bool, Vec<&XmlNode>)> = Vec::new();
    for (lane, lane_seconds) in track_lanes {
        let Some(&track_id) = lane.attr("track").and_then(|id| by_id.get(id)) else {
            continue;
        };
        let Some(clips) = lane.child("Clips") else {
            continue;
        };
        let in_seconds = clips
            .attr("timeUnit")
            .map_or(lane_seconds, |unit| unit == "seconds");
        sources.push((None, track_id, in_seconds, clips.all("Clip").collect()));
    }
    let mut scene_settings: Vec<LauncherSceneInfo> = Vec::new();
    let scenes: Vec<&XmlNode> = root
        .child("Scenes")
        .map(|scenes| scenes.all("Scene").collect())
        .unwrap_or_default();
    for (row, scene) in scenes.into_iter().enumerate().take(MAX_SCENES) {
        let row = row as u32;
        let mut settings = LauncherSceneInfo {
            row,
            name: scene.attr("name").unwrap_or_default().to_string(),
            color_index: scene.attr("color").map(parse_color),
            tempo: None,
            signature: None,
        };
        for part in scene.attr("comment").unwrap_or_default().split(';') {
            if let Some(tempo) = part.strip_prefix("foniq-tempo=") {
                settings.tempo = tempo.parse().ok().filter(|b| (20.0..=999.0).contains(b));
            } else if let Some(signature) = part.strip_prefix("foniq-signature=") {
                settings.signature = signature.split_once('/').and_then(|(n, d)| {
                    foniq_core::meter::TimeSignature::new(n.parse().ok()?, d.parse().ok()?)
                });
            }
        }
        // A scene named after its row, without anything else, sets nothing.
        if settings.name == format!("Scene {}", row + 1) {
            settings.name.clear();
        }
        if scene.attr("color").is_none() {
            settings.color_index = None;
        }
        if !settings.name.is_empty()
            || settings.color_index.is_some()
            || settings.tempo.is_some()
            || settings.signature.is_some()
        {
            scene_settings.push(settings);
        }
        let mut slots = Vec::new();
        if let Some(lane) = scene.child("Lanes") {
            slots.extend(lane.all("ClipSlot"));
        }
        for slot in slots {
            let Some(&track_id) = slot.attr("track").and_then(|id| by_id.get(id)) else {
                continue;
            };
            sources.push((
                Some(row),
                track_id,
                false,
                slot.all("Clip").take(1).collect(),
            ));
        }
    }
    project.launcher_scenes = scene_settings;
    for (row, track_id, in_seconds, clip_nodes) in sources {
        let mut launched = crate::TimelineInfo::default();
        let target = match row {
            None => &mut project.arrange,
            Some(_) => &mut launched,
        };
        let to_beats = if in_seconds { beats_per_second } else { 1.0 };
        let launch_options: ClipLaunchOverrides = clip_nodes
            .first()
            .filter(|_| row.is_some())
            .and_then(|clip| clip.attr("comment")?.strip_prefix(LAUNCH_COMMENT))
            .and_then(|json| serde_json::from_str(json).ok())
            .unwrap_or_default();
        for clip in clip_nodes {
            // A file's times are no promise: none is negative or not a number.
            let time = finite_beats(clip.num("time").unwrap_or(0.0) * to_beats);
            let duration = finite_beats(clip.num("duration").unwrap_or(0.0) * to_beats);
            let name = clip.attr("name").unwrap_or("Clip").to_string();
            // A Clip with no length holds nothing that can be seen or edited.
            if duration <= 0.0 {
                continue;
            }
            if let Some(notes) = clip.child("Notes") {
                let notes: Vec<MidiNote> = notes
                    .all("Note")
                    .filter_map(|n| {
                        Some(MidiNote {
                            pitch: n.num("key")?.clamp(0.0, 127.0) as u8,
                            velocity: (n.num("vel").unwrap_or(0.8) * 127.0)
                                .round()
                                .clamp(1.0, 127.0) as u8,
                            start_beat: finite_beats(
                                n.num("time").filter(|time| time.is_finite())?,
                            ),
                            duration_beats: finite_beats(n.num("duration")?),
                            play: Default::default(),
                        })
                    })
                    .filter(|note: &MidiNote| note.duration_beats > 0.0)
                    .collect();
                // A loop with no length plays nothing: it is no loop.
                let loop_start = finite_beats(clip.num("loopStart").unwrap_or(0.0));
                let loop_end = clip
                    .num("loopEnd")
                    .filter(|end| end.is_finite() && *end > loop_start);
                target.note_clips.push(NoteClipInfo {
                    muted: disabled(clip),
                    id: ClipId::new(),
                    track_id,
                    name,
                    position_beats: time,
                    duration_beats: duration,
                    notes,
                    start_marker_beats: clip.num("playStart").filter(|start| *start > 0.0),
                    loop_enabled: loop_end.is_some(),
                    loop_start_beats: loop_start,
                    loop_end_beats: loop_end.unwrap_or(0.0),
                    groove_grid: Default::default(),
                    scale: None,
                    color_index: None,
                });
                continue;
            }
            // Audio: directly in the clip or in a nested clip.
            // `window` is the clip that holds the audio, whose content unit
            // its `playStart` is written in.
            let (window, audio) = match clip.child("Audio") {
                Some(audio) => (clip, Some(audio)),
                None => clip
                    .child("Clips")
                    .and_then(|c| {
                        c.all("Clip")
                            .find_map(|inner| Some((inner, Some(inner.child("Audio")?))))
                    })
                    .unwrap_or((clip, None)),
            };
            let Some(file) = audio
                .and_then(|a| a.child("File"))
                .and_then(|f| f.attr("path"))
            else {
                continue;
            };
            let source = staged
                .entry(file.to_string())
                .or_insert_with(|| {
                    let mut bytes = Vec::new();
                    if !read_audio {
                        return stage(file, &bytes);
                    }
                    archive
                        .by_name(file)
                        .ok()?
                        .take(2 * 1024 * 1024 * 1024)
                        .read_to_end(&mut bytes)
                        .ok()?;
                    stage(file, &bytes)
                })
                .clone();
            let Some(source) = source else {
                missing.push(name);
                continue;
            };
            let offset_of = |node: &XmlNode| {
                let start = node.num("playStart")?;
                // Audio content counts in seconds unless it says beats.
                let beats = node.attr("contentTimeUnit") == Some("beats");
                Some(if beats {
                    start / beats_per_second
                } else {
                    start
                })
            };
            let play_start = offset_of(window).or_else(|| offset_of(clip)).unwrap_or(0.0);
            let in_beats = window.attr("contentTimeUnit") == Some("beats");
            let content_seconds = |key: &str| {
                let value = window.num(key)?;
                Some(if in_beats {
                    value / beats_per_second
                } else {
                    value
                })
            };
            let region = content_seconds("loopStart").unwrap_or(0.0).max(0.0);
            let looped = content_seconds("loopEnd").filter(|end| *end > region);
            let start = seconds_to_samples(play_start);
            let (loop_start, loop_end) = looped.map_or((0, 0), |end| {
                (seconds_to_samples(region), seconds_to_samples(end))
            });
            // A looped clip's window opens at its loop or its start,
            // whichever comes first.
            let source_offset = if looped.is_some() {
                start.min(loop_start)
            } else {
                start
            };
            let gain_envelope = window
                .attr("comment")
                .and_then(|comment| comment.strip_prefix(GAIN_COMMENT))
                .and_then(|json| serde_json::from_str::<foniq_core::track::GainEnvelope>(json).ok())
                .unwrap_or_default();
            let value = serde_json::json!({
                "gain_envelope": gain_envelope,
                "muted": disabled(clip) || disabled(window),
                "id": ClipId::new(),
                "track_id": track_id,
                "name": name,
                "position": beats_to_samples(time),
                "source_offset": source_offset,
                "start_marker": (start != source_offset).then_some(start),
                "loop_enabled": looped.is_some(),
                "loop_start": loop_start,
                "loop_end": loop_end,
                "duration": beats_to_samples(duration),
                "source": source,
            });
            if let Ok(info) = serde_json::from_value::<ClipInfo>(value) {
                target.clips.push(info);
            }
        }
        if let Some(row) = row {
            if !launched.clips.is_empty() || !launched.note_clips.is_empty() {
                project.launcher_clips.push(LauncherClipInfo {
                    id: ClipId::new(),
                    track_id,
                    row,
                    timeline: launched,
                    launch: launch_options,
                });
            }
        }
    }
    Ok(Imported {
        project,
        missing_media: missing,
    })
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
mod tests {
    #[test]
    fn values_that_are_no_numbers_are_not_imported() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("bad.dawproject");
        let xml = r#"<Project><Structure><Track id="t" name="T" contentType="notes">
            <Channel><Volume value="NaN"/><Pan value="inf"/></Channel></Track></Structure>
            <Arrangement><Lanes><Lanes track="t"><Clips>
            <Clip time="0" duration="NaN"/>
            <Clip time="1e300" duration="4"><Notes>
            <Note time="-1" duration="1" key="60"/><Note time="1" duration="0" key="62"/>
            </Notes></Clip></Clips></Lanes></Lanes></Arrangement></Project>"#;
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        zip.start_file("project.xml", zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut zip, xml.as_bytes()).unwrap();
        zip.finish().unwrap();

        let project = super::preview(&path, 48_000).unwrap().project;

        assert_eq!((project.tracks[0].gain, project.tracks[0].pan), (1.0, 0.5));
        let [clip] = &project.arrange.note_clips[..] else {
            panic!("the Clip with no length is left out");
        };
        assert_eq!(clip.position_beats, super::NOTE_CONTENT_END_BEATS);
        let [note] = &clip.notes[..] else {
            panic!("the note with no length is left out");
        };
        assert_eq!((note.start_beat, note.duration_beats), (0.0, 1.0));
    }

    #[test]
    fn groups_that_play_into_each_other_are_found_before_they_close_a_circle() {
        let mut first = TrackInfo::new("A");
        let second = TrackInfo::new("B");
        let third = TrackInfo::new("C");
        first.output = Some(second.id);
        let (a, b, c) = (first.id, second.id, third.id);
        let buses = [first, second, third];
        // B into A would close A -> B -> A.
        assert!(super::leads_back(&buses, a, b));
        // C into A is a plain chain.
        assert!(!super::leads_back(&buses, a, c));
    }

    #[test]
    fn a_note_loop_with_no_length_is_no_loop() {
        let dir = tempfile::tempdir().unwrap();
        let track = TrackInfo::new("Keys");
        let mut project = Project::default();
        project.arrange.note_clips.push(NoteClipInfo {
            muted: false,
            id: ClipId::new(),
            track_id: track.id,
            name: "Empty loop".into(),
            position_beats: 0.0,
            duration_beats: 4.0,
            notes: Vec::new(),
            start_marker_beats: None,
            loop_enabled: true,
            loop_start_beats: 2.0,
            loop_end_beats: 2.0,
            groove_grid: Default::default(),
            scale: None,
            color_index: None,
        });
        project.tracks = vec![track];
        let out = dir.path().join("loop.dawproject");
        export(&project, None, &out).unwrap();
        let back = import(&out, 48_000, |_, _| None).unwrap().project;
        assert!(!back.arrange.note_clips[0].loop_enabled);
    }

    #[test]
    fn a_muted_master_is_still_muted_after_the_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut master = TrackInfo::new("Master");
        master.mute = true;
        let project = Project {
            tracks: vec![TrackInfo::new("Audio")],
            master: Some(master),
            ..Project::default()
        };
        let out = dir.path().join("master.dawproject");
        export(&project, None, &out).unwrap();
        let back = import(&out, 48_000, |_, _| None).unwrap().project;
        assert!(back.master.is_some_and(|master| master.mute));
    }

    #[test]
    fn a_name_with_a_line_break_or_a_tab_comes_back_as_written() {
        let name = "Lead\nTake\t2 & <more>";
        let xml = format!("<Project name=\"{}\"/>", super::escape(name));
        let node = super::parse_xml(&xml).unwrap();
        assert_eq!(node.attr("name"), Some(name));
    }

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

    #[test]
    fn wav_header_is_read() {
        assert_eq!(wav_format(&wav(480)), Some((48_000, 2, 480)));
        assert_eq!(wav_format(b"nope"), None);
    }

    #[test]
    fn the_project_key_comes_back_from_dawproject() {
        let dir = tempfile::tempdir().unwrap();
        let key = foniq_core::scale::Scale {
            root: 9,
            kind: Default::default(),
        };
        let project = Project {
            bpm: 120.0,
            sample_rate: 48_000,
            key: Some(key),
            tracks: vec![TrackInfo::new("Keys")],
            ..Project::default()
        };
        let out = dir.path().join("key.dawproject");
        export(&project, None, &out).unwrap();
        let back = import(&out, 48_000, |_, _| None).unwrap().project;
        assert_eq!(back.key, Some(key));
    }

    #[test]
    fn clips_switched_off_stay_off_through_dawproject() {
        let dir = tempfile::tempdir().unwrap();
        let sample = dir.path().join("kick.wav");
        std::fs::write(&sample, wav(48_000)).unwrap();
        let mut midi = TrackInfo::new("Lead");
        midi.kind = TrackKind::Midi;
        let audio = TrackInfo::new("Drums");
        let mut project = Project {
            bpm: 120.0,
            sample_rate: 48_000,
            ..Project::default()
        };
        for muted in [true, false] {
            let name = if muted { "off" } else { "on" };
            let position = if muted { 0.0 } else { 8.0 };
            project.arrange.note_clips.push(
                serde_json::from_value(serde_json::json!({
                    "id": ClipId::new(),
                    "track_id": midi.id,
                    "name": name,
                    "position_beats": position,
                    "duration_beats": 4.0,
                    "notes": [],
                    "muted": muted,
                }))
                .unwrap(),
            );
            project.arrange.clips.push(
                serde_json::from_value(serde_json::json!({
                    "id": ClipId::new(),
                    "track_id": audio.id,
                    "name": name,
                    "position": if muted { 0 } else { 96_000 },
                    "source_offset": 0,
                    "duration": 48_000,
                    "source": MediaSourceRef::LocalFile { path: sample.clone() },
                    "muted": muted,
                }))
                .unwrap(),
            );
        }
        project.tracks = vec![midi, audio];
        let out = dir.path().join("muted.dawproject");
        export(&project, None, &out).unwrap();
        let back = import(&out, 48_000, |_, bytes| {
            let path = dir.path().join("staged.wav");
            std::fs::write(&path, bytes).ok()?;
            Some(MediaSourceRef::LocalFile { path })
        })
        .unwrap()
        .project;
        for clip in &back.arrange.note_clips {
            assert_eq!(clip.muted, clip.name == "off", "notes {}", clip.name);
        }
        for clip in &back.arrange.clips {
            assert_eq!(clip.muted, clip.name == "off", "audio {}", clip.name);
        }
        assert_eq!(back.arrange.note_clips.len(), 2);
        assert_eq!(back.arrange.clips.len(), 2);
    }

    #[test]
    fn project_round_trips_through_dawproject() {
        let dir = tempfile::tempdir().unwrap();
        let sample = dir.path().join("kick.wav");
        std::fs::write(&sample, wav(48_000)).unwrap();

        let mut project = Project {
            bpm: 100.0,
            sample_rate: 48_000,
            ..Project::default()
        };
        let mut midi = TrackInfo::new("Lead & <Bass>");
        midi.kind = TrackKind::Midi;
        midi.gain = 0.5;
        midi.pan = 0.25;
        midi.mute = true;
        let audio = TrackInfo::new("Drums");
        project.arrange.note_clips.push(NoteClipInfo {
            muted: false,
            id: ClipId::new(),
            track_id: midi.id,
            name: "Riff".into(),
            position_beats: 4.0,
            duration_beats: 8.0,
            notes: vec![MidiNote {
                pitch: 60,
                velocity: 100,
                start_beat: 0.5,
                duration_beats: 1.0,
                play: Default::default(),
            }],
            start_marker_beats: None,
            loop_enabled: false,
            loop_start_beats: 0.0,
            loop_end_beats: 0.0,
            groove_grid: Default::default(),
            scale: None,
            color_index: None,
        });
        let clip = serde_json::from_value::<ClipInfo>(serde_json::json!({
            "id": ClipId::new(),
            "track_id": audio.id,
            "name": "Kick",
            "position": 96_000,
            "source_offset": 0,
            "duration": 48_000,
            "source": MediaSourceRef::LocalFile { path: sample.clone() },
        }))
        .unwrap();
        project.arrange.clips.push(clip);
        project.tracks = vec![midi, audio];

        let out = dir.path().join("song.dawproject");
        let skipped = export(&project, None, &out).unwrap();
        assert!(skipped.is_empty());

        let imported = import(&out, 48_000, |name, bytes| {
            assert!(name.starts_with("audio/"));
            assert_eq!(wav_format(bytes), Some((48_000, 2, 48_000)));
            Some(MediaSourceRef::LocalFile {
                path: sample.clone(),
            })
        })
        .unwrap();
        let back = imported.project;
        assert!((back.bpm - 100.0).abs() < 1e-9);
        assert_eq!(back.tracks.len(), 2);
        assert_eq!(back.tracks[0].name, "Lead & <Bass>");
        assert!(back.tracks[0].mute);
        assert!((back.tracks[0].gain - 0.5).abs() < 1e-6);
        assert!((back.tracks[0].pan - 0.25).abs() < 1e-6);
        assert_eq!(back.tracks[0].kind, TrackKind::Midi);
        assert_eq!(back.arrange.note_clips.len(), 1);
        let note = back.arrange.note_clips[0].notes[0];
        assert_eq!((note.pitch, note.velocity), (60, 100));
        assert_eq!(back.arrange.note_clips[0].position_beats, 4.0);
        assert_eq!(back.arrange.clips.len(), 1);
        // The position and length survive the trip through beats.
        assert_eq!(back.arrange.clips[0].position, 96_000);
        assert_eq!(back.arrange.clips[0].duration, 48_000);
    }

    #[test]
    fn a_preview_reads_the_structure_and_writes_no_audio() {
        let dir = tempfile::tempdir().unwrap();
        let sample = dir.path().join("kick.wav");
        std::fs::write(&sample, wav(48_000)).unwrap();
        let mut project = Project {
            bpm: 100.0,
            sample_rate: 48_000,
            ..Project::default()
        };
        let audio = TrackInfo::new("Drums");
        let clip = serde_json::from_value::<ClipInfo>(serde_json::json!({
            "id": ClipId::new(),
            "track_id": audio.id,
            "name": "Kick",
            "position": 96_000,
            "source_offset": 0,
            "duration": 48_000,
            "source": MediaSourceRef::LocalFile { path: sample.clone() },
        }))
        .unwrap();
        project.arrange.clips.push(clip);
        project.tracks = vec![audio];
        let out = dir.path().join("song.dawproject");
        export(&project, None, &out).unwrap();
        let before: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();

        let back = preview(&out, 48_000).unwrap().project;
        assert_eq!(back.tracks.len(), 1);
        assert_eq!(back.arrange.clips.len(), 1);
        assert_eq!(back.arrange.clips[0].position, 96_000);
        // The clip points into the archive; nothing was written beside it.
        assert!(matches!(
            &back.arrange.clips[0].source,
            Some(MediaSourceRef::LocalFile { path }) if path.starts_with("audio")
        ));
        let after: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        assert_eq!(before, after);
    }

    #[test]
    fn a_trimmed_audio_clip_keeps_its_source_offset() {
        let dir = tempfile::tempdir().unwrap();
        let sample = dir.path().join("loop.wav");
        std::fs::write(&sample, wav(48_000)).unwrap();
        let track = TrackInfo::new("Loop");
        let mut project = Project {
            bpm: 100.0,
            sample_rate: 48_000,
            ..Project::default()
        };
        let clip = serde_json::from_value::<ClipInfo>(serde_json::json!({
            "id": ClipId::new(),
            "track_id": track.id,
            "name": "Tail",
            "position": 0,
            "source_offset": 12_000,
            "duration": 24_000,
            "source": MediaSourceRef::LocalFile { path: sample.clone() },
        }))
        .unwrap();
        project.arrange.clips.push(clip);
        project.tracks = vec![track];
        let out = dir.path().join("trim.dawproject");
        export(&project, None, &out).unwrap();

        let mut xml = String::new();
        zip::ZipArchive::new(std::fs::File::open(&out).unwrap())
            .unwrap()
            .by_name("project.xml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        // The offset, 0.25 s, sits on the clip whose content is in seconds.
        assert!(
            xml.contains("contentTimeUnit=\"seconds\" playStart=\"0.25\""),
            "{xml}"
        );

        let back = import(&out, 48_000, |_, _| {
            Some(MediaSourceRef::LocalFile {
                path: sample.clone(),
            })
        })
        .unwrap()
        .project;
        assert_eq!(back.arrange.clips[0].source_offset, 12_000);
        assert_eq!(back.arrange.clips[0].duration, 24_000);
    }

    #[test]
    fn a_gain_envelope_round_trips_in_the_clip_that_holds_the_file() {
        use foniq_core::track::{EnvelopePoint, GainEnvelope};
        let dir = tempfile::tempdir().unwrap();
        let sample = dir.path().join("loop.wav");
        std::fs::write(&sample, wav(48_000)).unwrap();
        let track = TrackInfo::new("Loop");
        let mut project = Project {
            sample_rate: 48_000,
            ..Project::default()
        };
        let envelope = GainEnvelope::new(vec![
            EnvelopePoint::new(0.0, -12.0, 0),
            EnvelopePoint::new(0.5, 0.0, 40),
            EnvelopePoint::new(1.0, -6.0, -30),
        ]);
        let mut clip = serde_json::from_value::<ClipInfo>(serde_json::json!({
            "id": ClipId::new(),
            "track_id": track.id,
            "name": "Swell",
            "source_offset": 0,
            "position": 0,
            "duration": 24_000,
            "source": MediaSourceRef::LocalFile { path: sample.clone() },
        }))
        .unwrap();
        clip.gain_envelope = envelope.clone();
        project.arrange.clips.push(clip);
        project.arrange.clips.push(
            serde_json::from_value::<ClipInfo>(serde_json::json!({
                "id": ClipId::new(),
                "track_id": track.id,
                "name": "Plain",
                "source_offset": 0,
                "position": 24_000,
                "duration": 24_000,
                "source": MediaSourceRef::LocalFile { path: sample.clone() },
            }))
            .unwrap(),
        );
        project.tracks = vec![track];
        let out = dir.path().join("envelope.dawproject");
        export(&project, None, &out).unwrap();
        let back = import(&out, 48_000, |_, _| {
            Some(MediaSourceRef::LocalFile {
                path: sample.clone(),
            })
        })
        .unwrap()
        .project;
        let find = |name: &str| back.arrange.clips.iter().find(|c| c.name == name).unwrap();
        assert_eq!(find("Swell").gain_envelope, envelope);
        assert!(find("Plain").gain_envelope.points().is_empty());
    }

    #[test]
    fn returns_sends_master_pan_and_audio_loops_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let sample = dir.path().join("loop.wav");
        std::fs::write(&sample, wav(48_000)).unwrap();
        let first = TrackInfo::new("A Return");
        let mut second = TrackInfo::new("B Return");
        second.gain = 0.5;
        let mut track = TrackInfo::new("Loop");
        track.sends = vec![(first.id, 0.25)];
        track.pre_fader_sends = vec![first.id];
        let mut first = first;
        first.sends = vec![(second.id, 0.75)];
        let mut master = TrackInfo::new("Master");
        master.pan = 0.25;
        let mut project = Project {
            bpm: 120.0,
            sample_rate: 48_000,
            ..Project::default()
        };
        let clip = serde_json::from_value::<ClipInfo>(serde_json::json!({
            "id": ClipId::new(),
            "track_id": track.id,
            "name": "Beat",
            "position": 0,
            "source_offset": 0,
            "start_marker": 12_000,
            "duration": 96_000,
            "loop_enabled": true,
            "loop_start": 6_000,
            "loop_end": 36_000,
            "source": MediaSourceRef::LocalFile { path: sample.clone() },
        }))
        .unwrap();
        project.arrange.clips.push(clip);
        project.tracks = vec![track];
        project.buses = vec![first, second];
        project.master = Some(master);
        let out = dir.path().join("mix.dawproject");
        export(&project, None, &out).unwrap();
        let back = import(&out, 48_000, |_, _| {
            Some(MediaSourceRef::LocalFile {
                path: sample.clone(),
            })
        })
        .unwrap()
        .project;

        assert_eq!(back.tracks.len(), 1);
        assert_eq!(back.buses.len(), 2);
        let (first, second) = (&back.buses[0], &back.buses[1]);
        assert_eq!(first.name, "A Return");
        assert!((second.gain - 0.5).abs() < 1e-6);
        assert_eq!(back.tracks[0].sends, [(first.id, 0.25)]);
        assert_eq!(back.tracks[0].pre_fader_sends, [first.id]);
        assert_eq!(first.sends, [(second.id, 0.75)]);
        assert!(first.pre_fader_sends.is_empty());
        assert!((back.master.as_ref().unwrap().pan - 0.25).abs() < 1e-6);
        let clip = &back.arrange.clips[0];
        assert!(clip.loop_enabled);
        assert_eq!((clip.loop_start, clip.loop_end), (6_000, 36_000));
        assert_eq!(clip.source_offset, 6_000);
        assert_eq!(clip.start_marker, Some(12_000));
    }

    #[test]
    fn groups_keep_their_members() {
        let dir = tempfile::tempdir().unwrap();
        let mut group = TrackInfo::new("Drums");
        group.is_group = true;
        let mut inner = TrackInfo::new("Kit");
        inner.is_group = true;
        inner.output = Some(group.id);
        let ret = TrackInfo::new("A Return");
        let mut member = TrackInfo::new("Kick");
        member.output = Some(group.id);
        let outside = TrackInfo::new("Bass");
        let project = Project {
            tracks: vec![member, outside],
            buses: vec![group, ret, inner],
            ..Project::default()
        };
        let out = dir.path().join("groups.dawproject");
        export(&project, None, &out).unwrap();
        let back = import(&out, 48_000, |_, _| None).unwrap().project;
        let groups: Vec<_> = back.buses.iter().map(|bus| bus.is_group).collect();
        assert_eq!(groups, [true, false, true]);
        assert_eq!(back.buses[2].output, Some(back.buses[0].id));
        assert_eq!(back.tracks[0].output, Some(back.buses[0].id));
        assert_eq!(back.tracks[1].output, None);
    }

    #[test]
    fn markers_tempo_signatures_and_chance_notes_are_written() {
        let mut project = Project {
            bpm: 120.0,
            ..Project::default()
        };
        let mut track = TrackInfo::new("Dice");
        track.kind = TrackKind::Midi;
        let id = track.id;
        project.tracks.push(track);
        let note = MidiNote {
            pitch: 60,
            velocity: 100,
            start_beat: 0.0,
            duration_beats: 1.0,
            play: foniq_core::note_play::NotePlay::new(50, 1),
        };
        let clip = NoteClipInfo {
            muted: false,
            id: ClipId::new(),
            track_id: id,
            name: "Dice".into(),
            position_beats: 4.0,
            duration_beats: 32.0,
            notes: vec![note],
            start_marker_beats: None,
            loop_enabled: true,
            loop_start_beats: 0.0,
            loop_end_beats: 1.0,
            groove_grid: Default::default(),
            scale: None,
            color_index: None,
        };
        let sounding = foniq_core::midi_file::timeline_notes(&clip).len();
        project.arrange.note_clips.push(clip);
        project.cue_markers.add(8.0).unwrap();
        project
            .time_signatures
            .set_change(2, foniq_core::meter::TimeSignature::new(7, 8).unwrap());
        let mut lane = AutomationLane::new(foniq_core::automation::AutomationTarget::Tempo);
        for (beat, value) in [(0.0, 0.25), (16.0, 0.75)] {
            lane.insert_point(foniq_core::automation::AutomationPoint {
                beat,
                value,
                curve: 0.0,
            });
        }
        project
            .arrange
            .automation
            .push(crate::TimelineAutomationInfo {
                track_id: TrackId::MASTER,
                lanes: vec![lane],
            });

        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("song.dawproject");
        export(&project, None, &out).unwrap();
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&out).unwrap()).unwrap();
        let mut xml = String::new();
        std::io::Read::read_to_string(&mut zip.by_name("project.xml").unwrap(), &mut xml).unwrap();
        assert!(xml.contains("<Marker time=\"8\" name=\"1\"/>"), "{xml}");
        assert!(xml.contains("<RealPoint time=\"0\" value=\"90\""), "{xml}");
        assert!(xml.contains("<RealPoint time=\"16\" value=\"190\""));
        assert!(xml.contains("<TimeSignaturePoint time=\"8\" numerator=\"7\" denominator=\"8\"/>"));
        // The chance clip is written pass by pass, without a loop.
        assert_eq!(xml.matches("<Note ").count(), sounding);
        assert!(sounding > 4 && sounding < 28);
        assert!(!xml.contains("loopStart"));
        // The file still reads back.
        assert!(import(&out, 48_000, |_, _| None).is_ok());
    }

    #[test]
    fn rejects_archives_without_a_project() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("bad.dawproject");
        std::fs::write(&out, b"not a zip").unwrap();
        assert!(import(&out, 48_000, |_, _| None).is_err());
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

    #[test]
    fn a_rendered_clip_is_written_from_its_own_file_start_to_end() {
        let dir = tempfile::tempdir().unwrap();
        let track = TrackInfo::new("Stretched");
        let mut project = Project {
            bpm: 120.0,
            sample_rate: 48_000,
            ..Project::default()
        };
        let clip_id = ClipId::new();
        let clip = serde_json::from_value::<ClipInfo>(serde_json::json!({
            "id": clip_id,
            "track_id": track.id,
            "name": "Long",
            "position": 0,
            "source_offset": 12_000,
            "duration": 24_000,
            "loop_enabled": true,
            "loop_start": 12_000,
            "loop_end": 24_000,
            "source": MediaSourceRef::LocalFile { path: dir.path().join("gone.wav") },
        }))
        .unwrap();
        project.arrange.clips.push(clip);
        project.tracks = vec![track];
        let mut media = ExportMedia::default();
        media.rendered.insert(clip_id, wav(24_000));
        let out = dir.path().join("rendered.dawproject");

        let skipped = export_with(&project, None, &out, &media).unwrap();

        assert!(skipped.is_empty(), "the source file is not needed");
        let xml = project_xml(&out);
        assert!(
            xml.contains("contentTimeUnit=\"seconds\" playStart=\"0\">"),
            "{xml}"
        );
        assert!(!xml.contains("loopStart"), "{xml}");
        assert!(
            xml.contains("duration=\"0.5\" sampleRate=\"48000\""),
            "{xml}"
        );
    }

    #[test]
    fn a_note_clip_s_start_marker_survives_the_trip() {
        let dir = tempfile::tempdir().unwrap();
        let track = TrackInfo::new("Keys");
        let mut project = Project::default();
        project.arrange.note_clips.push(NoteClipInfo {
            muted: false,
            id: ClipId::new(),
            track_id: track.id,
            name: "Late".into(),
            position_beats: 0.0,
            duration_beats: 4.0,
            notes: Vec::new(),
            start_marker_beats: Some(1.5),
            loop_enabled: false,
            loop_start_beats: 0.0,
            loop_end_beats: 0.0,
            groove_grid: Default::default(),
            scale: None,
            color_index: None,
        });
        project.tracks = vec![track];
        let out = dir.path().join("notes.dawproject");

        export(&project, None, &out).unwrap();

        let back = import(&out, 48_000, |_, _| None).unwrap().project;
        assert_eq!(back.arrange.note_clips[0].start_marker_beats, Some(1.5));
    }

    fn launcher_note_clip(track: TrackId, name: &str) -> NoteClipInfo {
        NoteClipInfo {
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

    #[test]
    fn the_launcher_scenes_and_slots_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = Project {
            sample_rate: 48_000,
            ..Project::default()
        };
        let mut lead = TrackInfo::new("Lead");
        lead.kind = TrackKind::Midi;
        let mut bass = TrackInfo::new("Bass");
        bass.kind = TrackKind::Midi;
        for (track, row, name) in [
            (lead.id, 0, "Verse"),
            (bass.id, 0, "Verse bass"),
            (lead.id, 2, "Drop"),
        ] {
            let timeline = crate::TimelineInfo {
                note_clips: vec![launcher_note_clip(track, name)],
                ..Default::default()
            };
            project.launcher_clips.push(LauncherClipInfo {
                id: ClipId::new(),
                track_id: track,
                row,
                timeline,
                launch: Default::default(),
            });
        }
        project.launcher_clips[2].launch = ClipLaunchOverrides {
            quantization: Some(foniq_core::perform::MusicalBoundary::OneBar),
            mode: Some(foniq_core::perform::ClipLaunchMode::Legato),
            follow: Some(foniq_core::follow_action::FollowAction {
                a: foniq_core::follow_action::FollowKind::Next,
                ..Default::default()
            }),
        };
        project.launcher_scenes = vec![
            LauncherSceneInfo {
                row: 0,
                name: "Intro & <go>".into(),
                color_index: Some(3),
                tempo: Some(140.0),
                signature: foniq_core::meter::TimeSignature::new(7, 8),
            },
            LauncherSceneInfo {
                row: 2,
                name: String::new(),
                color_index: None,
                tempo: None,
                signature: None,
            },
        ];
        project.tracks = vec![lead.clone(), bass.clone()];

        let out = dir.path().join("live.dawproject");
        export(&project, None, &out).unwrap();
        let back = import(&out, 48_000, |_, _| None).unwrap().project;

        // Row 1 holds nothing: it is written as an empty scene, so the rows
        // of the others stay where they were.
        let mut rows: Vec<_> = back
            .launcher_clips
            .iter()
            .map(|c| (c.row, c.timeline.note_clips[0].name.clone()))
            .collect();
        rows.sort();
        assert_eq!(
            rows,
            [
                (0, "Verse".to_string()),
                (0, "Verse bass".to_string()),
                (2, "Drop".to_string())
            ]
        );
        let tracks: Vec<_> = back
            .launcher_clips
            .iter()
            .filter(|c| c.row == 0)
            .map(|c| c.track_id)
            .collect();
        assert!(tracks.contains(&back.tracks[0].id) && tracks.contains(&back.tracks[1].id));
        assert_eq!(back.launcher_scenes.len(), 1);
        let scene = &back.launcher_scenes[0];
        assert_eq!(scene.name, "Intro & <go>");
        assert_eq!(scene.tempo, Some(140.0));
        assert_eq!(scene.signature, foniq_core::meter::TimeSignature::new(7, 8));
        assert!(scene.color_index.is_some());
        let clip = &back.launcher_clips[0].timeline.note_clips[0];
        assert_eq!((clip.notes[0].pitch, clip.notes[0].start_beat), (64, 1.0));
        assert!(clip.loop_enabled);
        let options = back
            .launcher_clips
            .iter()
            .find(|c| c.row == 2)
            .unwrap()
            .launch;
        assert_eq!(
            options.quantization,
            Some(foniq_core::perform::MusicalBoundary::OneBar)
        );
        assert_eq!(
            options.mode,
            Some(foniq_core::perform::ClipLaunchMode::Legato)
        );
        assert!(options
            .follow
            .is_some_and(|f| f.a == foniq_core::follow_action::FollowKind::Next));
        let plain = back.launcher_clips.iter().find(|c| c.row == 0).unwrap();
        assert_eq!(plain.launch, ClipLaunchOverrides::default());
        // The arrangement stays empty.
        assert!(back.arrange.note_clips.is_empty());
    }

    #[test]
    fn a_project_without_a_launcher_writes_no_scenes() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("plain.dawproject");
        export(&Project::default(), None, &out).unwrap();
        assert!(!project_xml(&out).contains("<Scenes>"));
    }
}
