//! MIDI to hardware: the notes of a track with a port, the clock and the
//! transport messages, what a stop or a change of port leaves behind.

use super::*;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::{InstrumentKind, MidiNote};
use foniq_core::midi_expression::{ControllerEvent, MidiExpression};
use foniq_core::midi_sync::{SyncSettings, TimecodeRate};
use foniq_core::track::TrackMidiOutput;
use graph_test_support::{graph_engine, routing_channel};

const BLOCK: usize = 512;

struct Rig {
    engine: AudioEngine,
    commands: rtrb::Producer<EngineCommand>,
    out: crate::midi_out::MidiOutReceiver,
    track: TrackId,
    buffer: Vec<f32>,
}

impl Rig {
    /// One MIDI track with a built-in instrument and one note of
    /// `beats` beats at pitch 60, velocity 100, at the start.
    fn new(beats: f64) -> Self {
        Self::with_controllers(beats, Vec::new())
    }

    /// The same, with `controllers` written in the clip.
    fn with_controllers(beats: f64, controllers: Vec<ControllerEvent>) -> Self {
        let track = TrackId::new();
        let (mut engine, mut commands, _events) =
            graph_engine(&[routing_channel(track), routing_channel(TrackId::MASTER)]);
        let out = engine.take_midi_out_receiver().expect("the ring is there");
        let clip = ClipId::new();
        commands.push(EngineCommand::SetSampleRate(48_000)).unwrap();
        commands.push(EngineCommand::add_track(track)).unwrap();
        commands
            .push(EngineCommand::SetInstrument {
                track_id: track,
                instrument: foniq_instruments::create_instrument(
                    InstrumentKind::SubtractiveSynth,
                    48_000.0,
                ),
            })
            .unwrap();
        commands
            .push(EngineCommand::AddNoteClip {
                track_id: track,
                insertion: crate::clip_insertion::PreparedNoteClipInsertion::new(
                    clip,
                    0.0,
                    8.0,
                    0.0,
                    false,
                    0.0,
                    0.0,
                    foniq_core::perform::GrooveGrid::Off,
                )
                .with_controllers(controllers),
            })
            .unwrap();
        commands
            .push(EngineCommand::AddNote {
                track_id: track,
                clip_id: clip,
                insertion: crate::clip_insertion::PreparedNoteInsertion::new(MidiNote {
                    pitch: 60,
                    velocity: 100,
                    start_beat: 0.0,
                    duration_beats: beats,
                    play: Default::default(),
                }),
            })
            .unwrap();
        let mut rig = Self {
            engine,
            commands,
            out,
            track,
            buffer: vec![0.0; BLOCK * 2],
        };
        // The first block takes in the content; a Play sent before it is lost.
        rig.run(1);
        rig
    }

    fn send(&mut self, command: EngineCommand) {
        self.commands.push(command).unwrap();
    }

    fn run(&mut self, blocks: usize) {
        for _ in 0..blocks {
            self.engine.process(&mut self.buffer, 2);
        }
    }

    /// Everything written so far: `(slot, bytes)`.
    fn heard(&mut self) -> Vec<(u8, Vec<u8>)> {
        let mut all = Vec::new();
        while let Ok(message) = self.out.pop() {
            all.push((message.slot, message.bytes().to_vec()));
        }
        all
    }
}

fn clock_and_transport(slots: u8) -> EngineCommand {
    EngineCommand::SetMidiSync {
        settings: SyncSettings {
            clock: true,
            transport: true,
            ..SyncSettings::default()
        },
        slots,
    }
}

#[test]
fn a_track_with_a_port_sends_its_notes_to_it_on_its_channel() {
    let mut rig = Rig::new(1.0);
    let track = rig.track;
    rig.send(EngineCommand::SetTrackMidiOutput(
        track,
        Some(TrackMidiOutput::new(3, 4)),
    ));
    rig.send(EngineCommand::Play);
    // One beat at 120 bpm is 24 000 samples: 47 blocks, then some.
    rig.run(52);
    let heard = rig.heard();
    assert_eq!(heard.first(), Some(&(3, vec![0x94, 60, 100])), "{heard:?}");
    assert!(
        heard.contains(&(3, vec![0x84, 60, 0])),
        "the note ends with the clip note: {heard:?}"
    );
    assert!(heard.iter().all(|(slot, _)| *slot == 3));
}

#[test]
fn a_track_without_a_port_and_a_project_without_sync_send_nothing() {
    let mut rig = Rig::new(1.0);
    rig.send(EngineCommand::Play);
    rig.run(52);
    assert!(rig.heard().is_empty());
}

#[test]
fn a_stop_ends_the_notes_the_hardware_holds() {
    let mut rig = Rig::new(8.0);
    let track = rig.track;
    rig.send(EngineCommand::SetTrackMidiOutput(
        track,
        Some(TrackMidiOutput::new(0, 0)),
    ));
    rig.send(EngineCommand::Play);
    rig.run(4);
    assert!(rig.heard().contains(&(0, vec![0x90, 60, 100])));
    rig.send(EngineCommand::Stop);
    rig.run(2);
    let heard = rig.heard();
    assert!(heard.contains(&(0, vec![0x80, 60, 0])), "{heard:?}");
    assert!(
        heard.contains(&(0, vec![0xB0, 123, 0])),
        "all notes off: {heard:?}"
    );
}

#[test]
fn moving_a_track_to_another_port_ends_what_the_old_one_holds() {
    let mut rig = Rig::new(8.0);
    let track = rig.track;
    rig.send(EngineCommand::SetTrackMidiOutput(
        track,
        Some(TrackMidiOutput::new(1, 2)),
    ));
    rig.send(EngineCommand::Play);
    rig.run(4);
    rig.heard();
    rig.send(EngineCommand::SetTrackMidiOutput(track, None));
    rig.run(1);
    let heard = rig.heard();
    assert!(heard.contains(&(1, vec![0x82, 60, 0])), "{heard:?}");
}

#[test]
fn clock_is_preceded_by_start_and_goes_only_to_the_chosen_slots() {
    let mut rig = Rig::new(1.0);
    rig.send(clock_and_transport(0b0000_0110));
    rig.send(EngineCommand::Play);
    // 4 beats at 120 bpm: 96 000 samples, 187.5 blocks.
    rig.run(190);
    let heard = rig.heard();
    let on_slot = |slot: u8| -> Vec<&Vec<u8>> {
        heard
            .iter()
            .filter(|(s, _)| *s == slot)
            .map(|(_, bytes)| bytes)
            .collect()
    };
    assert!(on_slot(0).is_empty() && on_slot(3).is_empty());
    for slot in [1, 2] {
        let messages = on_slot(slot);
        assert_eq!(messages[0], &vec![0xFA], "slot {slot} starts first");
        let clocks = messages.iter().filter(|m| ***m == vec![0xF8]).count();
        assert!(
            (96..=98).contains(&clocks),
            "{clocks} pulses on slot {slot}"
        );
    }
}

#[test]
fn stopping_the_transport_says_stop_and_the_clock_ends() {
    let mut rig = Rig::new(1.0);
    rig.send(clock_and_transport(1));
    rig.send(EngineCommand::Play);
    rig.run(10);
    rig.heard();
    rig.send(EngineCommand::Stop);
    rig.run(1);
    let after_stop = rig.heard();
    assert!(after_stop.contains(&(0, vec![0xFC])), "{after_stop:?}");
    rig.run(20);
    assert!(rig.heard().is_empty(), "nothing is sent while stopped");
}

#[test]
fn time_code_sends_a_full_frame_and_quarter_frames() {
    let mut rig = Rig::new(1.0);
    rig.send(EngineCommand::SetMidiSync {
        settings: SyncSettings {
            mtc: Some(TimecodeRate::Fps25),
            ..SyncSettings::default()
        },
        slots: 1,
    });
    rig.send(EngineCommand::Play);
    rig.run(100);
    let heard = rig.heard();
    assert_eq!(heard[0].1[..5], [0xF0, 0x7F, 0x7F, 0x01, 0x01], "{heard:?}");
    let pieces = heard.iter().filter(|(_, b)| b[0] == 0xF1).count();
    // 100 blocks of 512 samples at 48 kHz: 1.0667 s, 100 pieces a second.
    assert!((104..=108).contains(&pieces), "{pieces} quarter frames");
}

#[test]
fn a_silent_project_writes_nothing_even_while_playing() {
    let mut rig = Rig::new(1.0);
    rig.send(EngineCommand::Play);
    rig.run(20);
    assert!(rig.heard().is_empty());
    assert_eq!(rig.engine.midi_out_dropped(), 0);
}

#[test]
fn a_count_in_sends_nothing_and_the_start_comes_with_the_take() {
    let mut rig = Rig::new(1.0);
    rig.send(clock_and_transport(1));
    // One bar at 120 bpm: 96 000 samples, 187.5 blocks.
    rig.send(EngineCommand::PlayWithCountIn { bars: 1 });
    rig.run(180);
    assert!(
        rig.heard().is_empty(),
        "no Start and no pulse while the count-in holds the transport"
    );
    // The take begins inside the next dozen blocks: Start first, once, then
    // the clock, and nothing of the count-in is counted as playing.
    rig.run(12);
    let heard = rig.heard();
    assert_eq!(heard.first(), Some(&(0, vec![0xFA])), "{heard:?}");
    assert_eq!(
        heard
            .iter()
            .filter(|(_, bytes)| *bytes == vec![0xFA])
            .count(),
        1
    );
    assert!(heard.iter().any(|(_, bytes)| *bytes == vec![0xF8]));
}

#[test]
fn the_wheels_and_aftertouch_of_a_clip_go_to_the_port_and_back_to_rest() {
    let at_start = |expression| ControllerEvent {
        beat: 0.0,
        expression,
    };
    let mut rig = Rig::with_controllers(
        8.0,
        vec![
            at_start(MidiExpression::PitchBend(4096)),
            at_start(MidiExpression::ModWheel(70)),
            at_start(MidiExpression::Pressure(30)),
        ],
    );
    let track = rig.track;
    rig.send(EngineCommand::SetTrackMidiOutput(
        track,
        Some(TrackMidiOutput::new(0, 2)),
    ));
    rig.send(EngineCommand::Play);
    rig.run(4);
    let heard: Vec<_> = rig.heard().into_iter().map(|(_, bytes)| bytes).collect();
    let wanted = [vec![0xE2, 0, 96], vec![0xB2, 1, 70], vec![0xD2, 30]];
    for message in &wanted {
        assert_eq!(
            heard.iter().filter(|sent| *sent == message).count(),
            1,
            "{heard:?}"
        );
    }
    // The bend is there before the note it bends.
    let place = |message: &[u8]| heard.iter().position(|sent| sent == message);
    assert!(place(&[0xE2, 0, 96]) < place(&[0x92, 60, 100]), "{heard:?}");

    rig.send(EngineCommand::Stop);
    rig.run(2);
    let heard: Vec<_> = rig.heard().into_iter().map(|(_, bytes)| bytes).collect();
    for message in [vec![0xE2, 0, 64], vec![0xB2, 1, 0], vec![0xD2, 0]] {
        assert!(heard.contains(&message), "{heard:?}");
    }
}

#[test]
fn a_track_removed_lets_go_of_what_the_hardware_holds() {
    let mut rig = Rig::with_controllers(
        8.0,
        vec![ControllerEvent {
            beat: 0.0,
            expression: MidiExpression::ModWheel(70),
        }],
    );
    let track = rig.track;
    rig.send(EngineCommand::SetTrackMidiOutput(
        track,
        Some(TrackMidiOutput::new(0, 0)),
    ));
    rig.send(EngineCommand::Play);
    rig.run(4);
    rig.heard();
    rig.send(EngineCommand::RemoveTrack(track));
    rig.run(1);
    let heard = rig.heard();
    assert!(heard.contains(&(0, vec![0x80, 60, 0])), "{heard:?}");
    assert!(heard.contains(&(0, vec![0xB0, 1, 0])), "{heard:?}");
}
