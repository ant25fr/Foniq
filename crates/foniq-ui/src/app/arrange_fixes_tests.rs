//! Opening, renaming and measuring in Arrange.

use std::sync::Arc;
use std::time::{Duration, Instant};

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};
use foniq_core::id::TrackId;
use foniq_core::midi::{MidiNote, TrackKind};
use foniq_core::track::MediaSourceRef;

use super::test_support::app;
use super::*;
use crate::domains::arrangement::ArrangementMsg;
use crate::message::{BrowserImportTarget, PreparedBrowserImport};
use crate::state::ArrangementSelection;
use crate::state::{ProjectTrack, UiNoteClip};
use crate::widgets::piano_roll::{default_scroll_y, framing_scroll_y};
use foniq_core::id::ClipId;

fn app_with_track(name: &str) -> (App, TrackId) {
    let mut app = app();
    let mut track = ProjectTrack::new(TrackId::new(), name.into(), 0);
    track.kind = TrackKind::Midi;
    let id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    (app, id)
}

#[test]
fn one_press_on_a_name_selects_and_a_quick_second_one_renames() {
    let (mut app, keys) = app_with_track("Keys");
    let start = Instant::now();

    let _ = app.on_channel_name_pressed(keys, start);
    assert_eq!(app.state.arrangement.selected_track, Some(keys));
    assert_eq!(app.state.view.editing_track_name, None);

    let _ = app.on_channel_name_pressed(keys, start + Duration::from_secs(2));
    assert_eq!(
        app.state.view.editing_track_name, None,
        "two slow presses only select"
    );

    let _ = app.on_channel_name_pressed(keys, start + Duration::from_millis(2_150));
    assert_eq!(app.state.view.editing_track_name, Some(keys));
    assert_eq!(app.state.view.edit_name_text, "Keys");
}

#[test]
fn a_note_clip_opens_scrolled_to_its_notes() {
    let (mut app, drums) = app_with_track("Drums");
    let mut clip = UiNoteClip::test_clip(0.0, 4.0);
    clip.notes = [36, 42]
        .map(|pitch| MidiNote {
            play: Default::default(),
            pitch,
            velocity: 100,
            start_beat: 0.0,
            duration_beats: 0.5,
        })
        .to_vec();
    let id = clip.id;
    app.state.arrange_content_mut(drums).note_clips.push(clip);

    let _ = app.update_and_refresh_clips(open_clip(drums, id));

    let height = app.piano_roll_canvas_height();
    let framed = framing_scroll_y(36, 42, height);
    assert_eq!(app.state.piano_roll.scroll_y, framed);
    assert!(framed > default_scroll_y(height), "C1 lies below C4");

    // Scrolling afterwards is left alone while the same clip stays open.
    app.state.piano_roll.scroll_y = 10.0;
    let _ = app.update_and_refresh_clips(open_clip(drums, id));
    assert_eq!(app.state.piano_roll.scroll_y, 10.0);
}

#[test]
fn the_song_s_length_follows_the_tempo_lane() {
    let (mut app, keys) = app_with_track("Keys");
    app.state
        .arrange_content_mut(keys)
        .note_clips
        .push(UiNoteClip::test_clip(0.0, 16.0));
    let counted = app.state.song_seconds();
    assert_eq!(app.state.song_beats(), 16.0);

    let mut lane = AutomationLane::new(AutomationTarget::Tempo);
    lane.insert_point(AutomationPoint {
        beat: 0.0,
        value: foniq_core::tempo::normalized_from_bpm(app.state.transport.bpm / 2.0),
        curve: 0.0,
    });
    app.state
        .arrange_content_mut(TrackId::MASTER)
        .automation
        .push(lane);

    assert!((app.state.song_seconds() - counted * 2.0).abs() < 0.01);
}

#[tokio::test]
async fn a_loaded_project_keeps_each_group_s_tracks_together() {
    use foniq_core::track::TrackInfo;

    let mut group = TrackInfo::new("Drums");
    group.is_group = true;
    let mut kick = TrackInfo::new("Kick");
    let bass = TrackInfo::new("Bass");
    let mut snare = TrackInfo::new("Snare");
    kick.output = Some(group.id);
    snare.output = Some(group.id);
    // The file has the bass between the two drum tracks.
    let project = foniq_project::Project {
        sample_rate: 48_000,
        bpm: 120.0,
        tracks: vec![kick, bass, snare],
        buses: vec![group],
        ..Default::default()
    };
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("scattered.json");
    project.save_to_file(&path).unwrap();

    let loaded = load_project_async(path, 48_000).await.unwrap();
    let mut app = app();
    app.rebuild_from_loaded_project(loaded);

    let names: Vec<_> = app
        .state
        .project_tracks
        .tracks
        .iter()
        .map(|track| track.name.as_str())
        .collect();
    assert_eq!(names, ["Kick", "Snare", "Bass"]);
}

#[test]
fn files_prepared_side_by_side_all_land() {
    let mut app = app();
    // Both preparations start before either is done.
    let generations = [
        app.browser_import_request.begin(),
        app.browser_import_request.begin(),
    ];
    for (index, generation) in generations.into_iter().enumerate() {
        let audio = Arc::new(DecodedAudio {
            channels: vec![vec![0.25; 480]; 2],
            sample_rate: 48_000,
        });
        let _ = app.update(Message::BrowserImportPrepared {
            target: BrowserImportTarget::ArrangementNewTrackAt {
                group: None,
                position_samples: 0,
            },
            generation,
            payload: PreparedBrowserImport {
                treatment: crate::state::AuditionImportInput {
                    mode: crate::state::AuditionMode::Raw,
                    source_bpm: None,
                },
                audio,
                original_audio: None,
                name: format!("hit {index}"),
                source: MediaSourceRef::LocalFile {
                    path: format!("/hits/{index}.wav").into(),
                },
            },
        });
    }
    let clips: usize = app
        .state
        .project_tracks
        .tracks
        .iter()
        .filter_map(|track| app.state.arrange_content(track.id))
        .map(|content| content.clips.len())
        .sum();
    assert_eq!(clips, 2);
}

#[test]
fn doubling_a_note_clip_takes_the_place_of_its_neighbor() {
    let (mut app, keys) = app_with_track("Keys");
    let clip = UiNoteClip::test_clip(0.0, 4.0);
    let id = clip.id;
    let neighbor = UiNoteClip::test_clip(6.0, 4.0);
    let lane = app.state.arrange_content_mut(keys);
    lane.note_clips.push(clip);
    lane.note_clips.push(neighbor);

    let _ = app.update_and_refresh_clips(Message::PianoRoll(
        crate::domains::piano_roll::PianoRollMsg::DoubleNoteClip(keys, id),
    ));

    let spans: Vec<_> = app
        .state
        .arrange_content(keys)
        .unwrap()
        .note_clips
        .iter()
        .map(|clip| (clip.position_beats, clip.duration_beats))
        .collect();
    assert_eq!(spans, [(0.0, 8.0), (8.0, 2.0)]);
}

/// A click on the note clip in Arrange, which opens it in the piano roll.
fn open_clip(track_id: TrackId, clip_id: ClipId) -> Message {
    Message::Arrangement(ArrangementMsg::SelectArrangementClip {
        selection: ArrangementSelection::NoteClip { track_id, clip_id },
        shift_held: false,
    })
}
