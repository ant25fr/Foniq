//! Writing a `.dawproject`.

use super::*;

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
            "<Track contentType=\"{content}\" loaded=\"true\" id=\"{}\" name=\"{}\" color=\"{color}\"{}>{}</Track>",
            track_ids[&track.id],
            escape(&track.name),
            track_comment(track, &project.launcher_tracks),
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
            "<Track contentType=\"audio\" loaded=\"true\" id=\"{}\" name=\"{}\" color=\"{color}\"{}>{}</Track>",
            bus_ids[&bus.id],
            escape(&bus.name),
            track_comment(bus, &project.launcher_tracks),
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
    let mut clips_of = |timeline: &foniq_project::TimelineInfo, track_id: TrackId| -> String {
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
            // A looped Clip says where it starts even at its Loop Start,
            // since other programs take a missing one for zero.
            let start = clip
                .start_marker_beats
                .or((clip.loop_enabled).then_some(clip.loop_start_beats));
            if let Some(start) = start.filter(|_| !drawn) {
                let _ = write!(clips, " playStart=\"{start}\"");
            }
            clips.push_str(&clip_color(clip.color_index));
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
            let _ = write!(clips, "><Notes{}>", notes_comment(clip, drawn, &written));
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
                "<Clip time=\"{}\" duration=\"{}\" name=\"{}\"{enable}{}>\
                 <Clips><Clip time=\"0\" duration=\"{}\" contentTimeUnit=\"seconds\" playStart=\"{}\"{loop_attributes}>\
                 <Audio algorithm=\"raw\" channels=\"{channels}\" duration=\"{}\" sampleRate=\"{rate}\">\
                 <File path=\"{}\"/></Audio></Clip></Clips></Clip>",
                clip.position as f64 * bps,
                clip.duration as f64 * bps,
                escape(&clip.name),
                clip_color(clip.color_index),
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
    let swing = serde_json::to_string(&(project.swing, project.groove_profile))
        .map(|json| format!(" comment=\"{SWING_COMMENT}{}\"", escape(&json)))
        .unwrap_or_default();
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n\
         <Project version=\"1.0\"><Application name=\"FONIQ\" version=\"{}\"/>\
         <Transport><Tempo max=\"999\" min=\"20\" unit=\"bpm\" value=\"{}\" id=\"{tempo_id}\"{swing}/>\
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

pub(super) fn sanitize(name: &str) -> String {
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
