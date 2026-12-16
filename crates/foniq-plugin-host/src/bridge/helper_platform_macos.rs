//! Window handling on macos.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSView, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use crate::gui::GuiParent;

thread_local! {
    static STATE: RefCell<Option<(Retained<NSWindow>, Retained<NSView>)>> =
        const { RefCell::new(None) };
    static CLOSED: Cell<bool> = const { Cell::new(false) };
    static WAS_VISIBLE: Cell<bool> = const { Cell::new(false) };
}

fn ns_size((w, h): (u32, u32)) -> NSSize {
    NSSize::new(w as f64, h as f64)
}

pub fn init() {
    // JUCE/AppKit need a shared NSApplication on the main thread.
    if let Some(mtm) = MainThreadMarker::new() {
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    }
}

pub fn ensure_window(width: u32, height: u32, title: &str) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    STATE.with(|s| {
        let mut slot = s.borrow_mut();
        if slot.is_none() {
            let style = NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::Miniaturizable
                | NSWindowStyleMask::Resizable;
            let window = unsafe {
                NSWindow::initWithContentRect_styleMask_backing_defer(
                    NSWindow::alloc(mtm),
                    NSRect::new(NSPoint::new(0.0, 0.0), ns_size((width, height))),
                    style,
                    NSBackingStoreType::Buffered,
                    false,
                )
            };
            unsafe {
                window.setReleasedWhenClosed(false);
            }
            window.setTitle(&NSString::from_str(title));
            let Some(view) = window.contentView() else {
                return false;
            };
            *slot = Some((window, view));
        }
        true
    })
}

pub fn parent_handle() -> GuiParent {
    STATE.with(|s| match &*s.borrow() {
        Some((_, view)) => GuiParent::Cocoa(Retained::as_ptr(view) as *mut std::ffi::c_void),
        None => GuiParent::Cocoa(std::ptr::null_mut()),
    })
}

pub fn resize_to_content(width: u32, height: u32) {
    STATE.with(|s| {
        if let Some((window, _)) = &*s.borrow() {
            window.setContentSize(ns_size((width, height)));
        }
    });
}

pub fn show_window() {
    STATE.with(|s| {
        if let Some((window, _)) = &*s.borrow() {
            window.center();
            window.makeKeyAndOrderFront(None);
            WAS_VISIBLE.set(true);
        }
    });
}

pub fn hide_window() {
    STATE.with(|s| {
        if let Some((window, _)) = &*s.borrow() {
            window.orderOut(None);
        }
    });
}

pub fn raise_window() {
    show_window();
}

pub fn is_visible() -> bool {
    STATE.with(|s| {
        s.borrow()
            .as_ref()
            .is_some_and(|(window, _)| window.isVisible())
    })
}

pub fn take_gui_closed() -> bool {
    CLOSED.replace(false)
}

pub fn pump_messages() {
    // Run the run loop briefly so AppKit/JUCE deliver events, then check
    // whether the user closed the window.
    unsafe {
        core_foundation::runloop::CFRunLoopRunInMode(
            core_foundation::runloop::kCFRunLoopDefaultMode,
            0.0,
            1,
        );
    }
    STATE.with(|s| {
        if let Some((window, _)) = &*s.borrow() {
            let visible = window.isVisible();
            let was = WAS_VISIBLE.replace(visible);
            if was && !visible {
                CLOSED.set(true);
            }
        }
    });
}
