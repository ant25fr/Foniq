//! Clip launcher phase and ownership through prepared routing.

use super::*;
use crate::playback_source::{EngineClip, PreparedClipPlayback, PreparedPlaybackSource};
use foniq_core::id::ClipId;
use foniq_core::perform::MusicalBoundary;
use graph_test_support::{graph_engine, routing_channel};

fn clip(
    track_id: TrackId,
    request_id: u64,
    samples: &[f32],
    looping: bool,
) -> Box<PreparedClipPlayback> {
    let id = ClipId::new();
    Box::new(PreparedClipPlayback {
        track_id,
        clip_id: Some(id),
        request_id,
        length_samples: samples.len() as u64,
        looping,
        launch_mode: Default::default(),
        start_position: 0,
        source: Box::new(PreparedPlaybackSource::new(
            vec![EngineClip {
                gain_envelope: Default::default(),
                muted: false,
                tempo_rate: 1.0,
                follows_tempo: false,
                audition: false,
                id,
                audio: Arc::new(DecodedAudio {
                    channels: vec![samples.to_vec()],
                    sample_rate: 8,
                }),
                position: 0,
                source_offset: 0,
                start_marker: 0,
                duration: samples.len() as u64,
                loop_enabled: false,
                loop_start: 0,
                loop_end: 0,
                linear_gain: 1.0,
                fades: Default::default(),
                playback_direction: Default::default(),
                warp_markers: Default::default(),
            }],
            vec![],
            vec![],
        )),
    })
}
fn stop(track_id: TrackId) -> Box<PreparedClipPlayback> {
    Box::new(PreparedClipPlayback {
        track_id,
        clip_id: None,
        request_id: 99,
        length_samples: 1,
        looping: false,
        launch_mode: Default::default(),
        start_position: 0,
        source: Box::default(),
    })
}
fn setup() -> (
    AudioEngine,
    rtrb::Producer<EngineCommand>,
    rtrb::Consumer<EngineEvent>,
    TrackId,
    TrackId,
) {
    let a = TrackId::new();
    let b = TrackId::new();
    let (mut engine, mut commands, events) = graph_engine(&[
        routing_channel(a),
        routing_channel(b),
        routing_channel(TrackId::MASTER),
    ]);
    for command in [
        EngineCommand::SetSampleRate(8),
        EngineCommand::SetBpm(120.0),
        EngineCommand::add_track(a),
        EngineCommand::add_track(b),
    ] {
        commands.push(command).unwrap();
    }
    engine.process(&mut [], 1);
    (engine, commands, events, a, b)
}
#[allow(clippy::vec_box)]
fn launch(
    commands: &mut rtrb::Producer<EngineCommand>,
    clips: Vec<Box<PreparedClipPlayback>>,
    quantization: MusicalBoundary,
) {
    commands
        .push(EngineCommand::QueueClips {
            clips,
            quantization,
        })
        .unwrap();
}

fn legato(mut clip: Box<PreparedClipPlayback>) -> Box<PreparedClipPlayback> {
    clip.launch_mode = foniq_core::perform::ClipLaunchMode::Legato;
    clip
}

fn ramp(base: f32, len: usize) -> Vec<f32> {
    (0..len).map(|i| base + i as f32 * 0.01).collect()
}

fn assert_samples(output: &[f32], expected: &[f32]) {
    for (got, want) in output.iter().zip(expected) {
        assert!((got - want).abs() < 1e-5, "{output:?} != {expected:?}");
    }
}

fn at_end(mut clip: Box<PreparedClipPlayback>) -> Box<PreparedClipPlayback> {
    clip.launch_mode = foniq_core::perform::ClipLaunchMode::AtEnd;
    clip
}

#[path = "engine_clip_launcher_tests_launch_boundaries.rs"]
mod launch_boundaries;

#[path = "engine_clip_launcher_tests_recording_and_edits.rs"]
mod recording_and_edits;

#[path = "engine_clip_launcher_tests_legato_and_at_end.rs"]
mod legato_and_at_end;
