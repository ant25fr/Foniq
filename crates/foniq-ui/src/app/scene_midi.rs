//! The Perform scenes as a Standard MIDI File: the rows play one after the
//! other, each starting on a bar, with a marker naming it.

use foniq_core::meter::TimeSignature;
use foniq_core::midi::InstrumentKind;
use foniq_core::midi_file::{timeline_controllers, timeline_notes, MidiExportTrack};
use foniq_project::Project;

/// What a scene file holds.
pub(super) struct SceneMidi {
    pub tracks: Vec<MidiExportTrack>,
    /// `(beat, bpm)`, from the first row.
    pub tempos: Vec<(f64, f64)>,
    /// `(beat, numerator, denominator)`.
    pub signatures: Vec<(f64, u8, u8)>,
    /// `(beat, scene name)`.
    pub markers: Vec<(f64, String)>,
}

/// The most rows written, so a damaged project cannot write a huge file.
const MAX_ROWS: u32 = 512;

fn beats_per_bar(signature: TimeSignature) -> f64 {
    f64::from(signature.numerator()) * 4.0 / f64::from(signature.denominator())
}

/// The note clips of every row, rows laid end to end. A row lasts its longest
/// clip, rounded up to whole bars; its tempo and signature, if it sets any,
/// hold from its start until another row sets them. Audio clips are not
/// notes: they are left out.
pub(super) fn scene_midi(project: &Project) -> SceneMidi {
    let mut rows: Vec<u32> = project
        .launcher_clips
        .iter()
        .filter(|clip| !clip.timeline.note_clips.is_empty())
        .map(|clip| clip.row)
        .filter(|row| *row < MAX_ROWS)
        .collect();
    rows.sort_unstable();
    rows.dedup();

    let mut signature = project.time_signatures.signature_at_bar(0);
    let mut bpm = project.bpm;
    let mut out = SceneMidi {
        tracks: Vec::new(),
        tempos: vec![(0.0, bpm)],
        signatures: vec![(0.0, signature.numerator(), signature.denominator())],
        markers: Vec::new(),
    };
    let mut per_track: Vec<(foniq_core::id::TrackId, Vec<foniq_core::midi::MidiNote>)> = Vec::new();
    let mut controllers = Vec::new();
    let mut start = 0.0;
    let mut scenes: Vec<_> = project.launcher_scenes.iter().collect();
    scenes.sort_by_key(|scene| scene.row);
    let mut scenes = scenes.into_iter().peekable();
    for row in rows {
        let settings = project
            .launcher_scenes
            .iter()
            .find(|scene| scene.row == row);
        // Rows left out, having no notes, still set what holds after them.
        let (mut tempo, mut new_signature) = (None, None);
        while let Some(scene) = scenes.next_if(|scene| scene.row <= row) {
            tempo = scene.tempo.or(tempo);
            new_signature = scene.signature.or(new_signature);
        }
        if let Some(tempo) = tempo {
            if (tempo - bpm).abs() > f64::EPSILON && start > 0.0 {
                out.tempos.push((start, tempo));
            } else if start == 0.0 {
                out.tempos[0].1 = tempo;
            }
            bpm = tempo;
        }
        if let Some(new) = new_signature {
            if new != signature {
                if start == 0.0 {
                    out.signatures[0] = (0.0, new.numerator(), new.denominator());
                } else {
                    out.signatures
                        .push((start, new.numerator(), new.denominator()));
                }
                signature = new;
            }
        }
        let name = settings
            .filter(|scene| !scene.name.is_empty())
            .map_or_else(|| format!("Scene {}", row + 1), |scene| scene.name.clone());
        out.markers.push((start, name));

        let mut length: f64 = 0.0;
        for launched in project.launcher_clips.iter().filter(|clip| clip.row == row) {
            // A slot holds one Clip: the first of its track.
            let Some(clip) = launched
                .timeline
                .note_clips
                .iter()
                .find(|clip| clip.track_id == launched.track_id)
            else {
                continue;
            };
            length = length.max(clip.position_beats + clip.duration_beats);
            // A Clip switched off keeps its place but plays nothing.
            if clip.muted {
                continue;
            }
            let gestures = timeline_controllers(clip).into_iter().map(|mut event| {
                event.beat += start;
                event
            });
            controllers.push((launched.track_id, gestures.collect::<Vec<_>>()));
            let notes = timeline_notes(clip).into_iter().map(|mut note| {
                note.start_beat += start;
                note
            });
            match per_track
                .iter_mut()
                .find(|(id, _)| *id == launched.track_id)
            {
                Some((_, held)) => held.extend(notes),
                None => per_track.push((launched.track_id, notes.collect())),
            }
        }
        let bar = beats_per_bar(signature);
        // At least one bar, so an empty-looking clip still takes its place.
        start += ((length / bar).ceil().max(1.0)) * bar;
    }
    out.tracks = project
        .tracks
        .iter()
        .filter_map(|track| {
            let notes = per_track.iter().find(|(id, _)| *id == track.id)?.1.clone();
            let mut gestures: Vec<_> = controllers
                .iter()
                .filter(|(id, _)| *id == track.id)
                .flat_map(|(_, gestures)| gestures.iter().copied())
                .collect();
            foniq_core::midi_expression::sort_controllers(&mut gestures);
            (!notes.is_empty()).then(|| MidiExportTrack {
                name: track.name.clone(),
                notes,
                controllers: gestures,
                drums: matches!(
                    track.instrument,
                    Some(InstrumentKind::DrumRack | InstrumentKind::AnalogDrums)
                ),
            })
        })
        .collect();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use foniq_core::id::{ClipId, TrackId};
    use foniq_core::midi::{MidiNote, NoteClipInfo};
    use foniq_core::track::TrackInfo;
    use foniq_project::{LauncherClipInfo, LauncherSceneInfo, TimelineInfo};

    fn launched(track: TrackId, row: u32, beats: f64, pitch: u8) -> LauncherClipInfo {
        let clip = NoteClipInfo {
            controllers: Default::default(),
            muted: false,
            id: ClipId::new(),
            track_id: track,
            name: "c".into(),
            position_beats: 0.0,
            duration_beats: beats,
            notes: vec![MidiNote {
                pitch,
                velocity: 100,
                start_beat: 0.5,
                duration_beats: 0.5,
                play: Default::default(),
            }],
            start_marker_beats: None,
            loop_enabled: false,
            loop_start_beats: 0.0,
            loop_end_beats: 0.0,
            groove_grid: Default::default(),
            scale: None,
            color_index: None,
        };
        LauncherClipInfo {
            id: ClipId::new(),
            track_id: track,
            row,
            timeline: TimelineInfo {
                note_clips: vec![clip],
                ..Default::default()
            },
            launch: Default::default(),
        }
    }

    #[test]
    fn rows_play_one_after_the_other_on_whole_bars_with_their_names_tempo_and_signature() {
        let lead = TrackInfo::new("Lead");
        let mut project = Project {
            bpm: 120.0,
            tracks: vec![lead.clone()],
            ..Project::default()
        };
        // Row 0 lasts 6 beats: two 4/4 bars. Row 2 is in 3/4 at 90 bpm.
        project.launcher_clips = vec![launched(lead.id, 0, 6.0, 60), launched(lead.id, 2, 3.0, 62)];
        project.launcher_scenes = vec![
            LauncherSceneInfo {
                row: 0,
                name: "Intro".into(),
                color_index: None,
                tempo: None,
                signature: None,
            },
            LauncherSceneInfo {
                row: 2,
                name: String::new(),
                color_index: None,
                tempo: Some(90.0),
                signature: TimeSignature::new(3, 4),
            },
        ];
        let file = scene_midi(&project);
        assert_eq!(file.tracks.len(), 1);
        let starts: Vec<f64> = file.tracks[0].notes.iter().map(|n| n.start_beat).collect();
        assert_eq!(starts, [0.5, 8.5]);
        assert_eq!(
            file.markers,
            [(0.0, "Intro".to_string()), (8.0, "Scene 3".to_string())]
        );
        assert_eq!(file.tempos, [(0.0, 120.0), (8.0, 90.0)]);
        assert_eq!(file.signatures, [(0.0, 4, 4), (8.0, 3, 4)]);
        let bytes = foniq_core::midi_file::write_marked(
            &file.tracks,
            &file.tempos,
            &file.signatures,
            &file.markers,
        )
        .unwrap();
        let back = foniq_core::midi_file::MidiFile::read(&bytes).unwrap();
        assert_eq!(back.tracks[0].notes.len(), 2);
    }

    #[test]
    fn a_clip_switched_off_keeps_its_row_and_writes_no_notes() {
        let lead = TrackInfo::new("Lead");
        let mut project = Project {
            tracks: vec![lead.clone()],
            ..Project::default()
        };
        project.launcher_clips = vec![launched(lead.id, 0, 4.0, 60), launched(lead.id, 1, 4.0, 62)];
        project.launcher_clips[0].timeline.note_clips[0].muted = true;
        let file = scene_midi(&project);
        let starts: Vec<f64> = file.tracks[0].notes.iter().map(|n| n.start_beat).collect();
        assert_eq!(starts, [4.5]);
        assert_eq!(file.markers.len(), 2);
    }

    #[test]
    fn a_scene_without_notes_still_sets_the_tempo_of_the_rows_under_it() {
        let lead = TrackInfo::new("Lead");
        let mut project = Project {
            bpm: 120.0,
            tracks: vec![lead.clone()],
            ..Project::default()
        };
        project.launcher_clips = vec![launched(lead.id, 0, 4.0, 60), launched(lead.id, 2, 4.0, 62)];
        project.launcher_scenes = vec![LauncherSceneInfo {
            row: 1,
            name: "Audio break".into(),
            color_index: None,
            tempo: Some(90.0),
            signature: None,
        }];
        let file = scene_midi(&project);
        assert_eq!(file.tempos, [(0.0, 120.0), (4.0, 90.0)]);
        assert_eq!(file.markers.len(), 2);
    }

    #[test]
    fn a_project_without_note_clips_in_the_launcher_writes_nothing() {
        let file = scene_midi(&Project::default());
        assert!(file.tracks.is_empty() && file.markers.is_empty());
    }

    #[test]
    fn a_first_row_that_sets_the_tempo_starts_the_file_on_it() {
        let lead = TrackInfo::new("Lead");
        let mut project = Project {
            bpm: 120.0,
            tracks: vec![lead.clone()],
            ..Project::default()
        };
        project.launcher_clips = vec![launched(lead.id, 0, 4.0, 60)];
        project.launcher_scenes = vec![LauncherSceneInfo {
            row: 0,
            name: String::new(),
            color_index: None,
            tempo: Some(140.0),
            signature: None,
        }];
        assert_eq!(scene_midi(&project).tempos, [(0.0, 140.0)]);
    }
}
