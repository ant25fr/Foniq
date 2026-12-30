//! Reading a `.dawproject`.

use super::*;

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

pub(super) fn import_with(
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
        if let Some((swing, profile)) = tempo
            .attr("comment")
            .and_then(|comment| comment.strip_prefix(SWING_COMMENT))
            .and_then(|json| serde_json::from_str(json).ok())
        {
            project.swing = swing;
            project.groove_profile = profile;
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
                master.gain = gain_of(channel.child("Volume"), 1.0).clamp(0.0, 2.0) as f32;
                master.pan = pan_of(channel.child("Pan")).clamp(0.0, 1.0) as f32;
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
            track.gain = gain_of(channel.child("Volume"), 1.0).clamp(0.0, 2.0) as f32;
            track.pan = pan_of(channel.child("Pan")).clamp(0.0, 1.0) as f32;
            track.mute = channel
                .child("Mute")
                .and_then(|m| m.attr("value"))
                .is_some_and(|v| v == "true");
            track.solo = channel.attr("solo") == Some("true");
        }
        if let Some(color) = node.attr("color") {
            track.color_index = parse_color(color);
        }
        read_track_comment(node, &mut track, &mut project.launcher_tracks);
        if let Some(channel) = channel {
            for send in channel.child("Sends").iter().flat_map(|s| s.all("Send")) {
                if let Some(destination) = send.attr("destination") {
                    pending_sends.push((
                        track.id,
                        destination.to_string(),
                        gain_of(send.child("Volume"), 0.0).clamp(0.0, 1.0) as f32,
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
    // A project left with returns only is a project all the same.
    if project.tracks.is_empty() && project.buses.is_empty() {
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
    let bpm = project.bpm;
    let beats_to_samples = |b: f64| seconds_to_samples(b * 60.0 / bpm);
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
    read_tempo_and_signatures(&root, &mut project);
    if let Some(markers) = root.child("Arrangement").and_then(|a| a.child("Markers")) {
        let in_seconds = markers.attr("timeUnit") == Some("seconds");
        for marker in markers.all("Marker") {
            let Some(time) = marker.num("time") else {
                continue;
            };
            let beat = if in_seconds {
                time * project.bpm / 60.0
            } else {
                time
            };
            if let Some(id) = project.cue_markers.add(beat) {
                if let Some(name) = marker.attr("name").filter(|name| !name.is_empty()) {
                    project.cue_markers.rename(id, name);
                }
            }
        }
    }
    for (row, track_id, in_seconds, clip_nodes) in sources {
        let mut launched = foniq_project::TimelineInfo::default();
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
            // Notes: directly in the clip or in nested clips.
            let holders: Vec<(&XmlNode, &XmlNode)> = match clip.child("Notes") {
                Some(notes) => vec![(clip, notes)],
                None => clip
                    .child("Clips")
                    .into_iter()
                    .flat_map(|c| c.all("Clip"))
                    .filter_map(|inner| Some((inner, inner.child("Notes")?)))
                    .collect(),
            };
            if let Some(&(content, first)) = holders.first() {
                let per_beat = |holder: &XmlNode, notes: &XmlNode| {
                    let seconds = holder.attr("contentTimeUnit") == Some("seconds")
                        || notes.attr("timeUnit") == Some("seconds");
                    if seconds {
                        beats_per_second
                    } else {
                        1.0
                    }
                };
                let unit = per_beat(content, first);
                let notes: Vec<MidiNote> = holders
                    .iter()
                    .flat_map(|&(holder, notes)| {
                        let unit = per_beat(holder, notes);
                        // Where a nested clip starts inside the one holding it.
                        let offset = if std::ptr::eq(holder, clip) {
                            0.0
                        } else {
                            holder.num("time").unwrap_or(0.0) * to_beats
                        };
                        notes.all("Note").map(move |n| (n, unit, offset))
                    })
                    .filter_map(|(n, unit, offset)| {
                        Some(MidiNote {
                            pitch: n.num("key")?.clamp(0.0, 127.0) as u8,
                            velocity: (n.num("vel").unwrap_or(0.8) * 127.0)
                                .round()
                                .clamp(1.0, 127.0) as u8,
                            start_beat: finite_beats(
                                n.num("time").filter(|time| time.is_finite())? * unit + offset,
                            ),
                            duration_beats: finite_beats(n.num("duration")? * unit),
                            play: Default::default(),
                        })
                    })
                    .filter(|note: &MidiNote| note.duration_beats > 0.0)
                    .collect();
                // A loop with no length plays nothing: it is no loop.
                let loop_start = finite_beats(content.num("loopStart").unwrap_or(0.0) * unit);
                let loop_end = content
                    .num("loopEnd")
                    .map(|end| end * unit)
                    .filter(|end| end.is_finite() && *end > loop_start);
                let extras: NotesExtras = first
                    .attr("comment")
                    .and_then(|comment| comment.strip_prefix(NOTES_COMMENT))
                    .and_then(|json| serde_json::from_str(json).ok())
                    .unwrap_or_default();
                let mut read = NoteClipInfo {
                    controllers: extras.controllers,
                    muted: disabled(clip),
                    id: ClipId::new(),
                    track_id,
                    name,
                    position_beats: time,
                    duration_beats: duration,
                    notes,
                    start_marker_beats: content
                        .num("playStart")
                        .map(|start| start * unit)
                        .filter(|start| start.is_finite() && *start >= 0.0)
                        .filter(|start| *start > 0.0 || loop_start > 0.0),
                    loop_enabled: loop_end.is_some(),
                    loop_start_beats: loop_start,
                    loop_end_beats: loop_end.unwrap_or(0.0),
                    groove_grid: extras.groove_grid,
                    scale: extras.scale,
                    color_index: clip.attr("color").map(parse_color),
                };
                let (count, sum) = fingerprint(&read.notes);
                if let Some(kept) = extras
                    .drawn
                    .filter(|kept| kept.written.0 == count && (kept.written.1 - sum).abs() < 1e-6)
                {
                    read.notes = kept.notes;
                    read.loop_enabled = kept.loop_enabled;
                    read.loop_start_beats = kept.loop_start_beats;
                    read.loop_end_beats = kept.loop_end_beats;
                    read.start_marker_beats = kept.start_marker_beats;
                }
                target.note_clips.push(read);
                continue;
            }
            // Audio: directly in the clip, or one piece per nested clip.
            // `window` is the clip that holds the audio, whose content unit
            // its `playStart` is written in.
            let pieces = audio_pieces(clip, duration, to_beats, beats_per_second);
            let last = pieces.len().saturating_sub(1);
            for (index, piece) in pieces.into_iter().enumerate() {
                let AudioPiece {
                    window,
                    audio,
                    at,
                    duration,
                    skipped,
                } = piece;
                let name = name.clone();
                let time = finite_beats(time + at);
                let Some(file) = audio.child("File").and_then(|f| f.attr("path")) else {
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
                let play_start = offset_of(window).unwrap_or(0.0) + skipped;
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
                    .and_then(|json| {
                        serde_json::from_str::<foniq_core::track::GainEnvelope>(json).ok()
                    })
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
                    "color_index": clip.attr("color").map(parse_color),
                });
                if let Ok(mut info) = serde_json::from_value::<ClipInfo>(value) {
                    // Fades other programs write; ours are in the rendered file.
                    // The outer Clip's fades are those of its two ends.
                    let fade = |key: &str| {
                        let outer = if key == "fadeInTime" {
                            index == 0
                        } else {
                            index == last
                        };
                        let node = [outer.then_some(clip), Some(window)]
                            .into_iter()
                            .flatten()
                            .find(|n| n.attr(key).is_some())?;
                        let time = node.num(key)?;
                        let seconds = if node.attr("fadeTimeUnit") == Some("seconds") {
                            time
                        } else {
                            time / beats_per_second
                        };
                        Some(seconds_to_samples(seconds))
                    };
                    let (rise, fall) = (fade("fadeInTime"), fade("fadeOutTime"));
                    if rise.is_some() || fall.is_some() {
                        info.fades = foniq_core::track::ClipFades::new(
                            rise.unwrap_or(0),
                            fall.unwrap_or(0),
                            info.duration,
                        );
                    }
                    target.clips.push(info);
                }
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

/// One stretch of audio a Clip holds.
struct AudioPiece<'a> {
    /// The Clip that holds the `<Audio>` itself.
    window: &'a XmlNode,
    audio: &'a XmlNode,
    /// Beats after the start of the outer Clip, and how long it lasts.
    at: f64,
    duration: f64,
    /// Seconds of its content the outer Clip starts past.
    skipped: f64,
}

/// The audio of `clip`, `duration` beats long: its own, or that of each of
/// its nested Clips, held to the outer Clip's window.
fn audio_pieces<'a>(
    clip: &'a XmlNode,
    duration: f64,
    to_beats: f64,
    beats_per_second: f64,
) -> Vec<AudioPiece<'a>> {
    if let Some(audio) = clip.child("Audio") {
        return vec![AudioPiece {
            window: clip,
            audio,
            at: 0.0,
            duration,
            skipped: 0.0,
        }];
    }
    let Some(holder) = clip.child("Clips") else {
        return Vec::new();
    };
    // The unit the nested Clips are placed in.
    let unit = match clip
        .attr("contentTimeUnit")
        .or_else(|| holder.attr("timeUnit"))
    {
        Some("seconds") => beats_per_second,
        Some("beats") => 1.0,
        _ => to_beats,
    };
    let start = finite_beats(clip.num("playStart").unwrap_or(0.0) * unit);
    holder
        .all("Clip")
        .filter_map(|inner| {
            let audio = inner.child("Audio")?;
            let from = finite_beats(inner.num("time").unwrap_or(0.0) * unit) - start;
            let length = inner
                .num("duration")
                .map_or(duration - from, |length| length * unit);
            let at = from.max(0.0);
            let end = (from + length).min(duration);
            (end > at).then_some(AudioPiece {
                window: inner,
                audio,
                at,
                duration: end - at,
                skipped: (at - from) / beats_per_second,
            })
        })
        .collect()
}
