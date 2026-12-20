#![allow(clippy::unwrap_used)] // integration test: a failed unwrap is the test failing
//! A NaN or an infinity sent to the engine is refused, or read as a neutral
//! value: it must not reach the output, where a gain or a pan would turn the
//! whole mix to NaN and a feedback effect would keep it.

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::routing::RoutingChannel;
use foniq_engine::clip_insertion::PreparedClipInsertion;
use foniq_engine::commands::EngineCommand;
use foniq_engine::engine::{AudioEngine, AudioProcessBlock};
use foniq_engine::routing::PreparedRouting;
use std::sync::Arc;

struct Rig {
    engine: AudioEngine,
    commands: rtrb::Producer<EngineCommand>,
    track: TrackId,
}

fn rig(linear_gain: f32) -> Rig {
    let (engine, mut commands, _events) = AudioEngine::new();
    let track = TrackId::new();
    commands.push(EngineCommand::add_track(track)).unwrap();
    commands
        .push(EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: PreparedClipInsertion::new(),
            track_id: track,
            clip_id: ClipId::new(),
            audio: Arc::new(DecodedAudio {
                channels: vec![vec![0.25; 4_096]],
                sample_rate: 44_100,
            }),
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration: 4_096,
            loop_enabled: true,
            loop_start: 0,
            loop_end: 4_096,
            linear_gain,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        })
        .unwrap();
    let model: Vec<_> = [track, TrackId::MASTER]
        .into_iter()
        .map(|id| RoutingChannel {
            id,
            is_bus: id.is_master(),
            sends: Vec::new(),
            effects: Vec::new(),
            output: None,
            midi_from: None,
        })
        .collect();
    commands
        .push(EngineCommand::SetRouting(
            PreparedRouting::prepare(&model, 64).unwrap(),
        ))
        .unwrap();
    commands.push(EngineCommand::Play).unwrap();
    Rig {
        engine,
        commands,
        track,
    }
}

fn block(rig: &mut Rig) -> Vec<f32> {
    let mut output = vec![0.0; 64 * 2];
    rig.engine
        .process_block(AudioProcessBlock::new(&mut output, 2));
    output
}

fn peak(output: &[f32]) -> f32 {
    output
        .iter()
        .fold(0.0, |peak, sample| sample.abs().max(peak))
}

#[test]
fn a_non_finite_gain_pan_or_send_leaves_the_mix_as_it_was() {
    let mut rig = rig(1.0);
    let before = peak(&block(&mut rig));
    assert!(before > 0.01, "the clip is silent: {before}");
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let track = rig.track;
        for command in [
            EngineCommand::SetTrackGain(track, bad),
            EngineCommand::SetTrackPan(track, bad),
            EngineCommand::SetTrackDelay(track, bad),
            EngineCommand::SetClipGain {
                track_id: track,
                clip_id: ClipId::new(),
                linear_gain: bad,
            },
            EngineCommand::SetMetronomeVolume(bad),
        ] {
            rig.commands.push(command).unwrap();
        }
        let after = block(&mut rig);
        assert!(after.iter().all(|sample| sample.is_finite()), "{bad}");
        assert!((peak(&after) - before).abs() < 1e-4, "{bad}: {after:?}");
    }
}

#[test]
fn a_non_finite_tempo_is_refused() {
    let mut rig = rig(1.0);
    block(&mut rig);
    let tempo = rig.engine.transport().bpm();
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        rig.commands.push(EngineCommand::SetBpm(bad)).unwrap();
        block(&mut rig);
        assert_eq!(rig.engine.transport().bpm(), tempo, "{bad}");
    }
}

#[test]
fn a_clip_added_with_a_non_finite_gain_is_silent_not_nan() {
    for bad in [f32::NAN, f32::INFINITY] {
        let mut rig = rig(bad);
        let output = block(&mut rig);
        assert!(output.iter().all(|sample| sample.is_finite()), "{bad}");
    }
}
