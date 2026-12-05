//! `foniq-plugin-bridge` subprocess entry point.
//!
//! The bridge hosts ONE plugin instance in its own process. Its main thread
//! is the plugin's "UI thread" (JUCE binds its MessageManager here — the
//! same rule the in-process loader follows) and runs a platform message loop
//! for the plugin window. Two more threads serve the host:
//!
//! - one reads control frames from stdin and forwards them to the main thread
//!   (state, GUI and lifecycle are main-thread class in CLAP/VST3),
//! - the plugin's processing thread watches the shared memory (see
//!   [`super::shm`]): it applies the queued notes and parameter changes in
//!   order and processes each block in place.
//!
//! The plugin window is sized to the plugin's own preferred size (and follows
//! plugin-initiated resizes) on Windows, macOS and Linux.
//!
//! A crashing plugin kills this process; the parent detects it (EOF /
//! timeout / non-zero exit) and bypasses the device. The DAW is unaffected.

use std::cell::RefCell;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::Duration;

use foniq_core::routing::{ExternalInputBlock, ExternalInputId};

use super::late_notes::LateNotes;
use super::protocol::*;
use super::shm::{BridgePort, Event, ParamChange, MAX_CHANGES, MAX_INPUTS};
use crate::gui::PluginGuiHandle;
use crate::instance::PluginInstance;

thread_local! {
    /// The plugin GUI handle. Only ever touched from the bridge main thread
    /// (control handling + window procedure + runloop), like the in-process
    /// UI thread.
    static GUI: RefCell<Option<PluginGuiHandle>> = const { RefCell::new(None) };
}

fn with_gui<R>(f: impl FnOnce(&mut PluginGuiHandle) -> R) -> Option<R> {
    GUI.with(|g| g.borrow_mut().as_mut().map(f))
}

struct Shared {
    instance: Mutex<Option<Box<dyn PluginInstance>>>,
    stdout: Mutex<std::io::Stdout>,
    /// The memory shared with the host, once it has asked for it.
    audio: OnceLock<BridgePort>,
}

impl Shared {
    /// Runs `f` on the instance, after the events queued ahead of it.
    fn with_inst<R>(&self, f: impl FnOnce(&mut Box<dyn PluginInstance>) -> R) -> Result<R, String> {
        // A plugin panic while holding the lock must not poison the bridge.
        let mut guard = self.instance.lock().unwrap_or_else(|e| e.into_inner());
        let inst = guard
            .as_mut()
            .ok_or_else(|| "no plugin loaded".to_string())?;
        if let Some(port) = self.audio.get() {
            if port.pending().is_none() {
                port.drain(None, |event| apply(inst.as_mut(), event));
            }
        }
        Ok(f(inst))
    }

    fn write_frame(&self, frame: &[u8]) -> bool {
        let mut out = self.stdout.lock().unwrap_or_else(|e| e.into_inner());
        out.write_all(frame).is_ok() && out.flush().is_ok()
    }
}

/// Bridge binary entry point.
pub fn run() -> ExitCode {
    // Narrow what this process may do before any plugin code or thread exists.
    super::sandbox::harden_current_process();
    // This thread is the bridge's main thread: register it as the CLAP main
    // thread before any plugin code runs.
    crate::set_clap_main_thread();
    platform::init();
    #[cfg(not(any(windows, target_os = "macos")))]
    super::x_errors::keep_running();

    let stdout = std::io::stdout();
    let shared = Arc::new(Shared {
        instance: Mutex::new(None),
        stdout: Mutex::new(stdout),
        audio: OnceLock::new(),
    });
    let (main_tx, main_rx) = mpsc::channel::<ControlFrame>();
    let quit = Arc::new(AtomicBool::new(false));

    // Reader thread: control requests, forwarded to the main thread.
    {
        let quit = Arc::clone(&quit);
        std::thread::Builder::new()
            .name("foniq-bridge-control".into())
            .spawn(move || {
                let mut stdin = std::io::stdin().lock();
                while !quit.load(Ordering::SeqCst) {
                    let Ok(Some(frame)) = read_frame(&mut stdin) else {
                        break;
                    };
                    if frame.kind() != KIND_CONTROL {
                        continue;
                    }
                    if let Ok(request @ ControlFrame::Request { .. }) =
                        serde_json::from_slice::<ControlFrame>(frame.payload())
                    {
                        if main_tx.send(request).is_err() {
                            break;
                        }
                    }
                }
            })
            .expect("spawn bridge control thread");
    }

    // Processing thread: blocks and events from the shared memory.
    {
        let shared = Arc::clone(&shared);
        let quit = Arc::clone(&quit);
        std::thread::Builder::new()
            .name("foniq-bridge-audio".into())
            .spawn(move || {
                ask_for_realtime_priority();
                let mut late = LateNotes::default();
                let mut watch = ParamWatch::default();
                while !quit.load(Ordering::SeqCst) {
                    match shared.audio.get() {
                        Some(port) => serve_audio(&shared, port, &mut late, &mut watch),
                        None => std::thread::sleep(Duration::from_millis(1)),
                    }
                }
            })
            .expect("spawn bridge audio thread");
    }

    // Main thread: control requests + platform message loop.
    loop {
        match main_rx.recv_timeout(Duration::from_millis(2)) {
            Ok(ControlFrame::Request { seq, req }) => {
                let is_quit = matches!(req, BridgeRequest::Quit);
                let result = handle_control(&shared, req);
                let frame = encode_control(&ControlFrame::Response { seq, result });
                if !shared.write_frame(&frame) {
                    break;
                }
                if is_quit {
                    break;
                }
            }
            Ok(_) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        crate::poll_clap_events();
        // VST3 Linux editors repaint and handle input only from the host run
        // loop: without this the window stays blank.
        let _ = with_gui(|g| g.service_runloop());
        // Follow plugin-initiated resizes and keep the window matched to the
        // plugin's size.
        if let Some((w, h)) = take_requested_resize() {
            platform::resize_to_content(w, h);
            let _ = with_gui(|g| g.set_size(w, h));
        }
        if platform::take_gui_closed() {
            close_gui();
            let frame = encode_control(&ControlFrame::Event(BridgeEvent::GuiClosed));
            let _ = shared.write_frame(&frame);
        }
        platform::pump_messages();
    }

    quit.store(true, Ordering::SeqCst);
    tear_down(&shared);
    ExitCode::SUCCESS
}

/// Destroys the editor, then the plugin, on its main thread: leaving the
/// process with a live plugin skips its own cleanup, and some abort then.
fn tear_down(shared: &Shared) {
    close_gui();
    drop(GUI.with(|g| g.borrow_mut().take()));
    // Taken under the lock, so no block is half done.
    let instance = shared
        .instance
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    drop(instance);
}

/// Hands one queued event to the plugin.
fn apply(instance: &mut dyn PluginInstance, event: Event) {
    match event {
        Event::NoteOn {
            pitch,
            velocity,
            frame,
        } => instance.note_on_at(pitch, velocity, frame),
        Event::NoteOff { pitch, frame } => instance.note_off_at(pitch, frame),
        Event::Param { index, value } => {
            let _ = instance.set_param(index as usize, value);
        }
        Event::Expression { bytes } => {
            // Bytes from the host's ring: anything else is ignored.
            if let Some(expression) = foniq_core::midi_expression::MidiExpression::from_bytes(bytes)
            {
                instance.expression(expression);
            }
        }
        Event::Reset => instance.reset(),
        Event::StopProcessing => instance.stop_processing(),
    }
}

/// The processing thread runs ahead of ordinary threads where the system
/// allows it, as the host's own audio thread waits for it. Best effort: it
/// needs the right to use real-time scheduling.
fn ask_for_realtime_priority() {
    #[cfg(target_os = "linux")]
    {
        let priority = libc::sched_param { sched_priority: 60 };
        // SAFETY: sets this thread's own scheduling with a valid parameter.
        let refused = unsafe {
            libc::pthread_setschedparam(
                libc::pthread_self(),
                libc::SCHED_FIFO | libc::SCHED_RESET_ON_FORK,
                &priority,
            )
        };
        if refused != 0 {
            ask_the_system_for_realtime(refused);
        }
    }
}

/// Asks the desktop's real-time service (rtkit), which grants what a user
/// may not take alone, as the host's own audio thread is granted it.
#[cfg(target_os = "linux")]
fn ask_the_system_for_realtime(refused: libc::c_int) {
    // The service limits how long such a thread runs between two sleeps and
    // signals an overrun first: a slow block must not end the bridge.
    // SAFETY: ignoring a signal installs no handler of ours.
    unsafe { libc::signal(libc::SIGXCPU, libc::SIG_IGN) };
    // Zero frames lets the crate choose a budget for this rate.
    match audio_thread_priority::promote_current_thread_to_real_time(0, 48_000) {
        // Held for the thread's life, which is the process's: nothing has
        // to give the priority back.
        Ok(_) => log::debug!("bridge: real-time priority granted by the system"),
        Err(error) => {
            log::warn!("bridge: no real-time priority ({refused}; {error})");
        }
    }
}

/// Finds the parameters the plugin moved on its own, through its editor or a
/// preset, by comparing a stretch of them after each block with what the host
/// last knew.
#[derive(Default)]
struct ParamWatch {
    known: Vec<f32>,
    next: usize,
    found: Vec<ParamChange>,
    started: bool,
}

/// Parameters compared after one block: a plugin with thousands is gone
/// round in a few tens of blocks.
const COMPARED: usize = 128;

impl ParamWatch {
    /// Starts, once, from what the plugin holds before its first block, which
    /// is what the host was told when it loaded. It allocates, so only then.
    fn start(&mut self, instance: &dyn PluginInstance) {
        if !self.started {
            self.started = true;
            self.known = param_values(instance);
            self.found = Vec::with_capacity(MAX_CHANGES);
        }
    }

    /// The host moved a parameter itself: it is not news to it.
    fn sent(&mut self, event: Event) {
        if let Event::Param { index, value } = event {
            if let Some(known) = self.known.get_mut(index as usize) {
                *known = value;
            }
        }
    }

    fn changes(&mut self, instance: &dyn PluginInstance) -> &[ParamChange] {
        self.found.clear();
        let count = self.known.len();
        for _ in 0..COMPARED.min(count) {
            if self.found.len() == self.found.capacity() {
                break;
            }
            let index = self.next;
            self.next = (self.next + 1) % count;
            let value = crate::bridge::protocol::wire_f32(instance.get_param(index));
            if (value - self.known[index]).abs() > f32::EPSILON {
                self.known[index] = value;
                self.found.push(ParamChange {
                    index: index as u32,
                    value,
                });
            }
        }
        &self.found
    }
}

/// Answers the pending block, or passes on the events no block carries, or
/// sleeps until there is something to do.
fn serve_audio(shared: &Shared, port: &BridgePort, late: &mut LateNotes, watch: &mut ParamWatch) {
    let bell = port.bell();
    if port.pending().is_none() && !port.has_events() {
        port.sleep(bell, Duration::from_millis(100));
        return;
    }
    // A plugin panic while holding the lock must not poison the bridge.
    let mut guard = shared.instance.lock().unwrap_or_else(|e| e.into_inner());
    // Looked at again under the lock: a block may have arrived meanwhile.
    let Some(block) = port.pending() else {
        match guard.as_mut() {
            // No block carries these: they are heard at once.
            Some(instance) => port.drain(None, |event| {
                if event == Event::Reset {
                    late.clear();
                }
                watch.sent(event);
                apply(instance.as_mut(), event)
            }),
            None => port.drain(None, |_| {}),
        }
        return;
    };
    let Some(instance) = guard.as_mut() else {
        port.drain(Some(block.event_limit), |_| {});
        port.answer(&block, false, 0, false, None, &[]);
        return;
    };
    watch.start(instance.as_ref());
    let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let frames = block.frames as u32;
        late.start(frames, |event| apply(instance.as_mut(), event));
        port.drain(Some(block.event_limit), |event| {
            watch.sent(event);
            late.hear(event, frames, |event| apply(instance.as_mut(), event))
        });
        if let Some(context) = block.context {
            instance.set_audio_context(context);
        }
        port.process(&block, |audio, lent| {
            let inputs: [ExternalInputBlock<'_>; MAX_INPUTS] = std::array::from_fn(|index| {
                let input = lent.get(index);
                ExternalInputBlock {
                    id: ExternalInputId(input.map_or(0, |input| input.id)),
                    channels: input.map_or(0, |input| input.channels),
                    samples: input.map_or(&[][..], |input| input.samples),
                    connected: input.is_some_and(|input| input.connected),
                }
            });
            instance.process_with_inputs(audio, block.channels, &inputs[..lent.len()]);
        });
        instance.take_processing_error().is_none()
    }))
    // The plugin panicked inside the bridge: report failure but keep the
    // bridge alive so the host can still save state and quit.
    .unwrap_or(false);
    let latency = instance.latency_samples();
    let restart = instance.reconfiguration_requested();
    let changes = watch.changes(instance.as_ref());
    port.answer(
        &block,
        ok,
        latency,
        restart,
        instance.note_output(),
        changes,
    );
}

fn param_values(instance: &dyn PluginInstance) -> Vec<f32> {
    (0..instance.param_count())
        .map(|index| crate::bridge::protocol::wire_f32(instance.get_param(index)))
        .collect()
}

fn loaded_response(inst: &dyn PluginInstance, has_gui: bool) -> BridgeResponse {
    BridgeResponse::Loaded {
        name: inst.name().to_string(),
        is_instrument: inst.is_instrument(),
        has_gui,
        latency: inst.latency_samples(),
        descriptors: inst
            .param_descriptors_vec()
            .iter()
            .map(ParamDescriptorWire::from)
            .collect(),
        values: param_values(inst),
        external_inputs: inst.external_inputs().to_vec(),
    }
}

fn handle_control(shared: &Shared, req: BridgeRequest) -> Result<BridgeResponse, String> {
    match req {
        BridgeRequest::Load {
            format,
            path,
            uid,
            is_instrument_hint,
            sample_rate,
            max_buffer_size,
            state,
        } => {
            let path = Path::new(&path);
            match format.as_str() {
                "clap" => {
                    let partial = crate::clap_host::instance::ClapPluginInstance::load_partial(
                        path,
                        &uid,
                        is_instrument_hint,
                    )?;
                    let inst =
                        crate::clap_host::instance::ClapPluginInstance::init_on_main_thread_with_state(
                            partial,
                            sample_rate,
                            max_buffer_size,
                            state.as_deref(),
                            false,
                        )?;
                    let gui = inst.extract_gui_handle().map(PluginGuiHandle::Clap);
                    let has_gui = gui.is_some();
                    let resp = loaded_response(&inst, has_gui);
                    *shared.instance.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some(Box::new(inst));
                    GUI.with(|g| *g.borrow_mut() = gui);
                    Ok(resp)
                }
                "vst3" => {
                    let partial = crate::vst3_host::instance::Vst3PluginInstance::load_partial(
                        path,
                        &uid,
                        is_instrument_hint,
                    )?;
                    let inst =
                        crate::vst3_host::instance::Vst3PluginInstance::init_on_main_thread_with_state(
                            partial,
                            sample_rate,
                            max_buffer_size,
                            state.as_deref(),
                            false,
                        )?;
                    let gui = inst.extract_gui_handle().map(PluginGuiHandle::Vst3);
                    let has_gui = gui.is_some();
                    let resp = loaded_response(&inst, has_gui);
                    *shared.instance.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some(Box::new(inst));
                    GUI.with(|g| *g.borrow_mut() = gui);
                    Ok(resp)
                }
                other => Err(format!("unknown plugin format '{other}'")),
            }
        }
        BridgeRequest::AttachAudio { path } => {
            let port = BridgePort::open(Path::new(&path))
                .map_err(|error| format!("cannot map the shared audio memory: {error}"))?;
            shared
                .audio
                .set(port)
                .map_err(|_| "audio memory is already attached".to_string())?;
            Ok(BridgeResponse::Unit)
        }
        BridgeRequest::Prepare {
            sample_rate,
            max_buffer_size,
        } => shared.with_inst(|inst| {
            inst.prepare(sample_rate, max_buffer_size);
            BridgeResponse::Unit
        }),
        BridgeRequest::Activate => shared.with_inst(|inst| BridgeResponse::Bool(inst.activate())),
        BridgeRequest::Deactivate => shared.with_inst(|inst| {
            inst.deactivate();
            BridgeResponse::Unit
        }),
        BridgeRequest::Reconfigure => shared.with_inst(|inst| {
            inst.stop_for_reconfiguration();
            inst.reconfigure_on_main_thread()
                .map(|()| BridgeResponse::Reconfigured {
                    latency: inst.latency_samples(),
                    external_inputs: inst.external_inputs().to_vec(),
                })
        })?,
        BridgeRequest::GetParams => {
            shared.with_inst(|inst| BridgeResponse::Params(param_values(inst.as_ref())))
        }
        BridgeRequest::SaveState => {
            shared.with_inst(|inst| BridgeResponse::State(inst.save_state()))
        }
        BridgeRequest::LoadState { data } => {
            shared.with_inst(|inst| BridgeResponse::Bool(inst.load_state(&data)))
        }
        BridgeRequest::OpenGui { width, height } => open_gui(width, height),
        BridgeRequest::CloseGui => {
            close_gui();
            Ok(BridgeResponse::Unit)
        }
        BridgeRequest::Quit => Ok(BridgeResponse::Unit),
    }
}

/// Open the plugin's editor inside the bridge's own window, sized to the
/// plugin's preferred size (fallback: the requested size).
fn open_gui(width: u32, height: u32) -> Result<BridgeResponse, String> {
    if platform::is_visible() {
        platform::raise_window();
        return Ok(BridgeResponse::Bool(true));
    }
    let Some(gui) = GUI.with(|g| g.borrow_mut().take()) else {
        return Ok(BridgeResponse::Bool(false));
    };
    let mut gui = gui;
    // The editor may still be attached to a window that is no longer shown.
    if gui.is_open() {
        gui.hide();
        gui.destroy();
    }
    if !gui.create_gui() {
        GUI.with(|g| *g.borrow_mut() = Some(gui));
        return Ok(BridgeResponse::Bool(false));
    }
    // The plugin's own size wins over the requested one.
    let size = gui.get_size().unwrap_or((width.max(320), height.max(240)));
    if !platform::ensure_window(size.0, size.1, "FONIQ plugin (sandboxed)") {
        gui.destroy();
        GUI.with(|g| *g.borrow_mut() = Some(gui));
        return Err("cannot create the plugin window".to_string());
    }
    if !unsafe { gui.open_embedded(platform::parent_handle()) } {
        gui.destroy();
        GUI.with(|g| *g.borrow_mut() = Some(gui));
        platform::hide_window();
        return Ok(BridgeResponse::Bool(false));
    }
    // Re-read after embedding (some plugins resize on attach) and match the
    // window to the final plugin size.
    let size = gui.get_size().unwrap_or(size);
    platform::resize_to_content(size.0, size.1);
    let _ = gui.set_size(size.0, size.1);
    #[cfg(not(any(windows, target_os = "macos")))]
    platform::set_resizable(gui.can_resize(), size.0, size.1);
    platform::show_window();
    GUI.with(|g| *g.borrow_mut() = Some(gui));
    Ok(BridgeResponse::Bool(true))
}

/// A resize the plugin asked for: VST3 `resizeView` or CLAP `request_resize`.
fn take_requested_resize() -> Option<(u32, u32)> {
    let clap = crate::clap_host::host_impl::take_pending_gui_resizes();
    with_gui(|g| {
        g.take_pending_resize().or_else(|| {
            let ptr = g.clap_plugin_ptr()?;
            clap.iter()
                .find(|(p, _, _)| *p == ptr)
                .map(|&(_, w, h)| (w, h))
        })
    })
    .flatten()
}

/// Destroy the editor but keep its handle, so it can be opened again.
fn close_gui() {
    let _ = with_gui(|g| {
        if g.is_open() {
            g.hide();
            g.destroy();
        }
    });
    platform::hide_window();
}

// ── Platform window layer ──
//
// One module per platform. Each provides: init, ensure_window (create or
// resize to a client size), parent_handle (the GuiParent to embed into),
// resize_to_content, show/hide/raise/is_visible, take_gui_closed, and
// pump_messages (dispatch pending window-system events; forwards user
// resizes to the plugin via the GUI thread-local).

#[cfg(windows)]
mod platform {
    use std::sync::atomic::{AtomicBool, Ordering};

    use windows_sys::Win32::Foundation::{
        GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, RECT, WPARAM,
    };
    use windows_sys::Win32::Graphics::Gdi::ValidateRect;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    use crate::gui::GuiParent;

    static mut BRIDGE_HWND: HWND = std::ptr::null_mut();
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
                BRIDGE_HWND = std::ptr::null_mut();
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    pub fn init() {}

    /// Create the bridge window if needed and set its client area to
    /// `width` x `height`.
    pub fn ensure_window(width: u32, height: u32, title: &str) -> bool {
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
            if BRIDGE_HWND.is_null() {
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
                BRIDGE_HWND = hwnd;
            }
            resize_to_content(width, height);
            true
        }
    }

    pub fn parent_handle() -> GuiParent {
        GuiParent::Win32(unsafe { BRIDGE_HWND })
    }

    /// Resize the window so its CLIENT area is width x height.
    pub fn resize_to_content(width: u32, height: u32) {
        unsafe {
            let hwnd = BRIDGE_HWND;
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
        unsafe {
            if !BRIDGE_HWND.is_null() {
                ShowWindow(BRIDGE_HWND, SW_SHOW);
            }
        }
    }

    pub fn hide_window() {
        unsafe {
            if !BRIDGE_HWND.is_null() {
                ShowWindow(BRIDGE_HWND, SW_HIDE);
            }
        }
    }

    pub fn raise_window() {
        unsafe {
            if !BRIDGE_HWND.is_null() {
                SetForegroundWindow(BRIDGE_HWND);
                ShowWindow(BRIDGE_HWND, SW_RESTORE);
            }
        }
    }

    pub fn is_visible() -> bool {
        unsafe { !BRIDGE_HWND.is_null() && IsWindowVisible(BRIDGE_HWND) != 0 }
    }

    pub fn take_gui_closed() -> bool {
        GUI_CLOSED.swap(false, Ordering::SeqCst)
    }

    pub fn pump_messages() {
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            // Avoid a busy loop when no message is pending.
            if BRIDGE_HWND.is_null() {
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
}

#[cfg(target_os = "macos")]
mod platform {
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
}

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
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
}
