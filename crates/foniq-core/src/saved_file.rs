//! Writing and reading the files FONIQ cannot afford to lose half of: a write
//! replaces the whole file or nothing, and a file that cannot be read is set
//! aside before anything writes over it.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Writes `bytes` beside `path`, then renames them over it, so an
/// interrupted write leaves the earlier file as it was.
pub fn replace_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let temporary = sibling(
        path,
        &format!(
            ".{}-{}.part",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ),
    );
    let written = std::fs::File::create(&temporary)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            // On disk before it takes the old file's place.
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&temporary, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written
}

/// Copies a file that could not be read to `<name>.rejected`, and says where.
pub fn set_aside(path: &Path) -> io::Result<PathBuf> {
    let copy = sibling(path, ".rejected");
    std::fs::copy(path, &copy)?;
    Ok(copy)
}

/// `path` with `suffix` after its whole file name.
fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("foniq-saved-file-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn a_file_is_replaced_whole_and_nothing_is_left_beside_it() {
        let folder = folder("replace");
        let path = folder.join("ui.json");
        std::fs::write(&path, "old and longer").unwrap();

        replace_file(&path, b"new").unwrap();

        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_write_that_cannot_land_leaves_no_temporary_file() {
        let folder = folder("refused");
        // A folder cannot be replaced by a file.
        let path = folder.join("taken");
        std::fs::create_dir_all(path.join("inside")).unwrap();

        assert!(replace_file(&path, b"new").is_err());

        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_rejected_file_is_kept_under_its_own_name() {
        let folder = folder("aside");
        let path = folder.join("ui.json");
        std::fs::write(&path, "broken").unwrap();

        let copy = set_aside(&path).unwrap();

        assert_eq!(copy, folder.join("ui.json.rejected"));
        assert_eq!(std::fs::read_to_string(copy).unwrap(), "broken");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
