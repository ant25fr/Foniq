//! Writing and reading the files FONIQ cannot afford to lose half of: a write
//! replaces the whole file or nothing, and a file that cannot be read is set
//! aside before anything writes over it.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Writes `bytes` beside `path`, then renames them over it, so an
/// interrupted write leaves the earlier file as it was. A link is followed to
/// the file it names, and a file keeps the permissions it had.
pub fn replace_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    // Renaming over a link would put a file in its place and leave the one
    // it names as it was. A link that leads nowhere is replaced.
    let followed = path
        .is_symlink()
        .then(|| std::fs::canonicalize(path).ok())
        .flatten();
    let path = followed.as_deref().unwrap_or(path);
    let permissions = std::fs::metadata(path)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .map(|held| held.permissions())
        .filter(|held| !held.readonly());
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
            if let Some(permissions) = permissions {
                // Refused on some shares: the file is still worth writing.
                let _ = file.set_permissions(permissions);
            }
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
    let contents = std::fs::read(path)?;
    let mut copy = sibling(path, ".rejected");
    let mut number = 2;
    // An earlier copy may be the only one of something worth keeping.
    while std::fs::read(&copy).is_ok_and(|held| held != contents) {
        copy = sibling(path, &format!(".rejected-{number}"));
        number += 1;
    }
    std::fs::write(&copy, contents)?;
    Ok(copy)
}

/// `path` saved as an `extension` file, the dots of its name kept: "Mix v1.2"
/// is not "Mix v1". An extension listed in `replaced` gives way to it.
pub fn with_file_extension(mut path: PathBuf, extension: &str, replaced: &[&str]) -> PathBuf {
    let held = path.extension().and_then(|held| held.to_str());
    let is = |wanted: &str| held.is_some_and(|held| held.eq_ignore_ascii_case(wanted));
    if is(extension) {
        return path;
    }
    if replaced.iter().any(|other| is(other)) {
        path.set_extension(extension);
        return path;
    }
    let mut name = path.into_os_string();
    name.push(".");
    name.push(extension);
    name.into()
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

    #[cfg(unix)]
    #[test]
    fn a_link_and_the_permissions_of_a_file_are_kept() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let folder = folder("link");
        let real = folder.join("song.foniq");
        std::fs::write(&real, "old").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
        let link = folder.join("latest.foniq");
        symlink(&real, &link).unwrap();

        replace_file(&link, b"new").unwrap();

        assert!(link.is_symlink());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "new");
        let mode = std::fs::metadata(&real).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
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

    #[test]
    fn a_second_rejected_file_keeps_the_first_copy() {
        let folder = folder("twice");
        let path = folder.join("ui.json");
        std::fs::write(&path, "first").unwrap();
        let first = set_aside(&path).unwrap();
        std::fs::write(&path, "second").unwrap();

        let second = set_aside(&path).unwrap();

        assert_eq!(std::fs::read_to_string(first).unwrap(), "first");
        assert_eq!(std::fs::read_to_string(second).unwrap(), "second");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_dot_in_a_name_is_not_an_extension() {
        let saved = |name: &str| with_file_extension(name.into(), "foniq", &["vzp"]);
        assert_eq!(saved("Mix v1.2"), PathBuf::from("Mix v1.2.foniq"));
        assert_eq!(saved("Mix.FONIQ"), PathBuf::from("Mix.FONIQ"));
        assert_eq!(saved("Old.vzp"), PathBuf::from("Old.foniq"));
        assert_eq!(saved("Mix"), PathBuf::from("Mix.foniq"));
    }
}
