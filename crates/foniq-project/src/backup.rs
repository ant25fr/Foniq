//! Previous versions of a project, kept when it is saved over, as Live keeps
//! them in the project's `Backup` folder.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The folder beside a project that holds its previous versions.
pub const BACKUP_FOLDER: &str = "Backup";
/// How many previous versions of one project are kept.
pub const BACKUPS_KEPT: usize = 10;

/// The stamp's shape, `2026-12-13 140530`: `d` is a digit.
const STAMP: &[u8] = b"dddd-dd-dd dddddd";

/// Where `project`'s previous versions are kept.
pub fn backup_folder(project: &Path) -> Option<PathBuf> {
    Some(project.parent()?.join(BACKUP_FOLDER))
}

/// Whether `path` is one of the previous versions this module wrote.
pub fn is_backup(path: &Path) -> bool {
    let in_folder = path
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|folder| folder == BACKUP_FOLDER);
    in_folder
        && path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .is_some_and(|stem| split_stamp(stem).is_some())
}

/// Copies the project file about to be saved over into its backup folder,
/// and drops the oldest versions beyond [`BACKUPS_KEPT`]. Nothing is done for
/// a project that is not on disk yet, or for a backup saved over.
pub fn back_up(project: &Path, now: SystemTime) -> io::Result<Option<PathBuf>> {
    if !project.is_file() || is_backup(project) {
        return Ok(None);
    }
    let (Some(folder), Some(stem), Some(extension)) = (
        backup_folder(project),
        project.file_stem().and_then(|stem| stem.to_str()),
        project.extension().and_then(|extension| extension.to_str()),
    ) else {
        return Ok(None);
    };
    std::fs::create_dir_all(&folder)?;
    let target = folder.join(format!("{stem} [{}].{extension}", stamp(now)));
    // A second save within the second keeps the version from before both.
    if target.exists() {
        return Ok(None);
    }
    // Whole or absent: a half-copied version would look like a good one.
    let partial = target.with_extension("partial");
    let copied = std::fs::copy(project, &partial).and_then(|_| std::fs::rename(&partial, &target));
    if let Err(error) = copied {
        let _ = std::fs::remove_file(&partial);
        return Err(error);
    }
    prune(&folder, stem, extension)?;
    Ok(Some(target))
}

/// The project name of a backup's stem, `None` for any other name.
fn split_stamp(stem: &str) -> Option<&str> {
    let body = stem.strip_suffix(']')?;
    let at = body.len().checked_sub(STAMP.len())?;
    let written = &body.as_bytes()[at..];
    let shaped = written.iter().zip(STAMP).all(|(byte, shape)| match shape {
        b'd' => byte.is_ascii_digit(),
        _ => byte == shape,
    });
    if !shaped {
        return None;
    }
    body.get(..at)?.strip_suffix(" [")
}

fn prune(folder: &Path, stem: &str, extension: &str) -> io::Result<()> {
    let mut versions: Vec<PathBuf> = std::fs::read_dir(folder)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension().is_some_and(|found| found == extension)
                && path
                    .file_stem()
                    .and_then(|found| found.to_str())
                    .and_then(split_stamp)
                    == Some(stem)
        })
        .collect();
    // The stamps sort as time does.
    versions.sort();
    let extra = versions.len().saturating_sub(BACKUPS_KEPT);
    for old in &versions[..extra] {
        std::fs::remove_file(old)?;
    }
    Ok(())
}

/// `time` in UTC as the stamp of a backup's name.
fn stamp(time: SystemTime) -> String {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // Howard Hinnant's days-from-civil, inverted.
    let z = days + 719_468;
    let era = z / 146_097;
    let day_of_era = z % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}{:02}{:02}",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    #[test]
    fn the_stamp_is_the_utc_date_and_time() {
        assert_eq!(stamp(at(0)), "1970-01-01 000000");
        assert_eq!(stamp(at(951_782_400)), "2000-02-29 000000");
        assert_eq!(stamp(at(1_797_167_130)), "2026-12-13 130530");
    }

    #[test]
    fn saving_over_keeps_the_last_ten_versions() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Song [1].foniq");
        // Not on disk yet: nothing to keep.
        assert_eq!(back_up(&project, at(0)).unwrap(), None);
        let other = dir.path().join("Song.foniq");
        std::fs::write(&other, b"other").unwrap();
        back_up(&other, at(0)).unwrap();
        for version in 0..13 {
            std::fs::write(&project, format!("{version}")).unwrap();
            back_up(&project, at(version * 60)).unwrap().unwrap();
        }
        let folder = backup_folder(&project).unwrap();
        let mut kept: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        kept.sort();
        assert_eq!(
            kept.len(),
            BACKUPS_KEPT + 1,
            "the other project keeps its own"
        );
        assert_eq!(kept[0], "Song [1970-01-01 000000].foniq");
        assert_eq!(kept[1], "Song [1] [1970-01-01 000300].foniq");
        let newest = folder.join(&kept[BACKUPS_KEPT]);
        assert_eq!(std::fs::read_to_string(&newest).unwrap(), "12");
        assert!(is_backup(&newest));
        std::fs::write(&project, b"later").unwrap();
        assert_eq!(back_up(&project, at(12 * 60)).unwrap(), None);
        assert_eq!(std::fs::read_to_string(&newest).unwrap(), "12");
        assert!(!is_backup(&project));
        assert_eq!(back_up(&newest, at(9999)).unwrap(), None);
    }
}
