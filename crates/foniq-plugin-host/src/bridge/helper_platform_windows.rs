//! Window handling on windows.

use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

use windows_sys::Win32::Foundation::{
    GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::ValidateRect;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::gui::GuiParent;

/// The bridge window, created and destroyed on the helper's main thread.
static BRIDGE_HWND: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

fn bridge_hwnd() -> HWND {
    BRIDGE_HWND.load(Ordering::SeqCst)
}
static GUI_CLOSED: AtomicBool = AtomicBool::new(false);
static REGISTERED: AtomicBool = AtomicBool::new(false);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLOSE => {
            GUI_CLOSED.store(true, Ordering::SeqCst);
            ShowWindow(hwnd, SW_HIDE);
            0
        }
        WM_SIZE => {
            // Forward the new client size to the plugin editor.
            let w = (lparam & 0xFFFF) as u32;
            let h = (lparam >> 16) as u32;
            if w > 0 && h > 0 {
                let _ = super::with_gui(|g| {
                    if let Some((w, h)) = g.resize_from_host(w, h) {
                        let _ = g.set_size(w, h);
                    }
                });
            }
            0
        }
        WM_DESTROY => {
            BRIDGE_HWND.store(std::ptr::null_mut(), Ordering::SeqCst);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn init() {}

/// Create the bridge window if needed and set its client area to
/// `width` x `height`.
pub fn ensure_window(width: u32, height: u32, title: &str) -> bool {
    // SAFETY: these Win32 calls run on the helper's main thread, which creates and destroys the
    // bridge window; the handle is checked non-null before use and any other argument is a
    // local that outlives the call.
    unsafe {
        if !REGISTERED.load(Ordering::SeqCst) {
            let hinstance = GetModuleHandleW(std::ptr::null());
            let class = wide("FoniqPluginBridgeWnd");
            let mut wc: WNDCLASSEXW = std::mem::zeroed();
            wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            wc.style = CS_HREDRAW | CS_VREDRAW;
            wc.lpfnWndProc = Some(wnd_proc);
            wc.hInstance = hinstance;
            wc.lpszClassName = class.as_ptr();
            wc.hbrBackground = std::ptr::null_mut();
            let atom = RegisterClassExW(&wc);
            if atom == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return false;
            }
            REGISTERED.store(true, Ordering::SeqCst);
        }
        if bridge_hwnd().is_null() {
            let hinstance = GetModuleHandleW(std::ptr::null());
            let class = wide("FoniqPluginBridgeWnd");
            let title_w = wide(title);
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                title_w.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinstance,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                return false;
            }
            BRIDGE_HWND.store(hwnd, Ordering::SeqCst);
        }
        resize_to_content(width, height);
        true
    }
}

pub fn parent_handle() -> GuiParent {
    GuiParent::Win32(bridge_hwnd())
}

/// Resize the window so its CLIENT area is width x height.
pub fn resize_to_content(width: u32, height: u32) {
    // SAFETY: these Win32 calls run on the helper's main thread, which creates and destroys the
    // bridge window; the handle is checked non-null before use and any other argument is a
    // local that outlives the call.
    unsafe {
        let hwnd = bridge_hwnd();
        if hwnd.is_null() {
            return;
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        };
        AdjustWindowRectEx(&mut rect, style, 0, ex_style);
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            rect.right - rect.left,
            rect.bottom - rect.top,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

pub fn show_window() {
    // SAFETY: these Win32 calls run on the helper's main thread, which creates and destroys the
    // bridge window; the handle is checked non-null before use and any other argument is a
    // local that outlives the call.
    unsafe {
        if !bridge_hwnd().is_null() {
            ShowWindow(bridge_hwnd(), SW_SHOW);
        }
    }
}

pub fn hide_window() {
    // SAFETY: these Win32 calls run on the helper's main thread, which creates and destroys the
    // bridge window; the handle is checked non-null before use and any other argument is a
    // local that outlives the call.
    unsafe {
        if !bridge_hwnd().is_null() {
            ShowWindow(bridge_hwnd(), SW_HIDE);
        }
    }
}

pub fn raise_window() {
    // SAFETY: these Win32 calls run on the helper's main thread, which creates and destroys the
    // bridge window; the handle is checked non-null before use and any other argument is a
    // local that outlives the call.
    unsafe {
        if !bridge_hwnd().is_null() {
            SetForegroundWindow(bridge_hwnd());
            ShowWindow(bridge_hwnd(), SW_RESTORE);
        }
    }
}

pub fn is_visible() -> bool {
    let hwnd = bridge_hwnd();
    // SAFETY: `hwnd` is the bridge window or null (checked first); `IsWindowVisible` only reads
    // its state and the window is created and destroyed on this thread.
    !hwnd.is_null() && unsafe { IsWindowVisible(hwnd) } != 0
}

pub fn take_gui_closed() -> bool {
    GUI_CLOSED.swap(false, Ordering::SeqCst)
}

pub fn pump_messages() {
    // SAFETY: these Win32 calls run on the helper's main thread, which creates and destroys the
    // bridge window; the handle is checked non-null before use and any other argument is a
    // local that outlives the call.
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        // Avoid a busy loop when no message is pending.
        if bridge_hwnd().is_null() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
}

// Keep GDI import used (ValidateRect silences unused-import on some
// feature sets; the class brush is null so no painting is needed).
#[allow(dead_code)]
unsafe fn _keep(_h: HWND) {
    let r = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let _ = ValidateRect(std::ptr::null_mut(), &r);
}
