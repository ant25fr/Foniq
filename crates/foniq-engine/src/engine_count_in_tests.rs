//! Tests of the count-in ahead of an Arrange take.

use std::sync::Arc;

use super::*;
use crate::mixer::EngineClip;
use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::id::ClipId;

/// One bar of 4/4 at 120 BPM and 48 kHz.
const BAR: usize = 96_000;
/// A block size the bar is no multiple of.
const BLOCK: usize = 4_096;

/// An engine with one track playing a rising ramp from the song's start.
fn engine() -> (AudioEngine, rtrb::Producer<EngineCommand>) {
    let (mut engine, commands, _events) = AudioEngine::new();
    engine.sample_rate = 48_000;
    let audio = Arc::new(DecodedAudio {
        channels: vec![(0..48_000).map(|frame| frame as f32 / 96_000.0).collect()],
        sample_rate: 48_000,
    });
    let mut track = EngineTrack::new(TrackId::new());
    track.playback_source.clips.push(EngineClip {
        gain_envelope: Default::default(),
        muted: false,
        tempo_rate: 1.0,
        follows_tempo: false,
        audition: false,
        id: ClipId::new(),
        audio,
        position: 0,
        source_offset: 0,
        start_marker: 0,
        duration: 48_000,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 0,
        linear_gain: 1.0,
        fades: Default::default(),
        playback_direction: Default::default(),
        warp_markers: Default::default(),
    });
    engine.tracks.push(Box::new(track));
    (engine, commands)
}

/// Runs `blocks` stereo blocks and returns the left side.
fn run(engine: &mut AudioEngine, blocks: usize) -> Vec<f32> {
    let mut heard = Vec::new();
    for _ in 0..blocks {
        let mut output = vec![0.0f32; BLOCK * 2];
        engine.process(&mut output, 2);
        heard.extend(output.iter().step_by(2));
    }
    heard
}

#[test]
fn the_song_starts_on_the_sample_the_count_ends() {
    let (mut plain, mut commands) = engine();
    commands.push(EngineCommand::Play).unwrap();
    let song = run(&mut plain, 4);

    let (mut counted, mut commands) = engine();
    commands
        .push(EngineCommand::PlayWithCountIn { bars: 1 })
        .unwrap();
    let whole = BAR / BLOCK;
    let head = BAR % BLOCK;
    let mut heard = run(&mut counted, whole);
    assert_eq!(counted.transport.position(), 0);
    assert!(counted.transport.is_playing());
    assert_eq!(counted.take_count_in_end(), None);
    heard.extend(run(&mut counted, 1));
    assert_eq!(counted.take_count_in_end(), Some(head));
    assert_eq!(counted.take_count_in_end(), None);
    assert_eq!(counted.transport.position(), (BLOCK - head) as u64);
    heard.extend(run(&mut counted, 3));

    for (frame, (&late, &early)) in heard[BAR..].iter().zip(&song).enumerate() {
        assert!((late - early).abs() < 1e-5, "frame {frame}: {late} {early}");
    }
}

#[test]
fn the_count_is_clicked_on_every_beat_with_the_metronome_off() {
    let (mut engine, mut commands) = engine();
    commands
        .push(EngineCommand::PlayWithCountIn { bars: 1 })
        .unwrap();
    let heard = run(&mut engine, BAR / BLOCK);
    for beat in 0..4 {
        let at = beat * 24_000;
        assert!(heard[at].abs() > 0.1, "beat {beat}");
        assert!(heard[at + 2_000..at + 20_000].iter().all(|&s| s == 0.0));
    }
}

#[test]
fn a_playing_song_is_not_held_back() {
    let (mut engine, mut commands) = engine();
    commands.push(EngineCommand::Play).unwrap();
    run(&mut engine, 1);
    commands
        .push(EngineCommand::PlayWithCountIn { bars: 2 })
        .unwrap();
    run(&mut engine, 1);

    assert_eq!(engine.take_count_in_end(), Some(0));
    assert_eq!(engine.transport.position(), 2 * BLOCK as u64);
}

#[test]
fn stopping_during_the_count_forgets_it() {
    let (mut engine, mut commands) = engine();
    commands
        .push(EngineCommand::PlayWithCountIn { bars: 1 })
        .unwrap();
    run(&mut engine, 2);
    commands.push(EngineCommand::Stop).unwrap();
    run(&mut engine, 1);
    commands.push(EngineCommand::Play).unwrap();
    run(&mut engine, 1);

    assert_eq!(engine.transport.position(), BLOCK as u64);
    assert_eq!(engine.take_count_in_end(), None);
}

#[test]
fn the_count_is_heard_as_late_as_the_song_it_leads() {
    let (mut engine, mut commands) = engine();
    // As a plugin's latency holds the whole mix back.
    engine.routing.compensation.output_latency = 100;
    commands
        .push(EngineCommand::PlayWithCountIn { bars: 1 })
        .unwrap();
    let heard = run(&mut engine, BAR / BLOCK);
    for beat in 0..4 {
        let at = beat * 24_000 + 100;
        assert!(heard[at - 100..at].iter().all(|&s| s == 0.0), "beat {beat}");
        assert!(heard[at].abs() > 0.1, "beat {beat}");
    }
}
