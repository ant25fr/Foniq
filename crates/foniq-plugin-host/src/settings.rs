use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::info::PluginInfo;

const CURRENT_CACHE_REVISION: u32 = 2;

/// Plugin host settings, persisted to `~/.config/foniq/plugins.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginSettings {
    pub extra_scan_paths: Vec<PathBuf>,
    pub scan_default_paths: bool,
    pub cache: Vec<PluginInfo>,
    #[serde(default)]
    pub cache_revision: u32,
    /// Run each external plugin instance in its own `foniq-plugin-bridge`
    /// subprocess so a crashing or hanging plugin cannot take the DAW down.
    #[serde(default = "default_sandbox_plugins")]
    pub sandbox_plugins: bool,
    /// Give each sandboxed plugin one more audio buffer to answer, at the
    /// cost of that much delay.
    #[serde(default)]
    pub buffered_sandbox: bool,
}

/// How a plugin about to load is to be run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hosting {
    pub sandbox: bool,
    /// Frames of extra delay given to a sandboxed plugin; zero for none.
    pub extra_frames: u32,
}

fn default_sandbox_plugins() -> bool {
    true
}

impl Default for PluginSettings {
    fn default() -> Self {
        Self {
            extra_scan_paths: Vec::new(),
            scan_default_paths: true,
            cache: Vec::new(),
            cache_revision: CURRENT_CACHE_REVISION,
            sandbox_plugins: default_sandbox_plugins(),
            buffered_sandbox: false,
        }
    }
}

impl PluginSettings {
    /// How to run a plugin loaded while audio plays in buffers of `frames`.
    pub fn hosting(&self, frames: u32) -> Hosting {
        Hosting {
            sandbox: self.sandbox_plugins,
            extra_frames: if self.buffered_sandbox { frames } else { 0 },
        }
    }

    pub fn cache_needs_refresh(&self) -> bool {
        self.cache_revision < CURRENT_CACHE_REVISION
    }

    pub fn mark_cache_refreshed(&mut self) {
        self.cache_revision = CURRENT_CACHE_REVISION;
    }

    /// Path to the settings JSON file.
    pub fn settings_path() -> PathBuf {
        foniq_core::app_folder::app_folder(
            &dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")),
        )
        .join("plugins.json")
    }

    /// Load settings from disk. Returns default if file doesn't exist or can't
    /// be parsed; an unparsable file is set aside, as the next save writes
    /// over it.
    pub fn load() -> Self {
        Self::load_from(&Self::settings_path())
    }

    /// As [`Self::load`], from the file at `path`.
    pub fn load_from(path: &Path) -> Self {
        let Ok(contents) = std::fs::read(path) else {
            return Self::default();
        };
        serde_json::from_slice(&contents).unwrap_or_else(|error| {
            let kept = foniq_core::saved_file::set_aside(path);
            eprintln!("foniq: plugins.json could not be read ({error}); earlier file: {kept:?}");
            Self::default()
        })
    }

    /// Save settings to disk.
    pub fn save(&self) -> Result<(), std::io::Error> {
        self.save_to(&Self::settings_path())
    }

    /// As [`Self::save`], to the file at `path`.
    pub fn save_to(&self, path: &Path) -> Result<(), std::io::Error> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        foniq_core::saved_file::replace_file(path, json.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::PluginSettings;

    #[test]
    fn catalog_from_before_macos_bundle_discovery_is_refreshed() {
        let mut settings = PluginSettings {
            cache_revision: 1,
            ..Default::default()
        };
        assert!(settings.cache_needs_refresh());
        settings.mark_cache_refreshed();
        assert!(!settings.cache_needs_refresh());
    }

    #[test]
    fn legacy_catalog_requests_exactly_one_refresh() {
        let legacy = r#"{
            "extra_scan_paths": [],
            "scan_default_paths": true,
            "cache": []
        }"#;
        let mut settings: PluginSettings = serde_json::from_str(legacy).unwrap();

        assert!(settings.cache_needs_refresh());

        settings.mark_cache_refreshed();
        let saved = serde_json::to_string(&settings).unwrap();
        let reloaded: PluginSettings = serde_json::from_str(&saved).unwrap();
        assert!(!reloaded.cache_needs_refresh());
    }
}
