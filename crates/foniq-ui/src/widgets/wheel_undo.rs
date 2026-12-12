//! One undo step for a run of wheel notches, as Live keeps one per change.

use std::time::{Duration, Instant};

use crate::state::UndoGestureId;

/// A pause this long ends the adjustment.
const PAUSE: Duration = Duration::from_secs(1);

#[derive(Debug, Default)]
pub struct WheelUndo(Option<(UndoGestureId, Instant)>);

impl WheelUndo {
    /// The gesture the notch turned now belongs to.
    pub fn notch(&mut self) -> UndoGestureId {
        let gesture = match self.0 {
            Some((gesture, at)) if at.elapsed() < PAUSE => gesture,
            _ => UndoGestureId::new(),
        };
        self.0 = Some((gesture, Instant::now()));
        gesture
    }

    /// A click ends the adjustment.
    pub fn end(&mut self) {
        self.0 = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notches_share_a_gesture_until_a_click() {
        let mut wheel = WheelUndo::default();
        let first = wheel.notch();
        assert_eq!(wheel.notch(), first);
        wheel.end();
        assert_ne!(wheel.notch(), first);
    }
}
