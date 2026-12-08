//! A project made with Sections opens as Clips.

use std::sync::Arc;

use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::{MidiNote, TrackKind};
use foniq_project::PerformLayout;

use super::*;
use crate::domains::perform::Section;
use crate::state::{ProjectTrack, UiNoteClip};

fn note_clip(position: f64, pitch: u8) -> UiNoteClip {
    UiNoteClip {
        muted: false,
        id: ClipId::new(),
        name: "Part".into(),
        position_beats: position,
        duration_beats: 2.0,
        notes: vec![MidiNote {
            play: Default::default(),
            pitch,
            velocity: 100,
            start_beat: 0.5,
            duration_beats: 1.0,
        }],
        selected_notes: Default::default(),
        start_marker_beats: 0.0,
        loop_enabled: false,
        loop_start_beats: 0.0,
        loop_end_beats: 2.0,
        groove_grid: Default::default(),
        scale: None,
        color_index: None,
    }
}

/// An app holding a Sections project: one MIDI track, two Sections.
fn sections_app() -> (App, TrackId) {
    let mut app = super::super::test_support::app();
    let mut track = ProjectTrack::new(TrackId::new(), "Keys".into(), 0);
    track.kind = TrackKind::Midi;
    track.has_instrument = true;
    let id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    for (slot, parts) in [(1, vec![note_clip(0.0, 62)]), (0, vec![])] {
        let mut section = Section::new(slot);
        let parts = if parts.is_empty() {
            vec![note_clip(0.0, 60), note_clip(2.0, 64)]
        } else {
            parts
        };
        Arc::make_mut(&mut section.timeline).ensure(id).note_clips = parts;
        Arc::make_mut(&mut app.state.perform.sections)
            .sections
            .push(section);
    }
    app.state.perform.layout = PerformLayout::Sections;
    (app, id)
}

fn notes(app: &App, track: TrackId, row: u32) -> Vec<(u8, f64)> {
    let clip = app.state.perform.clips.at(track, row).unwrap();
    clip.timeline.get(track).unwrap().note_clips[0]
        .notes
        .iter()
        .map(|note| (note.pitch, note.start_beat))
        .collect()
}

#[test]
fn each_section_becomes_a_row_of_clips_in_slot_order() {
    let (mut app, track) = sections_app();

    app.adopt_clip_layout();

    assert_eq!(app.state.perform.layout, PerformLayout::Clips);
    // The first slot's two clips are one, each note where it played.
    assert_eq!(notes(&app, track, 0), [(60, 0.5), (64, 2.5)]);
    assert_eq!(notes(&app, track, 1)[0].0, 62);
    assert_eq!(app.state.perform.sections.sections.len(), 2);
    assert!(app.state.project.dirty);
}

#[test]
fn a_project_without_sections_only_changes_view() {
    let mut app = super::super::test_support::app();
    app.state.perform.layout = PerformLayout::Sections;

    app.adopt_clip_layout();

    assert_eq!(app.state.perform.layout, PerformLayout::Clips);
    assert!(app.state.perform.clips.clips.is_empty());
    assert!(!app.state.project.dirty);
}

#[tokio::test]
async fn the_converted_project_saves_and_opens_again() {
    let (mut app, track) = sections_app();
    app.adopt_clip_layout();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("converted.foniq");
    let project = app.project_for_save();
    super::super::save_project_async(path.clone(), None, project)
        .await
        .unwrap();
    let loaded = super::super::load_project_async(path, 48_000)
        .await
        .unwrap();
    let mut reopened = super::super::test_support::app();
    reopened.rebuild_from_loaded_project(loaded);
    reopened.adopt_clip_layout();

    assert_eq!(reopened.state.perform.clips.clips.len(), 2);
    assert_eq!(notes(&reopened, track, 0), [(60, 0.5), (64, 2.5)]);
}

#[test]
fn a_new_project_is_a_clip_project_without_asking() {
    let mut app = super::super::test_support::app();

    let _ = app.update(Message::Welcome(crate::domains::welcome::WelcomeMsg::New(
        crate::domains::welcome::ProjectTemplate::Empty,
    )));

    assert_eq!(app.state.perform.layout, PerformLayout::Clips);
}
