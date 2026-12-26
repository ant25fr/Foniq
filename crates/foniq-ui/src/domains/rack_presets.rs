//! An Effect Rack kept in a file: its chains, the devices inside them, its
//! mappings, macros and chain volumes, to bring onto any track later.

use std::path::{Path, PathBuf};

use foniq_core::rack::RackState;
use serde::{Deserialize, Serialize};

/// A rack preset file's extension.
pub const EXTENSION: &str = "foniqrack";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RackPreset {
    pub name: String,
    pub rack: RackState,
    /// The rack's own parameters: macros, chain volumes and switches.
    #[serde(default)]
    pub params: Vec<f32>,
}

/// Where saved racks are kept: the Browser lists them under FX.
pub fn racks_dir() -> PathBuf {
    crate::ui_settings::settings_folder().join("racks")
}

/// The rack presets in `folder`, by name.
pub fn list(folder: &Path) -> Vec<(String, PathBuf)> {
    let mut racks: Vec<(String, PathBuf)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case(EXTENSION))
        })
        .filter_map(|path| {
            let name = path.file_stem()?.to_string_lossy().into_owned();
            Some((name, path))
        })
        .collect();
    racks.sort_by_key(|(name, _)| name.to_lowercase());
    racks
}

/// The rack in `path`, kept within the rack's limits.
pub fn read(path: &Path) -> Result<RackPreset, String> {
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let mut preset: RackPreset =
        serde_json::from_str(&text).map_err(|error| format!("Not a rack preset: {error}"))?;
    // A number too large for its field reads as infinity, which is saved as
    // `null` and then reads no more: such a rack is refused, not kept.
    let saved = serde_json::to_vec(&preset).map_err(|error| error.to_string())?;
    if serde_json::from_slice::<RackPreset>(&saved).is_err() {
        return Err("Not a rack preset: a value is out of range".into());
    }
    preset.rack = crate::domains::rack::fit_to_devices(preset.rack);
    // The file names the rack, whatever it says inside.
    if let Some(stem) = path.file_stem() {
        preset.name = stem.to_string_lossy().into_owned();
    }
    Ok(preset)
}

pub fn write(path: &Path, preset: &RackPreset) -> Result<(), String> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    let text = serde_json::to_string_pretty(preset).map_err(|error| error.to_string())?;
    // A rack overwritten is replaced whole or not at all.
    foniq_core::saved_file::replace_file(path, text.as_bytes()).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use foniq_core::effect::EffectType;
    use foniq_core::rack::{RackChain, RackDevice};

    #[test]
    fn a_rack_preset_reads_back_as_it_was_written() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("Drum Crunch.foniqrack");
        let mut rack = RackState::default();
        rack.chains[0].devices.push(RackDevice {
            effect_type: EffectType::Saturator,
            params: vec![12.0],
            bypass: false,
        });
        rack.chains.push(RackChain::default());
        let preset = RackPreset {
            name: "anything".into(),
            rack,
            params: vec![0.5; 4],
        };

        write(&path, &preset).unwrap();

        let read = read(&path).unwrap();
        assert_eq!(read.name, "Drum Crunch");
        assert_eq!(read.rack.chains.len(), 2);
        assert_eq!(
            read.rack.chains[0].devices[0].effect_type,
            EffectType::Saturator
        );
        assert_eq!(read.params, preset.params);
        assert_eq!(list(folder.path()), [("Drum Crunch".into(), path)]);
    }

    #[test]
    fn a_file_that_is_no_rack_says_so() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("broken.foniqrack");
        std::fs::write(&path, "{}").unwrap();
        assert!(read(&path).is_err());
    }
}
