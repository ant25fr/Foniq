//! Grid patches saved to files of their own and loaded onto any Grid, as
//! Bitwig keeps Grid devices in presets.

use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use foniq_core::grid::{GridPatch, SampleAudio};
use foniq_core::track::MediaSourceRef;
use serde::{Deserialize, Serialize};

use crate::domains::grid::{patch_of, GridEdit, GridMsg, GridTarget};

use super::*;

/// The extension of a saved patch.
const EXTENSION: &str = "foniqgrid";
pub(super) const FORMAT_VERSION: u32 = 1;
/// Far past what 64 modules write.
const MAX_BYTES: u64 = 1024 * 1024;

#[derive(Serialize, Deserialize)]
pub(super) struct PatchFile {
    pub(super) foniq_grid: u32,
    /// A Grid FX patch hears audio and no notes, an instrument the other way.
    pub(super) effect: bool,
    pub(super) patch: GridPatch,
}

/// The patch as it is written: each sample by the file it came from, which
/// outlives the project's own staging. Says how many had none.
fn portable(patch: &GridPatch) -> (GridPatch, usize) {
    let mut kept = patch.clone();
    let before = kept.samples.len();
    kept.samples.retain_mut(|sample| {
        let path = match &sample.source {
            MediaSourceRef::LocalFile { path } => path.clone(),
            MediaSourceRef::StagedProjectMedia { source_path, .. } => source_path.clone(),
            _ => return false,
        };
        if !path.is_file() {
            return false;
        }
        sample.source = MediaSourceRef::LocalFile { path };
        true
    });
    let lost = before - kept.samples.len();
    (kept, lost)
}

fn write_patch(path: &Path, effect: bool, patch: &GridPatch) -> Result<usize, String> {
    let (patch, lost) = portable(patch);
    let file = PatchFile {
        foniq_grid: FORMAT_VERSION,
        effect,
        patch,
    };
    let bytes = serde_json::to_vec_pretty(&file).map_err(|error| error.to_string())?;
    foniq_core::saved_file::replace_file(path, &bytes).map_err(|error| error.to_string())?;
    Ok(lost)
}

/// The patch of `path`, cleaned of what a broken file could hold; its samples
/// are not read yet.
pub(super) fn read_patch(path: &Path, effect: bool) -> Result<GridPatch, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|error| error.to_string())?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("the file is too large for a Grid patch".into());
    }
    let file: PatchFile =
        serde_json::from_slice(&bytes).map_err(|_| "not a Grid patch".to_string())?;
    if file.foniq_grid != FORMAT_VERSION {
        return Err("saved by a newer version of FONIQ".into());
    }
    if file.effect != effect {
        return Err(if file.effect {
            "a Grid FX patch: load it on a Grid FX".into()
        } else {
            "an instrument patch: load it on a Grid".into()
        });
    }
    Ok(file.patch.sanitized())
}

impl App {
    pub(super) fn save_grid_patch(&mut self, target: GridTarget) -> Task<Message> {
        let Some(patch) = patch_of(&self.state.project_tracks, target).cloned() else {
            return Task::none();
        };
        let effect = target.effect_id.is_some();
        Task::perform(
            async move {
                let handle = rfd::AsyncFileDialog::new()
                    .set_title("Save Grid Patch")
                    .add_filter("FONIQ Grid Patch", &[EXTENSION])
                    .set_file_name(format!("Patch.{EXTENSION}"))
                    .save_file()
                    .await?;
                let mut path = handle.path().to_path_buf();
                if path.extension().is_none() {
                    path.set_extension(EXTENSION);
                }
                Some(write_patch(&path, effect, &patch))
            },
            |result| match result {
                Some(result) => Message::GridPatchSaved(result),
                None => Message::Tick,
            },
        )
    }

    pub(super) fn grid_patch_saved(&mut self, result: Result<usize, String>) {
        self.state.status_text = match result {
            Ok(0) => "Saved the Grid patch".into(),
            Ok(lost) => format!("Saved the Grid patch without {lost} sample(s) that have no file"),
            Err(error) => format!("Could not save the patch: {error}"),
        };
    }

    pub(super) fn load_grid_patch(&mut self, target: GridTarget) -> Task<Message> {
        let sample_rate = self.state.transport.sample_rate;
        Task::perform(
            async move {
                let path = rfd::AsyncFileDialog::new()
                    .set_title("Load Grid Patch")
                    .add_filter("FONIQ Grid Patch", &[EXTENSION])
                    .pick_file()
                    .await?
                    .path()
                    .to_path_buf();
                let mut patch = match read_patch(&path, target.effect_id.is_some()) {
                    Ok(patch) => patch,
                    Err(error) => return Some(Err(error)),
                };
                // A sample that cannot be read leaves its module silent, as
                // when a project has lost the file.
                for sample in &mut patch.samples {
                    let MediaSourceRef::LocalFile { path } = &sample.source else {
                        continue;
                    };
                    if let Ok((audio, source)) =
                        decode_and_stage_local_async(path.clone(), sample_rate).await
                    {
                        sample.audio = Some(SampleAudio::new(Arc::new(audio)));
                        sample.source = source;
                    }
                }
                Some(Ok(Box::new(patch)))
            },
            move |result| match result {
                Some(result) => Message::GridPatchLoaded(target, result),
                None => Message::Tick,
            },
        )
    }

    pub(super) fn grid_patch_loaded(
        &mut self,
        target: GridTarget,
        result: Result<Box<GridPatch>, String>,
    ) -> Task<Message> {
        match result {
            Ok(patch) => {
                let silent = patch.samples.iter().filter(|s| s.audio.is_none()).count();
                self.state.status_text = if silent == 0 {
                    "Loaded the Grid patch".into()
                } else {
                    format!("Loaded the Grid patch · {silent} sample(s) not found")
                };
                // An edit like any other: undone, saved, refused when frozen.
                self.update(Message::Grid(GridMsg::Edit(
                    target,
                    GridEdit::Replace(patch),
                )))
            }
            Err(error) => {
                self.state.status_text = format!("Could not load the patch: {error}");
                Task::none()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_comes_back_from_its_file_on_the_same_kind_of_grid_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.foniqgrid");
        let patch = GridPatch::instrument();
        assert_eq!(write_patch(&path, false, &patch), Ok(0));
        assert_eq!(read_patch(&path, false), Ok(patch));
        assert!(read_patch(&path, true).is_err());
        std::fs::write(&path, b"{}").unwrap();
        assert!(read_patch(&path, false).is_err());
    }
}
