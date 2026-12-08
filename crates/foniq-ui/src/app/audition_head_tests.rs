//! A preview that starts on the head of its file and goes on into the whole.

use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_engine::commands::EngineCommand;

use crate::state::AuditionHead;

fn sound(frames: usize, rate: u32) -> Arc<DecodedAudio> {
    Arc::new(DecodedAudio {
        channels: vec![vec![0.25; frames]],
        sample_rate: rate,
    })
}

/// An app that asked for audition `1`, with the commands it sends.
fn app_waiting_for_head() -> (super::App, rtrb::Consumer<EngineCommand>) {
    let mut app = super::test_support::app();
    let (commands, received) = rtrb::RingBuffer::new(16);
    app.cmd_tx = crate::domains::EngineCommandQueue::new(
        commands,
        foniq_engine::transport_ring::transport_ring().0,
    );
    let browser = &mut app.state.browser;
    browser.audition_enabled = true;
    browser.audition_generation = 1;
    browser.audition_head = AuditionHead::Waiting(1);
    (app, received)
}

fn sent(received: &mut rtrb::Consumer<EngineCommand>) -> Vec<EngineCommand> {
    std::iter::from_fn(|| received.pop().ok()).collect()
}

#[test]
fn the_head_plays_at_once_and_the_whole_file_goes_under_it() {
    let (mut app, mut received) = app_waiting_for_head();
    let rate = app.state.transport.sample_rate;

    let _ = app.on_audition_head_ready(1, Ok(sound(100, rate)));
    assert_eq!(app.state.browser.audition_head, AuditionHead::Playing(1));
    assert!(app.state.browser.audition_playing);
    assert!(matches!(
        sent(&mut received).as_slice(),
        [EngineCommand::StartAudition { .. }]
    ));

    let whole = sound(1_000, rate);
    assert!(app.take_over_from_head(1, &whole).is_some());
    let commands = sent(&mut received);
    assert!(matches!(
        commands.as_slice(),
        [EngineCommand::ReplaceAuditionAudio { audio }] if Arc::ptr_eq(audio, &whole)
    ));
    assert_eq!(app.state.browser.audition_head, AuditionHead::None);
}

#[test]
fn a_whole_file_that_comes_first_leaves_the_late_head_unplayed() {
    let (mut app, mut received) = app_waiting_for_head();
    let rate = app.state.transport.sample_rate;

    // Nothing plays yet: the caller starts the whole file as it always did.
    assert!(app.take_over_from_head(1, &sound(1_000, rate)).is_none());
    let _ = app.on_audition_head_ready(1, Ok(sound(100, rate)));
    assert!(sent(&mut received).is_empty());
    assert!(!app.state.browser.audition_playing);
}

#[test]
fn a_head_for_a_stopped_or_replaced_request_is_not_played() {
    let (mut app, mut received) = app_waiting_for_head();
    let rate = app.state.transport.sample_rate;
    // The producer stopped, or chose another file: the staging is over.
    app.state.browser.audition_head = AuditionHead::None;
    let _ = app.on_audition_head_ready(1, Ok(sound(100, rate)));
    assert!(sent(&mut received).is_empty());

    let (mut app, mut received) = app_waiting_for_head();
    let _ = app.on_audition_head_ready(1, Err("no such file".into()));
    assert!(sent(&mut received).is_empty());
    assert_eq!(app.state.browser.audition_head, AuditionHead::Waiting(1));
}

#[test]
fn a_whole_file_at_another_rate_is_converted_before_it_goes_under_the_head() {
    let (mut app, mut received) = app_waiting_for_head();
    let rate = app.state.transport.sample_rate;
    let _ = app.on_audition_head_ready(1, Ok(sound(100, rate)));
    let _ = sent(&mut received);

    let other = if rate == 44_100 { 48_000 } else { 44_100 };
    assert!(app.take_over_from_head(1, &sound(1_000, other)).is_some());
    // The conversion runs off the interface: nothing is replaced yet.
    assert!(sent(&mut received).is_empty());

    let _ = app.on_audition_whole_ready(1, Ok(sound(1_100, rate)));
    assert!(matches!(
        sent(&mut received).as_slice(),
        [EngineCommand::ReplaceAuditionAudio { .. }]
    ));
    // A conversion that arrives after a Stop is dropped.
    app.state.browser.cancel_audition_requests();
    let _ = app.on_audition_whole_ready(1, Ok(sound(1_100, rate)));
    assert!(sent(&mut received).is_empty());
}

#[test]
fn the_next_row_is_decoded_ahead_once_and_kept_for_its_preview() {
    use foniq_core::track::MediaSourceRef;
    let mut app = super::test_support::app();
    let path = std::path::PathBuf::from("/samples/next.wav");
    let source = || Some(MediaSourceRef::LocalFile { path: path.clone() });

    let _ = app.prefetch_preview(source());
    assert_eq!(app.state.browser.prefetching.as_ref(), Some(&path));
    // Asked again while it decodes: no second decode.
    let before = app.state.browser.prefetching.clone();
    let _ = app.prefetch_preview(source());
    assert_eq!(app.state.browser.prefetching, before);

    let rate = app.state.transport.sample_rate;
    app.on_preview_prefetched(path.clone(), Ok(sound(1_000, rate)));
    assert!(app.state.browser.prefetching.is_none());
    assert!(app.state.browser.cached_preview(&path).is_some());
    // Kept: nothing is decoded ahead for it again.
    let _ = app.prefetch_preview(source());
    assert!(app.state.browser.prefetching.is_none());

    // No audition, no file, a MIDI file, a failure: nothing kept, nothing hurt.
    app.state.browser.audition_enabled = false;
    let other = std::path::PathBuf::from("/samples/other.wav");
    let _ = app.prefetch_preview(Some(MediaSourceRef::LocalFile {
        path: other.clone(),
    }));
    assert!(app.state.browser.prefetching.is_none());
    let _ = app.prefetch_preview(None);
    app.on_preview_prefetched(other.clone(), Err("gone".into()));
    assert!(app.state.browser.cached_preview(&other).is_none());
    app.state.browser.audition_enabled = true;
    let midi = std::path::PathBuf::from("/samples/tune.mid");
    let _ = app.prefetch_preview(Some(MediaSourceRef::LocalFile { path: midi }));
    assert!(app.state.browser.prefetching.is_none());
}

#[test]
fn a_longer_stage_goes_under_the_one_that_plays_and_a_shorter_one_does_not() {
    let (mut app, mut received) = app_waiting_for_head();
    let rate = app.state.transport.sample_rate;
    let _ = app.on_audition_head_ready(1, Ok(sound(100, rate)));
    let _ = sent(&mut received);

    let longer = sound(900, rate);
    let _ = app.on_audition_head_ready(1, Ok(Arc::clone(&longer)));
    assert!(matches!(
        sent(&mut received).as_slice(),
        [EngineCommand::ReplaceAuditionAudio { audio }] if Arc::ptr_eq(audio, &longer)
    ));
    // It is still the audition of the head: the whole file comes next.
    assert_eq!(app.state.browser.audition_head, AuditionHead::Playing(1));

    // A stage no longer than what plays, or one for a stopped audition, is dropped.
    let _ = app.on_audition_head_ready(1, Ok(sound(500, rate)));
    assert!(sent(&mut received).is_empty());
    app.state.browser.audition_playing = false;
    let _ = app.on_audition_head_ready(1, Ok(sound(2_000, rate)));
    assert!(sent(&mut received).is_empty());
}

#[test]
fn a_new_sample_starts_at_its_beginning_not_where_the_last_one_was() {
    use foniq_core::track::MediaSourceRef;
    let (mut app, mut received) = app_waiting_for_head();
    let rate = app.state.transport.sample_rate;
    // The sample before was playing, five seconds in.
    app.state.browser.audition_position_frames = 5 * u64::from(rate);
    app.state.browser.audition_start_at = Some(1_000);
    let other = MediaSourceRef::LocalFile {
        path: "/samples/next.wav".into(),
    };
    app.state.browser.select_source(other);
    assert_eq!(app.state.browser.audition_start_at, None);
    assert_eq!(app.state.browser.audition_position_frames, 0);

    // The old voice reports once more before the new one starts.
    app.state.browser.audition_position_frames = 5 * u64::from(rate);
    let _ = app.on_audition_head_ready(1, Ok(sound(100, rate)));
    let commands = sent(&mut received);
    assert!(
        commands
            .iter()
            .all(|command| !matches!(command, EngineCommand::SeekAudition { .. })),
        "the new sample must not seek"
    );
}

#[test]
fn a_playhead_dragged_while_stopped_still_starts_the_same_sample_there_once() {
    let (mut app, mut received) = app_waiting_for_head();
    let rate = app.state.transport.sample_rate;
    app.state.browser.audition_start_at = Some(40);
    let _ = app.on_audition_head_ready(1, Ok(sound(100, rate)));
    let commands = sent(&mut received);
    assert!(commands.iter().any(|command| matches!(
        command,
        EngineCommand::SeekAudition {
            position_frames: 40
        }
    )));
    assert_eq!(app.state.browser.audition_start_at, None);

    // Dragged beyond the first stage: that stage does not play, a longer one will.
    let (mut app, mut received) = app_waiting_for_head();
    app.state.browser.audition_start_at = Some(5_000);
    let _ = app.on_audition_head_ready(1, Ok(sound(100, rate)));
    assert!(sent(&mut received).is_empty());
    assert_eq!(app.state.browser.audition_head, AuditionHead::Waiting(1));
}

#[test]
fn a_stage_that_arrives_while_the_whole_file_is_converted_still_goes_under_the_head() {
    let (mut app, mut received) = app_waiting_for_head();
    let rate = app.state.transport.sample_rate;
    let other = if rate == 44_100 { 48_000 } else { 44_100 };
    let _ = app.on_audition_head_ready(1, Ok(sound(100, rate)));
    let _ = sent(&mut received);

    // The whole file is decoded first and takes seconds to convert: the
    // head must not run out meanwhile for want of the longer stage.
    assert!(app.take_over_from_head(1, &sound(10_000, other)).is_some());
    assert_eq!(app.state.browser.audition_head, AuditionHead::Playing(1));
    let stage = sound(3_000, rate);
    let _ = app.on_audition_head_ready(1, Ok(Arc::clone(&stage)));
    assert!(matches!(
        sent(&mut received).as_slice(),
        [EngineCommand::ReplaceAuditionAudio { audio }] if Arc::ptr_eq(audio, &stage)
    ));

    // A treatment prepared beside it (Warp, once the tempo is found) bumps
    // the request but must not strand the head: the whole file still lands.
    app.state.browser.audition_generation = 2;
    let _ = app.on_audition_head_ready(1, Ok(sound(5_000, rate)));
    assert_eq!(sent(&mut received).len(), 1);
    let whole = sound(11_000, rate);
    let _ = app.on_audition_whole_ready(1, Ok(Arc::clone(&whole)));
    assert!(matches!(
        sent(&mut received).as_slice(),
        [EngineCommand::ReplaceAuditionAudio { audio }] if Arc::ptr_eq(audio, &whole)
    ));

    // The converted file ends the staging.
    assert_eq!(app.state.browser.audition_head, AuditionHead::None);
}

#[test]
fn a_head_that_ran_out_before_the_whole_file_was_ready_gives_way_to_it_from_the_start() {
    let (mut app, mut received) = app_waiting_for_head();
    let rate = app.state.transport.sample_rate;
    let other = if rate == 44_100 { 48_000 } else { 44_100 };
    let _ = app.on_audition_head_ready(1, Ok(sound(100, rate)));
    assert!(app.take_over_from_head(1, &sound(10_000, other)).is_some());
    let _ = sent(&mut received);
    // The head was over before the conversion was.
    app.state.browser.audition_playing = false;

    let whole = sound(11_000, rate);
    let _ = app.on_audition_whole_ready(1, Ok(Arc::clone(&whole)));
    assert!(matches!(
        sent(&mut received).as_slice(),
        [EngineCommand::StartAudition { audio, .. }] if Arc::ptr_eq(audio, &whole)
    ));
    assert!(app.state.browser.audition_playing);
}

#[test]
fn a_sample_reached_any_way_starts_at_its_beginning() {
    use foniq_core::track::MediaSourceRef;
    let mut app = super::test_support::app();
    let shown = MediaSourceRef::LocalFile {
        path: "/samples/shown.wav".into(),
    };
    let rate = app.state.transport.sample_rate;
    app.state.browser.select_source(shown.clone());
    app.state.browser.begin_waveform_load(&shown);
    app.state.browser.install_waveform(
        shown.clone(),
        crate::message::AnalysedBrowserAudio {
            audio: sound(1_000, rate),
            loop_fit: None,
        },
    );
    app.state.browser.audition_start_at = Some(500);
    app.state.browser.audition_continues = true;
    app.state.browser.audition_position_frames = 700;

    // The same sample played again keeps the place that was dragged to.
    app.state.browser.begin_audition_load(&shown);
    assert_eq!(app.state.browser.audition_start_at, Some(500));

    // Another one, reached without selecting it (the sample map): from zero.
    let other = MediaSourceRef::LocalFile {
        path: "/samples/other.wav".into(),
    };
    app.state.browser.begin_audition_load(&other);
    assert_eq!(app.state.browser.audition_start_at, None);
    assert!(!app.state.browser.audition_continues);
    assert_eq!(app.state.browser.audition_position_frames, 0);
}

#[test]
fn another_treatment_of_the_playing_sample_goes_on_at_the_same_proportion() {
    let (mut app, mut received) = app_waiting_for_head();
    let rate = app.state.transport.sample_rate;
    let _ = app.on_audition_head_ready(1, Ok(sound(1_000, rate)));
    let _ = sent(&mut received);
    app.state.browser.audition_position_frames = 250;

    app.continue_playing_here();
    // The warped treatment is twice as long: a quarter in is still a quarter in.
    app.start_browser_audition(sound(2_000, rate), crate::state::AuditionMode::Raw);
    let commands = sent(&mut received);
    assert!(commands.iter().any(|command| matches!(
        command,
        EngineCommand::SeekAudition {
            position_frames: 500
        }
    )));
    assert!(!app.state.browser.audition_continues);
}
