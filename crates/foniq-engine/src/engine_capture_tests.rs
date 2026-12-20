//! Capture timestamp regressions at the public engine command/event seam.

use super::*;
use crate::events::PerformanceCaptureStartedEvent;

use foniq_core::id::TrackId;

use crate::playback_source::PreparedPlaybackSource;

fn empty_row(track_id: TrackId) -> EngineCommand {
    crate::test_support::launch_row(
        vec![(
            track_id,
            PreparedPlaybackSource::new(Vec::new(), Vec::new(), Vec::new()),
        )],
        (4.0_f64 * 4.0) as u64,
        true,
    )
}

fn capture_started(events: &mut rtrb::Consumer<EngineEvent>) -> Option<u64> {
    std::iter::from_fn(|| events.pop().ok()).find_map(|event| match event {
        EngineEvent::PerformanceCaptureStarted(PerformanceCaptureStartedEvent {
            effective_at_samples,
            ..
        }) => Some(effective_at_samples),
        _ => None,
    })
}

#[test]
fn clip_rehearsal_advances_capture_time_without_moving_arrange_cursor() {
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    let track_id = TrackId::new();
    commands.push(EngineCommand::SetSampleRate(8)).unwrap();
    commands.push(EngineCommand::SetBpm(120.0)).unwrap();
    commands.push(EngineCommand::Seek(40)).unwrap();
    commands.push(EngineCommand::add_track(track_id)).unwrap();
    commands.push(empty_row(track_id)).unwrap();
    engine.process(&mut [0.0; 3], 1);
    assert_eq!(
        engine.transport().position(),
        40,
        "Perform must not advance the canonical Arrange cursor"
    );
    while events.pop().is_ok() {}

    commands
        .push(EngineCommand::StartPerformanceCapture)
        .unwrap();
    engine.process(&mut [0.0; 5], 1);

    assert_eq!(capture_started(&mut events), Some(3));
    assert_eq!(engine.transport().position(), 40);
}

#[test]
fn capture_stop_reports_callback_boundary_without_ui_tick_timing() {
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    commands.push(EngineCommand::Play).unwrap();
    engine.process(&mut [0.0; 7], 1);
    while events.pop().is_ok() {}

    commands
        .push(EngineCommand::StopPerformanceCapture)
        .unwrap();
    engine.process(&mut [0.0; 3], 1);

    let stopped = std::iter::from_fn(|| events.pop().ok()).find_map(|event| match event {
        EngineEvent::PerformanceCaptureStopped {
            effective_at_samples,
        } => Some(effective_at_samples),
        _ => None,
    });
    assert_eq!(stopped, Some(7));
}

#[test]
fn transport_stop_ends_capture_and_clip_playback_at_one_boundary() {
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    let track_id = TrackId::new();
    commands.push(EngineCommand::SetSampleRate(8)).unwrap();
    commands.push(EngineCommand::add_track(track_id)).unwrap();
    commands.push(empty_row(track_id)).unwrap();
    commands
        .push(EngineCommand::StartPerformanceCapture)
        .unwrap();
    engine.process(&mut [0.0; 7], 1);
    while events.pop().is_ok() {}

    commands.push(EngineCommand::Stop).unwrap();
    engine.process(&mut [0.0; 3], 1);

    let terminal: Vec<_> = std::iter::from_fn(|| events.pop().ok())
        .filter_map(|event| match event {
            EngineEvent::PerformanceCaptureStopped {
                effective_at_samples,
            } => Some(("capture", effective_at_samples)),
            EngineEvent::PlaybackStopped => Some(("playback", 7)),
            _ => None,
        })
        .collect();
    assert_eq!(terminal, [("capture", 7), ("playback", 7)]);
    assert!(!engine.transport().is_playing());
}

#[test]
fn stopping_perform_returns_to_the_exact_arrange_cursor_without_repair() {
    let (mut engine, mut commands, _events) = AudioEngine::new();
    let track_id = TrackId::new();
    commands.push(EngineCommand::SetSampleRate(8)).unwrap();
    commands.push(EngineCommand::Seek(40)).unwrap();
    commands.push(EngineCommand::add_track(track_id)).unwrap();
    commands.push(empty_row(track_id)).unwrap();
    engine.process(&mut [0.0; 7], 1);
    commands.push(EngineCommand::Stop).unwrap();
    engine.process(&mut [0.0; 3], 1);

    assert_eq!(engine.transport().position(), 40);
    assert!(!engine.transport().is_playing());
}

#[test]
fn moving_the_arrange_cursor_during_perform_does_not_retime_performance_events() {
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    let track_id = TrackId::new();
    commands.push(EngineCommand::SetSampleRate(8)).unwrap();
    commands.push(EngineCommand::add_track(track_id)).unwrap();
    commands.push(empty_row(track_id)).unwrap();
    engine.process(&mut [0.0; 3], 1);
    commands.push(EngineCommand::Seek(40)).unwrap();
    engine.process(&mut [0.0; 2], 1);
    while events.pop().is_ok() {}

    commands
        .push(EngineCommand::StartPerformanceCapture)
        .unwrap();
    engine.process(&mut [0.0], 1);

    assert_eq!(engine.transport().position(), 40);
    assert_eq!(capture_started(&mut events), Some(5));
}

#[test]
fn arrange_seek_and_stop_without_capture_announce_no_capture_stop() {
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    commands.push(EngineCommand::Play).unwrap();
    engine.process(&mut [0.0; 7], 1);
    while events.pop().is_ok() {}

    commands.push(EngineCommand::Seek(3)).unwrap();
    commands.push(EngineCommand::Stop).unwrap();
    for _ in 0..4 {
        engine.process(&mut [0.0; 3], 1);
    }

    assert!(
        !std::iter::from_fn(|| events.pop().ok())
            .any(|event| matches!(event, EngineEvent::PerformanceCaptureStopped { .. })),
        "no Capture was running"
    );
}
