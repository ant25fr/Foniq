//! A plugin editor hosted in this process makes X requests of its own, and
//! some fail: a window asked about as it closes. Xlib has one error handler
//! per process, winit's, which keeps the last error and takes it for the
//! outcome of its own next request, then panics: changing focus was enough to
//! end the application. Once an editor has been hosted, errors are reported
//! and kept from winit.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Errors reported before the rest go unsaid: an editor can repeat one on
/// every repaint.
const REPORTS: u32 = 8;

static HOSTED: AtomicBool = AtomicBool::new(false);
static SEEN: AtomicU32 = AtomicU32::new(0);

/// An editor is about to open in this process.
pub(super) fn editor_hosted() {
    HOSTED.store(true, Ordering::Relaxed);
}

/// Whether winit must not see the error that just came.
fn keep_from_winit() -> bool {
    if !HOSTED.load(Ordering::Relaxed) {
        return false;
    }
    if SEEN.fetch_add(1, Ordering::Relaxed) < REPORTS {
        eprintln!("vibez: X error ignored while hosting a plugin editor");
    }
    true
}

/// Registers the filter, to be called once before the window opens.
pub(crate) fn outlive_editor_errors() {
    winit::platform::x11::register_xlib_error_hook(Box::new(|_, _| keep_from_winit()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_are_winits_until_an_editor_is_hosted() {
        assert!(!keep_from_winit());
        editor_hosted();
        assert!(keep_from_winit());
    }
}
