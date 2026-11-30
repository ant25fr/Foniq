//! The bridge's wake-up on Windows: a named event both processes open, so a
//! sleeper wakes as soon as it is rung instead of looking again and again.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateWaitableTimerExW, SetEvent, SetWaitableTimer, WaitForMultipleObjects,
    WaitForSingleObject, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS,
};

/// An auto-reset event, and this process's own timer for the time limit: a
/// plain wait would round it up to the system's tick of about 16 ms.
pub(crate) struct Signal {
    event: HANDLE,
    timer: HANDLE,
}

// SAFETY: event and timer handles may be used from any thread. Each side's
// signal is waited on by one thread at a time.
unsafe impl Send for Signal {}
// SAFETY: as above.
unsafe impl Sync for Signal {}

impl Signal {
    /// Creates the event called `name`, or opens it if the other side has.
    pub fn open(name: &str) -> Self {
        let name: Vec<u16> = format!("Local\\{name}")
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: the name ends in a zero and outlives the call.
        let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
        // SAFETY: an unnamed timer with default security.
        let timer = unsafe {
            CreateWaitableTimerExW(
                std::ptr::null(),
                std::ptr::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            )
        };
        Self { event, timer }
    }

    /// Sleeps while `word` still holds `seen`, for at most `limit`. It may
    /// return early, so callers check the word and their own deadline again.
    pub fn sleep_while(&self, word: &AtomicU32, seen: u32, limit: Duration) {
        if word.load(Ordering::Acquire) != seen {
            return;
        }
        if self.event.is_null() {
            super::wait::nap_while(word, seen, limit);
            return;
        }
        // A negative due time is relative, in steps of 100 ns.
        let due = -((limit.as_nanos() / 100).clamp(1, i64::MAX as u128) as i64);
        // SAFETY: both handles are live; the due time outlives the call. A
        // ring that came before this wait left the event set.
        unsafe {
            let timed = !self.timer.is_null()
                && SetWaitableTimer(self.timer, &due, 0, None, std::ptr::null(), 0) != 0;
            if timed {
                let handles = [self.event, self.timer];
                WaitForMultipleObjects(2, handles.as_ptr(), 0, u32::MAX);
            } else {
                let millis = limit.as_millis().clamp(1, u128::from(u32::MAX - 1)) as u32;
                WaitForSingleObject(self.event, millis);
            }
        }
    }

    /// Wakes whoever sleeps on this signal.
    pub fn wake(&self, _word: &AtomicU32) {
        if !self.event.is_null() {
            // SAFETY: the handle is live.
            unsafe { SetEvent(self.event) };
        }
    }
}

impl Drop for Signal {
    fn drop(&mut self) {
        for handle in [self.event, self.timer] {
            if !handle.is_null() {
                // SAFETY: the handle is this signal's own, closed once.
                unsafe { CloseHandle(handle) };
            }
        }
    }
}

#[cfg(test)]
#[path = "wait_windows_tests.rs"]
mod tests;
