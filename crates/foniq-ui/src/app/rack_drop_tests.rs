//! A device dragged from the Browser joins the channel whose rack takes it.

use std::sync::Arc;

use foniq_core::effect::EffectType;
use foniq_core::id::TrackId;
use foniq_core::midi::{InstrumentKind, TrackKind};

use super::*;

fn app_with_track(kind: TrackKind) -> (App, TrackId) {
    let mut app = super::super::test_support::app();
    let mut track = ProjectTrack::new(TrackId::new(), "One".into(), 0);
    track.kind = kind;
    let id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    (app, id)
}

fn drag(app: &mut App, item: BrowserTaggable) {
    app.state
        .browser
        .begin_pending_taggable_drag(item, "device".into(), 0.0, 0.0);
    assert!(app.state.browser.move_pending_taggable_drag(40.0, 40.0));
}

#[test]
fn a_dropped_effect_and_instrument_join_the_rack_s_channel() {
    let (mut app, id) = app_with_track(TrackKind::Midi);
    drag(&mut app, BrowserTaggable::Effect(EffectType::Reverb));
    let _ = app.update(Message::DropDeviceOnRack(id));
    drag(
        &mut app,
        BrowserTaggable::Instrument(InstrumentKind::FmSynth),
    );
    let _ = app.update(Message::DropDeviceOnRack(id));
    let track = app.state.find_track(id).unwrap();
    assert_eq!(track.effects.len(), 1);
    assert_eq!(track.instrument_kind, Some(InstrumentKind::FmSynth));
    assert!(app.state.browser.tag_drag.is_none(), "the drag ended");
}

#[test]
fn an_instrument_dropped_on_an_audio_track_is_refused_and_says_so() {
    let (mut app, id) = app_with_track(TrackKind::Audio);
    drag(
        &mut app,
        BrowserTaggable::Instrument(InstrumentKind::FmSynth),
    );
    let _ = app.update(Message::DropDeviceOnRack(id));
    assert_eq!(app.state.find_track(id).unwrap().instrument_kind, None);
    assert!(app.state.status_text.contains("only MIDI tracks"));
}

#[test]
fn a_dragged_device_is_named_alone_by_the_pointer() {
    let (mut app, _) = app_with_track(TrackKind::Midi);
    drag(&mut app, BrowserTaggable::Effect(EffectType::Reverb));
    assert_eq!(
        app.state.browser.drag_detail(120.0).as_deref(),
        Some("device")
    );
}
