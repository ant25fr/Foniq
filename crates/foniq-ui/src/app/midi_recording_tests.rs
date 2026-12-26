//! A key played on an armed track ends up as a note of a clip.

use std::sync::Arc;
use std::time::Instant;

use foniq_audio_io::midi_input::MidiEvent;
use foniq_core::id::TrackId;
use foniq_core::midi::TrackKind;

use super::*;
use crate::state::ProjectTrack;

fn armed_app() -> (App, TrackId) {
    let mut app = super::super::test_support::app();
    let mut track = ProjectTrack::new(TrackId::new(), "Keys".into(), 0);
    track.kind = TrackKind::Midi;
    track.has_instrument = true;
    let id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    let _ = app.update(Message::ToggleMidiTrackArm(id));
    assert_eq!(app.state.midi_recording.armed, Some(id));
    (app, id)
}

#[test]
fn the_keyboards_play_the_armed_track_over_the_selected_one() {
    let (mut app, armed) = armed_app();
    let mut other = ProjectTrack::new(TrackId::new(), "Pad".into(), 1);
    other.kind = TrackKind::Midi;
    other.has_instrument = true;
    let other_id = other.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(other);
    app.state.arrangement.selected_track = Some(other_id);
    assert_eq!(
        super::super::midi_input::configured_target(&app.state),
        Some(armed)
    );
    let _ = app.update(Message::ToggleMidiTrackArm(armed));
    assert_eq!(
        super::super::midi_input::configured_target(&app.state),
        Some(other_id)
    );
}

#[test]
fn a_recorded_key_lands_as_one_undoable_clip() {
    let (mut app, track) = armed_app();
    assert!(app.state.midi_recording.begin(0.0, None));
    let beat = app.state.transport.samples_per_beat() as u64;
    for (event, at) in [
        (
            MidiEvent::NoteOn {
                pitch: 60,
                velocity: 100,
            },
            2 * beat,
        ),
        (MidiEvent::NoteOff { pitch: 60 }, 3 * beat),
    ] {
        app.take_played_keys(
            |keys, engine| keys.play(0, event, Some(track), engine),
            Instant::now(),
        );
        // Tokens count up from one.
        let token = if at == 2 * beat { 1 } else { 2 };
        app.place_recorded_key(token, at);
    }
    app.state.transport.position_samples = 4 * beat;
    app.stop_midi_recording();
    app.settle_midi_recording(Instant::now());

    let clips = &app.state.arrange_content(track).unwrap().note_clips;
    assert_eq!(clips.len(), 1);
    let note = &clips[0].notes[0];
    let start = clips[0].position_beats + note.start_beat;
    // A little before the stamp, by the output's delay.
    assert!((1.8..=2.0).contains(&start), "{start}");
    assert_eq!(note.pitch, 60);
    assert!(app.state.project.dirty);
    assert!(app.state.project.history.can_undo());
}

#[test]
fn keys_let_go_during_a_count_in_stay_out_of_the_take() {
    // Over a loop, where an early key could pass for the end of a pass.
    for loop_region in [None, Some((4.0, 8.0))] {
        let (mut app, track) = armed_app();
        let take = &mut app.state.midi_recording;
        assert!(take.begin(4.0, loop_region));
        take.wait_for_count_in();
        let mut key = |pitch, velocity, at| {
            let token = take.expect(track, pitch, velocity, 0.1).unwrap();
            take.stamped(token, at);
        };
        // Struck and let go while the song stood at the start.
        key(60, Some(100), 4.0);
        key(60, None, 4.0);
        // Held into the take, and played inside it.
        key(62, Some(100), 4.0);
        key(62, None, 5.1);
        key(64, Some(100), 6.1);
        key(64, None, 7.1);
        let now = Instant::now();
        take.stop(7.5, now);
        let landing = take.finish(now, None).unwrap().unwrap();

        let notes: Vec<_> = landing
            .notes
            .iter()
            .map(|note| (note.pitch, note.start_beat))
            .collect();
        assert_eq!(landing.position_beats, 4.0, "{loop_region:?}");
        assert_eq!(notes, [(62, 0.0), (64, 2.0)], "{loop_region:?}");
    }
}

#[test]
fn a_take_from_stopped_plays_behind_the_count_in_chosen() {
    let (mut app, _) = armed_app();
    let _ = app.update(Message::SetRecordCountIn(3));
    assert_eq!(app.state.record_count_in, 0, "not a length offered");
    let _ = app.update(Message::SetRecordCountIn(2));
    assert_eq!(app.state.record_count_in, 2);
    app.state.view.workspace = crate::state::Workspace::Arrange;
    app.state.audio_stream_health = crate::state::AudioStreamHealth::Running;
    let (commands, _sent) = rtrb::RingBuffer::new(64);
    let (transport, mut played) = foniq_engine::transport_ring::transport_ring();
    app.cmd_tx = crate::domains::EngineCommandQueue::new(commands, transport);

    let _ = app.toggle_recording();

    let commands: Vec<_> = std::iter::from_fn(|| played.pop().ok()).collect();
    assert!(
        commands
            .iter()
            .any(|sent| matches!(sent.command(), EngineCommand::PlayWithCountIn { bars: 2 })),
        "the song is started behind two bars"
    );
    assert!(!commands
        .iter()
        .any(|sent| matches!(sent.command(), EngineCommand::Play)));
}

#[test]
fn perform_does_not_play_during_an_arrange_take() {
    let (mut app, _) = armed_app();
    assert!(app.state.midi_recording.begin(0.0, None));
    app.state.view.workspace = crate::state::Workspace::Perform;

    let _ = app.update(Message::Transport(TransportMsg::Play));

    assert!(!app.state.perform.clip_editor.running);
    assert_eq!(
        app.state.status_text,
        "Stop recording before playing Perform"
    );
}

#[test]
fn a_deleted_track_takes_its_arm_with_it() {
    let (mut app, track) = armed_app();
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .retain(|other| other.id != track);
    app.settle_midi_recording(Instant::now());
    assert_eq!(app.state.midi_recording.armed, None);
}

#[test]
fn the_lead_counts_the_output_s_hold() {
    // Two periods and a half of 480 frames at 48 kHz are 25 ms.
    let lead = lead(Duration::from_millis(5), 480, 2, 48_000);
    assert_eq!(lead.as_millis(), 30);
}

#[test]
fn the_q_button_quantizes_the_next_take_on_its_grid() {
    use crate::domains::midi_recording::RecordGrid;

    let (mut app, track) = armed_app();
    let _ = app.update(Message::ToggleRecordQuantize);
    let _ = app.update(Message::SetRecordGrid(RecordGrid::Quarter));
    assert!(app.state.record_quantize);
    assert!(app.state.midi_recording.begin(0.0, None));
    let beat = app.state.transport.samples_per_beat() as u64;
    for (token, event, at) in [
        (
            1,
            MidiEvent::NoteOn {
                pitch: 60,
                velocity: 100,
            },
            2 * beat + beat / 5,
        ),
        (2, MidiEvent::NoteOff { pitch: 60 }, 3 * beat),
    ] {
        app.take_played_keys(
            |keys, engine| keys.play(0, event, Some(track), engine),
            Instant::now(),
        );
        app.place_recorded_key(token, at);
    }
    app.state.transport.position_samples = 4 * beat;
    app.stop_midi_recording();
    app.settle_midi_recording(Instant::now());
    let clip = &app.state.arrange_content(track).unwrap().note_clips[0];
    assert_eq!(clip.position_beats + clip.notes[0].start_beat, 2.0);
}

#[test]
fn overdub_leaves_a_muted_clip_s_notes_out_of_the_take() {
    let (mut app, track) = armed_app();
    app.state.record_overdub = true;
    let note = |pitch| foniq_core::midi::MidiNote {
        play: Default::default(),
        pitch,
        velocity: 100,
        start_beat: 0.0,
        duration_beats: 1.0,
    };
    let landing = |pitch| crate::domains::midi_recording::Landing {
        controllers: Default::default(),
        track,
        position_beats: 0.0,
        duration_beats: 4.0,
        notes: vec![note(pitch)],
    };
    app.land_midi_take(landing(48));
    app.state.arrange_content_mut(track).note_clips[0].muted = true;

    app.land_midi_take(landing(60));

    let clips = &app.state.arrange_content(track).unwrap().note_clips;
    let heard: Vec<u8> = clips
        .iter()
        .filter(|clip| !clip.muted)
        .flat_map(|clip| clip.notes.iter().map(|note| note.pitch))
        .collect();
    assert_eq!(heard, [60]);
}

#[test]
fn a_drum_struck_is_the_one_its_card_shows() {
    use foniq_core::id::TrackId;
    use foniq_core::midi::{InstrumentKind, TrackKind};

    let mut app = super::super::test_support::app();
    let mut track = crate::state::ProjectTrack::new(TrackId::new(), "Drums".into(), 2);
    track.kind = TrackKind::Midi;
    let id = track.id;
    std::sync::Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    let _ = app.update(crate::message::Message::Devices(
        crate::domains::devices::DevicesMsg::SetTrackInstrument(id, InstrumentKind::AnalogDrums),
    ));
    let shown = |app: &super::App| {
        let panel = app.instrument_panels.get(&id).cloned().unwrap_or_default();
        (panel.page, panel.drum)
    };
    // The open hat, on the Hats tab; a release or another note changes nothing.
    app.show_played_drum(id, 46, Some(100));
    assert_eq!(shown(&app), (3, 4));
    app.show_played_drum(id, 36, None);
    app.show_played_drum(id, 60, Some(100));
    assert_eq!(shown(&app), (3, 4));
    app.show_played_drum(id, 36, Some(100));
    assert_eq!(shown(&app), (0, 0));
}
