//! Writes the preferences files (ui.json, plugins.json) away from the
//! interface thread.
//!
//! Each of these writes ends with a sync to disk (see
//! [`foniq_core::saved_file::replace_file`]). A sync waits for the file
//! system's journal, and the journal waits for every other write to the same
//! disk: during a project auto-save or a bounce it took seconds, and the
//! interface froze with it (measured 04/12/2026 on a 327 MB project, the
//! interface thread parked in `jbd2_log_wait_commit`). The interface now
//! hands the file's newest contents to a writer thread and goes on; the
//! writer keeps only the last contents of each file.
//!
//! Tests write at once, as before: they read the files back.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// Replaces the file at `path` with `bytes` on the writer thread, after any
/// write queued before it. A newer write to the same file replaces one still
/// waiting. Errors are reported by [`take_errors`].
pub(crate) fn replace_file_later(path: PathBuf, bytes: Vec<u8>) {
    #[cfg(not(test))]
    if let Some(writer) = writer::get() {
        writer.queue(path, bytes);
        return;
    }
    if let Err(error) = write_now(&path, &bytes) {
        writer::report(describe(&path, &error));
    }
}

/// What could not be written since the last call, to tell the user.
pub(crate) fn take_errors() -> Vec<String> {
    writer::take_errors()
}

/// Waits, at most `timeout`, for every queued write to land: the files must
/// be on disk before the application quits. Returns whether they are.
pub(crate) fn flush(timeout: Duration) -> bool {
    writer::flush(timeout)
}

fn write_now(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    foniq_core::saved_file::replace_file(path, bytes)
}

fn describe(path: &Path, error: &std::io::Error) -> String {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    format!("{name} could not be saved: {error}")
}

mod writer {
    use std::path::PathBuf;
    use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
    use std::time::{Duration, Instant};

    #[derive(Default)]
    struct Queue {
        /// One entry per file, in the order they were first asked for.
        pending: Vec<(PathBuf, Vec<u8>)>,
        /// A write is under way, out of `pending`.
        writing: bool,
        errors: Vec<String>,
    }

    pub(super) struct Writer {
        queue: Mutex<Queue>,
        changed: Condvar,
    }

    static WRITER: Writer = Writer {
        queue: Mutex::new(Queue {
            pending: Vec::new(),
            writing: false,
            errors: Vec::new(),
        }),
        changed: Condvar::new(),
    };

    /// A poisoned lock only means a write panicked; the queue is still whole.
    fn lock() -> MutexGuard<'static, Queue> {
        WRITER
            .queue
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The writer, its thread started on first use; `None` when no thread
    /// could be started, and the caller writes itself.
    #[cfg_attr(test, allow(dead_code))]
    pub(super) fn get() -> Option<&'static Writer> {
        static STARTED: OnceLock<bool> = OnceLock::new();
        let started = *STARTED.get_or_init(|| {
            std::thread::Builder::new()
                .name("foniq-settings-writer".into())
                .spawn(run)
                .is_ok()
        });
        started.then_some(&WRITER)
    }

    impl Writer {
        #[cfg_attr(test, allow(dead_code))]
        pub(super) fn queue(&self, path: PathBuf, bytes: Vec<u8>) {
            let mut queue = lock();
            match queue.pending.iter_mut().find(|(queued, _)| *queued == path) {
                Some(entry) => entry.1 = bytes,
                None => queue.pending.push((path, bytes)),
            }
            drop(queue);
            self.changed.notify_all();
        }
    }

    #[cfg_attr(test, allow(dead_code))]
    fn run() {
        loop {
            let (path, bytes) = {
                let mut queue = lock();
                queue.writing = false;
                WRITER.changed.notify_all();
                while queue.pending.is_empty() {
                    queue = WRITER
                        .changed
                        .wait(queue)
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                }
                queue.writing = true;
                queue.pending.remove(0)
            };
            if let Err(error) = super::write_now(&path, &bytes) {
                lock().errors.push(super::describe(&path, &error));
            }
        }
    }

    pub(super) fn report(error: String) {
        lock().errors.push(error);
    }

    pub(super) fn take_errors() -> Vec<String> {
        let mut queue = lock();
        if queue.errors.is_empty() {
            return Vec::new();
        }
        std::mem::take(&mut queue.errors)
    }

    pub(super) fn flush(timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut queue = lock();
        while !queue.pending.is_empty() || queue.writing {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            queue = match WRITER.changed.wait_timeout(queue, left) {
                Ok((queue, _)) => queue,
                Err(poisoned) => poisoned.into_inner().0,
            };
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "foniq-background-save-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        path
    }

    #[test]
    fn the_writer_thread_keeps_only_the_newest_contents_and_lands_them() {
        let folder = folder("writer");
        let path = folder.join("ui.json");
        let writer = writer::get().expect("writer thread");
        for version in 0..50 {
            writer.queue(path.clone(), format!("version {version}").into_bytes());
        }
        assert!(flush(Duration::from_secs(10)));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "version 49");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_written_is_named_in_the_error() {
        let folder = folder("refused");
        // A folder cannot be replaced by a file.
        let path = folder.join("plugins.json");
        std::fs::create_dir_all(path.join("inside")).unwrap();
        let error = write_now(&path, b"{}").unwrap_err();
        assert!(describe(&path, &error).starts_with("plugins.json could not be saved"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
