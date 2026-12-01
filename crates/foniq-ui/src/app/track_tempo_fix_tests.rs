//! Tests of what a removed track leaves behind, of the tempo read from a
//! file, of the tempo a MIDI export writes and of re-warping everything.

use foniq_core::automation::AutomationTarget;
use foniq_core::id::TrackId;
use foniq_core::midi_map::MidiMapping;

use crate::domains::arrangement::ArrangementMsg;
use crate::message::Message;

use super::midi_mapping::MidiMapMsg;
use super::*;

#[test]
fn removing_a_track_frees_its_controllers() {
    let mut app = test_support::app();
    let _ = app.update(Message::Arrangement(ArrangementMsg::AddTrack));
    let kept = app.state.project_tracks.tracks[0].id;
    let _ = app.update(Message::Arrangement(ArrangementMsg::AddTrack));
    let removed = app.state.project_tracks.tracks[1].id;
    for (cc, track_id) in [(64, removed), (7, kept)] {
        let _ = app.update(Message::MidiMap(MidiMapMsg::Bind(MidiMapping {
            cc,
            track_id,
            target: AutomationTarget::TrackGain,
        })));
    }

    let _ = app.update(Message::Arrangement(ArrangementMsg::RemoveTrack(removed)));

    let left: Vec<u8> = app
        .state
        .project_tracks
        .midi_mappings
        .iter()
        .map(|mapping| mapping.cc)
        .collect();
    assert_eq!(left, [7]);
}

#[tokio::test]
async fn a_tempo_outside_the_limits_is_read_as_the_nearest_one_played() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("slow.json");
    let project = foniq_project::Project {
        bpm: 1.0,
        ..Default::default()
    };
    project.save_to_file(&path).unwrap();
    let loaded = super::load_project_async(path, 48_000).await.unwrap();
    let mut app = test_support::app();

    app.rebuild_from_loaded_project(loaded);

    assert_eq!(app.state.transport.bpm, foniq_core::constants::MIN_BPM);
}

#[test]
fn a_re_warp_of_nothing_says_so() {
    let mut app = test_support::app();
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(crate::state::ProjectTrack::new(
            TrackId::new(),
            "Audio".into(),
            0,
        ));

    let _ = app.handle_rewarp_all_clips();

    assert!(app.state.status_text.contains("no warped clips"));
}

#[test]
fn re_warp_all_reaches_the_clips_of_a_section() {
    let mut app = test_support::app();
    let track = crate::state::ProjectTrack::new(TrackId::new(), "Audio".into(), 0);
    let track_id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    let mut clip = crate::state::UiClip::test_clip(0, 4_800);
    clip.warped = true;
    clip.original_bpm = Some(100.0);
    clip.warped_to_bpm = Some(100.0);
    let mut section = crate::domains::perform::Section::new(0);
    Arc::make_mut(&mut section.timeline)
        .ensure(track_id)
        .clips
        .push(clip);
    Arc::make_mut(&mut app.state.perform.sections)
        .sections
        .push(section);

    let _ = app.handle_rewarp_all_clips();

    assert!(
        app.state.status_text.contains("Re-warping 1 clip(s)"),
        "{}",
        app.state.status_text
    );
}

#[tokio::test]
async fn a_take_is_re_warped_like_any_clip() {
    let mut app = test_support::app();
    let track = crate::state::ProjectTrack::new(TrackId::new(), "Audio".into(), 0);
    let track_id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    let mut take = crate::state::UiClip::test_clip(0, 4_800);
    take.warped = true;
    take.original_bpm = Some(100.0);
    take.warped_to_bpm = Some(100.0);
    let take_id = take.id;
    Arc::make_mut(&mut app.state.arrangement.timeline)
        .ensure(track_id)
        .take_lanes
        .push(crate::state::TakeLane {
            id: 0,
            name: "Take 1".into(),
            clips: vec![take.clone()],
        });
    app.state.transport.bpm = 50.0;

    let _ = app.handle_rewarp_all_clips();
    assert!(
        app.state.status_text.contains("Re-warping 1 clip(s)"),
        "{}",
        app.state.status_text
    );

    let input = crate::warp::WarpClipInput {
        audio: Arc::clone(&take.audio),
        fields_frames: take.audio.num_frames() as u64,
        source_offset: take.source_offset,
        start_marker: take.start_marker,
        duration: take.duration,
        loop_start: take.loop_start,
        loop_end: take.loop_end,
        clip_bpm: 100.0,
        project_bpm: 50.0,
        transpose_semitones: 0,
        stretch: take.stretch,
    };
    let success = crate::warp::warp_clip_async(input).await.unwrap();
    let _ = app.update(Message::ClipWarpReady {
        location: foniq_project::TimelineLocation::Arrange,
        track_id,
        clip_id: take_id,
        record_undo: true,
        result: Ok(success),
    });

    let content = app.state.arrange_content(track_id).unwrap();
    let warped = content.audio_clip(take_id).unwrap();
    assert_eq!(warped.duration, take.duration * 2);
    assert_eq!(warped.warped_to_bpm, Some(50.0));
    assert!(app.state.project.dirty);
}
