//! Sleeping until another process changes a shared word, without a lock or a
//! heap call once set up.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

#[cfg(windows)]
pub(crate) use super::wait_windows::Signal;

/// What one side sleeps on and the other rings. Both processes open it under
/// the same name.
#[cfg(not(windows))]
pub(crate) struct Signal;

#[cfg(target_os = "linux")]
impl Signal {
    /// The futex lives in the word itself: there is nothing to name.
    pub fn open(_name: &str) -> Self {
        Self
    }

    /// Sleeps while `word` still holds `seen`, for at most `limit`. It may
    /// return early, so callers check the word and their own deadline again.
    pub fn sleep_while(&self, word: &AtomicU32, seen: u32, limit: Duration) {
        let timeout = libc::timespec {
            tv_sec: limit.as_secs().min(i32::MAX as u64) as libc::time_t,
            tv_nsec: limit.subsec_nanos() as _,
        };
        // SAFETY: the word is live for the whole call, the timeout is a valid
        // relative time, and FUTEX_WAIT reads nothing else. The futex is
        // shared between processes, so it is not the private variant.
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
    pub fn wake(&self, word: &AtomicU32) {
        // SAFETY: FUTEX_WAKE only uses the word's address.
        unsafe {
            libc::syscall(libc::SYS_futex, word.as_ptr(), libc::FUTEX_WAKE, i32::MAX);
        }
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
impl Signal {
    pub fn open(_name: &str) -> Self {
        Self
    }

    pub fn sleep_while(&self, word: &AtomicU32, seen: u32, limit: Duration) {
        nap_while(word, seen, limit);
    }

    pub fn wake(&self, _word: &AtomicU32) {}
}

/// Without a wait shared between processes: nap briefly, and longer once the
/// other side is clearly idle.
#[cfg(not(target_os = "linux"))]
pub(super) fn nap_while(word: &AtomicU32, seen: u32, limit: Duration) {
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
