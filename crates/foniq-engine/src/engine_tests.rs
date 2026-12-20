//! Engine unit tests (rendering, transport, looping, metering).

use super::*;
use crate::events::{TrackMeterEvent, TrackNoteActivityEvent};
use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::id::{ClipId, EffectId, TrackId};
use foniq_core::routing::RoutingChannel;
use graph_test_support::{graph_engine, routing_channel, routing_effect, routing_plan};

/// Helper to create a simple stereo decoded audio with a known pattern.
fn make_test_audio(frames: usize) -> Arc<DecodedAudio> {
    let left: Vec<f32> = (0..frames).map(|i| (i as f32) / (frames as f32)).collect();
    let right: Vec<f32> = (0..frames)
        .map(|i| -((i as f32) / (frames as f32)))
        .collect();
    Arc::new(DecodedAudio {
        channels: vec![left, right],
        sample_rate: 44_100,
    })
}

fn make_constant_audio(frames: usize, value: f32) -> Arc<DecodedAudio> {
    Arc::new(DecodedAudio {
        channels: vec![vec![value; frames], vec![value; frames]],
        sample_rate: 44_100,
    })
}

fn start_audition(audio: Arc<DecodedAudio>) -> EngineCommand {
    EngineCommand::StartAudition {
        audio,
        start: AuditionStart::Immediate,
        looped: false,
    }
}

fn add_unity_clip(
    commands: &mut Producer<EngineCommand>,
    track_id: TrackId,
    audio: Arc<DecodedAudio>,
) {
    let duration = audio.num_frames() as u64;
    commands.push(EngineCommand::add_track(track_id)).unwrap();
    // Isolate sample addressing from the track's equal-power centre pan.
    commands
        .push(EngineCommand::SetTrackGain(
            track_id,
            std::f32::consts::SQRT_2,
        ))
        .unwrap();
    commands
        .push(EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: crate::clip_insertion::PreparedClipInsertion::new(),
            track_id,
            clip_id: ClipId::new(),
            audio,
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        })
        .unwrap();
}

fn rms(buf: &[f32]) -> f32 {
    (buf.iter().map(|s| s * s).sum::<f32>() / buf.len() as f32).sqrt()
}

fn constant_clip_track(
    cmd_tx: &mut rtrb::Producer<EngineCommand>,
    frames: usize,
) -> (TrackId, ClipId) {
    let tid = TrackId::new();
    let cid = ClipId::new();
    cmd_tx.push(EngineCommand::add_track(tid)).unwrap();
    cmd_tx
        .push(EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: crate::clip_insertion::PreparedClipInsertion::new(),
            track_id: tid,
            clip_id: cid,
            audio: make_constant_audio(frames, 0.5),
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration: frames as u64,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        })
        .unwrap();
    (tid, cid)
}

/// One track sending to one bus; block of constant audio.
fn engine_with_send(send: f32) -> (AudioEngine, rtrb::Producer<EngineCommand>, TrackId, TrackId) {
    let tid = TrackId::new();
    let bus = TrackId::new();
    let (mut engine, mut cmd_tx, _event_rx) = graph_engine(&[
        RoutingChannel {
            sends: vec![bus],
            ..routing_channel(tid)
        },
        RoutingChannel {
            is_bus: true,
            ..routing_channel(bus)
        },
        routing_channel(TrackId::MASTER),
    ]);
    cmd_tx.push(EngineCommand::add_track(tid)).unwrap();
    cmd_tx
        .push(EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: crate::clip_insertion::PreparedClipInsertion::new(),
            track_id: tid,
            clip_id: ClipId::new(),
            audio: make_constant_audio(50_000, 0.5),
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration: 50_000,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        })
        .unwrap();
    cmd_tx.push(EngineCommand::add_bus(bus)).unwrap();
    cmd_tx
        .push(EngineCommand::SetSend {
            track_id: tid,
            bus_id: bus,
            amount: send,
        })
        .unwrap();
    cmd_tx.push(EngineCommand::Play).unwrap();
    // Drain the setup commands with one silent-prep block.
    let mut buf = vec![0.0f32; 16];
    engine.process(&mut buf, 2);
    (engine, cmd_tx, tid, bus)
}

#[path = "engine_tests_transport_and_tracks.rs"]
mod transport_and_tracks;

#[path = "engine_tests_audition_and_notes.rs"]
mod audition_and_notes;

#[path = "engine_tests_capture_and_automation.rs"]
mod capture_and_automation;

#[path = "engine_tests_mixing_and_sends.rs"]
mod mixing_and_sends;

#[path = "engine_tests_channel_strip.rs"]
mod channel_strip;
