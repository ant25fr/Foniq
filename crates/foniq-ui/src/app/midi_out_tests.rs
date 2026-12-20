//! The MIDI output settings and a track's output are saved, undoable and
//! survive a reopen.

use std::sync::Arc;

use foniq_core::id::TrackId;
use foniq_core::midi_sync::TimecodeRate;
use foniq_core::track::TrackMidiOutput;

use super::midi_out::{MidiOutMsg, MidiOutSettings};
use crate::domains::midi_from::plugin_track;
use crate::message::Message;

fn app_with_track() -> (super::App, TrackId) {
    let mut app = super::test_support::app();
    let track = plugin_track("Lead");
    let id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    (app, id)
}

fn output(app: &super::App, id: TrackId) -> Option<TrackMidiOutput> {
    app.state.find_track(id).and_then(|track| track.midi_output)
}

#[test]
fn a_track_output_is_one_undoable_edit() {
    let (mut app, id) = app_with_track();
    let wanted = Some(TrackMidiOutput::new(2, 9));

    let _ = app.update(Message::MidiOut(MidiOutMsg::SetTrackOutput(id, wanted)));

    assert_eq!(output(&app, id), wanted);
    assert!(app.state.project.dirty);
    let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
    assert_eq!(output(&app, id), None);
}

#[test]
fn choosing_the_current_output_is_not_an_edit() {
    let (mut app, id) = app_with_track();

    let _ = app.update(Message::MidiOut(MidiOutMsg::SetTrackOutput(id, None)));

    assert!(!app.state.project.dirty);
    assert!(!app.state.project.history.can_undo());
}

#[tokio::test]
async fn a_track_output_reopens_with_the_project() {
    let (mut app, id) = app_with_track();
    let wanted = Some(TrackMidiOutput::new(5, 0));
    let _ = app.update(Message::MidiOut(MidiOutMsg::SetTrackOutput(id, wanted)));
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("out.foniq");
    super::save_project_async(path.clone(), None, app.project_from_state())
        .await
        .unwrap();
    let loaded = super::load_project_async(path, foniq_core::constants::DEFAULT_SAMPLE_RATE)
        .await
        .unwrap();
    let mut reopened = super::test_support::app();

    reopened.rebuild_from_loaded_project(loaded);

    assert_eq!(output(&reopened, id), wanted);
}

#[test]
fn sync_choices_change_the_settings_and_the_slot_bits() {
    let mut app = super::test_support::app();

    let _ = app.update(Message::MidiOut(MidiOutMsg::SetClock(true)));
    let _ = app.update(Message::MidiOut(MidiOutMsg::SetTimeCode(Some(
        TimecodeRate::Fps25,
    ))));
    let _ = app.update(Message::MidiOut(MidiOutMsg::ToggleSyncSlot(3)));
    let _ = app.update(Message::MidiOut(MidiOutMsg::ToggleSyncSlot(99)));
    let _ = app.update(Message::MidiOut(MidiOutMsg::NudgeDelay(5000)));

    let settings = &app.midi_out.settings;
    assert!(settings.sync.clock);
    assert_eq!(settings.sync.mtc, Some(TimecodeRate::Fps25));
    assert_eq!(settings.sync_slots, 0b1000);
    assert_eq!(settings.delay_ms, super::midi_out::MAX_DELAY_MS);
}

#[test]
fn settings_from_an_older_file_default_and_round_trip() {
    let older: MidiOutSettings = serde_json::from_str("{}").unwrap();
    assert_eq!(older, MidiOutSettings::default());
    let mut settings = MidiOutSettings::default();
    settings.ports[1] = Some("Synth".into());
    settings.sync.transport = true;
    settings.sync_slots = 2;
    let text = serde_json::to_string(&settings).unwrap();
    assert_eq!(
        serde_json::from_str::<MidiOutSettings>(&text).unwrap(),
        settings
    );
}
