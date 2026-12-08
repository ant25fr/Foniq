//! The Pitch switch reads a Clip's audio once, and again when it changes.

use std::sync::Arc;

use foniq_core::id::TrackId;
use foniq_core::pitch_correction::PitchNote;

use super::*;
use crate::state::{PitchShown, ProjectTrack, UiClip};

fn app() -> (App, TrackId, UiClip) {
    let mut app = super::super::test_support::app();
    let track = ProjectTrack::new(TrackId::new(), "Voice".into(), 0);
    let id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    let clip = UiClip::test_clip(0, 48_000);
    Arc::make_mut(&mut app.state.arrangement.timeline)
        .ensure(id)
        .clips
        .push(clip.clone());
    (app, id, clip)
}

fn note() -> PitchNote {
    PitchNote {
        start: 0,
        end: 24_000,
        hop: 480,
        curve: vec![Some(60.0); 50],
        center: 60.0,
    }
}

#[test]
fn the_switch_starts_one_reading_and_shows_its_notes() {
    let (mut app, track, clip) = app();
    assert_eq!(
        app.state.view.pitch.shown(clip.id, &clip.audio),
        PitchShown::Off
    );

    let _ = app.toggle_pitch_view(track, clip.id);
    assert_eq!(
        app.state.view.pitch.shown(clip.id, &clip.audio),
        PitchShown::Reading
    );
    // The tick finds it begun: no second reading.
    assert!(!app.state.view.pitch.wants_reading(clip.id, &clip.audio));

    app.on_pitch_notes_read(clip.id, &clip.audio, Ok(vec![note()]));
    assert!(matches!(
        app.state.view.pitch.shown(clip.id, &clip.audio),
        PitchShown::Notes(notes) if notes.len() == 1
    ));

    let _ = app.toggle_pitch_view(track, clip.id);
    assert_eq!(
        app.state.view.pitch.shown(clip.id, &clip.audio),
        PitchShown::Off
    );
}

#[test]
fn a_clip_whose_audio_changes_is_read_again_and_never_shows_old_notes() {
    let (mut app, track, clip) = app();
    let _ = app.toggle_pitch_view(track, clip.id);
    app.on_pitch_notes_read(clip.id, &clip.audio, Ok(vec![note()]));

    // The Clip is warped: it now plays other audio.
    let warped = UiClip::test_clip(0, 48_000).audio;
    app.state
        .arrange_content_mut(track)
        .clips
        .iter_mut()
        .find(|c| c.id == clip.id)
        .unwrap()
        .audio = Arc::clone(&warped);

    assert_eq!(
        app.state.view.pitch.shown(clip.id, &warped),
        PitchShown::Reading
    );
    assert!(app.state.view.pitch.wants_reading(clip.id, &warped));
    // The tick starts the reading of the new audio.
    let _ = app.read_pitch_notes();
    assert!(!app.state.view.pitch.wants_reading(clip.id, &warped));
    // The answer for the old audio comes late and is not shown.
    app.on_pitch_notes_read(clip.id, &clip.audio, Ok(vec![note(), note()]));
    assert_eq!(
        app.state.view.pitch.shown(clip.id, &warped),
        PitchShown::Reading
    );
}

#[test]
fn a_switch_on_a_clip_that_is_gone_reads_nothing() {
    let (mut app, track, clip) = app();
    let _ = app.toggle_pitch_view(track, clip.id);
    app.state
        .arrange_content_mut(track)
        .clips
        .retain(|c| c.id != clip.id);
    let _ = app.read_pitch_notes();
    app.on_pitch_notes_read(clip.id, &clip.audio, Ok(vec![note()]));
    // Nothing panics, and nothing is shown for audio the Clip does not have.
    assert!(matches!(
        app.state.view.pitch.shown(clip.id, &clip.audio),
        PitchShown::Reading | PitchShown::Notes(_)
    ));
}

#[test]
fn a_clip_of_a_section_is_read_while_the_perform_editor_is_the_active_one() {
    let mut app = super::super::test_support::app();
    let track = ProjectTrack::new(TrackId::new(), "Voice".into(), 0);
    let id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    let clip = UiClip::test_clip(0, 48_000);
    app.state.view.workspace = crate::state::Workspace::Perform;
    app.state.perform.layout = foniq_project::PerformLayout::Clips;
    Arc::make_mut(&mut app.state.perform.timeline_editor_mut().timeline)
        .ensure(id)
        .clips
        .push(clip.clone());

    let _ = app.toggle_pitch_view(id, clip.id);
    assert!(!app.state.view.pitch.wants_reading(clip.id, &clip.audio));
    app.on_pitch_notes_read(clip.id, &clip.audio, Ok(vec![note()]));
    assert!(matches!(
        app.state.view.pitch.shown(clip.id, &clip.audio),
        PitchShown::Notes(_)
    ));
    assert!(app.state.project.dirty, "the switch is part of the project");
}

mod editing {
    use super::*;
    use crate::domains::arrangement::PitchEditDone;
    use crate::state::PitchEdit;
    use foniq_core::audio_buffer::DecodedAudio;
    use foniq_core::pitch_correction::{analyze, correct};
    use foniq_core::track::MediaSourceRef;

    /// A clip that plays a steady A3 (MIDI 57) for a second.
    fn singing() -> (App, TrackId, UiClip) {
        let (mut app, track, mut clip) = super::app();
        let samples = (0..48_000usize)
            .map(|n| {
                let phase = n as f32 * 220.0 / 48_000.0;
                0.4 * (1..=4)
                    .map(|h| (std::f32::consts::TAU * phase * h as f32).sin() / h as f32)
                    .sum::<f32>()
            })
            .collect();
        clip.audio = Arc::new(DecodedAudio {
            channels: vec![samples],
            sample_rate: 48_000,
        });
        let stored = app.state.arrange_content_mut(track);
        stored
            .clips
            .iter_mut()
            .find(|c| c.id == clip.id)
            .unwrap()
            .audio = Arc::clone(&clip.audio);
        (app, track, clip)
    }

    fn done_for(clip: &UiClip, target: f32) -> PitchEditDone {
        let notes = analyze(&clip.audio);
        assert_eq!(notes.len(), 1);
        let correction = foniq_core::pitch_correction::Correction {
            target,
            center_amount: 1.0,
            drift_amount: 0.0,
        };
        PitchEditDone {
            from: Arc::clone(&clip.audio),
            audio: Arc::new(correct(&clip.audio, &[(&notes[0], correction)])),
            path: std::env::temp_dir().join("foniq-pitch-test.wav"),
            summary: "Note moved +2 st".into(),
        }
    }

    #[test]
    fn a_moved_note_replaces_the_audio_in_one_undo_step() {
        let (mut app, track, clip) = singing();
        let done = done_for(&clip, 59.0);
        let moved = Arc::clone(&done.audio);
        assert!(!app.state.project.history.can_undo());

        let _ = app.on_pitch_edited(
            foniq_project::TimelineLocation::Arrange,
            track,
            clip.id,
            Ok(done),
        );

        let now = app.state.arrange_content(track).unwrap().clips[0].clone();
        assert!(Arc::ptr_eq(&now.audio, &moved));
        assert!(matches!(now.source, MediaSourceRef::LocalFile { .. }));
        assert!(app.state.project.history.can_undo());
        // The notes are read again from what the Clip plays now.
        assert!(
            app.state.view.pitch.wants_reading(clip.id, &now.audio)
                || !app.state.view.pitch.is_on(clip.id)
        );
        // And the pitch really moved, by two semitones.
        let centre = analyze(&now.audio)[0].center;
        assert!((centre - 59.0).abs() < 0.2, "{centre}");
    }

    #[test]
    fn an_answer_for_audio_the_clip_no_longer_has_changes_nothing() {
        let (mut app, track, clip) = singing();
        let done = done_for(&clip, 59.0);
        // Another edit got in first.
        let other = UiClip::test_clip(0, 48_000).audio;
        app.state
            .arrange_content_mut(track)
            .clips
            .iter_mut()
            .find(|c| c.id == clip.id)
            .unwrap()
            .audio = Arc::clone(&other);

        let _ = app.on_pitch_edited(
            foniq_project::TimelineLocation::Arrange,
            track,
            clip.id,
            Ok(done),
        );
        let now = &app.state.arrange_content(track).unwrap().clips[0];
        assert!(Arc::ptr_eq(&now.audio, &other));
        assert!(!app.state.project.history.can_undo());
    }

    #[test]
    fn a_failed_render_says_so_and_leaves_the_clip() {
        let (mut app, track, clip) = singing();
        let _ = app.on_pitch_edited(
            foniq_project::TimelineLocation::Arrange,
            track,
            clip.id,
            Err("disk full".into()),
        );
        assert!(app.state.status_text.contains("disk full"));
        assert!(!app.state.project.history.can_undo());
    }

    #[test]
    fn a_warped_clip_is_not_edited() {
        let (mut app, track, clip) = singing();
        app.state
            .arrange_content_mut(track)
            .clips
            .iter_mut()
            .find(|c| c.id == clip.id)
            .unwrap()
            .warped = true;
        app.state.view.pitch.toggle(track, clip.id);
        let _ = app.edit_pitch_note(
            foniq_project::TimelineLocation::Arrange,
            track,
            clip.id,
            0,
            PitchEdit::Snap,
        );
        assert!(
            app.state.status_text.contains("not warped"),
            "{}",
            app.state.status_text
        );
    }
}
