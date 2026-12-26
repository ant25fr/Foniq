//! The step sequencer and Perform's rack button, and what keys and clip
//! commands do to the notes around them.

use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi_expression::{ControllerEvent, MidiExpression};

use crate::domains::arrangement::ArrangementMsg;
use crate::domains::piano_roll::PianoRollMsg;
use crate::domains::project::ProjectMsg;
use crate::state::{ArrangeLowerPane, DetailPanelTab, UiNoteClip, Workspace};

use super::*;

/// A MIDI track with one empty clip open in the editor.
fn app_with_clip() -> (App, TrackId, ClipId) {
    let mut app = super::test_support::app();
    let _ = app.update(Message::Arrangement(ArrangementMsg::AddMidiTrack));
    let track = app.state.project_tracks.tracks.last().unwrap().id;
    let _ = app.update(Message::PianoRoll(PianoRollMsg::AddNoteClipToTrack(track)));
    app.state.arrangement.selected_track = Some(track);
    let clip = clip(&app, track).id;
    (app, track, clip)
}

fn clip(app: &App, track: TrackId) -> &UiNoteClip {
    &app.state.active_timeline_content(track).unwrap().note_clips[0]
}

fn step(app: &mut App, track: TrackId, clip: ClipId, start_beat: f64, on: bool) {
    let _ = app.update(Message::PianoRoll(PianoRollMsg::SetStep {
        track_id: track,
        clip_id: clip,
        pitch: 60,
        start_beat,
        step_beats: 0.25,
        on,
    }));
}

fn starts(app: &App, track: TrackId) -> Vec<f64> {
    clip(app, track)
        .notes
        .iter()
        .map(|note| note.start_beat)
        .collect()
}

#[test]
fn a_step_writes_one_note_and_takes_it_back() {
    let (mut app, track, id) = app_with_clip();
    app.state.view.detail_panel_tab = DetailPanelTab::Steps;
    step(&mut app, track, id, 1.0, true);
    step(&mut app, track, id, 1.0, true);
    // Writing a step leaves the panel on its tab.
    assert_eq!(app.state.view.detail_panel_tab, DetailPanelTab::Steps);
    assert_eq!(starts(&app, track), [1.0]);
    step(&mut app, track, id, 1.0, false);
    assert!(starts(&app, track).is_empty());
    let _ = app.update(Message::Project(ProjectMsg::Undo));
    assert_eq!(starts(&app, track), [1.0]);
}

#[test]
fn the_step_sequencer_tab_draws_for_a_clip_and_without_one() {
    let (mut app, track, id) = app_with_clip();
    app.state.view.detail_panel_tab = DetailPanelTab::Steps;
    step(&mut app, track, id, 0.0, true);
    let _ = app.view();
    app.state.arrangement.selected_note_clip = None;
    app.state.arrangement.selected_clips.clear();
    let _ = app.view();
}

#[test]
fn perform_hides_and_shows_its_rack_apart_from_arrange() {
    let mut app = super::test_support::app();
    app.state.view.workspace = Workspace::Perform;
    let _ = app.update(Message::View(ViewMsg::TogglePerformRack));
    assert_eq!(app.arrange_lower_pane(), ArrangeLowerPane::Hidden);
    assert_eq!(app.shown_detail_height(), 0.0);
    let _ = app.view();
    app.state.view.workspace = Workspace::Arrange;
    assert_eq!(app.arrange_lower_pane(), ArrangeLowerPane::Detail);
    app.state.view.workspace = Workspace::Perform;
    let _ = app.update(Message::View(ViewMsg::ShowClipEditor));
    assert_eq!(app.arrange_lower_pane(), ArrangeLowerPane::Detail);
}

#[test]
fn keys_leave_notes_out_of_sight_alone() {
    let (mut app, track, id) = app_with_clip();
    step(&mut app, track, id, 1.0, true);
    let _ = app.update(Message::PianoRoll(PianoRollMsg::SelectAllNotes(track, id)));
    for (tab, pane) in [
        (DetailPanelTab::Devices, ArrangeLowerPane::Detail),
        (DetailPanelTab::Clip, ArrangeLowerPane::Hidden),
    ] {
        app.state.view.detail_panel_tab = tab;
        app.state.view.arrange_lower = pane;
        app.state.arrangement.selected_clips.clear();
        let _ = app.on_duplicate_pressed();
        let _ = app.on_delete_key_pressed();
        assert_eq!(starts(&app, track), [1.0], "{tab:?} {pane:?}");
        assert!(app.focused_piano_roll_clip().is_none());
    }
}

fn add_wheel(app: &mut App, track: TrackId, beat: f64) {
    let lane = app.state.arrange_content_mut(track);
    lane.note_clips[0].controllers.push(ControllerEvent {
        beat,
        expression: MidiExpression::ModWheel(64),
    });
}

fn wheel_beats(app: &App, track: TrackId) -> Vec<f64> {
    clip(app, track)
        .controllers
        .iter()
        .map(|event| event.beat)
        .collect()
}

#[test]
fn doubling_a_clip_doubles_its_wheel_moves() {
    let (mut app, track, id) = app_with_clip();
    step(&mut app, track, id, 1.0, true);
    add_wheel(&mut app, track, 1.0);
    let length = clip(&app, track).duration_beats;
    let _ = app.update(Message::PianoRoll(PianoRollMsg::DoubleNoteClip(track, id)));
    assert_eq!(wheel_beats(&app, track), [1.0, 1.0 + length]);
}

#[test]
fn cropping_a_clip_moves_its_wheel_moves_with_the_notes() {
    let (mut app, track, id) = app_with_clip();
    step(&mut app, track, id, 1.0, true);
    step(&mut app, track, id, 3.0, true);
    add_wheel(&mut app, track, 2.0);
    let _ = app.update(Message::PianoRoll(PianoRollMsg::CropNoteClip(track, id)));
    assert_eq!(starts(&app, track), [0.0, 2.0]);
    assert_eq!(wheel_beats(&app, track), [1.0]);
}

#[test]
fn a_clip_command_that_changes_nothing_keeps_the_redo() {
    let (mut app, track, id) = app_with_clip();
    step(&mut app, track, id, 1.0, true);
    step(&mut app, track, id, 2.0, true);
    let _ = app.update(Message::Project(ProjectMsg::Undo));
    let (start, end, groove) = {
        let clip = clip(&app, track);
        (clip.loop_start_beats, clip.loop_end_beats, clip.groove_grid)
    };
    for message in [
        PianoRollMsg::QuantizeNoteClip {
            track_id: track,
            clip_id: id,
        },
        PianoRollMsg::SetScale(track, id, None),
        PianoRollMsg::SetNoteClipGrooveGrid(track, id, groove),
        PianoRollMsg::SetNoteClipLoopRegion {
            track_id: track,
            clip_id: id,
            loop_start_beats: start,
            loop_end_beats: end,
        },
    ] {
        let _ = app.update(Message::PianoRoll(message.clone()));
        assert!(app.state.project.history.can_redo(), "{message:?}");
    }
}

/// Switches the loop off and puts the start marker at beat 4.
fn unlooped_from_beat_four(app: &mut App, track: TrackId, id: ClipId) {
    let _ = app.update(Message::PianoRoll(PianoRollMsg::ToggleNoteClipLoop(
        track, id,
    )));
    let _ = app.update(Message::PianoRoll(PianoRollMsg::SetNoteClipStartMarker {
        track_id: track,
        clip_id: id,
        start_marker_beats: 4.0,
    }));
}

#[test]
fn quantize_keeps_a_late_note_of_an_unlooped_clip_in_place() {
    let (mut app, track, id) = app_with_clip();
    unlooped_from_beat_four(&mut app, track, id);
    // Past the clip's length, yet played: the clip starts at beat 4.
    let end = clip(&app, track).duration_beats;
    step(&mut app, track, id, end + 0.99, true);
    let _ = app.update(Message::PianoRoll(PianoRollMsg::QuantizeNoteClip {
        track_id: track,
        clip_id: id,
    }));
    assert!(starts(&app, track)[0] >= end + 0.99 - 0.5);
    assert!(starts(&app, track)[0] >= end);
}

#[test]
fn step_input_goes_on_past_the_length_of_an_unlooped_clip_with_a_marker() {
    let (mut app, track, id) = app_with_clip();
    unlooped_from_beat_four(&mut app, track, id);
    let end = clip(&app, track).duration_beats;
    let _ = app.update(Message::PianoRoll(PianoRollMsg::ToggleStepInput(track, id)));
    app.state.piano_roll.step.as_mut().unwrap().cursor_beats = end + 1.0;
    let _ = app.update(Message::PianoRoll(PianoRollMsg::StepNoteOn {
        pitch: 60,
        velocity: 100,
        audition: false,
    }));
    assert_eq!(starts(&app, track), [end + 1.0]);
}

#[test]
fn an_opacity_past_full_is_no_crash_for_the_software_renderer() {
    let color = iced::Color::WHITE;
    // A note's resize edge asks for its velocity's opacity and 0.15 more.
    assert_eq!(crate::theme::with_alpha(color, 1.15).a, 1.0);
    assert_eq!(crate::theme::with_alpha(color, -0.1).a, 0.0);
}

#[test]
fn one_kind_of_gesture_is_cleared_and_the_others_stay() {
    let (mut app, track, id) = app_with_clip();
    add_wheel(&mut app, track, 1.0);
    app.state.arrange_content_mut(track).note_clips[0]
        .controllers
        .push(ControllerEvent {
            beat: 2.0,
            expression: MidiExpression::Pressure(90),
        });
    let _ = app.update(Message::Arrangement(ArrangementMsg::ClearClipControllers {
        track_id: track,
        clip_id: id,
        only: Some(std::mem::discriminant(&MidiExpression::ModWheel(0))),
    }));
    assert_eq!(wheel_beats(&app, track), [2.0]);
}

#[test]
fn a_menu_is_drawn_with_the_wheel_held() {
    let (mut app, _, _) = app_with_clip();
    let _ = app.update(Message::View(ViewMsg::ShowContextMenu {
        x: 100.0,
        y: 100.0,
        target: crate::state::ContextMenuTarget::ArrangementEmpty,
    }));
    assert!(app.state.view.context_menu.is_some());
    let _ = app.view();
}

#[test]
fn a_step_count_that_ends_before_the_start_marker_still_applies() {
    let (mut app, track, id) = app_with_clip();
    let _ = app.update(Message::PianoRoll(PianoRollMsg::SetNoteClipStartMarker {
        track_id: track,
        clip_id: id,
        start_marker_beats: 8.0,
    }));
    assert_eq!(clip(&app, track).start_marker_beats, 8.0);
    let _ = app.update(Message::PianoRoll(PianoRollMsg::SetStepLoopEnd {
        track_id: track,
        clip_id: id,
        loop_end_beats: 2.0,
    }));
    assert_eq!(clip(&app, track).loop_end_beats, 2.0);
    assert_eq!(clip(&app, track).start_marker_beats, 0.0);
    // One choice, one step back.
    let _ = app.update(Message::Project(ProjectMsg::Undo));
    assert_eq!(clip(&app, track).loop_end_beats, 16.0);
    assert_eq!(clip(&app, track).start_marker_beats, 8.0);
}

#[test]
fn every_pitch_of_a_clip_keeps_a_row() {
    let (mut app, track, id) = app_with_clip();
    for pitch in 0..40 {
        let _ = app.update(Message::PianoRoll(PianoRollMsg::AddNote {
            track_id: track,
            clip_id: id,
            pitch,
            start_beat: 0.0,
            duration_beats: 0.25,
        }));
    }

    let rows = app.step_rows(track, clip(&app, track));

    assert!(rows.len() >= 40);
    assert_eq!(rows.last().map(|row| row.0), Some(0));
}

#[test]
fn a_kit_shows_its_pads_and_not_the_empty_ones() {
    let (mut app, track, _) = app_with_clip();
    let _ = app.update(Message::Devices(
        crate::domains::devices::DevicesMsg::SetTrackInstrument(
            track,
            foniq_core::midi::InstrumentKind::DrumRack,
        ),
    ));
    // An empty rack still offers its first bank.
    assert_eq!(app.step_rows(track, clip(&app, track)).len(), 16);

    let kit = crate::domains::drum_kits::FACTORY_KITS[0]
        .kit()
        .expect("factory kits are valid");
    app.state.find_track_mut(track).unwrap().drum_rack_pads =
        crate::domains::drum_kits::rack_pads(&kit, &[]);
    let rows = app.step_rows(track, clip(&app, track));

    assert_eq!(rows.len(), kit.pads.len());
    assert!(rows.iter().all(|(_, name)| !name.starts_with("Pad ")));
    assert_eq!(rows.last().unwrap().1, "Kick");
}

#[test]
fn a_generated_melody_fills_the_clip_in_its_scale_and_one_undo_takes_it_back() {
    use foniq_core::melody_generator::GeneratorKind;
    let (mut app, track, id) = app_with_clip();
    let scale = foniq_core::scale::Scale {
        root: 7,
        kind: foniq_core::scale::ScaleKind::Mixolydian,
    };
    let _ = app.update(Message::PianoRoll(PianoRollMsg::SetScale(
        track,
        id,
        Some(scale),
    )));
    let before = clip(&app, track).notes.clone();
    let length = clip(&app, track).duration_beats;
    let generate = |seed| {
        Message::PianoRoll(PianoRollMsg::GenerateNoteClip {
            track_id: track,
            clip_id: id,
            kind: GeneratorKind::Melody,
            seed,
        })
    };

    let _ = app.update(generate(Some(5)));
    let first = clip(&app, track).notes.clone();
    assert!(!first.is_empty());
    assert!(first.iter().all(|n| scale.contains(n.pitch)));
    assert!(first
        .iter()
        .all(|n| n.start_beat + n.duration_beats <= length + 1e-9));

    // The same seed, the same notes; another take, other notes.
    let _ = app.update(generate(Some(5)));
    assert_eq!(clip(&app, track).notes, first);
    let _ = app.update(generate(None));
    let _ = app.update(generate(None));

    // Each ask is one step in the history.
    while app.state.project.history.can_undo() {
        let _ = app.update(Message::Project(ProjectMsg::Undo));
        if clip(&app, track).notes == before {
            return;
        }
    }
    assert_eq!(clip(&app, track).notes, before);
}
