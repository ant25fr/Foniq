use std::collections::{BTreeMap, BTreeSet};

use super::*;

/// Each key of a `.ftl` source with the `$variables` its text uses.
fn keys(source: &str) -> BTreeMap<String, BTreeSet<String>> {
    let mut keys: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in source.lines() {
        let starts_key = line
            .split_once('=')
            .map(|(name, _)| name.trim())
            .filter(|name| {
                !name.is_empty()
                    && !line.starts_with(char::is_whitespace)
                    && name
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            });
        if let Some(name) = starts_key {
            current = Some(name.to_string());
            keys.entry(name.to_string()).or_default();
        } else if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let Some(key) = &current else { continue };
        for (at, _) in line.match_indices('$') {
            let name: String = line[at + 1..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .collect();
            if let Some(variables) = keys.get_mut(key) {
                variables.insert(name);
            }
        }
    }
    keys
}

#[test]
fn every_language_has_the_keys_and_the_variables_of_english() {
    let english = keys(Locale::English.source());
    assert!(!english.is_empty(), "no English text was read");
    for locale in Locale::ALL {
        let other = keys(locale.source());
        for (key, variables) in &english {
            let found = other
                .get(key)
                .unwrap_or_else(|| panic!("{} lacks `{key}`", locale.tag()));
            assert_eq!(
                found,
                variables,
                "`{key}` takes other variables in {}",
                locale.tag()
            );
        }
        for key in other.keys() {
            assert!(
                english.contains_key(key),
                "`{key}` of {} has no English text",
                locale.tag()
            );
        }
    }
}

#[test]
fn every_text_parses_and_none_is_empty() {
    for locale in Locale::ALL {
        for key in keys(locale.source()).keys() {
            let shown = lookup(locale, key, None)
                .unwrap_or_else(|| panic!("`{key}` of {} does not parse", locale.tag()));
            assert!(
                !shown.trim().is_empty(),
                "`{key}` is empty in {}",
                locale.tag()
            );
        }
    }
}

#[test]
fn a_text_is_found_in_each_language_and_a_missing_key_shows_as_itself() {
    assert_eq!(
        lookup(Locale::English, "welcome-title", None).as_deref(),
        Some("Welcome to FONIQ")
    );
    assert_eq!(
        lookup(Locale::French, "welcome-title", None).as_deref(),
        Some("Bienvenue dans FONIQ")
    );
    assert_eq!(lookup(Locale::French, "no-such-key", None), None);
    assert_eq!(tr("no-such-key"), "no-such-key");
}

#[test]
fn arguments_are_put_in_the_text_without_isolation_marks() {
    let bundle = bundle(Locale::English);
    let resource = FluentResource::try_new("count = { $n } clips".to_string())
        .unwrap_or_else(|(partial, _)| partial);
    let mut own = FluentBundle::new_concurrent(vec!["en".parse().unwrap_or_default()]);
    own.set_use_isolating(false);
    let _ = own.add_resource(resource);
    let mut args = FluentArgs::new();
    args.set("n", 3);
    let mut errors = Vec::new();
    let pattern = own.get_message("count").and_then(|m| m.value());
    let shown = pattern.map(|p| own.format_pattern(p, Some(&args), &mut errors));
    assert_eq!(shown.as_deref(), Some("3 clips"));
    assert!(bundle.get_message("welcome-title").is_some());
}

#[test]
fn a_saved_language_this_version_does_not_know_reads_as_system() {
    let known: Language = serde_json::from_str("\"french\"").unwrap_or_default();
    let unknown: Language = serde_json::from_str("\"klingon\"").unwrap_or(Language::English);
    assert_eq!(known, Language::French);
    assert_eq!(unknown, Language::System);
}

fn counted(locale: Locale, key: &str, count: i64) -> Option<String> {
    let mut args = FluentArgs::new();
    args.set("count", count);
    lookup(locale, key, Some(&args))
}

#[test]
fn a_count_takes_the_plural_of_each_language() {
    let english = |n| counted(Locale::English, "summary-tracks", n);
    assert_eq!(english(1).as_deref(), Some("1 track"));
    assert_eq!(english(0).as_deref(), Some("0 tracks"));
    assert_eq!(english(4).as_deref(), Some("4 tracks"));
    // In French zero is singular.
    let french = |n| counted(Locale::French, "summary-tracks", n);
    assert_eq!(french(0).as_deref(), Some("0 piste"));
    assert_eq!(french(1).as_deref(), Some("1 piste"));
    assert_eq!(french(2).as_deref(), Some("2 pistes"));
}

#[test]
fn every_template_and_every_key_the_code_asks_for_has_a_text_in_each_language() {
    use crate::domains::welcome::ProjectTemplate;
    for locale in Locale::ALL {
        for template in ProjectTemplate::ALL {
            for key in [template.name_key(), template.description_key()] {
                assert!(
                    lookup(locale, key, None).is_some(),
                    "`{key}` is missing in {}",
                    locale.tag()
                );
            }
        }
        // The keys written as literals in the code that shows them.
        for key in ["settings-language", "settings-language-hint"] {
            assert!(
                lookup(locale, key, None).is_some(),
                "`{key}` in {}",
                locale.tag()
            );
        }
    }
}

#[test]
fn every_settings_page_has_a_name_and_a_hint_in_each_language() {
    for locale in Locale::ALL {
        for tab in [
            "audio",
            "midi",
            "project",
            "plugins",
            "warping",
            "stems",
            "perform",
            "appearance",
            "shortcuts",
            "updates",
        ] {
            for key in [
                format!("settings-tab-{tab}"),
                format!("settings-tab-{tab}-hint"),
            ] {
                assert!(
                    lookup(locale, &key, None).is_some(),
                    "`{key}` in {}",
                    locale.tag()
                );
            }
        }
    }
}
