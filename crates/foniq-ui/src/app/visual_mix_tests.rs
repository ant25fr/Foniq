//! The visual mixer in Mix's detail panel, and the MIDI effects card's new
//! rows, through the router.

use iced::{mouse, Point};

use super::test_support::app;
use super::view_harness::events_at;
use super::*;
use crate::domains::arrangement::ArrangementMsg;
use crate::domains::project::ProjectMsg;
use crate::domains::view::ViewMsg;
use crate::state::{DetailPanelTab, ProjectTrack, UndoGestureId, Workspace};
use foniq_core::id::TrackId;

fn mix_with(tracks: usize) -> (App, Vec<TrackId>) {
    let mut app = app();
    app.state.view.window_width = 1_400.0;
    app.state.view.window_height = 900.0;
    let ids = (0..tracks)
        .map(|index| {
            let track = ProjectTrack::new(TrackId::new(), format!("Track {index}"), index as u8);
            let id = track.id;
            std::sync::Arc::make_mut(&mut app.state.project_tracks)
                .tracks
                .push(track);
            id
        })
        .collect();
    app.state.view.workspace = Workspace::Mix;
    let _ = app.update(Message::View(ViewMsg::SwitchDetailTab(
        DetailPanelTab::VisualMix,
    )));
    (app, ids)
}

#[test]
fn a_dot_moved_sets_fader_and_pan_in_one_step_of_undo() {
    let (mut app, ids) = mix_with(2);
    let gesture = UndoGestureId::new();
    for (gain, pan) in [(0.8, 0.4), (0.5, 0.2)] {
        let _ = app.update(Message::PlaceChannel {
            track_id: ids[1],
            gain,
            pan,
            gesture,
        });
    }
    let track = app.state.project_tracks.find(ids[1]).unwrap();
    assert_eq!((track.gain, track.pan), (0.5, 0.2));

    let _ = app.update(Message::Project(ProjectMsg::Undo));

    let track = app.state.project_tracks.find(ids[1]).unwrap();
    assert_eq!((track.gain, track.pan), (1.0, 0.5));
}

#[test]
fn the_stage_shows_every_channel_and_a_click_selects_one() {
    let (mut app, ids) = mix_with(3);
    // Spread the dots so each can be found alone.
    for (index, id) in ids.iter().enumerate() {
        let _ = app.update(Message::Arrangement(ArrangementMsg::SetTrackPan(
            *id,
            0.15 + 0.35 * index as f32,
        )));
    }
    let mut chosen = Vec::new();
    for y in (300..880).step_by(6) {
        for x in (40..1_380).step_by(10) {
            let point = Point::new(x as f32, y as f32);
            for message in events_at(
                &app,
                point,
                &[
                    iced::Event::Mouse(mouse::Event::CursorMoved { position: point }),
                    iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                    iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                ],
            ) {
                if let Message::Arrangement(ArrangementMsg::SelectTrack(id)) = message {
                    if !chosen.contains(&id) {
                        chosen.push(id);
                    }
                }
            }
        }
        if chosen.len() == ids.len() {
            break;
        }
    }
    for id in &ids {
        assert!(chosen.contains(id), "{chosen:?}");
    }
    // The master is on the stage too, under the tracks where they meet.
    let master = &app.state.project_tracks.master;
    assert_eq!((master.gain, master.pan), (1.0, 0.5));
    let _ = app.update(Message::select_track(ids[2]));
    assert_eq!(app.state.arrangement.selected_track, Some(ids[2]));
}

#[test]
fn leaving_mix_the_rack_takes_the_visual_mixer_s_tab_and_its_fixed_height() {
    let (mut app, ids) = mix_with(1);
    let _ = app.update(Message::select_track(ids[0]));
    // A height a drag once asked for: the device panel never takes it.
    app.state.view.detail_panel_height = Some(150.0);
    let fixed = crate::shell_layout::DEVICE_PANEL_HEIGHT;
    assert!(
        app.device_panel_shown(),
        "the visual mixer keeps the height too"
    );

    let _ = app.update(Message::View(ViewMsg::SwitchWorkspace(Workspace::Arrange)));

    assert_eq!(app.state.view.detail_panel_tab, DetailPanelTab::Devices);
    assert!(app.device_panel_shown());
    assert_eq!(app.effective_detail_height(), fixed);
}

#[test]
fn the_midi_effects_card_folds_and_a_new_instrument_comes_unfolded() {
    use crate::domains::devices::DevicesMsg;
    use foniq_core::effect::FoldedDevice;
    use foniq_core::midi::InstrumentKind;
    let mut app = app();
    let _ = app.update(Message::Arrangement(ArrangementMsg::AddInstrumentTrack));
    let track_id = app.state.project_tracks.tracks[0].id;
    let _ = app.update(Message::Devices(DevicesMsg::SetTrackInstrument(
        track_id,
        InstrumentKind::SubtractiveSynth,
    )));
    let midi = FoldedDevice::midi_effects(track_id);
    for _ in 0..2 {
        let _ = app.update(Message::DeviceTitlePressed(midi));
    }
    assert!(app.is_device_folded(midi));
    assert!(app.folded_devices_to_save().contains(&midi));

    let instrument = FoldedDevice::instrument(track_id);
    let _ = app.update(Message::ToggleDeviceFold(instrument));
    assert!(app.is_device_folded(instrument));
    let _ = app.update(Message::Devices(DevicesMsg::SetTrackInstrument(
        track_id,
        InstrumentKind::FmSynth,
    )));
    assert!(!app.is_device_folded(instrument));
    assert!(
        app.is_device_folded(midi),
        "the MIDI effects stay as they were"
    );
}

#[test]
fn the_samples_that_come_with_foniq_are_a_root_that_is_not_saved() {
    // The samples are not always in the source tree (a checkout without
    // them, a CI run): there is then no bundled root to check.
    let Some(samples) = crate::state::bundled_samples_dir() else {
        return;
    };
    let mut app = app();
    let mine = std::path::PathBuf::from("my-samples");
    app.state.browser.roots = vec![mine.clone(), samples.clone()];
    app.state.browser.samples_root = Some(samples);

    assert_eq!(app.ui_settings().sample_library_roots, [mine]);
}
