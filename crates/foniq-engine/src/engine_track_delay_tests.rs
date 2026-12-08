//! Track Delay in live playback: the strip sounds later, nothing else moves.

use super::*;
use crate::clip_insertion::PreparedClipInsertion;
use crate::transport_ring::TransportSender;
use graph_test_support::{constant_clip, graph_engine, routing_channel};

const BLOCK: usize = 256;

struct Playing {
    engine: AudioEngine,
    commands: Producer<EngineCommand>,
    _events: Consumer<EngineEvent>,
    transport: TransportSender,
    track_id: TrackId,
}

impl Playing {
    fn new(delay_ms: f32) -> Self {
        let track_id = TrackId::new();
        let (mut engine, commands, events) =
            graph_engine(&[routing_channel(track_id), routing_channel(TrackId::MASTER)]);
        let transport = engine.take_transport_sender().unwrap();
        let mut playing = Self {
            engine,
            commands,
            _events: events,
            transport,
            track_id,
        };
        playing.send(EngineCommand::add_track(track_id));
        playing.send(EngineCommand::SetTrackDelay(track_id, delay_ms));
        let clip = constant_clip(20_000, 0.25);
        playing.send(EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: PreparedClipInsertion::new(),
            track_id,
            clip_id: clip.id,
            audio: clip.audio,
            position: clip.position,
            source_offset: clip.source_offset,
            start_marker: clip.start_marker,
            duration: clip.duration,
            loop_enabled: clip.loop_enabled,
            loop_start: clip.loop_start,
            loop_end: clip.loop_end,
            linear_gain: clip.linear_gain,
            fades: clip.fades,
            playback_direction: clip.playback_direction,
            warp_markers: clip.warp_markers,
        });
        playing
    }

    fn send(&mut self, command: EngineCommand) {
        self.transport.record_main_command(&command);
        assert!(self.commands.push(command).is_ok());
    }

    /// The first frame, over a few callbacks, whose left sample is audible.
    fn first_audible_frame(&mut self) -> Option<usize> {
        let play = self.transport.stamp(EngineCommand::Play);
        assert!(self.transport.push(play).is_ok());
        let mut heard = Vec::new();
        for _ in 0..8 {
            let mut block = [0.0f32; BLOCK * 2];
            self.engine
                .process_block(AudioProcessBlock::new(&mut block, 2));
            heard.extend(block.iter().step_by(2).copied());
        }
        assert!(heard.iter().all(|sample| sample.is_finite()));
        heard.iter().position(|sample| sample.abs() > 1.0e-4)
    }
}

#[test]
fn the_strip_sounds_the_asked_number_of_milliseconds_later() {
    let straight = Playing::new(0.0).first_audible_frame().unwrap();
    let mut late = Playing::new(5.0);
    let later = late.first_audible_frame().unwrap();
    // 5 ms at 44.1 kHz, rounded to a frame.
    assert_eq!(later - straight, 221);
}

#[test]
fn a_delay_taken_off_again_restores_the_straight_timing() {
    let mut playing = Playing::new(5.0);
    playing.send(EngineCommand::SetTrackDelay(playing.track_id, 0.0));
    let straight = Playing::new(0.0).first_audible_frame().unwrap();
    assert_eq!(playing.first_audible_frame().unwrap(), straight);
}
