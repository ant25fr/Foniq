//! Asking an editor to paint again once its window has settled.
//!
//! The editor draws from its own connection. What it paints while the window
//! manager is still showing or resizing the window around it is lost, and
//! some toolkits then leave those parts black until the pointer passes over
//! them.

use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, Window};

/// When to ask again, counted from the last change of the window: soon for
/// most editors, later for one that was slow to appear.
const AFTER: [Duration; 3] = [
    Duration::from_millis(250),
    Duration::from_secs(1),
    Duration::from_secs(3),
];

/// Windows nested deeper than this under the host's are left alone.
const DEPTH: u32 = 8;

/// The repaints still owed since the window last changed.
#[derive(Debug, Clone, Copy, Default)]
pub struct Repaints {
    changed: Option<Instant>,
    asked: usize,
}

impl Repaints {
    /// The window was shown or resized.
    pub fn schedule(&mut self, now: Instant) {
        *self = Self {
            changed: Some(now),
            asked: 0,
        };
    }

    /// True once for each moment that has come.
    pub fn due(&mut self, now: Instant) -> bool {
        let Some(changed) = self.changed else {
            return false;
        };
        let reached = AFTER
            .iter()
            .take_while(|&&after| now.saturating_duration_since(changed) >= after)
            .count();
        let due = reached > self.asked;
        self.asked = reached;
        if reached == AFTER.len() {
            self.changed = None;
        }
        due
    }
}

/// Sends an expose event to every window under `host`. A window that closed
/// in the meantime is skipped.
pub fn expose_children(conn: &impl Connection, host: Window) {
    expose_below(conn, host, DEPTH);
}

fn expose_below(conn: &impl Connection, parent: Window, depth: u32) {
    let Some(tree) = conn
        .query_tree(parent)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
    else {
        return;
    };
    for child in tree.children {
        // A zero size means the whole window.
        if let Ok(cookie) = conn.clear_area(true, child, 0, 0, 0, 0) {
            cookie.ignore_error();
        }
        if depth > 1 {
            expose_below(conn, child, depth - 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_moment_asks_once_and_a_change_starts_over() {
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        let mut repaints = Repaints::default();
        assert!(!repaints.due(at(0)), "nothing changed yet");
        repaints.schedule(at(0));
        assert!(!repaints.due(at(100)));
        assert!(repaints.due(at(260)));
        assert!(!repaints.due(at(500)));
        assert!(repaints.due(at(1_100)));
        repaints.schedule(at(2_000));
        assert!(!repaints.due(at(2_100)));
        // A late look asks once for all the moments it missed.
        assert!(repaints.due(at(9_000)));
        assert!(!repaints.due(at(60_000)));
    }
}
