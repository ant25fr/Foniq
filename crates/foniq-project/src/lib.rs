//! Project documents traverse every independent musical-content store.

use std::path::Path;

use foniq_core::automation::AutomationLane;
use foniq_core::id::{ClipId, SectionId, TrackId};
use foniq_core::midi::NoteClipInfo;
use foniq_core::track::{ClipInfo, InstrumentStateInfo, TrackInfo};
use serde::{Deserialize, Serialize};

pub use foniq_core::perform::SectionLaunchQuantization;
use foniq_core::perform::{GrooveProfile, SwingAmount};

pub mod backup;
mod clip_launcher;
pub mod dawproject;
pub mod device_preset;
mod extension;
pub mod format_policy;
pub mod project_format_v1;
mod track_height;
pub use clip_launcher::{
    ClipLaunchOverrides, LauncherClipInfo, LauncherSceneInfo, LauncherTrackInfo, PerformLayout,
};
pub use extension::{is_container_path, OPENABLE_PROJECT_EXTENSIONS, PROJECT_EXTENSION};
pub use track_height::TrackHeight;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TimelineLocation {
    Arrange,
    Section(SectionId),
    LauncherClip(ClipId),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimelineAutomationInfo {
    pub track_id: TrackId,
    pub lanes: Vec<AutomationLane>,
}

/// Serializable musical content for one timeline, associated with shared
/// Project Tracks by stable `TrackId`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TimelineInfo {
    #[serde(default)]
    pub clips: Vec<ClipInfo>,
    #[serde(default)]
    pub note_clips: Vec<NoteClipInfo>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub automation: Vec<TimelineAutomationInfo>,
    /// The names of the take lanes; their Clips are among `clips`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub take_lanes: Vec<TakeLaneInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TakeLaneInfo {
    pub track_id: TrackId,
    pub lane: u32,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SectionInfo {
    pub id: SectionId,
    pub slot: u16,
    pub name: String,
    pub length_beats: f64,
    pub launch_quantization: SectionLaunchQuantization,
    pub looping: bool,
    #[serde(default)]
    pub timeline: TimelineInfo,
}

/// The views of the application a project can open in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProjectView {
    Arrange,
    Perform,
    Mix,
}

/// A serializable project containing tracks and clips.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    #[serde(default)]
    pub reduced_latency_monitoring: bool,
    /// Hardware controllers bound to parameters.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub midi_mappings: Vec<foniq_core::midi_map::MidiMapping>,
    /// The Master and returns whose channel EQ was removed: opening the
    /// project gives one to every other that lacks it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed_channel_eqs: Vec<TrackId>,
    /// Device cards left folded.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folded_devices: Vec<foniq_core::effect::FoldedDevice>,
    /// The MIDI track the keyboards were armed on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub armed_midi_track: Option<TrackId>,
    /// The audio Clips whose editor shows the Pitch view, with their tracks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pitch_view: Vec<(TrackId, foniq_core::id::ClipId)>,
    /// Arrange's cue markers.
    #[serde(
        default,
        skip_serializing_if = "foniq_core::cue_marker::CueMarkers::is_empty"
    )]
    pub cue_markers: foniq_core::cue_marker::CueMarkers,
    /// The project's key, which the piano roll and Scale effects follow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<foniq_core::scale::Scale>,
    pub name: String,
    pub bpm: f64,
    /// Arrange's time signatures; older projects are 4/4 throughout.
    #[serde(
        default,
        skip_serializing_if = "foniq_core::meter::MeterMap::is_default"
    )]
    pub time_signatures: foniq_core::meter::MeterMap,
    /// Immutable timing-model identity used to interpret Project Swing.
    #[serde(default)]
    pub groove_profile: GrooveProfile,
    /// Project-wide Swing applied only to generated events.
    #[serde(default)]
    pub swing: SwingAmount,
    pub sample_rate: u32,
    pub tracks: Vec<TrackInfo>,
    /// Flattening retains the legacy top-level `clips` / `note_clips` JSON
    /// shape while giving Arrange and Sections one canonical timeline model.
    #[serde(flatten)]
    pub arrange: TimelineInfo,
    /// The master bus channel (gain + effect chain). Absent in
    /// projects saved before the master was a real channel.
    #[serde(default)]
    pub master: Option<TrackInfo>,
    /// Return buses (mixer-only channels fed by track sends).
    #[serde(default)]
    pub buses: Vec<TrackInfo>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<SectionInfo>,
    #[serde(default)]
    pub perform_layout: PerformLayout,
    /// The view the project was saved in, shown again when it opens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<ProjectView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub launcher_clips: Vec<LauncherClipInfo>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub launcher_tracks: Vec<LauncherTrackInfo>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub launcher_scenes: Vec<LauncherSceneInfo>,
    /// Arrange lane height of every track resized away from the default.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub track_heights: Vec<(TrackId, TrackHeight)>,
    /// A demonstration shipped with the application: it opens as a new,
    /// unnamed project, so nothing is ever written over it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub demonstration: bool,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            removed_channel_eqs: Default::default(),
            demonstration: false,
            armed_midi_track: None,
            pitch_view: Vec::new(),
            reduced_latency_monitoring: false,
            midi_mappings: Vec::new(),
            folded_devices: Vec::new(),
            cue_markers: Default::default(),
            key: None,
            name: "Untitled".to_string(),
            bpm: foniq_core::constants::DEFAULT_BPM,
            time_signatures: Default::default(),
            groove_profile: GrooveProfile::default(),
            swing: SwingAmount::default(),
            sample_rate: foniq_core::constants::DEFAULT_SAMPLE_RATE,
            tracks: Vec::new(),
            arrange: TimelineInfo::default(),
            master: None,
            buses: Vec::new(),
            sections: Vec::new(),
            perform_layout: PerformLayout::default(),
            view: None,
            launcher_clips: Vec::new(),
            launcher_tracks: Vec::new(),
            launcher_scenes: Vec::new(),
            track_heights: Vec::new(),
        }
    }
}

/// Errors that can occur during project save/load.
#[derive(Debug)]
pub enum ProjectError {
    Io(std::io::Error),
    Json(serde_json::Error),
    ClipProjectRequiresContainer,
}

impl std::fmt::Display for ProjectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProjectError::Io(e) => write!(f, "I/O error: {e}"),
            ProjectError::Json(e) => write!(f, "JSON error: {e}"),
            ProjectError::ClipProjectRequiresContainer => write!(
                f,
                "Clip projects must be saved as .foniq. Use Save As to choose a .foniq file."
            ),
        }
    }
}

impl std::error::Error for ProjectError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ProjectError::Io(e) => Some(e),
            ProjectError::Json(e) => Some(e),
            ProjectError::ClipProjectRequiresContainer => None,
        }
    }
}

impl From<std::io::Error> for ProjectError {
    fn from(e: std::io::Error) -> Self {
        ProjectError::Io(e)
    }
}

impl From<serde_json::Error> for ProjectError {
    fn from(e: serde_json::Error) -> Self {
        ProjectError::Json(e)
    }
}

impl Project {
    /// Re-count every audio clip's frames for the engine running at
    /// `sample_rate`. Notes and automation are in beats and need nothing.
    pub fn convert_sample_rate(&mut self, sample_rate: u32) {
        let saved_rate = self.sample_rate;
        for (_, timeline) in self.timelines_mut() {
            for clip in &mut timeline.clips {
                clip.convert_sample_rate(saved_rate, sample_rate);
            }
        }
        self.sample_rate = sample_rate;
    }

    /// Whether any clip or device plays decoded audio, which a change of
    /// sample rate must convert.
    pub fn holds_audio(&self) -> bool {
        self.timelines()
            .any(|(_, timeline)| !timeline.clips.is_empty())
            || self
                .tracks
                .iter()
                .any(|track| match &track.native_instrument {
                    Some(InstrumentStateInfo::Sampler { source, zones, .. }) => {
                        source.is_some() || !zones.is_empty()
                    }
                    Some(InstrumentStateInfo::DrumRack { pads }) => {
                        pads.iter().any(|pad| pad.source.is_some())
                    }
                    _ => false,
                })
            || self
                .tracks
                .iter()
                .chain(&self.buses)
                .chain(&self.master)
                .any(|track| track.grid_samples().next().is_some())
    }

    pub fn timelines(&self) -> impl Iterator<Item = (TimelineLocation, &TimelineInfo)> + '_ {
        std::iter::once((TimelineLocation::Arrange, &self.arrange))
            .chain(
                self.sections
                    .iter()
                    .map(|section| (TimelineLocation::Section(section.id), &section.timeline)),
            )
            .chain(
                self.launcher_clips
                    .iter()
                    .map(|clip| (TimelineLocation::LauncherClip(clip.id), &clip.timeline)),
            )
    }

    pub fn timelines_mut(
        &mut self,
    ) -> impl Iterator<Item = (TimelineLocation, &mut TimelineInfo)> + '_ {
        std::iter::once((TimelineLocation::Arrange, &mut self.arrange))
            .chain(
                self.sections
                    .iter_mut()
                    .map(|section| (TimelineLocation::Section(section.id), &mut section.timeline)),
            )
            .chain(
                self.launcher_clips
                    .iter_mut()
                    .map(|clip| (TimelineLocation::LauncherClip(clip.id), &mut clip.timeline)),
            )
    }

    pub fn timeline(&self, location: TimelineLocation) -> Option<&TimelineInfo> {
        match location {
            TimelineLocation::Arrange => Some(&self.arrange),
            TimelineLocation::LauncherClip(id) => self
                .launcher_clips
                .iter()
                .find(|clip| clip.id == id)
                .map(|clip| &clip.timeline),
            TimelineLocation::Section(id) => self
                .sections
                .iter()
                .find(|section| section.id == id)
                .map(|section| &section.timeline),
        }
    }

    pub fn timeline_mut(&mut self, location: TimelineLocation) -> Option<&mut TimelineInfo> {
        match location {
            TimelineLocation::Arrange => Some(&mut self.arrange),
            TimelineLocation::LauncherClip(id) => self
                .launcher_clips
                .iter_mut()
                .find(|clip| clip.id == id)
                .map(|clip| &mut clip.timeline),
            TimelineLocation::Section(id) => self
                .sections
                .iter_mut()
                .find(|section| section.id == id)
                .map(|section| &mut section.timeline),
        }
    }

    pub fn max_persisted_id(&self) -> u64 {
        let mut maximum = 0;
        for track in self
            .tracks
            .iter()
            .chain(self.master.iter())
            .chain(self.buses.iter())
        {
            maximum = maximum.max(track.id.raw());
            for effect in &track.effects {
                maximum = maximum.max(effect.id.raw());
                for route in &effect.sidechains {
                    maximum = maximum.max(route.source.raw());
                }
            }
            for lane in &track.automation {
                maximum = maximum.max(lane.id.raw());
            }
        }
        for clip in &self.launcher_clips {
            maximum = maximum.max(clip.id.raw()).max(clip.track_id.raw());
        }
        for section in &self.sections {
            maximum = maximum.max(section.id.raw());
        }
        for (_, timeline) in self.timelines() {
            for clip in &timeline.clips {
                maximum = maximum.max(clip.id.raw());
            }
            for clip in &timeline.note_clips {
                maximum = maximum.max(clip.id.raw());
            }
            for automation in &timeline.automation {
                for lane in &automation.lanes {
                    maximum = maximum.max(lane.id.raw());
                }
            }
        }
        maximum
    }

    pub fn validate_legacy_save(&self) -> Result<(), ProjectError> {
        if self.perform_layout == PerformLayout::Clips || !self.launcher_clips.is_empty() {
            return Err(ProjectError::ClipProjectRequiresContainer);
        }
        Ok(())
    }

    /// Save the project to a JSON file.
    pub fn save_to_file(&self, path: &Path) -> Result<(), ProjectError> {
        self.validate_legacy_save()?;
        let json = serde_json::to_string_pretty(self)?;
        foniq_core::saved_file::replace_file(path, json.as_bytes())?;
        Ok(())
    }

    /// Load a project from a JSON file.
    pub fn load_from_file(path: &Path) -> Result<Self, ProjectError> {
        let json = std::fs::read_to_string(path)?;
        let project = serde_json::from_str(&json)?;
        Ok(project)
    }
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;

#[cfg(test)]
mod automation_persistence_tests {
    use super::*;
    use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};
    use foniq_core::track::TrackInfo;

    #[test]
    fn lanes_survive_a_save_load_roundtrip() {
        let mut track = TrackInfo::new("T1");
        let mut lane = AutomationLane::new(AutomationTarget::TrackGain);
        lane.insert_point(AutomationPoint {
            beat: 0.0,
            value: 1.0,
            curve: 0.0,
        });
        lane.insert_point(AutomationPoint {
            beat: 8.0,
            value: 0.25,
            curve: 0.5,
        });
        track.automation.push(lane.clone());

        let project = Project {
            reduced_latency_monitoring: false,
            midi_mappings: Vec::new(),
            cue_markers: Default::default(),
            key: None,
            master: None,
            buses: Vec::new(),
            name: "roundtrip".to_string(),
            tracks: vec![track],
            ..Default::default()
        };

        let dir = std::env::temp_dir().join("foniq-lane-roundtrip-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("p.json");
        project.save_to_file(&path).unwrap();
        let loaded = Project::load_from_file(&path).unwrap();
        std::fs::remove_dir_all(&dir).ok();

        assert_eq!(loaded.tracks[0].automation, vec![lane]);
    }

    #[test]
    fn projects_without_lanes_still_load() {
        // Backcompat: pre-automation files have no `automation` key.
        let json = r#"{"name":"old","bpm":120.0,"sample_rate":48000,
            "tracks":[{"id":1,"name":"T","gain":1.0,"pan":0.5,
            "mute":false,"solo":false}],"clips":[]}"#;
        let project: Project = serde_json::from_str(json).unwrap();
        assert!(project.tracks[0].automation.is_empty());
    }
}

#[cfg(test)]
mod compensation_project_tests;
#[cfg(test)]
mod midi_from_project_tests;

#[cfg(test)]
#[path = "tempo_modulation_project_tests.rs"]
mod tempo_modulation_project_tests;
