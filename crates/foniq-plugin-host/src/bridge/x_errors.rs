//! Xlib ends the process on any protocol error unless a handler is set. A
//! plugin editor that names a window property the server does not know would
//! take its bridge, and so its sound, with it: the error is reported instead.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};

/// Errors reported before the rest go unsaid: an editor can repeat one on
/// every repaint.
const REPORTS: u32 = 8;

/// The leading fields of Xlib's `XErrorEvent`.
#[repr(C)]
struct ErrorEvent {
    kind: libc::c_int,
    display: *mut c_void,
    resource: libc::c_ulong,
    serial: libc::c_ulong,
    error_code: u8,
    request_code: u8,
    minor_code: u8,
}

type InitThreads = unsafe extern "C" fn() -> libc::c_int;
type Handler = unsafe extern "C" fn(*mut c_void, *const ErrorEvent) -> libc::c_int;
type SetHandler = unsafe extern "C" fn(Option<Handler>) -> Option<Handler>;

unsafe extern "C" fn report(_: *mut c_void, event: *const ErrorEvent) -> libc::c_int {
    // SAFETY: Xlib passes a valid event for the duration of the call.
    if let Some(event) = unsafe { event.as_ref() } {
        static SEEN: AtomicU32 = AtomicU32::new(0);
        if SEEN.fetch_add(1, Ordering::Relaxed) >= REPORTS {
            return 0;
        }
        eprintln!(
            "foniq: X error {} on request {} ignored",
            event.error_code, event.request_code
        );
    }
    0
}

/// Readies Xlib for the editors, where it is installed: it is told that
/// several threads will use it, which toolkits such as JUCE expect to be
/// said before any other call, and its fatal error handler is replaced.
pub(super) fn keep_running() {
    // SAFETY: loading the system's Xlib runs only its own initializers.
    let Ok(library) = (unsafe { libloading::Library::new("libX11.so.6") }) else {
        return;
    };
    // SAFETY: the symbol has this signature in every Xlib.
    if let Ok(init) = unsafe { library.get::<InitThreads>(b"XInitThreads\0") } {
        // SAFETY: no thread of this process has used Xlib yet.
        unsafe { init() };
    }
    // SAFETY: the symbol has this signature in every Xlib.
    if let Ok(set) = unsafe { library.get::<SetHandler>(b"XSetErrorHandler\0") } {
        // SAFETY: the handler is a plain function that stays valid.
        unsafe { set(Some(report)) };
    }
    // The handler is Xlib's from here on: the library must stay loaded.
    std::mem::forget(library);
}
