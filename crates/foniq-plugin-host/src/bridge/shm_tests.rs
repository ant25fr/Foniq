//! The shared region's two ends talking within one process.

use super::*;

fn ports() -> (HostPort, BridgePort) {
    let host = HostPort::create().expect("shared memory");
    let bridge = BridgePort::open(host.path()).expect("second mapping");
    host.unlink();
    (host, bridge)
}

#[test]
fn a_block_goes_over_and_comes_back_processed() {
    let (mut host, bridge) = ports();
    assert!(!host.busy());
    assert!(bridge.pending().is_none());
    let side = [0.5, 0.25, 0.125, 1.0];
    host.push(Event::NoteOn {
        pitch: 60,
        velocity: 100,
        frame: 1,
    });
    host.submit(
        &[1.0, 2.0, 3.0, 4.0],
        2,
        Some(DeviceAudioContext {
            musical_sample: 7,
            continuous_sample: 9,
            sample_rate: 48_000,
            bpm: 128.5,
            playing: true,
        }),
        std::iter::once(BlockInput {
            id: 3,
            channels: 2,
            samples: &side,
            connected: true,
        }),
    );
    // Queued after the block: it belongs to the next one.
    host.push(Event::Reset);
    assert!(host.busy());

    let pending = bridge.pending().expect("a block");
    assert_eq!((pending.channels, pending.frames), (2, 2));
    assert_eq!(pending.context.map(|c| c.bpm), Some(128.5));
    let mut events = Vec::new();
    bridge.drain(Some(pending.event_limit), |event| events.push(event));
    assert_eq!(
        events,
        [Event::NoteOn {
            pitch: 60,
            velocity: 100,
            frame: 1
        }]
    );
    bridge.process(&pending, |audio, inputs| {
        assert_eq!(
            inputs,
            [LentInput {
                id: 3,
                channels: 2,
                samples: &side,
                connected: true
            }]
        );
        audio.iter_mut().for_each(|sample| *sample *= 2.0);
    });
    let mut played = NoteOutput::default();
    played.push(BlockNote::on(1, 72, 90));
    let moved = [ParamChange {
        index: 3,
        value: 0.25,
    }];
    bridge.answer(&pending, true, 64, false, Some(&played), &moved);

    assert!(host.wait(Duration::from_secs(1), || false));
    let mut audio = [0.0; 4];
    let mut notes = NoteOutput::default();
    let reply = host.collect(&mut audio, &mut notes, 100);
    let mut changes = Vec::new();
    host.changes(|change| changes.push(change));
    assert_eq!(changes, moved);
    assert_eq!(
        reply,
        Reply {
            ok: true,
            latency: 64,
            restart: false
        }
    );
    assert_eq!(audio, [2.0, 4.0, 6.0, 8.0]);
    assert_eq!(notes.notes(), [BlockNote::on(101, 72, 90)]);
    let mut left = Vec::new();
    bridge.drain(None, |event| left.push(event));
    assert_eq!(left, [Event::Reset]);
}

#[test]
fn waiting_for_a_silent_bridge_ends_at_the_limit() {
    let (mut host, _bridge) = ports();
    host.submit(&[0.0; 8], 2, None, std::iter::empty());
    let start = Instant::now();
    assert!(!host.wait(Duration::from_millis(30), || false));
    let waited = start.elapsed();
    assert!(waited >= Duration::from_millis(30), "{waited:?}");
    assert!(waited < Duration::from_millis(500), "{waited:?}");
    assert!(host.busy());
    // A bridge known to be gone is not waited for.
    let start = Instant::now();
    assert!(!host.wait(Duration::from_secs(10), || true));
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[test]
fn a_full_ring_drops_edits_but_keeps_room_for_releases() {
    let (host, bridge) = ports();
    let mut accepted = 0;
    while host.push(Event::Param {
        index: 0,
        value: 0.5,
    }) {
        accepted += 1;
    }
    assert_eq!(accepted, EVENTS - EVENT_RESERVE);
    for _ in 0..EVENT_RESERVE {
        assert!(host.push(Event::NoteOff { pitch: 1, frame: 0 }));
    }
    assert!(!host.push(Event::Reset));
    let mut seen = 0;
    bridge.drain(None, |_| seen += 1);
    assert_eq!(seen, EVENTS);
    assert!(host.push(Event::Reset));
}

#[test]
fn a_bridge_on_another_thread_answers_a_thousand_blocks() {
    let (mut host, bridge) = ports();
    let worker = std::thread::spawn(move || {
        let mut answered = 0;
        while answered < 1_000 {
            let bell = bridge.bell();
            let Some(pending) = bridge.pending() else {
                bridge.sleep(bell, Duration::from_millis(100));
                continue;
            };
            bridge.process(&pending, |audio, _| {
                audio.iter_mut().for_each(|sample| *sample += 1.0);
            });
            bridge.answer(&pending, true, 0, false, None, &[]);
            answered += 1;
        }
    });
    let mut notes = NoteOutput::default();
    for turn in 0..1_000 {
        let mut audio = [turn as f32; 16];
        host.submit(&audio, 2, None, std::iter::empty());
        assert!(host.wait(Duration::from_secs(5), || false), "block {turn}");
        host.collect(&mut audio, &mut notes, 0);
        assert_eq!(audio, [turn as f32 + 1.0; 16]);
    }
    worker.join().unwrap();
}
