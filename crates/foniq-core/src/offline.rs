//! Offline mode: Foniq opens no connection of its own.
//!
//! Asked for with `--offline` or `FONIQ_OFFLINE=1`. Every place that could
//! reach another machine (the release check, the update download, Ableton
//! Link, a link handed to the browser) asks [`ensure_online`] first, and the
//! `offline_guard` test fails when a source file starts using a network
//! API without being on its list. Nothing else changes: offline is not an
//! error the producer has to hear about.

use std::sync::atomic::{AtomicBool, Ordering};

pub const FLAG: &str = "--offline";
pub const ENVIRONMENT_VARIABLE: &str = "FONIQ_OFFLINE";

static OFFLINE: AtomicBool = AtomicBool::new(false);

pub fn set_offline(offline: bool) {
    OFFLINE.store(offline, Ordering::Relaxed);
}

pub fn is_offline() -> bool {
    OFFLINE.load(Ordering::Relaxed)
}

/// Whether the command line or the environment asks for offline mode. `0`,
/// `false`, `no`, `off` and an empty value in the variable mean online.
pub fn requested<I, S>(args: I, environment: Option<&str>) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let in_environment = environment.is_some_and(|value| {
        let value = value.trim().to_ascii_lowercase();
        !matches!(value.as_str(), "" | "0" | "false" | "no" | "off")
    });
    in_environment || args.into_iter().any(|arg| arg.as_ref() == FLAG)
}

/// Reads this process's arguments and environment, once, at start.
pub fn init_from_process() {
    let environment = std::env::var(ENVIRONMENT_VARIABLE).ok();
    set_offline(requested(std::env::args().skip(1), environment.as_deref()));
}

/// `Ok` when `what` may reach the network, the reason it may not otherwise.
pub fn ensure_online(what: &str) -> Result<(), String> {
    if is_offline() {
        Err(format!("{what}: Foniq is offline (--offline)"))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flag_or_the_variable_asks_for_offline() {
        assert!(requested(["--offline"], None));
        assert!(requested(["x", "--offline"], None));
        assert!(requested(Vec::<&str>::new(), Some("1")));
        assert!(requested(Vec::<&str>::new(), Some("yes")));
    }

    #[test]
    fn nothing_asked_or_the_variable_off_stays_online() {
        assert!(!requested(Vec::<&str>::new(), None));
        assert!(!requested(["--version"], None));
        for off in ["", "0", "false", "No", " off "] {
            assert!(!requested(Vec::<&str>::new(), Some(off)), "{off:?}");
        }
    }
}
