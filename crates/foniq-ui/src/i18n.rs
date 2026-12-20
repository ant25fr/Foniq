//! The words of the interface in the language the user chose.
//!
//! Texts live in `locales/<language>.ftl` (Fluent), embedded in the binary.
//! English is the reference: a key missing from another language falls back
//! to it, and a key missing everywhere shows as itself, so a gap is visible
//! and never a crash.
//!
//! Never translate what is saved or compared: project, preset and shortcut
//! keys, file names, names the user typed. Only what is read on screen.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};
use serde::{Deserialize, Serialize};
use unic_langid::LanguageIdentifier;

/// What the user picks in Settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    English,
    French,
    /// Follows the system; English when the system language is not offered.
    /// Also what a value this version does not know reads as.
    #[default]
    #[serde(other)]
    System,
}

impl Language {
    fn resolved(self) -> Locale {
        match self {
            Self::English => Locale::English,
            Self::French => Locale::French,
            // Tests read English whatever the machine runs in.
            Self::System if cfg!(test) => Locale::English,
            Self::System => sys_locale::get_locale()
                .filter(|name| name.to_ascii_lowercase().starts_with("fr"))
                .map_or(Locale::English, |_| Locale::French),
        }
    }
}

/// A language the texts exist in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Locale {
    English,
    French,
}

impl Locale {
    const ALL: [Self; 2] = [Self::English, Self::French];

    const fn source(self) -> &'static str {
        match self {
            Self::English => include_str!("../locales/en.ftl"),
            Self::French => include_str!("../locales/fr.ftl"),
        }
    }

    const fn tag(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::French => "fr",
        }
    }

    const fn index(self) -> u8 {
        match self {
            Self::English => 0,
            Self::French => 1,
        }
    }

    fn from_index(index: u8) -> Self {
        if index == Self::French.index() {
            Self::French
        } else {
            Self::English
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Shows the interface in `language` from the next frame.
pub fn set_language(language: Language) {
    CURRENT.store(language.resolved().index(), Ordering::Relaxed);
    crate::theme::request_repaint();
}

fn bundle(locale: Locale) -> &'static FluentBundle<FluentResource> {
    static BUNDLES: OnceLock<[FluentBundle<FluentResource>; 2]> = OnceLock::new();
    let bundles = BUNDLES.get_or_init(|| Locale::ALL.map(build));
    &bundles[usize::from(locale.index())]
}

fn build(locale: Locale) -> FluentBundle<FluentResource> {
    let tag: LanguageIdentifier = locale.tag().parse().unwrap_or_default();
    let mut bundle = FluentBundle::new_concurrent(vec![tag]);
    // The isolation marks Fluent puts round arguments draw as boxes in a
    // font that lacks them.
    bundle.set_use_isolating(false);
    // A line that does not parse is dropped, the rest of the file still works.
    let resource = FluentResource::try_new(locale.source().to_string())
        .unwrap_or_else(|(partial, _)| partial);
    // A key defined twice keeps its first text.
    let _ = bundle.add_resource(resource);
    bundle
}

fn lookup(locale: Locale, key: &str, args: Option<&FluentArgs>) -> Option<String> {
    let bundle = bundle(locale);
    let pattern = bundle.get_message(key)?.value()?;
    let mut errors = Vec::new();
    Some(
        bundle
            .format_pattern(pattern, args, &mut errors)
            .into_owned(),
    )
}

fn text(key: &str, args: Option<&FluentArgs>) -> String {
    let current = Locale::from_index(CURRENT.load(Ordering::Relaxed));
    lookup(current, key, args)
        .or_else(|| lookup(Locale::English, key, args))
        .unwrap_or_else(|| key.to_string())
}

/// The text of `key` in the language shown.
pub fn tr(key: &str) -> String {
    text(key, None)
}

/// The text of `key` with its arguments, set by `fill`:
/// `tr_args("recent-count", |a| a.set("count", 3))`.
pub fn tr_args(key: &str, fill: impl FnOnce(&mut FluentArgs<'_>)) -> String {
    let mut args = FluentArgs::new();
    fill(&mut args);
    text(key, Some(&args))
}

#[cfg(test)]
#[path = "i18n_tests.rs"]
mod tests;
