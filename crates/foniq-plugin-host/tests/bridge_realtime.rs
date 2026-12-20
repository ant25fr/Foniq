#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
//! A sandboxed plugin as the audio thread meets it: the same sound as in
//! process, no heap call, no wait beyond the block, and a host that goes on
//! when the bridge stalls or dies.

mod support;

use std::sync::Arc;
#[cfg(unix)]
use std::time::{Duration, Instant};

use foniq_core::audio_context::DeviceAudioContext;
use foniq_plugin_host::bridge::{load_remote_with_buffer, BridgeChild, RemotePluginInstance};
use foniq_plugin_host::instance::PluginInstance;
use foniq_plugin_host::{PluginCategory, PluginFormat, PluginId, PluginInfo};
use support::allocation::count_activity;
use support::Fixture;

#[global_allocator]
static ALLOCATOR: support::allocation::AllocationCounter = support::allocation::AllocationCounter;

const FRAMES: u32 = 512;

fn load(
    fixture: &Fixture,
    uid: &str,
    instrument: bool,
    state: Option<Vec<u8>>,
) -> (RemotePluginInstance, Arc<BridgeChild>) {
    support::helper::install();
    let info = PluginInfo {
        id: PluginId {
            format: PluginFormat::Clap,
            uid: uid.to_string(),
        },
        name: "Probe".to_string(),
        vendor: String::new(),
        category: if instrument {
            PluginCategory::Instrument
        } else {
            PluginCategory::Effect
        },
        format: PluginFormat::Clap,
        path: fixture.clap.clone(),
    };
    let (mut plugin, child) =
        load_remote_with_buffer(&info, instrument, 48_000.0, FRAMES, state).expect("bridge loads");
    assert!(plugin.activate());
    (plugin, child)
}

fn effect(fixture: &Fixture, state: Option<Vec<u8>>) -> (RemotePluginInstance, Arc<BridgeChild>) {
    load(fixture, foniq_routing_fixture::CLAP_ID, false, state)
}

fn signal(frames: usize, turn: usize) -> Vec<f32> {
    (0..frames * 2)
        .map(|index| ((index + turn * 131) as f32 * 0.031).sin() * 0.5)
        .collect()
}

fn context(sample: u64) -> DeviceAudioContext {
    DeviceAudioContext {
        musical_sample: sample,
        continuous_sample: sample,
        sample_rate: 48_000,
        bpm: 120.0,
        playing: true,
    }
}

#[test]
fn the_bridge_plays_what_the_plugin_plays_in_process() {
    let fixture = Fixture::new();
    let state = support::state(7, 7, 0);
    let mut local = fixture.load("clap", FRAMES);
    assert!(local.load_state(&state));
    assert!(local.activate());
    let (mut remote, child) = effect(&fixture, Some(state));
    // Compared sample for sample, so no block may be missed.
    child.set_offline(true);
    assert_eq!(remote.latency_samples(), local.latency_samples());

    // The last call is longer than the plugin takes at once.
    for (turn, frames) in [512, 64, 1, 333, 1_500].into_iter().enumerate() {
        let source = signal(frames, turn);
        let mut here = source.clone();
        for chunk in here.chunks_mut(FRAMES as usize * 2) {
            local.process_audio(chunk, 2);
        }
        let mut there = source;
        remote.process_audio(&mut there, 2);
        assert_eq!(there, here, "block {turn} of {frames} frames");
    }
    assert_eq!(remote.take_processing_error(), None);
    assert_eq!(
        remote.activation_sample_rate(),
        Some(48_000),
        "the engine must see the rate the bridge activated at"
    );
}

#[test]
fn notes_reach_the_plugin_and_its_notes_come_back() {
    let fixture = Fixture::new();
    let (mut plugin, child) = load(&fixture, "foniq.fixture.instrument", true, None);
    child.set_offline(true);
    plugin.note_on_at(60, 100, 3);
    plugin.note_on_at(64, 100, 700);
    // Longer than one exchange: later notes keep their place in the call.
    let mut audio = vec![0.0; 1_024 * 2];
    plugin.process_audio(&mut audio, 2);
    let played = plugin.note_output().expect("note output").notes().to_vec();
    assert!(
        played
            .iter()
            .any(|note| note.on && note.pitch == 72 && note.frame == 3),
        "{played:?}"
    );
    assert!(
        played
            .iter()
            .any(|note| note.on && note.pitch == 76 && note.frame == 700),
        "a note past the first exchange keeps its frame: {played:?}"
    );
    assert_eq!(plugin.take_processing_error(), None);

    // A full event ring refuses even a note-off: the release must wait for
    // the next block instead of being lost and leaving the key held.
    for _ in 0..3_841 {
        plugin.note_on_at(60, 100, 0);
    }
    for _ in 0..256 {
        plugin.note_off_at(60, 0);
    }
    plugin.note_off_at(61, 0); // stranded: the ring is full
    let mut played = Vec::new();
    // The first block lets the bridge consume the queued events; the
    // stranded release rides with whichever block has room for it.
    for _ in 0..2 {
        let mut audio = vec![0.0; 1_024 * 2];
        plugin.process_audio(&mut audio, 2);
        played.extend(
            plugin
                .note_output()
                .expect("note output")
                .notes()
                .iter()
                .copied(),
        );
        assert_eq!(plugin.take_processing_error(), None);
    }
    assert!(
        played.iter().any(|note| !note.on && note.pitch == 73),
        "the stranded note-off must reach the plugin: {played:?}"
    );
}

/// The bridge may take the events off the ring before the next block, as a
/// loaded machine lets it: the plugin's own queue is then the one that fills,
/// and a release must still find room in it.
#[test]
fn a_release_reaches_a_plugin_whose_note_queue_is_full() {
    let fixture = Fixture::new();
    let (mut plugin, child) = load(&fixture, "foniq.fixture.instrument", true, None);
    child.set_offline(true);
    for _ in 0..3_000 {
        plugin.note_on_at(60, 100, 0);
    }
    // Longer than the bridge sleeps between two looks at the ring.
    std::thread::sleep(std::time::Duration::from_millis(400));
    plugin.note_off_at(60, 0);
    plugin.note_off_at(61, 0);
    std::thread::sleep(std::time::Duration::from_millis(400));

    let mut audio = vec![0.0; 512 * 2];
    plugin.process_audio(&mut audio, 2);

    let played = plugin.note_output().expect("note output").notes();
    for pitch in [72, 73] {
        assert!(
            played.iter().any(|note| !note.on && note.pitch == pitch),
            "the release of {pitch} is lost among {} notes",
            played.len()
        );
    }
}

#[test]
fn nothing_the_audio_thread_calls_touches_the_heap() {
    let fixture = Fixture::new();
    let (mut plugin, child) = effect(&fixture, None);
    child.set_offline(true);
    let mut audio = signal(FRAMES as usize, 0);
    let key = signal(FRAMES as usize, 1);
    let inputs = [foniq_core::routing::ExternalInputBlock {
        id: foniq_core::routing::ExternalInputId(0),
        samples: &key,
        channels: 2,
        connected: true,
    }];
    // The first block included.
    let (allocations, frees) = count_activity(|| {
        for turn in 0..50u64 {
            plugin.set_audio_context(context(turn * u64::from(FRAMES)));
            plugin.note_on_at(60, 100, 0);
            plugin.note_off_at(60, 10);
            plugin.set_param(0, 0.25);
            let _ = plugin.get_param(0);
            plugin.process_with_inputs(&mut audio, 2, &inputs);
            let _ = plugin.note_output();
            let _ = plugin.latency_samples();
            let _ = plugin.processing_configuration_valid();
            let _ = plugin.take_processing_error();
        }
        plugin.reset();
        plugin.stop_processing();
    });
    assert_eq!((allocations, frees), (0, 0));
}

#[test]
fn a_failing_process_call_is_reported() {
    let fixture = Fixture::new();
    let (mut plugin, child) = effect(
        &fixture,
        Some(support::state(0, 0, support::FAIL_NEXT_PROCESS)),
    );
    child.set_offline(true);
    let mut audio = signal(64, 0);
    plugin.process_audio(&mut audio, 2);
    assert!(audio.iter().all(|sample| *sample == 0.0));
    assert!(plugin.take_processing_error().is_some());
}

#[test]
fn a_plugin_that_asks_to_restart_is_restarted_in_its_bridge() {
    let fixture = Fixture::new();
    let (mut plugin, child) = effect(&fixture, None);
    child.set_offline(true);
    let mut audio = signal(64, 0);
    plugin.process_audio(&mut audio, 2);
    assert!(!plugin.reconfiguration_requested());
    assert_eq!(plugin.latency_samples(), 0);

    // A new state changes the delay, which the plugin applies on restart.
    assert!(plugin.load_state(&support::state(7, 7, 0)));
    plugin.process_audio(&mut audio, 2);
    assert!(plugin.reconfiguration_requested());

    plugin.stop_for_reconfiguration();
    plugin.reconfigure_on_main_thread().expect("restarts");
    assert!(!plugin.reconfiguration_requested());
    assert_eq!(plugin.latency_samples(), 7);
    let mut audio = signal(64, 0);
    plugin.process_audio(&mut audio, 2);
    assert_eq!(plugin.take_processing_error(), None);
    assert_eq!(plugin.latency_samples(), 7);
}

#[cfg(unix)]
fn send(process: u32, signal: libc::c_int) {
    // SAFETY: signals the bridge process this test started.
    assert_eq!(unsafe { libc::kill(process as libc::pid_t, signal) }, 0);
}

#[cfg(unix)]
#[test]
fn a_stalled_bridge_never_holds_the_audio_thread() {
    let fixture = Fixture::new();
    let (mut plugin, child) = effect(&fixture, None);
    let mut audio = signal(256, 0);
    child.set_offline(true);
    plugin.process_audio(&mut audio, 2);
    child.set_offline(false);

    send(child.process_id(), libc::SIGSTOP);
    // The signal is delivered later: until the bridge has stopped, it may
    // still answer a block.
    let mut status = 0;
    // SAFETY: waits for the stop of the bridge process this test started,
    // which leaves the process to be reaped by its owner.
    let stopped = unsafe {
        libc::waitpid(
            child.process_id() as libc::pid_t,
            &mut status,
            libc::WUNTRACED,
        )
    };
    assert!(stopped > 0 && libc::WIFSTOPPED(status));
    // A block of 256 frames lasts 5.3 ms. The first call waits that long, the
    // following ones find the block still out and do not wait at all.
    let mut waits = Vec::new();
    for turn in 0..20 {
        let mut audio = signal(256, turn);
        let start = Instant::now();
        plugin.process_audio(&mut audio, 2);
        waits.push(start.elapsed());
        assert!(
            audio.iter().all(|sample| *sample == 0.0),
            "a late block is silent"
        );
    }
    send(child.process_id(), libc::SIGCONT);
    assert!(waits[0] < Duration::from_millis(100), "{waits:?}");
    assert!(
        waits[1..]
            .iter()
            .all(|wait| *wait < Duration::from_millis(5)),
        "{waits:?}"
    );
    assert_eq!(plugin.take_processing_error(), None, "late is not crashed");
    assert!(plugin.late_blocks() >= 1);
    // Every block asked of the stalled bridge came back silent, and was
    // counted for the interface to say.
    assert_eq!(child.silent_blocks(), 20);

    // Awake again, the plugin is heard again.
    std::thread::sleep(Duration::from_millis(200));
    child.set_offline(true);
    let mut audio = signal(256, 0);
    plugin.process_audio(&mut audio, 2);
    assert!(audio.iter().any(|sample| *sample != 0.0));
    assert!(!child.is_crashed());
}

#[cfg(unix)]
#[test]
fn a_dead_bridge_silences_its_device_and_says_so() {
    let fixture = Fixture::new();
    let (mut plugin, child) = effect(&fixture, None);
    send(child.process_id(), libc::SIGKILL);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !child.is_crashed() {
        assert!(Instant::now() < deadline, "death goes unnoticed");
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut audio = signal(256, 0);
    let start = Instant::now();
    plugin.process_audio(&mut audio, 2);
    assert!(start.elapsed() < Duration::from_millis(50));
    assert!(audio.iter().all(|sample| *sample == 0.0));
    assert!(plugin.take_processing_error().is_some());
    assert!(!plugin.processing_configuration_valid());
}

#[test]
fn the_extra_buffer_delays_the_same_sound_by_what_it_declares() {
    let fixture = Fixture::new();
    let (mut straight, child) = effect(&fixture, None);
    child.set_offline(true);
    let (mut delayed, delayed_child) = effect(&fixture, None);
    delayed_child.set_offline(true);
    delayed.set_extra_delay(FRAMES);
    assert_eq!(delayed.latency_samples(), FRAMES);

    // Blocks of every size, some longer than the delay.
    let sizes = [512, 1, 33, 512, 1_300, 7, 512, 512];
    let (mut now, mut later) = (Vec::new(), Vec::new());
    let allocations = {
        let mut heap = 0;
        for (turn, &frames) in sizes.iter().enumerate() {
            let mut a = signal(frames, turn);
            let mut b = a.clone();
            straight.process_audio(&mut a, 2);
            let (allocated, freed) = count_activity(|| delayed.process_audio(&mut b, 2));
            heap += allocated + freed;
            now.extend(a);
            later.extend(b);
        }
        heap
    };
    assert_eq!(allocations, 0);
    assert_eq!(delayed.take_processing_error(), None);
    let delay = FRAMES as usize * 2;
    assert!(later[..delay].iter().all(|&sample| sample == 0.0));
    assert_eq!(later[delay..], now[..now.len() - delay]);
    assert!(now.iter().any(|&sample| sample.abs() > 0.1));
}

#[test]
fn the_wheels_and_aftertouch_reach_a_plugin_in_its_bridge() {
    use foniq_core::midi_expression::MidiExpression;
    let fixture = Fixture::new();
    let (mut plugin, child) = load(&fixture, "foniq.fixture.instrument", true, None);
    child.set_offline(true);
    plugin.expression(MidiExpression::PitchBend(-1));
    plugin.expression(MidiExpression::ModWheel(90));
    plugin.expression(MidiExpression::Pressure(30));
    let mut audio = vec![0.0; 512 * 2];
    plugin.process_audio(&mut audio, 2);
    // The fixture echoes each MIDI message as a note: its status nibble as
    // the key, its value as the velocity.
    let played: Vec<(u8, u8)> = plugin
        .note_output()
        .expect("note output")
        .notes()
        .iter()
        .map(|note| (note.pitch, note.velocity))
        .collect();
    assert_eq!(played, [(0xE, 63), (0xB, 90), (0xD, 30)]);
    assert_eq!(plugin.take_processing_error(), None);
}
