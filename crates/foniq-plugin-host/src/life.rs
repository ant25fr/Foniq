//! A flag that says whether a plugin instance is still loaded.
//!
//! The UI keeps raw plugin pointers (for the editor window and for saving the
//! state) after the instance itself has moved into the engine. Those pointers
//! are valid only while the instance lives. Each instance owns one
//! [`PluginLife`] and ends it first thing in `Drop`; every holder of a raw
//! pointer asks [`PluginLife::is_alive`] before using it, so a pointer that
//! outlived its plugin is refused instead of dereferenced.
//!
//! The flag is exact when the instance is dropped on the thread that uses the
//! pointer (the UI thread, where retired instances are dropped). It cannot
//! close the window in which another thread drops the instance between the
//! check and the use.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Shared "this plugin instance is still loaded" flag.
#[derive(Clone, Debug)]
pub struct PluginLife(Arc<AtomicBool>);

impl PluginLife {
    /// A new flag, alive until [`PluginLife::end`].
    pub fn new() -> Self {
        Self(Arc::new(AtomicBool::new(true)))
    }

    /// Whether the instance this flag belongs to is still loaded.
    pub fn is_alive(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    /// Marks the instance as gone. Called first in its `Drop`.
    pub fn end(&self) {
        self.0.store(false, Ordering::Release);
    }
}

impl Default for PluginLife {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::PluginLife;

    #[test]
    fn a_new_flag_is_alive_and_ending_it_shows_in_every_clone() {
        let life = PluginLife::new();
        let held = life.clone();
        assert!(life.is_alive() && held.is_alive());
        life.end();
        assert!(!life.is_alive() && !held.is_alive());
    }
}
