//! A Standard MIDI File opened as a project: one MIDI track and one Clip per
//! track of the file, at the file's tempo. A file whose tempo changes gets an
//! Arrange tempo lane.

use std::path::Path;

use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};
use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::{InstrumentKind, NoteClipInfo, TrackKind};
use foniq_core::midi_file::{MidiFile, MidiFileError};
use foniq_core::track::TrackInfo;

use foniq_project::{Project, TimelineAutomationInfo};

/// How far past a bar line a file may end and still end on it: a last
/// note-off often lands a tick or two late.
const BAR_LINE_SLACK_BEATS: f64 = 1.0 / 32.0;

/// Whether `path` names a Standard MIDI File.
pub fn is_midi(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("mid") || extension.eq_ignore_ascii_case("midi")
    })
}

pub fn import(path: &Path, sample_rate: u32) -> Result<Project, MidiFileError> {
    let bytes = std::fs::read(path).map_err(|error| MidiFileError::Malformed(error.to_string()))?;
    let name = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "MIDI".into());
    import_bytes(&bytes, &name, sample_rate)
}

pub fn import_bytes(bytes: &[u8], name: &str, sample_rate: u32) -> Result<Project, MidiFileError> {
    let file = MidiFile::read(bytes)?;
    let mut project = Project {
        name: name.to_string(),
        sample_rate,
        ..Project::default()
    };
    if let Some(bpm) = MidiFile::read_tempo(bytes) {
        project.bpm = bpm;
    }
    follow_tempo_changes(&mut project, MidiFile::read_tempo_changes(bytes));
    project.time_signatures = MidiFile::read_signatures(bytes);
    // Whole bars, so the Clip ends where the file does.
    let meter = &project.time_signatures;
    let last_bar = meter
        .position_at((file.length_beats - BAR_LINE_SLACK_BEATS).max(0.0))
        .bar;
    let length = meter.bar_start(last_bar.saturating_add(1));
    for (index, source) in file.tracks.iter().enumerate() {
        let title = source
            .name
            .clone()
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| format!("{name} {}", index + 1));
        let mut track = TrackInfo::new(title.clone());
        track.kind = TrackKind::Midi;
        track.instrument = Some(if source.on_drum_channel {
            InstrumentKind::DrumRack
        } else {
            InstrumentKind::SubtractiveSynth
        });
        track.color_index = (index % 8) as u8;
        project.arrange.note_clips.push(NoteClipInfo {
            id: ClipId::new(),
            track_id: track.id,
            name: title,
            position_beats: 0.0,
            duration_beats: length,
            notes: source.notes.clone(),
            controllers: source.controllers.clone(),
            start_marker_beats: None,
            loop_enabled: false,
            loop_start_beats: 0.0,
            loop_end_beats: 0.0,
            groove_grid: Default::default(),
            scale: None,
            muted: false,
            color_index: None,
        });
        project.tracks.push(track);
    }
    Ok(project)
}

/// Writes the file's tempo changes as a lane of held steps on the master
/// channel. A file keeping one tempo needs none.
fn follow_tempo_changes(project: &mut Project, mut changes: Vec<(f64, f64)>) {
    // Until its first Set Tempo a file runs at 120.
    if changes.first().is_some_and(|first| first.0 > 0.0) {
        changes.insert(0, (0.0, 120.0));
        changes.dedup_by(|next, held| next.1 == held.1);
    }
    let Some(&(_, opening)) = changes.first() else {
        return;
    };
    project.bpm = opening;
    if changes.len() < 2 {
        return;
    }
    let mut points = Vec::with_capacity(changes.len() * 2);
    let mut held = None;
    for (beat, bpm) in changes {
        let value = foniq_core::tempo::normalized_from_bpm(bpm);
        let point = |value| AutomationPoint {
            beat,
            value,
            curve: 0.0,
        };
        points.extend(held.map(point));
        points.push(point(value));
        held = Some(value);
    }
    let mut lane = AutomationLane::new(AutomationTarget::Tempo);
    lane.points = points;
    project.arrange.automation.push(TimelineAutomationInfo {
        track_id: TrackId::MASTER,
        lanes: vec![lane],
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use foniq_core::midi::MidiNote;
    use foniq_core::midi_file::{write, write_timed, MidiExportTrack};

    fn bytes(tracks: &[(&str, bool)], bpm: f64) -> Vec<u8> {
        let tracks: Vec<_> = tracks
            .iter()
            .map(|(name, drums)| MidiExportTrack {
                name: (*name).into(),
                notes: (0..6)
                    .map(|i| MidiNote {
                        pitch: 36 + i,
                        velocity: 100,
                        start_beat: f64::from(i),
                        duration_beats: 0.5,
                        play: Default::default(),
                    })
                    .collect(),
                controllers: Vec::new(),
                drums: *drums,
            })
            .collect();
        write(&tracks, bpm).unwrap()
    }

    #[test]
    fn a_file_opens_as_a_track_and_a_clip_each_at_its_tempo() {
        let project = import_bytes(
            &bytes(&[("Lead", false), ("Kit", true)], 93.0),
            "song",
            48_000,
        )
        .unwrap();
        assert_eq!(project.name, "song");
        assert!((project.bpm - 93.0).abs() < 0.01);
        assert_eq!(project.tracks.len(), 2);
        assert_eq!(project.arrange.note_clips.len(), 2);
        assert_eq!(project.tracks[0].name, "Lead");
        assert_eq!(project.tracks[1].instrument, Some(InstrumentKind::DrumRack));
        let clip = &project.arrange.note_clips[0];
        assert_eq!(clip.track_id, project.tracks[0].id);
        assert_eq!(clip.notes.len(), 6);
        // Six beats of notes need two bars.
        assert_eq!(clip.duration_beats, 8.0);
    }

    #[test]
    fn the_file_signatures_come_across_and_the_clip_ends_on_their_bar_line() {
        let note = MidiNote {
            pitch: 60,
            velocity: 100,
            start_beat: 8.0,
            duration_beats: 0.5,
            play: Default::default(),
        };
        let track = MidiExportTrack {
            name: "Lead".into(),
            notes: vec![note],
            controllers: Vec::new(),
            drums: false,
        };
        // Two bars of 3/4, then 7/8 from beat 6.
        let file = write_timed(&[track], &[(0.0, 120.0)], &[(0.0, 3, 4), (6.0, 7, 8)]).unwrap();

        let project = import_bytes(&file, "odd", 48_000).unwrap();

        let meter = &project.time_signatures;
        assert_eq!(meter.signature_at_bar(0).numerator(), 3);
        assert_eq!(meter.signature_at_bar(1).numerator(), 3);
        assert_eq!(meter.signature_at_bar(2).numerator(), 7);
        assert_eq!(meter.signature_at_bar(2).denominator(), 8);
        // The note ends at beat 8.5, in the 7/8 bar running from 6 to 9.5.
        assert_eq!(project.arrange.note_clips[0].duration_beats, 9.5);
    }

    #[test]
    fn a_tempo_that_changes_in_the_file_becomes_a_tempo_lane() {
        let note = MidiNote {
            pitch: 60,
            velocity: 100,
            start_beat: 12.0,
            duration_beats: 0.5,
            play: Default::default(),
        };
        let track = MidiExportTrack {
            name: "Lead".into(),
            notes: vec![note],
            controllers: Vec::new(),
            drums: false,
        };
        let file = write_timed(&[track], &[(0.0, 100.0), (8.0, 150.0)], &[]).unwrap();

        let project = import_bytes(&file, "rubato", 48_000).unwrap();

        assert!((project.bpm - 100.0).abs() < 0.01);
        let lanes = &project.arrange.automation[0].lanes;
        let bpm = |beat| foniq_core::tempo::bpm_at(lanes, beat, project.bpm);
        // The tempo holds, then steps.
        assert!((bpm(7.99) - 100.0).abs() < 0.01, "{}", bpm(7.99));
        assert!((bpm(8.0) - 150.0).abs() < 0.01, "{}", bpm(8.0));

        let steady = import_bytes(&bytes(&[("Lead", false)], 93.0), "a", 48_000).unwrap();
        assert!(steady.arrange.automation.is_empty());
    }

    #[test]
    fn what_is_not_a_midi_file_is_refused() {
        for junk in [&b""[..], b"MThd", b"hello", &[0xff; 64]] {
            assert!(import_bytes(junk, "x", 48_000).is_err());
        }
    }

    #[test]
    fn the_extension_is_recognised() {
        assert!(is_midi(Path::new("a.MID")));
        assert!(is_midi(Path::new("a.midi")));
        assert!(!is_midi(Path::new("a.wav")));
    }

    #[test]
    fn a_file_runs_at_120_until_its_first_set_tempo() {
        let note = MidiNote {
            pitch: 60,
            velocity: 100,
            start_beat: 0.0,
            duration_beats: 8.0,
            play: Default::default(),
        };
        let track = MidiExportTrack {
            name: "Lead".into(),
            notes: vec![note],
            controllers: Vec::new(),
            drums: false,
        };
        // One Set Tempo only, four beats in.
        let file = write_timed(&[track], &[(4.0, 90.0)], &[]).unwrap();

        let project = import_bytes(&file, "late", 48_000).unwrap();

        assert_eq!(project.bpm, 120.0);
        let lane = &project.arrange.automation[0].lanes[0];
        assert_eq!(lane.points.last().unwrap().beat, 4.0);
    }
}
