//! Parent-side handle to one `foniq-plugin-bridge` subprocess.
//!
//! The child hosts a single plugin instance. Control requests go over framed
//! stdin/stdout (see [`protocol`]) from the interface's threads, and a reader
//! thread takes the replies off the child's stdout. Audio does not travel
//! here: it crosses shared memory (see [`super::shm`]).
//!
//! On Windows the pipes are created manually with 1 MiB buffers so a large
//! state never blocks on a small default pipe; on Linux the pipe size is
//! raised best-effort via `F_SETPIPE_SZ`.
//!
//! Crash/hang isolation: every request has a timeout. A timeout or a dead
//! child (EOF on stdout) marks the handle crashed; further calls fail fast
//! with [`BridgeError::Dead`] and the child process is killed, so a
//! misbehaving plugin can never take the DAW down with it. The audio thread
//! only marks the handle: a watch thread does the killing.

use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use super::protocol::*;

#[derive(Debug, Clone)]
pub enum BridgeError {
    /// The helper binary could not be spawned at all.
    Spawn(String),
    /// The bridge binary was not found next to the app executable.
    HelperMissing,
    /// Frame could not be sent (stdin gone / child wedged).
    Send(String),
    /// No answer within the timeout — the plugin is hung or crashed.
    Timeout,
    /// The child process exited or closed its stdout.
    Dead,
    /// The child answered with an error string.
    Remote(String),
}

impl std::fmt::Display for BridgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BridgeError::Spawn(e) => write!(f, "failed to spawn plugin bridge: {e}"),
            BridgeError::HelperMissing => write!(f, "foniq-plugin-bridge helper not found"),
            BridgeError::Send(e) => write!(f, "bridge write failed: {e}"),
            BridgeError::Timeout => write!(f, "plugin bridge timed out (hung or crashed)"),
            BridgeError::Dead => write!(f, "plugin bridge process died (plugin crashed)"),
            BridgeError::Remote(e) => write!(f, "plugin bridge error: {e}"),
        }
    }
}

impl std::error::Error for BridgeError {}

struct Inner {
    child: Mutex<Child>,
    /// Frames for the writer thread, which alone writes the child's stdin: a
    /// child that stops reading fills the pipe and blocks the write, which
    /// must never hold up a caller whose request has a timeout.
    outbox: Mutex<mpsc::Sender<Vec<u8>>>,
    control_rx: Mutex<mpsc::Receiver<ControlFrame>>,
    /// Serializes control requests so seq matching is trivial.
    control_lock: Mutex<()>,
    seq: AtomicU64,
    crashed: AtomicBool,
    has_gui: AtomicBool,
    /// Requests under way, which can hold the plugin for seconds.
    requests: AtomicU32,
    /// Set for a render, whose blocks have no deadline.
    offline: AtomicBool,
    /// Blocks played silent because the plugin was too late.
    silent_blocks: AtomicU64,
}

/// The first argument that makes the `foniq` app run as a plugin bridge
/// instead of opening its window (see `src/main.rs`).
pub const IN_APP_BRIDGE_FLAG: &str = "--plugin-bridge";

/// The running app, when it is the `foniq` executable that can stand in for
/// the helper. A test binary or another host of this crate cannot.
pub(crate) fn in_app_helper() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let stem = exe.file_stem()?.to_str()?;
    (stem == "foniq").then_some(exe)
}

/// A running bridge subprocess hosting one plugin instance.
pub struct BridgeChild {
    inner: Arc<Inner>,
}

impl BridgeChild {
    /// Locate the `foniq-plugin-bridge` helper next to the current
    /// executable (same layout as the `foniq-plugin-scan` helper).
    pub fn helper_binary() -> Option<PathBuf> {
        let exe = std::env::current_exe().ok()?;
        let dir = exe.parent()?;
        let name = format!("foniq-plugin-bridge{}", std::env::consts::EXE_SUFFIX);
        [dir.to_path_buf(), dir.parent()?.to_path_buf()]
            .into_iter()
            .map(|d| d.join(&name))
            .find(|p| p.is_file())
    }

    /// Spawn the helper found next to the current executable. Without one
    /// (an app started by `cargo run`, which builds the app alone), the app
    /// itself runs as the helper when it answers to [`IN_APP_BRIDGE_FLAG`]:
    /// a plugin is then still kept out of the app's process, and a crash in
    /// it never closes FONIQ.
    pub fn spawn() -> Result<Arc<Self>, BridgeError> {
        if let Some(path) = Self::helper_binary() {
            return Self::spawn_program(&path, &[]);
        }
        match in_app_helper() {
            Some(app) => Self::spawn_program(&app, &[IN_APP_BRIDGE_FLAG]),
            None => Err(BridgeError::HelperMissing),
        }
    }

    /// Spawn a specific helper binary. Public so tests can point at a
    /// stand-in process.
    pub fn spawn_with(path: &Path) -> Result<Arc<Self>, BridgeError> {
        Self::spawn_program(path, &[])
    }

    fn spawn_program(path: &Path, args: &[&str]) -> Result<Arc<Self>, BridgeError> {
        #[cfg(windows)]
        {
            let (child, parent_write, parent_read) = spawn_with_big_pipes(path, args)?;
            Self::from_parts(child, parent_write, parent_read)
        }
        #[cfg(not(windows))]
        {
            let mut command = Command::new(path);
            command.args(args);
            super::sandbox::apply_env(&mut command);
            let mut child = command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| BridgeError::Spawn(format!("{}: {e}", path.display())))?;
            #[cfg(target_os = "linux")]
            {
                // Best-effort: give both pipes a 1 MiB buffer so a full
                // audio block never blocks on the default 64 KiB pipe.
                if let Some(s) = &child.stdin {
                    enlarge_pipe(s);
                }
                if let Some(s) = &child.stdout {
                    enlarge_pipe(s);
                }
            }
            let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
                let _ = child.kill();
                let _ = child.wait();
                return Err(BridgeError::Spawn(format!(
                    "{}: bridge pipes are not available",
                    path.display()
                )));
            };
            Self::from_parts(child, stdin, stdout)
        }
    }

    /// Spawn an arbitrary command with arguments, for tests of code that holds
    /// a bridge (a stand-in that never answers, say).
    #[doc(hidden)]
    pub fn spawn_command(program: &Path, args: &[&str]) -> Result<Arc<Self>, BridgeError> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| BridgeError::Spawn(format!("{}: {e}", program.display())))?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(BridgeError::Spawn(format!(
                "{}: bridge pipes are not available",
                program.display()
            )));
        };
        Self::from_parts(child, stdin, stdout)
    }

    fn from_parts<W, R>(mut child: Child, stdin: W, stdout: R) -> Result<Arc<Self>, BridgeError>
    where
        W: Write + Send + 'static,
        R: Read + Send + 'static,
    {
        // What the helper and its plugin report reaches the app's own error
        // output. Always drained, so a chatty plugin cannot fill the pipe.
        if let Some(stderr) = child.stderr.take() {
            std::thread::Builder::new()
                .name("foniq-bridge-stderr".into())
                .spawn(move || relay_errors(stderr, std::io::stderr()))
                .map_err(|e| BridgeError::Spawn(e.to_string()))?;
        }

        let (control_tx, control_rx) = mpsc::channel::<ControlFrame>();
        let (outbox, frames) = mpsc::channel::<Vec<u8>>();

        let inner = Arc::new(Inner {
            child: Mutex::new(child),
            outbox: Mutex::new(outbox),
            control_rx: Mutex::new(control_rx),
            control_lock: Mutex::new(()),
            seq: AtomicU64::new(1),
            crashed: AtomicBool::new(false),
            has_gui: AtomicBool::new(false),
            requests: AtomicU32::new(0),
            offline: AtomicBool::new(false),
            silent_blocks: AtomicU64::new(0),
        });

        // Writer thread: the only one to write the child's stdin. It ends
        // when the bridge is dropped, or when a write fails (the child died,
        // or was killed after a timeout, which breaks the pipe).
        {
            let weak = Arc::downgrade(&inner);
            std::thread::Builder::new()
                .name("foniq-bridge-writer".into())
                .spawn(move || {
                    let mut stdin = stdin;
                    while let Ok(frame) = frames.recv() {
                        if stdin.write_all(&frame).and_then(|_| stdin.flush()).is_err() {
                            if let Some(inner) = weak.upgrade() {
                                inner.crashed.store(true, Ordering::SeqCst);
                            }
                            return;
                        }
                    }
                })
                .map_err(|e| BridgeError::Spawn(format!("writer thread: {e}")))?;
        }

        // Reader thread: demultiplexes stdout frames. When it ends (EOF or
        // error) its senders are dropped, so blocked receivers see
        // Disconnected and report Dead.
        {
            let weak = Arc::downgrade(&inner);
            std::thread::Builder::new()
                .name("foniq-bridge-reader".into())
                .spawn(move || {
                    let mut stdout = stdout;
                    loop {
                        match read_frame(&mut stdout) {
                            Ok(Some(frame)) => match frame.kind() {
                                KIND_CONTROL => {
                                    match serde_json::from_slice::<ControlFrame>(frame.payload()) {
                                        Ok(frame) => {
                                            if control_tx.send(frame).is_err() {
                                                break;
                                            }
                                        }
                                        Err(_) => break,
                                    }
                                }
                                _ => { /* unknown kind: ignore */ }
                            },
                            Ok(None) => break,
                            Err(_) => break,
                        }
                    }
                    if let Some(inner) = weak.upgrade() {
                        inner.crashed.store(true, Ordering::SeqCst);
                    }
                })
                .map_err(|e| BridgeError::Spawn(format!("reader thread: {e}")))?;
        }

        // Watch thread: kills a child the audio thread has given up on, which
        // must not do it itself.
        {
            let weak = Arc::downgrade(&inner);
            std::thread::Builder::new()
                .name("foniq-bridge-watch".into())
                .spawn(move || loop {
                    std::thread::sleep(Duration::from_millis(200));
                    let Some(inner) = weak.upgrade() else { return };
                    if inner.crashed.load(Ordering::SeqCst) {
                        let _ = inner.child.lock().unwrap_or_else(|e| e.into_inner()).kill();
                        return;
                    }
                })
                .map_err(|e| BridgeError::Spawn(format!("watch thread: {e}")))?;
        }

        Ok(Arc::new(BridgeChild { inner }))
    }

    /// True once the child has died, timed out, or wedged. It takes no lock,
    /// so the audio thread may ask.
    pub fn is_crashed(&self) -> bool {
        self.inner.crashed.load(Ordering::SeqCst)
    }

    /// Gives up on the child without blocking; the watch thread kills it.
    pub(super) fn abandon(&self) {
        self.inner.crashed.store(true, Ordering::SeqCst);
    }

    /// Whether a control request is under way.
    pub(super) fn has_control_request(&self) -> bool {
        self.inner.requests.load(Ordering::SeqCst) > 0
    }

    /// Marks the instance as rendering offline: its blocks wait for the
    /// plugin instead of keeping to real time.
    pub fn set_offline(&self, offline: bool) {
        self.inner.offline.store(offline, Ordering::SeqCst);
    }

    pub fn is_offline(&self) -> bool {
        self.inner.offline.load(Ordering::SeqCst)
    }

    /// Counts a block left silent because the plugin was too late, from the
    /// audio thread.
    pub(super) fn note_silent_block(&self) {
        self.inner.silent_blocks.fetch_add(1, Ordering::Relaxed);
    }

    /// Blocks played silent because the plugin was too late.
    pub fn silent_blocks(&self) -> u64 {
        self.inner.silent_blocks.load(Ordering::Relaxed)
    }

    /// The bridge process's identifier.
    pub fn process_id(&self) -> u32 {
        self.inner
            .child
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .id()
    }

    /// Whether the loaded plugin reported a GUI (set after `Load`).
    pub fn has_gui(&self) -> bool {
        self.inner.has_gui.load(Ordering::SeqCst)
    }

    pub(crate) fn set_has_gui(&self, v: bool) {
        self.inner.has_gui.store(v, Ordering::SeqCst);
    }

    fn mark_crashed(&self) {
        self.inner.crashed.store(true, Ordering::SeqCst);
        let mut child = self
            .inner
            .child
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let _ = child.kill();
    }

    /// Queues one frame for the child's stdin; never waits on the pipe. A
    /// write that fails later marks the child crashed, which the request
    /// waiting for its answer sees as a timeout or as the child gone.
    fn send_frame(&self, frame: Vec<u8>) -> Result<(), BridgeError> {
        if self.is_crashed() {
            return Err(BridgeError::Dead);
        }
        let outbox = self.inner.outbox.lock().unwrap_or_else(|e| e.into_inner());
        match outbox.send(frame) {
            Ok(()) => Ok(()),
            Err(e) => {
                drop(outbox);
                self.mark_crashed();
                Err(BridgeError::Send(e.to_string()))
            }
        }
    }

    /// Send a control request and wait for its response.
    pub fn request(
        &self,
        req: BridgeRequest,
        timeout: Duration,
    ) -> Result<BridgeResponse, BridgeError> {
        if self.is_crashed() {
            return Err(BridgeError::Dead);
        }
        self.inner.requests.fetch_add(1, Ordering::SeqCst);
        let result = self.exchange_control(req, timeout);
        self.inner.requests.fetch_sub(1, Ordering::SeqCst);
        result
    }

    fn exchange_control(
        &self,
        req: BridgeRequest,
        timeout: Duration,
    ) -> Result<BridgeResponse, BridgeError> {
        let _guard = self
            .inner
            .control_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let seq = self.inner.seq.fetch_add(1, Ordering::SeqCst);
        self.send_frame(encode_control(&ControlFrame::Request { seq, req }))?;
        let deadline = Instant::now() + timeout;
        let rx = self
            .inner
            .control_rx
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                self.mark_crashed();
                return Err(BridgeError::Timeout);
            }
            match rx.recv_timeout(remaining) {
                Ok(ControlFrame::Response { seq: s, result }) => {
                    if s == seq {
                        return result.map_err(BridgeError::Remote);
                    }
                    // Stale response (shouldn't happen: requests are
                    // serialized); keep waiting.
                }
                // The only event says the user closed the editor, which
                // the helper has already torn down: opening it again
                // needs nothing from this side.
                Ok(ControlFrame::Event(_)) => {}
                Ok(ControlFrame::Request { .. }) => { /* protocol violation: ignore */ }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    self.mark_crashed();
                    return Err(BridgeError::Timeout);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    self.mark_crashed();
                    return Err(BridgeError::Dead);
                }
            }
        }
    }
}

/// How long a bridge asked to quit has to destroy its plugin.
const QUIT_GRACE: Duration = Duration::from_secs(2);

impl Drop for BridgeChild {
    fn drop(&mut self) {
        // Ask the child to quit, then give it the time to destroy its plugin
        // before killing it, without holding up the thread dropping it.
        let asked = !self.inner.crashed.load(Ordering::SeqCst)
            && self.inner.outbox.lock().is_ok_and(|outbox| {
                outbox
                    .send(encode_control(&ControlFrame::Request {
                        seq: self.inner.seq.fetch_add(1, Ordering::SeqCst),
                        req: BridgeRequest::Quit,
                    }))
                    .is_ok()
            });
        let inner = Arc::clone(&self.inner);
        let reap = move || reap(&inner, if asked { QUIT_GRACE } else { Duration::ZERO });
        if !asked {
            reap();
        } else if std::thread::Builder::new()
            .name("foniq-bridge-reap".into())
            .spawn(reap)
            .is_err()
        {
            let inner = &self.inner;
            self::reap(inner, Duration::ZERO);
        }
    }
}

/// Waits up to `grace` for the child to leave, then kills it.
fn reap(inner: &Inner, grace: Duration) {
    let deadline = Instant::now() + grace;
    let mut child = inner.child.lock().unwrap_or_else(|e| e.into_inner());
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            _ => return,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

// ── Big pipes ──

/// 1 MiB per pipe direction: a full 4096-frame 8-channel block (128 KiB)
/// fits many times over, so writes never block on pipe capacity.
#[cfg(windows)]
const PIPE_SIZE: u32 = 1 << 20;

#[cfg(windows)]
fn spawn_with_big_pipes(
    path: &Path,
    args: &[&str],
) -> Result<(Child, std::fs::File, std::fs::File), BridgeError> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT};
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::System::Pipes::CreatePipe;

    unsafe fn make_pipe(size: u32) -> std::io::Result<(HANDLE, HANDLE)> {
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: std::ptr::null_mut(),
            bInheritHandle: 1,
        };
        let mut read: HANDLE = std::ptr::null_mut();
        let mut write: HANDLE = std::ptr::null_mut();
        if CreatePipe(&mut read, &mut write, &sa, size) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok((read, write))
    }

    let spawn_err = |e: std::io::Error| BridgeError::Spawn(format!("{}: {e}", path.display()));
    // Parent -> child (child stdin) and child -> parent (child stdout).
    // SAFETY: `make_pipe` only calls `CreatePipe` with a local `SECURITY_ATTRIBUTES` and local
    // out-pointers, and returns the new handles.
    let (in_read, in_write) = unsafe { make_pipe(PIPE_SIZE) }.map_err(spawn_err)?;
    // SAFETY: `make_pipe` only calls `CreatePipe` with a local `SECURITY_ATTRIBUTES` and local
    // out-pointers, and returns the new handles.
    let (out_read, out_write) = unsafe { make_pipe(PIPE_SIZE) }.map_err(spawn_err)?;
    // SAFETY: the handles come from `CreatePipe` above and are still open; clearing the inherit
    // flag only changes their attributes.
    unsafe {
        // The parent's ends must not be inherited by the child.
        SetHandleInformation(in_write, HANDLE_FLAG_INHERIT, 0);
        SetHandleInformation(out_read, HANDLE_FLAG_INHERIT, 0);
        // The child's ends keep the inherit flag set by CreatePipe.
    }
    // SAFETY: the handle was just created by `CreatePipe`, is open, and is owned by nothing
    // else, so `OwnedHandle` may take ownership.
    let child_stdin = Stdio::from(unsafe { OwnedHandle::from_raw_handle(in_read) });
    // SAFETY: the handle was just created by `CreatePipe`, is open, and is owned by nothing
    // else, so `OwnedHandle` may take ownership.
    let child_stdout = Stdio::from(unsafe { OwnedHandle::from_raw_handle(out_write) });
    let mut command = Command::new(path);
    command.args(args);
    super::sandbox::apply_env(&mut command);
    let child = command
        .stdin(child_stdin)
        .stdout(child_stdout)
        .stderr(Stdio::piped())
        .spawn()
        .map_err(spawn_err)?;
    // SAFETY: the handle was just created by `CreatePipe`, is open, and is owned by nothing
    // else, so `OwnedHandle` may take ownership.
    let parent_write = std::fs::File::from(unsafe { OwnedHandle::from_raw_handle(in_write) });
    // SAFETY: the handle was just created by `CreatePipe`, is open, and is owned by nothing
    // else, so `OwnedHandle` may take ownership.
    let parent_read = std::fs::File::from(unsafe { OwnedHandle::from_raw_handle(out_read) });
    Ok((child, parent_write, parent_read))
}

/// Copies the helper's error output to `out`, a line at a time, each marked
/// as the helper's. Reading goes on when writing fails.
fn relay_errors(from: impl Read, mut out: impl Write) {
    let mut lines = std::io::BufReader::new(from);
    let mut line = Vec::new();
    loop {
        line.clear();
        // A line without an end is cut, so it cannot grow without limit.
        match (&mut lines).take(4096).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let text = String::from_utf8_lossy(&line);
        let _ = writeln!(out, "foniq-plugin-bridge: {}", text.trim_end());
    }
}

#[cfg(target_os = "linux")]
fn enlarge_pipe<T: std::os::unix::io::AsRawFd>(f: &T) {
    // Best effort; may be capped by /proc/sys/fs/pipe-max-size.
    // SAFETY: `fcntl` with F_SETPIPE_SZ takes only the descriptor, owned by `f` for this call, and an int.
    unsafe {
        libc::fcntl(f.as_raw_fd(), libc::F_SETPIPE_SZ, PIPE_SIZE_LINUX);
    }
}

#[cfg(target_os = "linux")]
const PIPE_SIZE_LINUX: libc::c_int = 1 << 20;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_missing_binary_fails() {
        let res = BridgeChild::spawn_with(Path::new("definitely-not-a-real-binary-xyz"));
        assert!(matches!(res, Err(BridgeError::Spawn(_))));
    }

    #[test]
    fn the_helper_s_error_lines_are_relayed() {
        let mut out = Vec::new();
        relay_errors(&b"first\r\nbad \xff byte\nlast"[..], &mut out);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "foniq-plugin-bridge: first\n\
             foniq-plugin-bridge: bad \u{fffd} byte\n\
             foniq-plugin-bridge: last\n"
        );
    }

    #[cfg(windows)]
    #[test]
    fn dead_child_reports_dead() {
        // cmd /c exit 3: spawns, writes nothing, exits immediately.
        let child = BridgeChild::spawn_command(Path::new("cmd"), &["/c", "exit 3"]).unwrap();
        let result = child.request(BridgeRequest::GetParams, Duration::from_millis(500));
        assert!(matches!(
            result,
            Err(BridgeError::Dead) | Err(BridgeError::Timeout)
        ));
        // After the reader saw EOF the handle must report crashed.
        std::thread::sleep(Duration::from_millis(100));
        assert!(child.is_crashed());
    }

    /// A hung bridge reads nothing, so a state larger than the pipe cannot be
    /// written; the request must still end by its timeout, not wait on the pipe.
    #[cfg(windows)]
    #[test]
    fn a_large_request_to_a_hung_child_still_times_out() {
        let child =
            BridgeChild::spawn_command(Path::new("cmd"), &["/c", "ping -n 30 127.0.0.1 >nul"])
                .unwrap();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let asking = Arc::clone(&child);
        std::thread::spawn(move || {
            let result = asking.request(
                BridgeRequest::LoadState {
                    data: vec![0u8; 16 << 20],
                },
                Duration::from_millis(500),
            );
            let _ = done_tx.send(result.is_err());
        });
        let ended = done_rx.recv_timeout(Duration::from_secs(10));
        assert_eq!(ended, Ok(true), "the request outlived its timeout");
    }

    #[cfg(windows)]
    #[test]
    fn hung_child_times_out_and_is_killed() {
        // ping for 30s never writes to stdout: the request must time out.
        let child =
            BridgeChild::spawn_command(Path::new("cmd"), &["/c", "ping -n 30 127.0.0.1 >nul"])
                .unwrap();
        let result = child.request(BridgeRequest::GetParams, Duration::from_millis(300));
        assert!(matches!(result, Err(BridgeError::Timeout)));
        assert!(child.is_crashed());
    }
}
