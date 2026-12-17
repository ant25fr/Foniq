//! Play right after a Capture, or right after undoing one, starts in the next callback.

use super::*;
use crate::domains::perform::capture::{CaptureAction, CaptureMsg};
use crate::domains::project::ProjectMsg;
use crate::state::{ProjectTrack, UiNoteClip};
use foniq_core::id::TrackId;
use foniq_core::midi::MidiNote;
use foniq_engine::engine::{AudioEngine, AudioProcessBlock};

const SAMPLES_PER_BEAT: u64 = 22_050;

fn note_clip(position_beats: f64) -> UiNoteClip {
    UiNoteClip {
        name: "Groove".into(),
        notes: (0..8)
            .map(|step| MidiNote {
                play: Default::default(),
                pitch: 36,
                velocity: 100,
                start_beat: f64::from(step) * 0.5,
                duration_beats: 0.25,
            })
            .collect(),
        ..UiNoteClip::test_clip(position_beats, 4.0)
    }
}

fn callback(engine: &mut AudioEngine) {
    engine.process_block(AudioProcessBlock::new(&mut [0.0; 512], 2));
}

/// Two tracks, the first with arranged notes, both running in a real engine.
fn project() -> (App, AudioEngine, [TrackId; 2]) {
    let mut app = super::test_support::app();
    let (mut engine, commands, events) = AudioEngine::new();
    app.cmd_tx =
        crate::domains::EngineCommandQueue::new(commands, engine.take_transport_sender().unwrap());
    app.event_rx = Some(events);
    let tracks = [TrackId::new(), TrackId::new()];
    for (index, track_id) in tracks.into_iter().enumerate() {
        let track = ProjectTrack::new(track_id, format!("Track {index}"), index as u8);
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
    }
    Arc::make_mut(&mut app.state.arrangement.timeline)
        .ensure(tracks[0])
        .note_clips
        .extend([8.0, 12.0, 16.0, 20.0].map(note_clip));
    for track in app.state.project_tracks.tracks.clone() {
        app.replay_track_to_engine(&track);
    }
    settle(&mut app, &mut engine);
    (app, engine, tracks)
}

/// Serves every storage request the way the UI tick does until the engine
/// has taken all queued content.
fn settle(app: &mut App, engine: &mut AudioEngine) {
    for _ in 0..256 {
        callback(engine);
        app.poll_engine_events();
    }
}

/// A Capture of one Section pass in which the user muted the second track.
fn capture_with_a_perform_mute(app: &mut App, tracks: [TrackId; 2]) {
    let mut section = crate::domains::perform::capture::test_sources::row(0);
    section.length_beats = 4.0;
    for track_id in tracks {
        Arc::make_mut(&mut section.timeline)
            .ensure(track_id)
            .note_clips
            .push(note_clip(0.0));
    }
    let _ = app.state.perform.capture.update(CaptureMsg::Toggle);
    let _ = app.apply_capture_action(CaptureAction::Start);
    let capture = &mut app.state.perform.capture;
    capture.start(0);
    crate::domains::perform::capture::test_sources::play(capture, &section, 0);
    capture.track_mute_changed(tracks[1], true, SAMPLES_PER_BEAT);
    let completed = capture.finish(4 * SAMPLES_PER_BEAT);
    app.finish_performance_capture(completed);
}

#[test]
fn play_right_after_a_capture_with_perform_mutes_starts_in_the_next_callback() {
    let (mut app, mut engine, tracks) = project();

    capture_with_a_perform_mute(&mut app, tracks);
    app.send_command(EngineCommand::Play);
    callback(&mut engine);

    assert!(
        engine.transport().is_playing(),
        "Play must not wait for the Capture's clips to reach the engine"
    );
}

#[test]
fn play_right_after_undoing_a_capture_starts_in_the_next_callback() {
    let (mut app, mut engine, tracks) = project();
    capture_with_a_perform_mute(&mut app, tracks);
    settle(&mut app, &mut engine);

    let _ = app.update_and_refresh_clips(Message::Project(ProjectMsg::Undo));
    app.send_command(EngineCommand::Play);
    callback(&mut engine);

    assert!(
        engine.transport().is_playing(),
        "Play must not wait for the undone project to reach the engine"
    );
}

#[test]
fn an_undo_keeps_a_lane_taken_back_by_hand_out_of_the_engine() {
    use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};

    let (mut app, mut engine, tracks) = project();
    let mut lane = AutomationLane::new(AutomationTarget::TrackGain);
    lane.insert_point(AutomationPoint {
        beat: 0.0,
        value: 0.0,
        curve: 0.0,
    });
    Arc::make_mut(&mut app.state.arrangement.timeline)
        .ensure(tracks[0])
        .automation
        .push(lane.clone());
    app.send_command(EngineCommand::SetAutomationLane {
        track_id: tracks[0],
        insertion: foniq_engine::clip_insertion::PreparedAutomationLaneInsertion::new(lane),
    });
    Arc::make_mut(&mut app.state.project_tracks).tracks[0].kind = foniq_core::midi::TrackKind::Midi;
    settle(&mut app, &mut engine);
    let _ = app.update_and_refresh_clips(Message::Devices(
        crate::domains::devices::DevicesMsg::SetTrackInstrument(
            tracks[0],
            foniq_core::midi::InstrumentKind::SubtractiveSynth,
        ),
    ));
    settle(&mut app, &mut engine);
    let _ = app.update_and_refresh_clips(Message::Arrangement(
        crate::domains::arrangement::ArrangementMsg::SetTrackGain(tracks[0], 0.9),
    ));
    let _ = app.update_and_refresh_clips(Message::Arrangement(
        crate::domains::arrangement::ArrangementMsg::AddTrack,
    ));
    settle(&mut app, &mut engine);

    let _ = app.update_and_refresh_clips(Message::Project(ProjectMsg::Undo));
    let start = (8.0 * app.state.transport.samples_per_beat()) as u64;
    app.send_command(EngineCommand::Seek(start));
    app.send_command(EngineCommand::Play);
    let mut peak = 0.0f32;
    for _ in 0..256 {
        let mut block = [0.0f32; 512];
        engine.process_block(AudioProcessBlock::new(&mut block, 2));
        app.poll_engine_events();
        peak = block
            .iter()
            .fold(peak, |peak, sample| peak.max(sample.abs()));
    }
    // The lane draws silence; the Producer took the fader back from it.
    assert!(peak > 0.01, "{peak}");
}
