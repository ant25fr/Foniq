//! Tests of the Windows wake-up.

use std::sync::Arc;
use std::time::Instant;

use super::*;

fn name(kind: &str) -> String {
    format!("foniq-signal-test-{}-{kind}", std::process::id())
}

#[test]
fn a_ring_wakes_the_other_opening_of_the_same_name() {
    let word = Arc::new(AtomicU32::new(0));
    let sleeper = Signal::open(&name("ring"));
    let ringer = Signal::open(&name("ring"));
    let seen = Arc::clone(&word);
    let thread = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(20));
        seen.store(1, Ordering::Release);
        ringer.wake(&seen);
    });
    let start = Instant::now();
    while word.load(Ordering::Acquire) == 0 {
        sleeper.sleep_while(&word, 0, Duration::from_secs(5));
        assert!(start.elapsed() < Duration::from_secs(4), "never woken");
    }
    thread.join().unwrap();
}

#[test]
fn a_short_limit_is_not_rounded_up_to_the_system_tick() {
    let word = AtomicU32::new(0);
    let signal = Signal::open(&name("limit"));
    let start = Instant::now();
    for _ in 0..20 {
        signal.sleep_while(&word, 0, Duration::from_millis(2));
    }
    // Twenty ticks of 16 ms would take over 300 ms.
    assert!(
        start.elapsed() < Duration::from_millis(200),
        "{:?}",
        start.elapsed()
    );
}
