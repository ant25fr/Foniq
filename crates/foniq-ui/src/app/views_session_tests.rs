//! Perform's launcher as a session view, pointed at through the real view.

use std::sync::Arc;

use iced::{mouse, Point};

use super::*;
use crate::app::test_support::app;
use crate::app::view_harness::events_at;
use crate::domains::arrangement::ArrangementMsg;
use crate::domains::perform::{ClipMsg, PerformMsg};
use crate::domains::view::ViewMsg;
use crate::state::{ProjectTrack, Workspace};
use foniq_core::id::TrackId;
use foniq_core::midi::TrackKind;

/// A tall launcher holding one MIDI track with a Clip in its first row.
fn launcher() -> (App, TrackId) {
    let mut app = app();
    app.state.view.window_width = 1_000.0;
    app.state.view.window_height = 1_100.0;
    app.state.view.workspace = Workspace::Perform;
    app.state.perform.layout = foniq_project::PerformLayout::Clips;
    app.state.browser.open = false;
    let mut track = ProjectTrack::new(TrackId::new(), "Keys".into(), 0);
    track.kind = TrackKind::Midi;
    let id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    let _ = app.update(Message::Perform(PerformMsg::Clips(ClipMsg::CreateMidi {
        track_id: id,
        row: 0,
    })));
    (app, id)
}

/// Every message a click sends somewhere across the launcher's columns.
fn clicks(app: &App) -> Vec<String> {
    let span = app.workspace_span();
    let right = span.left + span.width;
    let click = |point: Point| {
        events_at(
            app,
            point,
            &[
                iced::Event::Mouse(mouse::Event::CursorMoved { position: point }),
                iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ],
        )
    };
    let mut sent = Vec::new();
    // The first track's column, a return's beside the scenes, then the
    // scene column at the right.
    let beside = right - SCENE_WIDTH - RETURN_WIDTH;
    for x in [
        beside + 12.0,
        beside + RETURN_WIDTH / 2.0 - 16.0,
        beside + RETURN_WIDTH / 2.0,
        span.left + 22.0,
        span.left + 36.0,
        span.left + 60.0,
        right - SCENE_WIDTH,
    ] {
        let mut y = 100.0;
        while y < 800.0 {
            sent.extend(click(Point::new(x, y)).iter().map(|m| format!("{m:?}")));
            y += 6.0;
        }
    }
    sent
}

#[test]
fn the_launcher_launches_clips_and_scenes_and_mixes_its_tracks() {
    let (app, id) = launcher();
    let sent = clicks(&app);
    let clip = app.state.perform.clips.at(id, 0).unwrap().id;
    for wanted in [
        Message::Perform(PerformMsg::Clips(ClipMsg::Toggle(clip))),
        Message::Perform(PerformMsg::Clips(ClipMsg::StopTrack(id))),
        Message::Perform(PerformMsg::Clips(ClipMsg::LaunchRow(0))),
        Message::Perform(PerformMsg::Clips(ClipMsg::StopAll)),
        Message::select_track(id),
        Message::set_track_mute(id),
    ] {
        let wanted = format!("{wanted:?}");
        assert!(sent.contains(&wanted), "{wanted}");
    }
}

#[test]
fn hiding_the_mixer_takes_its_buttons_away() {
    let (mut app, id) = launcher();
    let _ = app.update(Message::View(
        crate::domains::view::ViewMsg::ToggleSessionMixer,
    ));

    let mute = format!("{:?}", Message::set_track_mute(id));

    assert!(!clicks(&app).contains(&mute));
}

#[test]
fn a_fader_moved_in_perform_sets_the_tracks_volume() {
    let (mut app, id) = launcher();

    let _ = app.update(Message::set_track_gain(id, 0.25));

    assert_eq!(app.state.find_track(id).unwrap().gain, 0.25);
}

#[test]
fn the_mixer_keeps_rows_in_view_before_its_own_height() {
    // 1100 - 260 - 300 - 24 leaves 516 for slots and mixer.
    assert_eq!(mixer_height(1_100.0, 260.0, 0, None), Some(150.0));
    assert_eq!(mixer_height(1_100.0, 260.0, 0, Some(900.0)), Some(444.0));
    assert_eq!(mixer_height(1_100.0, 260.0, 0, Some(40.0)), Some(116.0));
    // Two rows of sends need their own room, more scroll.
    assert_eq!(mixer_height(1_100.0, 260.0, 20, Some(40.0)), Some(184.0));
    // A small window keeps six rows with the compact mixer.
    assert_eq!(mixer_height(760.0, 186.0, 2, None), Some(COMPACT_HEIGHT));
    assert_eq!(mixer_height(600.0, 186.0, 0, None), None);
}

#[test]
fn a_small_window_keeps_the_mixers_buttons_in_their_compact_form() {
    let (mut app, id) = launcher();
    app.state.view.window_height = 760.0;
    assert_eq!(app.session_mixer_height(0), Some(COMPACT_HEIGHT));

    let sent = clicks(&app);

    assert!(sent.contains(&format!("{:?}", Message::set_track_mute(id))));
}

#[test]
fn sends_switch_before_or_after_the_fader() {
    let (mut app, id) = launcher();
    let _ = app.update(Message::add_bus());
    let bus = app.state.project_tracks.buses[0].id;

    let wanted = Message::Arrangement(ArrangementMsg::ToggleSendPreFader {
        track_id: id,
        bus_id: bus,
    });

    assert!(clicks(&app).contains(&format!("{wanted:?}")));
}

#[test]
fn a_group_column_launches_and_stops_its_tracks() {
    let (mut app, id) = launcher();
    let _ = app.update(Message::Arrangement(
        ArrangementMsg::ToggleChannelSelection(id),
    ));
    let _ = app.update(Message::Arrangement(ArrangementMsg::GroupSelectedTracks));
    let group = app.state.project_tracks.buses[0].id;
    assert!(app.state.project_tracks.buses[0].is_group);

    let sent = clicks(&app);
    for row in [Some(0), None] {
        let wanted = Message::Perform(PerformMsg::Clips(ClipMsg::LaunchGroup { group, row }));
        assert!(sent.contains(&format!("{wanted:?}")), "{row:?}");
    }

    let _ = app.update(Message::Perform(PerformMsg::Clips(ClipMsg::LaunchGroup {
        group,
        row: Some(0),
    })));
    let clip = app.state.perform.clips.at(id, 0).unwrap().id;
    assert_eq!(
        app.state.perform.clip_editor.queued.get(&id),
        Some(&Some(clip))
    );
}

#[test]
fn dragging_the_mixers_top_edge_up_makes_it_taller() {
    let (mut app, _) = launcher();
    let view = |app: &mut App, msg| {
        let _ = app.update(Message::View(msg));
    };
    view(&mut app, ViewMsg::CursorMoved(100.0, 500.0));
    view(&mut app, ViewMsg::BeginSessionMixerResize { height: 150.0 });
    view(&mut app, ViewMsg::CursorMoved(100.0, 440.0));
    view(&mut app, ViewMsg::MouseReleased);
    view(&mut app, ViewMsg::CursorMoved(100.0, 100.0));

    assert_eq!(app.state.view.session_mixer_height, Some(210.0));
    assert_eq!(app.session_mixer_height(0), Some(210.0));
}

#[test]
fn the_returns_show_beside_the_scenes_with_a_send_from_every_track() {
    let (mut app, id) = launcher();
    let _ = app.update(Message::add_bus());
    let bus = app.state.project_tracks.buses[0].id;
    app.state.view.window_width = 700.0;

    let sent = clicks(&app);

    for wanted in [Message::set_track_mute(bus), Message::select_track(bus)] {
        let wanted = format!("{wanted:?}");
        assert!(sent.contains(&wanted), "{wanted}");
    }
    let _ = app.update(Message::set_send(id, bus, 0.5));
    assert_eq!(app.state.find_track(id).unwrap().sends, vec![(bus, 0.5)]);
}

#[test]
fn a_returns_menu_deletes_the_return() {
    let (mut app, _) = launcher();
    let _ = app.update(Message::add_bus());
    let bus = app.state.project_tracks.buses[0].id;
    app.state.view.context_menu = Some(crate::state::ContextMenu {
        x: 100.0,
        y: 100.0,
        target: crate::state::ContextMenuTarget::TrackHeader { track_id: bus },
    });
    let wanted = format!("{:?}", Message::remove_bus(bus));

    let found = (0..80).any(|step| {
        let point = Point::new(160.0, 104.0 + step as f32 * 4.0);
        events_at(
            &app,
            point,
            &[
                iced::Event::Mouse(mouse::Event::CursorMoved { position: point }),
                iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ],
        )
        .iter()
        .any(|message| {
            matches!(message, Message::MenuItemSelected(_, inner)
                if format!("{inner:?}") == wanted)
        })
    });

    assert!(found);
}
