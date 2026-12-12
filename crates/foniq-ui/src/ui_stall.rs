//! Journal of the moments the interface stops answering.
//!
//! The interface thread marks when it starts and ends each message and each
//! view. A watchdog thread looks every 100 ms: work that has lasted over
//! [`STUCK`], or no sign of life for [`SILENT`] (the thread is stuck outside
//! FONIQ's own code: drawing, the window system, a plugin's window), is
//! written to `ui-stalls.log` beside the preferences, with what the thread
//! was last doing. A stall that ends is written with its length. The file is
//! cut back to its last half when it passes [`LOG_LIMIT`].
//!
//! Everything slow — the file, the clock comparisons — happens on the
//! watchdog thread; the interface thread only stores two numbers and, for
//! each message, a label of at most [`LABEL_LIMIT`] bytes.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Work on the interface thread longer than this is a stall.
const STUCK: Duration = Duration::from_millis(250);
/// The interface ticks at least every 100 ms: this long without any message
/// or view means it is blocked somewhere else.
const SILENT: Duration = Duration::from_millis(1000);
const WATCH_EVERY: Duration = Duration::from_millis(100);
const LABEL_LIMIT: usize = 96;
const LOG_LIMIT: u64 = 512 * 1024;

struct Watch {
    epoch: Instant,
    /// Milliseconds since `epoch` + 1 when the current work began; 0 between
    /// pieces of work.
    busy_since: AtomicU64,
    /// Milliseconds since `epoch` of the last start or end of work.
    last_seen: AtomicU64,
    /// What the interface thread is doing, or did last.
    label: Mutex<String>,
    /// The watchdog already wrote the stall now under way.
    reported: AtomicBool,
    /// The interface has started its first piece of work: until then the
    /// window is being made, and a silence is not a stall.
    started: AtomicBool,
    /// Lines for the watchdog to write.
    lines: Mutex<Vec<String>>,
}

fn watch() -> &'static Watch {
    static WATCH: OnceLock<Watch> = OnceLock::new();
    WATCH.get_or_init(|| Watch {
        epoch: Instant::now(),
        busy_since: AtomicU64::new(0),
        last_seen: AtomicU64::new(0),
        label: Mutex::new(String::new()),
        reported: AtomicBool::new(false),
        started: AtomicBool::new(false),
        lines: Mutex::new(Vec::new()),
    })
}

fn now_ms(watch: &Watch) -> u64 {
    watch.epoch.elapsed().as_millis() as u64
}

/// Starts the watchdog thread (once). Without it nothing is written, and
/// the interface works as before.
pub(crate) fn start(log: PathBuf) {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let watch = watch();
        watch.last_seen.store(now_ms(watch), Ordering::Relaxed);
        let _ = std::thread::Builder::new()
            .name("foniq-ui-watchdog".into())
            .spawn(move || run(log));
    });
}

/// A `fmt::Write` that keeps the first [`LABEL_LIMIT`] bytes and then stops
/// the formatting, so a message carrying audio is not printed whole.
struct Bounded<'a>(&'a mut String);

impl std::fmt::Write for Bounded<'_> {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        let room = LABEL_LIMIT.saturating_sub(self.0.len());
        if text.len() <= room {
            self.0.push_str(text);
            return Ok(());
        }
        let mut end = room;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        self.0.push_str(&text[..end]);
        Err(std::fmt::Error)
    }
}

/// Marks the start of a piece of work on the interface thread.
pub(crate) fn enter(what: &dyn std::fmt::Debug) {
    let watch = watch();
    if let Ok(mut label) = watch.label.try_lock() {
        label.clear();
        let _ = write!(Bounded(&mut label), "{what:?}");
    }
    let now = now_ms(watch);
    watch.reported.store(false, Ordering::Relaxed);
    watch.started.store(true, Ordering::Relaxed);
    watch.last_seen.store(now, Ordering::Relaxed);
    watch.busy_since.store(now + 1, Ordering::Release);
}

/// Marks its end; a piece of work that lasted too long is written down.
pub(crate) fn leave() {
    let watch = watch();
    let now = now_ms(watch);
    let began = watch.busy_since.swap(0, Ordering::AcqRel);
    watch.last_seen.store(now, Ordering::Relaxed);
    if began == 0 {
        return;
    }
    let lasted = now.saturating_sub(began - 1);
    if lasted >= STUCK.as_millis() as u64 {
        let label = watch
            .label
            .try_lock()
            .map(|label| label.clone())
            .unwrap_or_default();
        push(format!("interface busy {lasted} ms in {label}"));
    }
}

fn push(line: String) {
    if let Ok(mut lines) = watch().lines.lock() {
        if lines.len() < 256 {
            lines.push(line);
        }
    }
}

fn run(log: PathBuf) {
    let watch = watch();
    // A silence already written, so it is written once, then its end.
    let mut silent_since: Option<u64> = None;
    loop {
        std::thread::sleep(WATCH_EVERY);
        let now = now_ms(watch);
        let busy_since = watch.busy_since.load(Ordering::Acquire);
        let last_seen = watch.last_seen.load(Ordering::Relaxed);
        let label = || {
            watch
                .label
                .try_lock()
                .map(|label| label.clone())
                .unwrap_or_else(|_| "?".into())
        };
        if busy_since != 0 {
            let lasted = now.saturating_sub(busy_since - 1);
            if lasted >= STUCK.as_millis() as u64 && !watch.reported.swap(true, Ordering::Relaxed) {
                push(format!(
                    "interface still busy after {lasted} ms in {}",
                    label()
                ));
            }
        } else if !watch.started.load(Ordering::Relaxed) {
            // Still opening the window: nothing to compare with yet.
        } else if now.saturating_sub(last_seen) >= SILENT.as_millis() as u64 {
            if silent_since.is_none() {
                silent_since = Some(last_seen);
                push(format!(
                    "interface silent for {} ms outside FONIQ's code, after {}",
                    now - last_seen,
                    label()
                ));
            }
        } else if let Some(since) = silent_since.take() {
            push(format!(
                "interface came back after {} ms of silence",
                last_seen.saturating_sub(since)
            ));
        }
        let lines = watch
            .lines
            .lock()
            .map(|mut lines| std::mem::take(&mut *lines))
            .unwrap_or_default();
        if !lines.is_empty() {
            write_lines(&log, &lines);
        }
    }
}

/// The lines of `text` from about its middle on. A line with accents can
/// straddle the middle byte, which is no place to cut a string.
fn second_half(text: &str) -> &str {
    let mut half = text.len() / 2;
    while !text.is_char_boundary(half) {
        half += 1;
    }
    let cut = text[half..]
        .find('\n')
        .map_or(text.len(), |at| half + at + 1);
    &text[cut..]
}

fn write_lines(log: &std::path::Path, lines: &[String]) {
    if std::fs::metadata(log).is_ok_and(|meta| meta.len() > LOG_LIMIT) {
        if let Ok(text) = std::fs::read_to_string(log) {
            let _ = std::fs::write(log, second_half(&text));
        }
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or_default();
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
    else {
        return;
    };
    for line in lines {
        eprintln!("foniq: {line}");
        let _ = writeln!(file, "{stamp} {line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_is_cut_at_a_line_even_when_a_letter_straddles_its_middle() {
        // Six two-byte letters a line: the middle byte falls inside one.
        let text = "ééé\nééé\nééé\n";
        assert_eq!(second_half(text), "ééé\n");
        assert_eq!(second_half("é"), "");
    }

    #[test]
    fn a_label_keeps_its_start_and_stops_formatting_a_long_message() {
        let mut label = String::new();
        let samples = vec![0.5f32; 1_000_000];
        let _ = write!(Bounded(&mut label), "{samples:?}");
        assert_eq!(label.len(), LABEL_LIMIT);
        assert!(label.starts_with("[0.5, 0.5"));
    }

    #[test]
    fn a_label_never_cuts_a_character_in_half() {
        let mut label = String::new();
        let _ = write!(Bounded(&mut label), "{}", "é".repeat(LABEL_LIMIT));
        assert!(label.len() <= LABEL_LIMIT);
        assert!(label.chars().all(|c| c == 'é'));
    }
}
