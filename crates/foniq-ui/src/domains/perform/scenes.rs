//! A scene is a row of the launcher: its name, colour, tempo and time
//! signature, and the Clips of its row, which move with it.

use std::sync::Arc;

use foniq_core::meter::TimeSignature;

use super::{ClipStore, PerformState};

/// What a scene sets of its own. A row with none is not saved.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SceneSettings {
    pub name: String,
    /// An entry of the Clip colour palette.
    pub color_index: Option<u8>,
    /// The tempo the project takes when the scene launches.
    pub tempo: Option<f64>,
    /// The signature Perform counts in from when the scene launches.
    pub signature: Option<TimeSignature>,
}

/// The signatures a scene's menu offers; any other can be typed in its name.
pub const MENU_SIGNATURES: [(u8, u8); 6] = [(2, 4), (3, 4), (4, 4), (5, 4), (6, 8), (7, 8)];

/// The signature written in a scene's name, as "Bridge 7/8". A fraction no
/// bar is counted in, such as "Verse 1/2", is left as part of the name.
pub fn signature_in_name(name: &str) -> Option<TimeSignature> {
    name.split_whitespace()
        .filter_map(TimeSignature::parse)
        .find(|signature| signature.numerator() > 1 && signature.denominator() >= 4)
}

/// The tempos a scene may set, those the transport accepts.
const TEMPO_RANGE: std::ops::RangeInclusive<f64> = 20.0..=999.0;

/// The tempo written in a scene's name, as "Drop 174 BPM".
pub fn tempo_in_name(name: &str) -> Option<f64> {
    let words: Vec<String> = name
        .split_whitespace()
        .map(str::to_ascii_lowercase)
        .collect();
    words.iter().enumerate().find_map(|(index, word)| {
        let number = match word.strip_suffix("bpm") {
            Some("") => words.get(index.checked_sub(1)?)?.as_str(),
            Some(number) => number,
            None => return None,
        };
        let tempo = number.replace(',', ".").parse().ok()?;
        TEMPO_RANGE.contains(&tempo).then_some(tempo)
    })
}

impl ClipStore {
    pub fn scene(&self, row: u32) -> Option<&SceneSettings> {
        self.scenes.get(&row)
    }

    /// The saved scenes, from the top.
    pub fn launcher_scenes(&self) -> Vec<foniq_project::LauncherSceneInfo> {
        self.scenes
            .iter()
            .map(|(&row, scene)| foniq_project::LauncherSceneInfo {
                row,
                name: scene.name.clone(),
                color_index: scene.color_index,
                tempo: scene.tempo,
                signature: scene.signature,
            })
            .collect()
    }

    pub fn restore_launcher_scenes(&mut self, scenes: &[foniq_project::LauncherSceneInfo]) {
        for scene in scenes {
            let settings = SceneSettings {
                name: scene.name.clone(),
                color_index: scene.color_index,
                tempo: scene.tempo.filter(|tempo| TEMPO_RANGE.contains(tempo)),
                signature: scene.signature,
            };
            if settings != SceneSettings::default() {
                self.scenes.insert(scene.row, settings);
            }
        }
    }

    /// Gives every Clip and scene the row `to` gives its row.
    fn renumber(&mut self, to: impl Fn(u32) -> u32) {
        for clip in &mut self.clips {
            clip.row = to(clip.row);
        }
        self.scenes = std::mem::take(&mut self.scenes)
            .into_iter()
            .map(|(row, scene)| (to(row), scene))
            .collect();
    }

    /// Opens an empty scene at `row`, the ones from there moving down.
    pub fn insert_scene(&mut self, row: u32) {
        self.renumber(|other| other.saturating_add(u32::from(other >= row)));
    }

    /// Takes out `row`, whose Clips must already be gone, the rows under it
    /// moving up.
    pub fn close_scene(&mut self, row: u32) {
        self.scenes.remove(&row);
        self.renumber(|other| other - u32::from(other > row));
    }

    /// Puts a copy of `row`, its settings and its Clips, under it.
    pub fn duplicate_scene(&mut self, row: u32) {
        let below = row.saturating_add(1);
        self.insert_scene(below);
        if let Some(scene) = self.scenes.get(&row).cloned() {
            self.scenes.insert(below, scene);
        }
        let copies: Vec<_> = self
            .clips
            .iter()
            .filter(|clip| clip.row == row)
            .map(|clip| clip.copied_to(clip.track_id, below))
            .collect();
        self.clips.extend(copies);
    }

    /// Moves the scene at `from` to `to`, the ones between making room.
    pub fn move_scene(&mut self, from: u32, to: u32) {
        self.renumber(|row| {
            if row == from {
                to
            } else if from < row && row <= to {
                row - 1
            } else if to <= row && row < from {
                row + 1
            } else {
                row
            }
        });
    }

    /// The last row holding a Clip or a scene's settings.
    pub fn last_used_row(&self) -> Option<u32> {
        self.clips
            .iter()
            .map(|clip| clip.row)
            .chain(self.scenes.keys().copied())
            .max()
    }
}

impl PerformState {
    /// Rearranges the rows. Leaves the shared store untouched when nothing
    /// moves, and the chosen slot on the Clip it held.
    pub(crate) fn arrange_scenes(&mut self, arrange: impl FnOnce(&mut ClipStore)) {
        let mut store = (*self.clips).clone();
        arrange(&mut store);
        let place = |store: &ClipStore| -> Vec<_> {
            store.clips.iter().map(|clip| (clip.id, clip.row)).collect()
        };
        if place(&store) == place(&self.clips) && store.scenes == self.clips.scenes {
            return;
        }
        self.clips = Arc::new(store);
        if let Some(clip) = self
            .clip_editor
            .selected
            .and_then(|id| self.clips.by_id(id))
        {
            self.clip_editor.slot = Some((clip.track_id, clip.row));
        }
    }

    /// Leaves the shared store untouched when `edit` changes nothing.
    pub(crate) fn edit_scene(&mut self, row: u32, edit: impl FnOnce(&mut SceneSettings)) {
        let current = self.clips.scene(row).cloned().unwrap_or_default();
        let mut scene = current.clone();
        edit(&mut scene);
        if scene == current {
            return;
        }
        let store = Arc::make_mut(&mut self.clips);
        if scene == SceneSettings::default() {
            store.scenes.remove(&row);
        } else {
            store.scenes.insert(row, scene);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tempo_is_read_from_a_scene_name() {
        assert_eq!(tempo_in_name("Drop 174 BPM"), Some(174.0));
        assert_eq!(tempo_in_name("86,5bpm halftime"), Some(86.5));
        assert_eq!(tempo_in_name("Verse 2"), None);
        assert_eq!(tempo_in_name("BPM"), None);
        assert_eq!(tempo_in_name("5000 bpm"), None);
    }

    #[test]
    fn a_signature_is_read_from_a_scene_name() {
        assert_eq!(signature_in_name("Bridge 7/8"), TimeSignature::new(7, 8));
        assert_eq!(signature_in_name("Take 1/2/3"), None);
        assert_eq!(
            signature_in_name("Verse 1/2"),
            None,
            "a part, not a signature"
        );
        assert_eq!(signature_in_name("Drop 174 BPM"), None);
    }

    #[test]
    fn scenes_move_with_their_settings() {
        let mut perform = PerformState::default();
        for (row, name) in [(0, "A"), (1, "B"), (2, "C")] {
            perform.edit_scene(row, |scene| scene.name = name.into());
        }
        let store = Arc::make_mut(&mut perform.clips);
        let names = |store: &ClipStore| -> Vec<String> {
            (0..5)
                .map(|row| store.scene(row).map_or("-".into(), |s| s.name.clone()))
                .collect()
        };

        store.move_scene(0, 2);
        assert_eq!(names(store), ["B", "C", "A", "-", "-"]);
        store.move_scene(2, 0);
        assert_eq!(names(store), ["A", "B", "C", "-", "-"]);
        store.insert_scene(1);
        assert_eq!(names(store), ["A", "-", "B", "C", "-"]);
        store.close_scene(1);
        store.duplicate_scene(0);
        assert_eq!(names(store), ["A", "A", "B", "C", "-"]);
        store.close_scene(0);
        assert_eq!(names(store), ["A", "B", "C", "-", "-"]);
    }

    #[test]
    fn a_scene_back_on_its_defaults_is_forgotten() {
        let mut perform = PerformState::default();
        let untouched = Arc::clone(&perform.clips);
        perform.edit_scene(3, |_| {});
        assert!(Arc::ptr_eq(&untouched, &perform.clips));

        perform.edit_scene(3, |scene| scene.tempo = Some(174.0));
        assert_eq!(perform.clips.last_used_row(), Some(3));
        perform.edit_scene(3, |scene| scene.tempo = None);
        assert_eq!(perform.clips.scene(3), None);
        assert!(perform.clips.launcher_scenes().is_empty());
    }
}
