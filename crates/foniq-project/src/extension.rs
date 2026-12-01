//! The file extensions a FONIQ project is saved under and opened from.

use std::path::Path;

/// New projects are saved under this one.
pub const PROJECT_EXTENSION: &str = "foniq";

/// Self-contained containers: today's, and those written before it. `.fon`
/// was left because Windows takes it for a bitmap font.
const CONTAINER_EXTENSIONS: [&str; 3] = [PROJECT_EXTENSION, "fon", "vzp"];

/// Every extension the Open dialog offers, older JSON projects included.
pub const OPENABLE_PROJECT_EXTENSIONS: [&str; 5] =
    [PROJECT_EXTENSION, "fon", "vzp", "vibez", "json"];

/// Whether saving to `path` writes a self-contained container rather than the
/// older JSON.
pub fn is_container_path(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        CONTAINER_EXTENSIONS
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_and_earlier_container_names_are_containers_and_json_is_not() {
        for name in ["a.foniq", "a.FONIQ", "a.fon", "a.vzp"] {
            assert!(is_container_path(Path::new(name)), "{name}");
        }
        for name in ["a.vibez", "a.json", "a"] {
            assert!(!is_container_path(Path::new(name)), "{name}");
        }
    }
}
