//! Transport tests.

use super::super::test_support::RecordingEngine;
use super::*;

fn transport() -> TransportState {
    TransportState::default()
}

#[test]
fn the_metronome_toggle_reaches_the_engine() {
    let mut t = transport();
    let mut engine = RecordingEngine::default();
    t.update(
        TransportMsg::ToggleMetronome,
        &mut engine,
        TransportCtx::default(),
    );
    assert!(t.metronome);
    assert!(matches!(engine.0[0], EngineCommand::SetMetronome(true)));
    t.update(
        TransportMsg::ToggleMetronome,
        &mut engine,
        TransportCtx::default(),
    );
    assert!(matches!(engine.0[1], EngineCommand::SetMetronome(false)));
}

#[test]
fn taps_set_the_average_tempo_and_a_pause_starts_over() {
    let mut t = transport();
    let mut engine = RecordingEngine::default();
    let start = std::time::Instant::now();
    let mut tap = |t: &mut TransportState, ms: u64| {
        t.update(
            TransportMsg::TapTempo(start + std::time::Duration::from_millis(ms)),
            &mut engine,
            TransportCtx::default(),
        )
    };
    assert_eq!(tap(&mut t, 0), TransportAction::None);
    for ms in [600, 1_200, 1_800] {
        tap(&mut t, ms);
    }
    assert_eq!(t.bpm, 100.0);
    // After a long pause the first tap alone changes nothing.
    assert_eq!(tap(&mut t, 10_000), TransportAction::None);
    assert_eq!(t.bpm, 100.0);
    tap(&mut t, 10_500);
    assert_eq!(t.bpm, 120.0);
}

#[test]
fn the_click_volume_steps_stay_in_range() {
    let mut t = transport();
    let mut engine = RecordingEngine::default();
    for _ in 0..30 {
        t.update(
            TransportMsg::NudgeMetronomeVolume(0.1),
            &mut engine,
            TransportCtx::default(),
        );
    }
    assert_eq!(t.metronome_volume, 2.0);
    t.update(
        TransportMsg::SetMetronomeVolume(-1.0),
        &mut engine,
        TransportCtx::default(),
    );
    assert_eq!(t.metronome_volume, 0.0);
    assert!(matches!(
        engine.0.last(),
        Some(EngineCommand::SetMetronomeVolume(v)) if *v == 0.0
    ));
}

#[test]
fn play_sends_play() {
    let mut t = transport();
    let mut engine = RecordingEngine::default();
    t.update(TransportMsg::Play, &mut engine, TransportCtx::default());
    assert!(matches!(engine.0[0], EngineCommand::Play));
}

#[test]
fn stop_before_any_click_returns_to_the_song_start() {
    let mut t = transport();
    t.playback = PlaybackPhase::Playing;
    t.position_samples = 12345;
    let mut engine = RecordingEngine::default();
    t.update(TransportMsg::Stop, &mut engine, TransportCtx::default());
    assert!(!t.will_play());
    assert_eq!(t.position_samples, 0);
    assert!(matches!(engine.0[1], EngineCommand::Seek(0)));
}

/// Clicks `beat`, plays, and lets the playhead run on past it.
fn playing_from(beat: f64) -> (TransportState, RecordingEngine) {
    let mut t = transport();
    let mut engine = RecordingEngine::default();
    t.update(
        TransportMsg::SeekToBeat(beat),
        &mut engine,
        TransportCtx::default(),
    );
    t.update(TransportMsg::Play, &mut engine, TransportCtx::default());
    t.follow_engine(true);
    let ran_on = t.position_samples + 100_000;
    t.position_samples = ran_on;
    engine.0.clear();
    (t, engine)
}

#[test]
fn stop_returns_to_where_play_started() {
    let (mut t, mut engine) = playing_from(128.0);
    let start = t.beats_to_samples(128.0);

    t.update(TransportMsg::Stop, &mut engine, TransportCtx::default());

    assert_eq!(t.position_samples, start);
    assert!(matches!(
        engine.0.as_slice(),
        [EngineCommand::Stop, EngineCommand::Seek(s)] if *s == start
    ));
}

#[test]
fn stop_returns_to_the_same_beat_after_a_tempo_change() {
    let (mut t, mut engine) = playing_from(32.0);
    t.update(
        TransportMsg::NudgeBpm(-60.0),
        &mut engine,
        TransportCtx::default(),
    );

    t.update(TransportMsg::Stop, &mut engine, TransportCtx::default());

    assert_eq!(t.bpm, 60.0);
    assert_eq!(t.position_samples, t.beats_to_samples(32.0));
}

#[test]
fn the_loop_region_lands_on_the_beats_to_samples() {
    let mut t = transport();
    t.bpm = 130.0;
    let mut engine = RecordingEngine::default();

    t.update(
        TransportMsg::SetArrangementLoopRegion {
            start_beats: 1.0,
            end_beats: 2.0,
        },
        &mut engine,
        TransportCtx::default(),
    );

    assert!(matches!(
        engine.0[0],
        EngineCommand::SetArrangementLoopRegion {
            start: 20_354,
            end: 40_708
        }
    ));
}

#[test]
fn a_tempo_change_while_stopped_keeps_the_playhead_on_its_beat() {
    let mut t = transport();
    let mut engine = RecordingEngine::default();
    t.update(
        TransportMsg::SeekToBeat(32.0),
        &mut engine,
        TransportCtx::default(),
    );
    engine.0.clear();

    t.update(
        TransportMsg::NudgeBpm(-60.0),
        &mut engine,
        TransportCtx::default(),
    );

    let on_the_beat = t.beats_to_samples(32.0);
    assert_eq!(t.position_samples, on_the_beat);
    assert!(
        matches!(engine.0.last(), Some(EngineCommand::Seek(pos)) if *pos == on_the_beat),
        "Play starts where the engine's playhead is"
    );
}

#[test]
fn a_click_while_playing_moves_where_stop_returns() {
    let (mut t, mut engine) = playing_from(128.0);
    t.update(
        TransportMsg::SeekToBeat(64.0),
        &mut engine,
        TransportCtx::default(),
    );
    t.position_samples += 100_000;

    t.update(TransportMsg::Stop, &mut engine, TransportCtx::default());

    assert_eq!(t.position_samples, t.beats_to_samples(64.0));
}

#[test]
fn stopping_on_its_own_returns_to_where_play_started() {
    let (mut t, mut engine) = playing_from(128.0);
    let start = t.beats_to_samples(128.0);

    t.update(
        TransportMsg::EngineStopped,
        &mut engine,
        TransportCtx::default(),
    );

    assert!(!t.is_playing());
    assert_eq!(t.position_samples, start);
    assert!(matches!(engine.0.as_slice(), [EngineCommand::Seek(s)] if *s == start));
}

#[test]
fn the_confirmation_of_a_requested_stop_does_not_seek_again() {
    let (mut t, mut engine) = playing_from(128.0);
    t.update(TransportMsg::Stop, &mut engine, TransportCtx::default());
    engine.0.clear();

    t.update(
        TransportMsg::EngineStopped,
        &mut engine,
        TransportCtx::default(),
    );

    assert!(!t.is_playing());
    assert!(engine.0.is_empty());
}

#[test]
fn play_right_after_stop_does_not_seek_when_the_stop_is_confirmed() {
    let (mut t, mut engine) = playing_from(128.0);
    t.update(TransportMsg::Stop, &mut engine, TransportCtx::default());
    t.update(TransportMsg::Play, &mut engine, TransportCtx::default());
    engine.0.clear();

    t.update(
        TransportMsg::EngineStopped,
        &mut engine,
        TransportCtx::default(),
    );

    assert!(engine.0.is_empty(), "the new playback must not jump back");
    assert!(t.will_play());
}

#[test]
fn perform_stopping_on_its_own_keeps_the_arrange_cursor() {
    let (mut t, mut engine) = playing_from(128.0);
    let cursor = t.position_samples;

    t.update(
        TransportMsg::EngineStopped,
        &mut engine,
        TransportCtx {
            perform_playback_active: true,
            ..TransportCtx::default()
        },
    );

    assert!(!t.is_playing());
    assert_eq!(t.position_samples, cursor);
    assert!(engine.0.is_empty());
}

#[test]
fn a_second_stop_goes_to_the_song_start_and_play_starts_there() {
    let (mut t, mut engine) = playing_from(128.0);
    t.update(TransportMsg::Stop, &mut engine, TransportCtx::default());
    t.follow_engine(false);
    assert_eq!(t.position_samples, t.beats_to_samples(128.0));

    engine.0.clear();
    t.update(TransportMsg::Stop, &mut engine, TransportCtx::default());
    assert_eq!(t.position_samples, 0);
    assert!(matches!(
        engine.0.as_slice(),
        [EngineCommand::Stop, EngineCommand::Seek(0)]
    ));

    t.update(TransportMsg::Play, &mut engine, TransportCtx::default());
    t.follow_engine(true);
    t.position_samples = 50_000;
    t.update(TransportMsg::Stop, &mut engine, TransportCtx::default());
    assert_eq!(t.position_samples, 0);
}

#[test]
fn continue_plays_from_where_playback_stopped_and_stop_still_returns() {
    let (mut t, mut engine) = playing_from(128.0);
    let stopped_at = t.position_samples;
    t.update(TransportMsg::Stop, &mut engine, TransportCtx::default());
    t.follow_engine(false);
    engine.0.clear();

    t.update(
        TransportMsg::ContinuePlayback,
        &mut engine,
        TransportCtx::default(),
    );
    assert_eq!(t.position_samples, stopped_at);
    assert!(matches!(
        engine.0.as_slice(),
        [EngineCommand::Seek(s), EngineCommand::Play] if *s == stopped_at
    ));

    t.follow_engine(true);
    t.position_samples = stopped_at + 1_000;
    t.update(TransportMsg::Stop, &mut engine, TransportCtx::default());
    assert_eq!(t.position_samples, t.beats_to_samples(128.0));
}

#[test]
fn continue_after_a_click_plays_from_the_click() {
    let (mut t, mut engine) = playing_from(128.0);
    t.update(TransportMsg::Stop, &mut engine, TransportCtx::default());
    t.follow_engine(false);
    t.update(
        TransportMsg::SeekToBeat(64.0),
        &mut engine,
        TransportCtx::default(),
    );

    t.update(
        TransportMsg::ContinuePlayback,
        &mut engine,
        TransportCtx::default(),
    );

    assert_eq!(t.position_samples, t.beats_to_samples(64.0));
}

#[test]
fn continue_after_stopping_on_its_own_plays_from_where_it_stopped() {
    let (mut t, mut engine) = playing_from(128.0);
    let stopped_at = t.position_samples;
    t.update(
        TransportMsg::EngineStopped,
        &mut engine,
        TransportCtx::default(),
    );

    t.update(
        TransportMsg::ContinuePlayback,
        &mut engine,
        TransportCtx::default(),
    );

    assert_eq!(t.position_samples, stopped_at);
}

#[test]
fn continue_while_playing_stops_like_space() {
    let (mut t, mut engine) = playing_from(128.0);

    t.update(
        TransportMsg::ContinuePlayback,
        &mut engine,
        TransportCtx::default(),
    );

    assert!(!t.will_play());
    assert_eq!(t.position_samples, t.beats_to_samples(128.0));
}

#[test]
fn perform_stop_preserves_the_arrange_cursor_and_does_not_seek() {
    let mut t = transport();
    t.playback = PlaybackPhase::Playing;
    t.position_samples = 12_345;
    let mut engine = RecordingEngine::default();
    t.update(
        TransportMsg::Stop,
        &mut engine,
        TransportCtx {
            perform_playback_active: true,
            ..TransportCtx::default()
        },
    );

    assert!(!t.will_play());
    assert_eq!(t.position_samples, 12_345);
    assert!(matches!(engine.0.as_slice(), [EngineCommand::Stop]));
}

#[test]
fn play_shows_playing_only_once_the_engine_starts() {
    let mut t = transport();
    let mut engine = RecordingEngine::default();
    t.update(TransportMsg::Play, &mut engine, TransportCtx::default());
    assert!(!t.is_playing());
    assert!(t.will_play());

    t.follow_engine(true);
    assert!(t.is_playing());
    assert!(t.will_play());
}

#[test]
fn stop_shows_stopped_only_once_the_engine_stops() {
    let mut t = transport();
    t.playback = PlaybackPhase::Playing;
    let mut engine = RecordingEngine::default();
    t.update(TransportMsg::Stop, &mut engine, TransportCtx::default());
    assert!(t.is_playing());
    assert!(!t.will_play());

    t.follow_engine(false);
    assert!(!t.is_playing());
}

#[test]
fn toggling_before_the_engine_answers_follows_the_request() {
    let mut t = transport();
    let mut engine = RecordingEngine::default();
    t.update(
        TransportMsg::TogglePlayback,
        &mut engine,
        TransportCtx::default(),
    );
    t.update(
        TransportMsg::TogglePlayback,
        &mut engine,
        TransportCtx::default(),
    );
    assert!(matches!(
        engine.0.as_slice(),
        [
            EngineCommand::Play,
            EngineCommand::Stop,
            EngineCommand::Seek(0)
        ]
    ));

    t.follow_engine(true);
    assert!(t.is_playing());
    assert!(
        !t.will_play(),
        "the Stop sent after Play is still on its way"
    );
}

#[test]
fn bpm_submit_parses_clamps_and_reports_change() {
    let mut t = transport();
    t.bpm_text = "1500".to_string();
    let mut engine = RecordingEngine::default();
    let action = t.update(
        TransportMsg::BpmSubmit,
        &mut engine,
        TransportCtx::default(),
    );
    assert_eq!(t.bpm, 999.0);
    assert_eq!(
        action,
        TransportAction::TempoChanged {
            old_bpm: 120.0,
            new_bpm: 999.0
        }
    );
    assert!(matches!(engine.0[0], EngineCommand::SetBpm(b) if (b - 999.0).abs() < 1e-9));
}

#[test]
fn a_tempo_reads_as_typed_and_nan_is_refused() {
    let mut t = transport();
    let mut engine = RecordingEngine::default();
    for (typed, bpm, shown) in [("87,5", 87.5, "87.5"), ("nan", 87.5, "87.5")] {
        t.bpm_text = typed.into();
        t.update(
            TransportMsg::BpmSubmit,
            &mut engine,
            TransportCtx::default(),
        );
        assert_eq!((t.bpm, t.bpm_text.as_str()), (bpm, shown));
    }
}

#[test]
fn garbage_bpm_text_restores_current_tempo() {
    let mut t = transport();
    t.bpm_text = "not a number".to_string();
    let mut engine = RecordingEngine::default();
    let action = t.update(
        TransportMsg::BpmSubmit,
        &mut engine,
        TransportCtx::default(),
    );
    assert_eq!(action, TransportAction::None);
    assert_eq!(t.bpm_text, "120");
    assert!(engine.0.is_empty());
}

#[test]
fn perform_playback_rejects_bpm_submit() {
    let mut t = transport();
    t.bpm_text = "140".into();
    let mut engine = RecordingEngine::default();

    let action = t.update(
        TransportMsg::BpmSubmit,
        &mut engine,
        TransportCtx {
            perform_tempo_locked: true,
            ..TransportCtx::default()
        },
    );

    assert_eq!(t.bpm, 120.0);
    assert_eq!(t.bpm_text, "120");
    assert_eq!(action, TransportAction::TempoRejected);
    assert!(engine.0.is_empty());
}

#[test]
fn beat_seek_uses_absolute_ruler_position() {
    let mut t = transport();
    let mut engine = RecordingEngine::default();

    let action = t.update(
        TransportMsg::SeekToBeat(3.5),
        &mut engine,
        TransportCtx::default(),
    );

    assert_eq!(t.position_samples, 77_175);
    assert_eq!(action, TransportAction::ClearTimeSelection);
    assert!(matches!(engine.0[0], EngineCommand::Seek(77_175)));
}

#[test]
fn enabling_loop_adopts_time_selection() {
    let mut t = transport();
    let mut engine = RecordingEngine::default();
    let ctx = TransportCtx {
        total_duration_samples: 0,
        time_selection: Some((4.0, 8.0)),
        ..TransportCtx::default()
    };
    t.update(TransportMsg::ToggleArrangementLoop, &mut engine, ctx);
    assert!(t.loop_enabled);
    assert_eq!((t.loop_start_beats, t.loop_end_beats), (4.0, 8.0));
    assert!(matches!(
        engine.0[1],
        EngineCommand::SetArrangementLoopRegion { .. }
    ));
}

#[test]
fn nudge_from_spinner_reports_tempo_change() {
    let mut t = transport();
    let mut engine = RecordingEngine::default();
    let action = t.update(
        TransportMsg::NudgeBpm(1.0),
        &mut engine,
        TransportCtx::default(),
    );
    assert_eq!(
        action,
        TransportAction::TempoChanged {
            old_bpm: 120.0,
            new_bpm: 121.0
        }
    );
}
