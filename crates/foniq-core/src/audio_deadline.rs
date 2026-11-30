//! When the block the audio thread is rendering is due, for devices that wait
//! on another process: however many there are, they share what is left of it.
//!
//! The value belongs to its thread, so a render on another thread, which has
//! no deadline, never sees the live one.

use std::cell::Cell;
use std::time::Instant;

thread_local! {
    static DEADLINE: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Holds a deadline for as long as it lives.
#[must_use]
pub struct Scope {
    previous: Option<Instant>,
}

/// Declares that what this thread does until the scope ends is due by `due`.
pub fn until(due: Instant) -> Scope {
    Scope {
        previous: DEADLINE.replace(Some(due)),
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        DEADLINE.set(self.previous);
    }
}

/// This thread's deadline, if it renders against one.
pub fn current() -> Option<Instant> {
    DEADLINE.get()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_deadline_holds_for_its_scope_and_its_thread_only() {
        assert_eq!(current(), None);
        let due = Instant::now() + Duration::from_millis(5);
        {
            let _scope = until(due);
            assert_eq!(current(), Some(due));
            std::thread::spawn(|| assert_eq!(current(), None))
                .join()
                .unwrap();
        }
        assert_eq!(current(), None);
    }
}
