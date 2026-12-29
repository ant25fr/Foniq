//! Project persistence and loaded project runtime preparation.

use foniq_core::effect::EffectType;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use foniq_core::id::{EffectId, TrackId};
use foniq_core::midi::TrackKind;
use foniq_core::track::{InstrumentStateInfo, MediaSourceRef, TrackInfo};
use foniq_engine::commands::EngineCommand;
use foniq_plugin_host::gui::PluginGuiKey;

use foniq_project::{Project, TimelineLocation};

use crate::message::ProjectLoadResult;
use crate::state::{ProjectTrack, UiDrumPad, UiEffect, UiNoteClip};
use crate::ui_settings::UiSettings;

use super::*;

fn plugin_instrument_for_replay(track: &TrackInfo) -> Option<foniq_core::effect::PluginDeviceInfo> {
    // Native and plugin instruments are mutually exclusive. Older projects
    // written by the replacement bug may contain both; prefer the complete
    // native state so its sampler media cannot be shadowed by a stale plugin.
    track
        .instrument
        .is_none()
        .then(|| track.plugin_instrument.clone())
        .flatten()
}

/// `bpm` within the tempos the transport plays.
fn playable_bpm(bpm: f64) -> f64 {
    use foniq_core::constants::{DEFAULT_BPM, MAX_BPM, MIN_BPM};
    if bpm.is_finite() {
        bpm.clamp(MIN_BPM, MAX_BPM)
    } else {
        DEFAULT_BPM
    }
}

#[path = "project_io_reset.rs"]
mod reset;

#[path = "project_io_save.rs"]
mod save;

#[path = "project_io_rebuild.rs"]
mod rebuild;

impl App {
    pub(super) fn rebuild_from_loaded_project(&mut self, mut loaded: ProjectLoadResult) {
        super::project_sections::sanitize_loaded_crossfades(&mut loaded.clips);
        super::project_sections::sanitize_loaded_routing(&mut loaded.project);
        super::project_sections::sanitize_loaded_mix(&mut loaded.project);
        let remote_provenance = first_remote_provenance_label(&loaded.project);
        self.clear_project_runtime();
        let ProjectLoadResult {
            path,
            project,
            clips,
            unresolved_clips,
            sampler_samples,
            sampler_zones,
            drum_rack_pad_samples,
            warnings,
        } = loaded;
        let saved_layout = project.perform_layout;
        let mut requests = rebuild::PluginRequests::default();
        self.restore_document(&project, unresolved_clips);
        for track_info in &project.tracks {
            self.restore_track(&project, track_info, &mut requests);
        }
        for (track_id, zone) in zones_not_loaded(&project, &sampler_zones) {
            if let Some(track) = self.state.find_track_mut(track_id) {
                track.missing_zones.push(zone);
            }
        }
        crate::domains::midi_from::drop_impossible(
            &mut Arc::make_mut(&mut self.state.project_tracks).tracks,
        );
        self.restore_master(&project, &mut requests);
        for bus_info in &project.buses {
            self.restore_bus(&project, bus_info, &mut requests);
        }
        self.install_loaded_clips(clips);
        self.restore_note_clips(&project);
        self.restore_samples(sampler_samples, sampler_zones, drum_rack_pad_samples);
        self.finish_load(
            &project,
            &path,
            &warnings,
            remote_provenance,
            saved_layout,
            requests,
        );
    }
}

fn first_remote_provenance_label(project: &Project) -> Option<String> {
    let grid_sources = project
        .tracks
        .iter()
        .flat_map(|track| track.grid_samples().map(|sample| &sample.source));
    let track_sources = project.tracks.iter().flat_map(|track| {
        let sampler = match &track.native_instrument {
            Some(InstrumentStateInfo::Sampler { source, zones, .. }) => source
                .iter()
                .chain(zones.iter().map(|zone| &zone.source))
                .collect::<Vec<_>>(),
            Some(InstrumentStateInfo::HybridSynth { table, .. }) => table.iter().collect(),
            Some(InstrumentStateInfo::DrumRack { pads }) => {
                pads.iter().filter_map(|pad| pad.source.as_ref()).collect()
            }
            _ => Vec::new(),
        };
        sampler
    });
    project
        .timelines()
        .flat_map(|(_, timeline)| timeline.clips.iter())
        .filter_map(|clip| clip.source.as_ref())
        .chain(track_sources)
        .chain(grid_sources)
        .filter_map(MediaSourceRef::provenance)
        .find_map(|provenance| match provenance {
            foniq_core::track::MediaProvenance::Remote { .. } => Some(provenance.display_label()),
            foniq_core::track::MediaProvenance::Local { .. } => None,
        })
}

fn restored_effect_params(
    saved: &[f32],
    descriptors: &[foniq_core::effect::ParamDescriptor],
) -> Vec<f32> {
    // A damaged or foreign file may hold a value no control can reach, which
    // the device cards cannot draw.
    let mut params: Vec<f32> = saved
        .iter()
        .enumerate()
        .map(|(index, &value)| match descriptors.get(index) {
            Some(d) if value.is_finite() => value.clamp(d.min, d.max),
            Some(d) => d.default,
            None => value,
        })
        .collect();
    // Older projects lack appended controls; keep their existing values and
    // make the same neutral defaults editable that the DSP already restored.
    params.extend(
        descriptors
            .iter()
            .skip(saved.len())
            .map(|descriptor| descriptor.default),
    );
    params
}

/// [`restored_effect_params`] for an instrument's saved values. Only the
/// values the file holds: the instrument supplies the rest itself.
fn restored_instrument_params(
    saved: &[f32],
    kind: Option<foniq_core::midi::InstrumentKind>,
) -> Vec<f32> {
    let descriptors = kind.map_or(&[][..], foniq_instruments::descriptors_for);
    let mut params = restored_effect_params(saved, descriptors);
    params.truncate(saved.len());
    if kind == Some(foniq_core::midi::InstrumentKind::AnalogDrums) {
        foniq_instruments::analog_drums::upgrade_params(&mut params);
    }
    params
}

/// The saved multisample zones whose audio could not be read: kept aside so
/// that the next save does not lose them.
fn zones_not_loaded(
    project: &Project,
    loaded: &[crate::message::LoadedSamplerZone],
) -> Vec<(foniq_core::id::TrackId, foniq_core::track::SamplerZoneInfo)> {
    project
        .tracks
        .iter()
        .filter_map(|track| match &track.native_instrument {
            Some(foniq_core::track::InstrumentStateInfo::Sampler { zones, .. }) => {
                Some((track.id, zones))
            }
            _ => None,
        })
        .flat_map(|(id, zones)| zones.iter().map(move |zone| (id, zone.clone())))
        .filter(|(id, zone)| {
            !loaded.iter().any(|read| {
                read.track_id == *id
                    && read.source == zone.source
                    && read.spec == crate::state::UiSampleZone::spec_of(zone)
            })
        })
        .collect()
}

fn expand_drum_rack_pads(pads: &[foniq_core::track::DrumPadState]) -> Vec<UiDrumPad> {
    let mut expanded = crate::state::default_drum_rack_pads();
    for (slot, saved) in expanded.iter_mut().zip(pads) {
        *slot = UiDrumPad::from_state(saved);
    }
    expanded
}

pub(super) fn drum_rack_pads_for_save(pads: &[UiDrumPad]) -> Vec<foniq_core::track::DrumPadState> {
    let empty = UiDrumPad::default().to_state();
    let used = pads
        .iter()
        .rposition(|pad| pad.to_state() != empty)
        .map_or(0, |index| index + 1);
    let stored = used
        .max(foniq_core::track::DRUM_RACK_BANK_SIZE)
        .min(pads.len());
    pads[..stored].iter().map(UiDrumPad::to_state).collect()
}

/// The view a project opens in: the one it was saved in, or for a file that
/// does not say, Perform when only its launcher holds clips.
pub(super) fn opening_view(project: &foniq_project::Project) -> crate::state::Workspace {
    use crate::state::Workspace;
    match project.view {
        Some(foniq_project::ProjectView::Arrange) => Workspace::Arrange,
        Some(foniq_project::ProjectView::Perform) => Workspace::Perform,
        Some(foniq_project::ProjectView::Mix) => Workspace::Mix,
        None => {
            let arranged =
                !project.arrange.clips.is_empty() || !project.arrange.note_clips.is_empty();
            if !arranged && !project.launcher_clips.is_empty() {
                Workspace::Perform
            } else {
                Workspace::Arrange
            }
        }
    }
}

#[cfg(test)]
#[path = "project_io_tests.rs"]
mod instrument_invariant_tests;

/// The built-in EQ a channel strip carries.
fn is_channel_eq(effect: &crate::state::UiEffect) -> bool {
    effect.effect_type == EffectType::Eq && effect.plugin_ref.is_none()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_new_or_opened_project_forgets_the_view_before_zoom_to_selection() {
        let mut app = super::super::test_support::app();
        app.state.view.zoom_before_selection = Some(Default::default());

        app.clear_project_runtime();

        assert!(app.state.view.zoom_before_selection.is_none());
    }

    #[test]
    fn ui_json_saves_the_mix_split_beside_the_arrange_one() {
        let mut app = super::super::test_support::app();
        app.state.view.mix_detail_panel_height = Some(312.0);

        let saved = serde_json::to_value(app.ui_settings()).unwrap();

        assert_eq!(saved["mix_detail_panel_height"], 312.0);
        // Never dragged in Arrange/Perform, so the arrange split is unset.
        assert_eq!(saved["detail_panel_height"], serde_json::Value::Null);
    }
}
