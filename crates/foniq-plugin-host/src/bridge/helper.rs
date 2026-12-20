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
        if std::thread::Builder::new()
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
            .is_err()
        {
            return ExitCode::FAILURE;
        }
    }

    // Processing thread: blocks and events from the shared memory.
    {
        let shared = Arc::clone(&shared);
        let quit = Arc::clone(&quit);
        if std::thread::Builder::new()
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
            .is_err()
        {
            return ExitCode::FAILURE;
        }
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
    // SAFETY: `parent_handle()` is the helper's own window, created just above on this thread
    // and kept until the GUI is destroyed.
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
#[path = "helper_platform_windows.rs"]
mod platform;

#[cfg(target_os = "macos")]
#[path = "helper_platform_macos.rs"]
mod platform;

#[cfg(not(any(windows, target_os = "macos")))]
#[path = "helper_platform_other.rs"]
mod platform;
