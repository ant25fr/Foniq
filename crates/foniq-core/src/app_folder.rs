//! The folder FONIQ keeps its settings and themes in.

use std::path::{Path, PathBuf};

pub const APP_FOLDER: &str = "foniq";

/// FONIQ's folder inside `base`, the system's folder for settings. It is
/// not created here: whoever writes in it first does.
pub fn app_folder(base: &Path) -> PathBuf {
    base.join(APP_FOLDER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_is_foniq_s_own_and_nothing_is_created() {
        let base =
            std::env::temp_dir().join(format!("foniq-app-folder-fresh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        let folder = app_folder(&base);

        assert_eq!(folder, base.join(APP_FOLDER));
        assert!(!folder.exists());
        std::fs::remove_dir_all(base).unwrap();
    }
}
