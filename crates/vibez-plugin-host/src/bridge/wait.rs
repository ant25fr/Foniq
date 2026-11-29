//! Sleeping until another process changes a shared word, without a lock or a
//! heap call on either side.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// Sleeps while `word` still holds `seen`, for at most `limit`. It may return
/// early, so callers check the word and their own deadline again.
#[cfg(target_os = "linux")]
pub(crate) fn sleep_while(word: &AtomicU32, seen: u32, limit: Duration) {
    let timeout = libc::timespec {
        tv_sec: limit.as_secs().min(i32::MAX as u64) as libc::time_t,
        tv_nsec: limit.subsec_nanos() as _,
    };
    // SAFETY: the word is live for the whole call, the timeout is a valid
    // relative time, and FUTEX_WAIT reads nothing else. The futex is shared
    // between processes, so it is not the private variant.
    unsafe {
        libc::syscall(
            libc::SYS_futex,
            word.as_ptr(),
            libc::FUTEX_WAIT,
            seen,
            &timeout as *const libc::timespec,
        );
    }
}

/// Wakes whoever sleeps on `word`.
#[cfg(target_os = "linux")]
pub(crate) fn wake(word: &AtomicU32) {
    // SAFETY: FUTEX_WAKE only uses the word's address.
    unsafe {
        libc::syscall(libc::SYS_futex, word.as_ptr(), libc::FUTEX_WAKE, i32::MAX);
    }
}

/// Windows and macOS offer no portable wait on a word shared between
/// processes: nap briefly, and longer once the other side is clearly idle.
#[cfg(not(target_os = "linux"))]
pub(crate) fn sleep_while(word: &AtomicU32, seen: u32, limit: Duration) {
    let start = std::time::Instant::now();
    while word.load(Ordering::Acquire) == seen {
        let waited = start.elapsed();
        if waited >= limit {
            return;
        }
        if waited < Duration::from_micros(200) {
            std::thread::yield_now();
        } else if waited < Duration::from_millis(20) {
            std::thread::sleep(Duration::from_micros(50));
        } else {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn wake(_word: &AtomicU32) {}

/// Looks at `word` a few times before sleeping, as most answers come within
/// microseconds.
pub(crate) fn spin_while(word: &AtomicU32, seen: u32) {
    for _ in 0..200 {
        if word.load(Ordering::Acquire) != seen {
            return;
        }
        std::hint::spin_loop();
    }
}
