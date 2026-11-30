//! The folder FONIQ keeps its settings and themes in, taken over from the one
//! used under the former name.

use std::io;
use std::path::{Path, PathBuf};

pub const APP_FOLDER: &str = "foniq";

/// The folder used before the application was renamed.
const FORMER_APP_FOLDER: &str = "vibez";

/// FONIQ's folder inside `base`. The first time, it receives a copy of the
/// former folder, which stays as it is for an earlier version still installed.
/// When that copy fails, the former folder is used rather than starting blank.
pub fn app_folder(base: &Path) -> PathBuf {
    let current = base.join(APP_FOLDER);
    let former = base.join(FORMER_APP_FOLDER);
    if current.exists() || !former.is_dir() {
        return current;
    }
    // Copied aside then renamed, so a folder seen under its name is complete.
    let staging = base.join(format!("{APP_FOLDER}.copying-{}", std::process::id()));
    let copied = copy_folder(&former, &staging).and_then(|()| std::fs::rename(&staging, &current));
    if copied.is_ok() {
        return current;
    }
    let _ = std::fs::remove_dir_all(&staging);
    // Another FONIQ process may have made the copy meanwhile.
    if current.is_dir() {
        current
    } else {
        former
    }
}

fn copy_folder(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let destination = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &destination)?;
        } else {
            std::fs::copy(entry.path(), destination)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("foniq-app-folder-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn the_former_settings_are_copied_once_and_left_in_place() {
        let base = base("copy");
        let former = base.join(FORMER_APP_FOLDER);
        std::fs::create_dir_all(former.join("themes")).unwrap();
        std::fs::write(former.join("ui.json"), "old").unwrap();
        std::fs::write(former.join("themes/mine.vzt"), "theme").unwrap();

        let folder = app_folder(&base);

        assert_eq!(folder, base.join(APP_FOLDER));
        assert_eq!(
            std::fs::read_to_string(folder.join("ui.json")).unwrap(),
            "old"
        );
        assert!(folder.join("themes/mine.vzt").is_file());
        assert!(former.join("ui.json").is_file());

        std::fs::write(folder.join("ui.json"), "new").unwrap();
        let folder = app_folder(&base);
        assert_eq!(
            std::fs::read_to_string(folder.join("ui.json")).unwrap(),
            "new"
        );
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_first_installation_creates_nothing() {
        let base = base("fresh");

        let folder = app_folder(&base);

        assert_eq!(folder, base.join(APP_FOLDER));
        assert!(!folder.exists());
        std::fs::remove_dir_all(base).unwrap();
    }
}
