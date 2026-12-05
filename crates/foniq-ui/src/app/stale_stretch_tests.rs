//! A warped Clip between a change of tempo and its new stretch.

use super::*;
use crate::state::UiClip;
use foniq_core::id::TrackId;

fn warped_at(bpm: f64) -> UiClip {
    let mut clip = UiClip::test_clip(48_000, 96_000);
    clip.warped = true;
    clip.original_bpm = Some(bpm);
    clip.warped_to_bpm = Some(bpm);
    clip
}

#[test]
fn a_stretch_made_for_another_tempo_reads_at_the_ratio_of_the_tempos() {
    let clip = warped_at(120.0);
    let at = |bpm: f64| 48_000.0 * 60.0 / bpm;
    assert_eq!(
        crate::domains::perform::stale_stretch_rate(&clip, at(120.0)),
        1.0
    );
    assert!((crate::domains::perform::stale_stretch_rate(&clip, at(150.0)) - 1.25).abs() < 1e-9);
    let mut unwarped = clip.clone();
    unwarped.warped = false;
    assert_eq!(
        crate::domains::perform::stale_stretch_rate(&unwarped, at(150.0)),
        1.0
    );
}

#[test]
fn a_warped_arrange_clip_keeps_its_beats_while_its_new_stretch_is_made() {
    let mut app = super::test_support::app();
    let (commands, mut sent) = rtrb::RingBuffer::new(256);
    app.cmd_tx = crate::domains::EngineCommandQueue::new(
        commands,
        foniq_engine::transport_ring::transport_ring().0,
    );
    app.state.transport.sample_rate = 48_000;
    app.state.transport.bpm = 120.0;
    let track = TrackId::new();
    let clip = warped_at(120.0);
    let id = clip.id;
    Arc::make_mut(&mut app.state.arrangement.timeline)
        .ensure(track)
        .clips
        .push(clip);

    let _ = app.update(Message::Transport(
        crate::domains::transport::TransportMsg::NudgeBpm(30.0),
    ));
    app.cmd_tx.flush();

    let commands: Vec<_> = std::iter::from_fn(|| sent.pop().ok()).collect();
    let moved = commands.iter().position(|command| {
        matches!(command, EngineCommand::MoveClip { clip_id, new_position, .. }
            if *clip_id == id && *new_position == 38_400)
    });
    let rate = commands.iter().position(|command| {
        matches!(command, EngineCommand::SetClipTempoRate { clip_id, tempo_rate, .. }
            if *clip_id == id && (*tempo_rate - 1.25).abs() < 1e-9)
    });
    assert!(moved.is_some(), "MoveClip, {} commands", commands.len());
    assert!(rate.is_some(), "SetClipTempoRate");
}
