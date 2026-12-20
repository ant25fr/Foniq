//! Clip packets retain every source owner across bounded event backpressure.

use super::*;
use crate::playback_source::{EngineClip, PreparedClipPlayback, PreparedPlaybackSource};
use foniq_core::{id::ClipId, perform::MusicalBoundary};

fn clip(track_id: TrackId, request_id: u64) -> Box<PreparedClipPlayback> {
    let id = ClipId::new();
    Box::new(PreparedClipPlayback {
        track_id,
        clip_id: Some(id),
        request_id,
        length_samples: 100,
        looping: true,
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
                    channels: vec![vec![0.1; 100]],
                    sample_rate: 8,
                }),
                position: 0,
                source_offset: 0,
                start_marker: 0,
                duration: 100,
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

#[allow(clippy::vec_box)]
fn queue(
    engine: &mut AudioEngine,
    commands: &mut Producer<EngineCommand>,
    clips: Vec<Box<PreparedClipPlayback>>,
    quantization: MusicalBoundary,
) {
    while engine.event_tx.push(EngineEvent::PlaybackStarted).is_ok() {}
    commands
        .push(EngineCommand::QueueClips {
            clips,
            quantization,
        })
        .unwrap();
}

/// Runs `engine` in blocks until it reports `count` Clips taking over, and
/// returns each one's track and position.
fn transitions(
    engine: &mut AudioEngine,
    events: &mut rtrb::Consumer<EngineEvent>,
    count: usize,
) -> Vec<(TrackId, u64)> {
    let mut seen = Vec::new();
    let mut output = [0.0; 14];
    for _ in 0..2_000 {
        assert_eq!(
            crate::retirement::tests::allocations(|| engine.process(&mut output, 2)),
            (0, 0)
        );
        while let Ok(event) = events.pop() {
            if let EngineEvent::ClipTransitioned {
                track_id,
                effective_at_samples,
                ..
            } = event
            {
                seen.push((track_id, effective_at_samples));
            }
        }
        if seen.len() >= count {
            break;
        }
    }
    seen
}

fn two_playing_tracks() -> (
    AudioEngine,
    Producer<EngineCommand>,
    rtrb::Consumer<EngineEvent>,
    [TrackId; 2],
) {
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    let tracks = [TrackId::new(), TrackId::new()];
    commands.push(EngineCommand::SetSampleRate(100)).unwrap();
    commands.push(EngineCommand::SetBpm(60.0)).unwrap();
    for track in tracks {
        commands.push(EngineCommand::add_track(track)).unwrap();
    }
    commands
        .push(EngineCommand::QueueClips {
            clips: vec![clip(tracks[0], 1), clip(tracks[1], 2)],
            quantization: MusicalBoundary::Immediate,
        })
        .unwrap();
    assert_eq!(transitions(&mut engine, &mut events, 2).len(), 2);
    (engine, commands, events, tracks)
}

fn delayed_engine() -> (AudioEngine, Consumer<EngineEvent>, TrackId) {
    use foniq_core::routing::*;
    let (mut engine, _, events) = AudioEngine::new();
    let id = TrackId::new();
    let effect = foniq_core::id::EffectId::new();
    let mut track = EngineTrack::new(id);
    track.effects.push(EffectSlot {
        levels: Default::default(),
        id: effect,
        effect: Box::new(crate::test_support::DelayProbe::new(137)),
        bypass: false,
    });
    engine.tracks.push(Box::new(track));
    let channels = [
        RoutingChannel {
            id,
            is_bus: false,
            sends: vec![],
            effects: vec![RoutingEffect {
                id: effect,
                inputs: vec![],
                assignments: vec![],
                inactive_inputs: vec![],
            }],
            output: None,
            midi_from: None,
        },
        RoutingChannel {
            id: TrackId::MASTER,
            is_bus: true,
            sends: vec![],
            effects: vec![],
            output: None,
            midi_from: None,
        },
    ];
    let reports = [(
        RoutingNode {
            channel: id,
            stage: NodeStage::Effect(effect),
        },
        137,
    )];
    engine.routing =
        crate::routing::PreparedRouting::prepare_compensated(&channels, 8, &reports, &[], 1)
            .unwrap();
    engine.project_routing_published = true;
    engine.sample_rate = 8;
    (engine, events, id)
}

#[path = "engine_clip_batch_tests_launch_timing.rs"]
mod launch_timing;

#[path = "engine_clip_batch_tests_packet_retirement.rs"]
mod packet_retirement;

#[path = "engine_clip_batch_tests_publication_and_capture.rs"]
mod publication_and_capture;
