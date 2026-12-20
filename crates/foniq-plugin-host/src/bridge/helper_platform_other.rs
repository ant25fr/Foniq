//! Window handling on other.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::properties::WmSizeHints;
use x11rb::protocol::xproto::{self, ConnectionExt as _};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::gui::GuiParent;
use crate::repaint::{self, Repaints};

struct X11 {
    conn: RustConnection,
    win: u32,
    wm_delete: u32,
    mapped: Cell<bool>,
    /// Last size known to the plugin, to ignore moves and echoes.
    size: Cell<(u32, u32)>,
    resizable: Cell<bool>,
    last_embed: Cell<Instant>,
    repaints: Cell<Repaints>,
}

impl X11 {
    /// The editor is owed a repaint: the window was shown or resized.
    fn repaint_later(&self) {
        let mut repaints = self.repaints.get();
        repaints.schedule(Instant::now());
        self.repaints.set(repaints);
    }

    /// Map the window and wait for the server: the plugin parents its
    /// editor from its own connection, so the window must exist there.
    fn map(&self) {
        let _ = self.conn.map_window(self.win);
        let _ = self.conn.sync();
        self.mapped.set(true);
        self.repaint_later();
    }

    /// The window opens at a provisional size before the editor reports
    /// its own. Drop the notifications of those sizes, which would
    /// otherwise reach the editor as a resize by the user.
    fn discard_stale_sizes(&self) {
        // Give the window manager time to apply the final size.
        std::thread::sleep(Duration::from_millis(50));
        let _ = self.conn.sync();
        while let Ok(Some(event)) = self.conn.poll_for_event() {
            self.note_close_request(&event);
        }
    }

    fn note_close_request(&self, event: &Event) {
        if let Event::ClientMessage(cm) = event {
            if cm.format == 32 && cm.data.as_data32()[0] == self.wm_delete {
                CLOSED.set(true);
            }
        }
    }

    /// A fixed-size editor locks the window with min == max hints.
    fn apply_size_hints(&self, width: u32, height: u32) {
        let lock = (!self.resizable.get()).then_some((width as i32, height as i32));
        let hints = WmSizeHints {
            min_size: lock,
            max_size: lock,
            ..Default::default()
        };
        let _ = hints.set_normal_hints(&self.conn, self.win);
    }
}

thread_local! {
    static STATE: RefCell<Option<X11>> = const { RefCell::new(None) };
    static CLOSED: Cell<bool> = const { Cell::new(false) };
}

fn intern_atom(conn: &RustConnection, name: &str) -> Option<u32> {
    conn.intern_atom(false, name.as_bytes())
        .ok()?
        .reply()
        .ok()
        .map(|r| r.atom)
}

pub fn init() {}

pub fn ensure_window(width: u32, height: u32, title: &str) -> bool {
    STATE.with(|s| {
        let mut slot = s.borrow_mut();
        if slot.is_none() {
            let (conn, screen_num) = match RustConnection::connect(None) {
                Ok(v) => v,
                Err(_) => return false,
            };
            let screen = conn.setup().roots[screen_num].clone();
            let wm_protocols = intern_atom(&conn, "WM_PROTOCOLS").unwrap_or(0);
            let wm_delete = intern_atom(&conn, "WM_DELETE_WINDOW").unwrap_or(0);
            let win = match conn.generate_id() {
                Ok(id) => id,
                Err(_) => return false,
            };
            if conn
                .create_window(
                    x11rb::COPY_DEPTH_FROM_PARENT,
                    win,
                    screen.root,
                    100,
                    100,
                    width.max(320) as u16,
                    height.max(240) as u16,
                    0,
                    xproto::WindowClass::INPUT_OUTPUT,
                    0,
                    &xproto::CreateWindowAux::new()
                        .event_mask(xproto::EventMask::STRUCTURE_NOTIFY),
                )
                .is_err()
            {
                return false;
            }
            let _ = conn.change_property8(
                xproto::PropMode::REPLACE,
                win,
                xproto::AtomEnum::WM_NAME,
                xproto::AtomEnum::STRING,
                title.as_bytes(),
            );
            if wm_protocols != 0 && wm_delete != 0 {
                let _ = conn.change_property32(
                    xproto::PropMode::REPLACE,
                    win,
                    wm_protocols,
                    xproto::AtomEnum::ATOM,
                    &[wm_delete],
                );
            }
            *slot = Some(X11 {
                conn,
                win,
                wm_delete,
                mapped: Cell::new(false),
                size: Cell::new((width.max(320), height.max(240))),
                resizable: Cell::new(true),
                last_embed: Cell::new(Instant::now()),
                repaints: Cell::default(),
            });
        }
        true
    }) && {
        resize_to_content(width, height);
        STATE.with(|s| {
            if let Some(x) = &*s.borrow() {
                x.map();
            }
        });
        true
    }
}

pub fn set_resizable(resizable: bool, width: u32, height: u32) {
    STATE.with(|s| {
        if let Some(x) = &*s.borrow() {
            x.resizable.set(resizable);
            x.apply_size_hints(width, height);
            let _ = x.conn.flush();
        }
    });
}

pub fn parent_handle() -> GuiParent {
    STATE.with(|s| {
        s.borrow()
            .as_ref()
            .map(|x| GuiParent::X11(x.win))
            .unwrap_or(GuiParent::X11(0))
    })
}

pub fn resize_to_content(width: u32, height: u32) {
    STATE.with(|s| {
        if let Some(x) = &*s.borrow() {
            x.size.set((width.max(1), height.max(1)));
            // Move the lock first or the window manager refuses the size.
            x.apply_size_hints(width.max(1), height.max(1));
            let _ = x.conn.configure_window(
                x.win,
                &xproto::ConfigureWindowAux::new()
                    .width(width.max(1))
                    .height(height.max(1)),
            );
            x.repaint_later();
            let _ = x.conn.flush();
        }
    });
}

pub fn show_window() {
    STATE.with(|s| {
        if let Some(x) = &*s.borrow() {
            x.map();
            x.discard_stale_sizes();
        }
    });
}

pub fn hide_window() {
    STATE.with(|s| {
        if let Some(x) = &*s.borrow() {
            let _ = x.conn.unmap_window(x.win);
            let _ = x.conn.flush();
            x.mapped.set(false);
        }
    });
}

pub fn raise_window() {
    STATE.with(|s| {
        if let Some(x) = &*s.borrow() {
            let _ = x.conn.configure_window(
                x.win,
                &xproto::ConfigureWindowAux::new().stack_mode(xproto::StackMode::ABOVE),
            );
            x.map();
        }
    });
}

pub fn is_visible() -> bool {
    STATE.with(|s| s.borrow().as_ref().is_some_and(|x| x.mapped.get()))
}

pub fn take_gui_closed() -> bool {
    CLOSED.replace(false)
}

pub fn pump_messages() {
    STATE.with(|s| {
        let Some(x) = &*s.borrow() else {
            std::thread::sleep(std::time::Duration::from_millis(1));
            return;
        };
        while let Ok(Some(event)) = x.conn.poll_for_event() {
            match event {
                Event::ConfigureNotify(cfg) => {
                    let (w, h) = (cfg.width as u32, cfg.height as u32);
                    if w > 0 && h > 0 && (w, h) != x.size.get() {
                        x.size.set((w, h));
                        x.repaint_later();
                        let _ = super::with_gui(|g| {
                            if let Some((w, h)) = g.resize_from_host(w, h) {
                                x.size.set((w, h));
                                let _ = x.conn.configure_window(
                                    x.win,
                                    &xproto::ConfigureWindowAux::new().width(w).height(h),
                                );
                            }
                        });
                    }
                }
                other => x.note_close_request(&other),
            }
        }
        if x.mapped.get() && x.last_embed.get().elapsed() >= Duration::from_millis(100) {
            x.last_embed.set(Instant::now());
            let (w, h) = x.size.get();
            let _ = crate::xembed::sync_clients(&x.conn, x.win, w, h);
        }
        let mut repaints = x.repaints.get();
        if x.mapped.get() && repaints.due(Instant::now()) {
            repaint::expose_children(&x.conn, x.win);
        }
        x.repaints.set(repaints);
        let _ = x.conn.flush();
    });
}
