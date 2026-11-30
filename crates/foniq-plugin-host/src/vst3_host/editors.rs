//! Which edit controllers have a view on screen, so a plugin watched in its
//! editor is never left to sleep. Read on the audio thread: no lock.

use std::sync::atomic::{AtomicUsize, Ordering};

/// More editors than a screen holds; one past them only lets its plugin
/// sleep.
const SLOTS: usize = 128;

static OPEN: [AtomicUsize; SLOTS] = [const { AtomicUsize::new(0) }; SLOTS];

/// A view of `controller` is on screen.
pub(crate) fn opened(controller: usize) {
    if controller == 0 || is_open(controller) {
        return;
    }
    for slot in &OPEN {
        if slot
            .compare_exchange(0, controller, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            return;
        }
    }
}

/// And no longer.
pub(crate) fn closed(controller: usize) {
    for slot in &OPEN {
        let _ = slot.compare_exchange(controller, 0, Ordering::AcqRel, Ordering::Relaxed);
    }
}

pub(crate) fn is_open(controller: usize) -> bool {
    controller != 0
        && OPEN
            .iter()
            .any(|slot| slot.load(Ordering::Acquire) == controller)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_editor_is_open_until_it_closes() {
        let (one, other) = (0x1000, 0x2000);
        assert!(!is_open(one) && !is_open(0));
        opened(one);
        opened(one);
        opened(other);
        assert!(is_open(one) && is_open(other));
        closed(one);
        assert!(!is_open(one) && is_open(other));
        closed(other);
    }
}
