//! Devices domain: the per-track device chain. Built-in effects
//! (add/remove/reorder/params/bypass), native instruments and their
//! params, drum pad editing, note audition, and the device context
//! menu.
//!
//! Follows the transport reference pattern with one addition: tracks
//! are the shared model (like database entities), so `update`
//! receives `&mut [ProjectTrack]` explicitly. The domain may touch the
//! DEVICE fields of a track and nothing else; every dependency is
//! visible in the signature, which is what keeps this testable with
//! plain `Vec<ProjectTrack>` fixtures.
//!
//! Deliberately NOT here (async/infrastructure, future services
//! tranche): plugin scanning and loading pipelines, plugin GUI window
//! management, and file dialogs. Their cross-domain needs surface as
//! [`DevicesAction`] fields instead.

use crate::domains::device_params::DeviceSlot;
use foniq_core::effect::EffectType;
use foniq_core::id::{EffectId, TrackId};
use foniq_core::midi::InstrumentKind;
use foniq_engine::commands::EngineCommand;
use foniq_plugin_host::gui::PluginGuiKey;

use super::EngineHandle;
use crate::state::{DeviceContextMenu, DeviceMenuCategory, ProjectTrack, UiDrumPad};

/// Messages the devices domain handles.
#[derive(Debug, Clone)]
pub enum DevicesMsg {
    AddEffect(TrackId, EffectType),
    /// A saved Effect Rack, added at the end of the track's chain.
    AddRackPreset(TrackId, Box<crate::domains::rack_presets::RackPreset>),
    /// A saved rack's chains, mappings and macros in place of a rack's.
    ReplaceRack(
        TrackId,
        EffectId,
        Box<crate::domains::rack_presets::RackPreset>,
    ),
    RemoveEffect(TrackId, EffectId),
    SetEffectParam(TrackId, EffectId, usize, f32),
    /// Set several parameters of one effect atomically (the EQ
    /// display drags frequency and gain together).
    SetEffectParams(TrackId, EffectId, Vec<(usize, f32)>),
    ToggleEffectBypass(TrackId, EffectId),
    SetSidechainSource {
        track_id: TrackId,
        effect_id: EffectId,
        input_id: foniq_core::routing::ExternalInputId,
        source: Option<TrackId>,
    },
    SetSidechainTap {
        track_id: TrackId,
        effect_id: EffectId,
        input_id: foniq_core::routing::ExternalInputId,
        tap: foniq_core::routing::SourceTap,
    },
    MoveEffectUp(TrackId, EffectId),
    MoveEffectDown(TrackId, EffectId),
    /// Put the effect at this place in its chain, as a drag does.
    MoveEffect {
        track_id: TrackId,
        effect_id: EffectId,
        to: usize,
    },
    SetTrackInstrument(TrackId, InstrumentKind),
    RemoveTrackInstrument(TrackId),
    SetInstrumentParam(TrackId, usize, f32),
    /// Several instrument values as one edit, as a preset applies them.
    SetInstrumentParams(TrackId, Vec<(usize, f32)>),
    SelectDrumRackPad(TrackId, usize),
    SelectDrumRackBank(TrackId, usize),
    ClearDrumRackPad(TrackId, usize),
    SetDrumPadChokeGroup {
        track_id: TrackId,
        pad_index: usize,
        choke_group: Option<u8>,
    },
    /// Several of a pad's Sampler values as one edit.
    SetDrumPadParams(TrackId, usize, Vec<(usize, f32)>),
    /// Names a pad; an empty name goes back to its sample's.
    RenameDrumPad(TrackId, usize, String),
    /// Every pad at once, as a kit loads.
    ReplaceDrumRackPads(TrackId, Vec<UiDrumPad>),
    /// Preview a pitch on a track's instrument. `on: false` releases.
    AuditionNote {
        track_id: TrackId,
        pitch: u8,
        on: bool,
    },
    /// Release every pitch one gesture auditioned (a plucked string).
    ReleaseAuditionNotes {
        track_id: TrackId,
        pitches: Vec<u8>,
    },
    ShowContextMenu {
        x: f32,
        y: f32,
        track_id: TrackId,
    },
    DismissContextMenu,
    SetMenuCategory(DeviceMenuCategory),
    MenuSearch(String),
}

impl DevicesMsg {
    /// The track whose instrument this message replaces or removes.
    pub fn instrument_change_track(&self) -> Option<TrackId> {
        match self {
            DevicesMsg::SetTrackInstrument(track_id, _)
            | DevicesMsg::RemoveTrackInstrument(track_id) => Some(*track_id),
            _ => None,
        }
    }

    /// Whether this message edits the project (drives the dirty flag).
    pub fn marks_dirty(&self) -> bool {
        !matches!(
            self,
            DevicesMsg::AuditionNote { .. }
                | DevicesMsg::ReleaseAuditionNotes { .. }
                | DevicesMsg::SelectDrumRackPad(..)
                | DevicesMsg::SelectDrumRackBank(..)
                | DevicesMsg::ShowContextMenu { .. }
                | DevicesMsg::DismissContextMenu
                | DevicesMsg::SetMenuCategory(_)
                | DevicesMsg::MenuSearch(_)
        )
    }
}

/// Whether `edit` only starts a measurement over, as Spyglass's Reset does:
/// nothing to save or to undo.
pub fn restarts_a_measure(tracks: &crate::state::ProjectTracksState, edit: &DevicesMsg) -> bool {
    let DevicesMsg::SetEffectParam(track_id, effect_id, foniq_dsp::spyglass::param::RESET, _) =
        edit
    else {
        return false;
    };
    tracks.find(*track_id).is_some_and(|track| {
        track.effects.iter().any(|effect| {
            effect.id == *effect_id
                && effect.effect_type == foniq_core::effect::EffectType::Spyglass
        })
    })
}

/// The device and parameter values a parameter edit asks for.
pub struct ParamEdit {
    pub track_id: TrackId,
    pub slot: DeviceSlot,
    pub updates: Vec<(usize, f32)>,
}

impl DevicesMsg {
    pub fn param_edit(&self) -> Option<ParamEdit> {
        let (track_id, slot, updates) = match self {
            DevicesMsg::SetEffectParam(track, effect, index, value) => {
                (*track, DeviceSlot::Effect(*effect), vec![(*index, *value)])
            }
            DevicesMsg::SetEffectParams(track, effect, updates) => {
                (*track, DeviceSlot::Effect(*effect), updates.clone())
            }
            DevicesMsg::SetInstrumentParam(track, index, value) => {
                (*track, DeviceSlot::Instrument, vec![(*index, *value)])
            }
            DevicesMsg::SetInstrumentParams(track, updates) => {
                (*track, DeviceSlot::Instrument, updates.clone())
            }
            DevicesMsg::SetDrumPadParams(track, pad, updates) => {
                (*track, DeviceSlot::DrumPad(*pad), updates.clone())
            }
            _ => return None,
        };
        Some(ParamEdit {
            track_id,
            slot,
            updates,
        })
    }
}

impl DevicesMsg {
    /// The track whose devices this message would change, which a frozen
    /// track refuses. Playing, selecting and browsing change none.
    pub fn edited_track(&self) -> Option<TrackId> {
        match self {
            Self::AddEffect(track_id, _)
            | Self::AddRackPreset(track_id, _)
            | Self::ReplaceRack(track_id, ..)
            | Self::RemoveEffect(track_id, _)
            | Self::SetEffectParam(track_id, ..)
            | Self::SetEffectParams(track_id, ..)
            | Self::ToggleEffectBypass(track_id, _)
            | Self::SetSidechainSource { track_id, .. }
            | Self::SetSidechainTap { track_id, .. }
            | Self::MoveEffectUp(track_id, _)
            | Self::MoveEffectDown(track_id, _)
            | Self::MoveEffect { track_id, .. }
            | Self::SetTrackInstrument(track_id, _)
            | Self::RemoveTrackInstrument(track_id)
            | Self::SetInstrumentParam(track_id, ..)
            | Self::SetInstrumentParams(track_id, _)
            | Self::ClearDrumRackPad(track_id, _)
            | Self::SetDrumPadChokeGroup { track_id, .. }
            | Self::SetDrumPadParams(track_id, ..)
            | Self::RenameDrumPad(track_id, ..)
            | Self::ReplaceDrumRackPads(track_id, _) => Some(*track_id),
            Self::SelectDrumRackPad(..)
            | Self::SelectDrumRackBank(..)
            | Self::AuditionNote { .. }
            | Self::ReleaseAuditionNotes { .. }
            | Self::ShowContextMenu { .. }
            | Self::DismissContextMenu
            | Self::SetMenuCategory(_)
            | Self::MenuSearch(_) => None,
        }
    }
}

/// An edit that leaves every value as it is once clamped to its range is no
/// change (PATTERNS §7). Checked before project state is copied for writing.
pub fn is_unchanged_param_edit(
    project: &crate::state::ProjectTracksState,
    message: &DevicesMsg,
) -> bool {
    let Some(edit) = message.param_edit() else {
        return false;
    };
    let Some(device) = project
        .find(edit.track_id)
        .and_then(|track| crate::domains::device_params::DeviceParams::find(track, edit.slot))
    else {
        return false;
    };
    edit.updates.iter().all(|&(index, value)| {
        device
            .descriptors
            .get(index)
            .zip(device.params.get(index))
            .is_some_and(|(descriptor, current)| {
                value.clamp(descriptor.min, descriptor.max) == *current
            })
    })
}

/// Cross-domain effects requested by a devices update. A struct
/// rather than an enum because several can occur at once.
#[derive(Debug, Default, PartialEq)]
pub struct DevicesAction {
    /// A plugin GUI window (and its raw pointers) must be torn down.
    pub close_gui: Option<PluginGuiKey>,
    /// The interaction implies focusing this track.
    pub select_track: Option<TrackId>,
    /// Status bar text.
    pub status: Option<String>,
    pub routing_changed: Option<bool>,
    /// A device left its channel: an effect, or `None` for the instrument.
    /// The controllers bound to its parameters are let go.
    pub removed_device: Option<(TrackId, Option<EffectId>)>,
}

/// Devices domain state slice: currently just the context menu; the
/// device data itself lives on the shared track model.
#[derive(Debug, Default)]
pub struct DevicesState {
    pub context_menu: Option<DeviceContextMenu>,
    pub last_routing: Option<Vec<foniq_core::routing::RoutingChannel>>,
    pub last_timing: Option<crate::domains::compensation::TimingSignature>,
    pub compensation_generation: u64,
    pub sidechain_choices: super::sidechain::SidechainChoiceCache,
    pub sidechain_meters:
        std::collections::HashMap<(EffectId, foniq_core::routing::ExternalInputId), (f32, f32)>,
}

/// Default parameter values for a freshly added native instrument.
/// Stores instrument values. A track saved before its instrument gained
/// controls holds fewer values; the missing ones take their defaults first,
/// so edits to the newer controls are kept.
/// `value` kept within the range of the instrument's control, so a preset
/// file cannot set what the card cannot draw.
fn within_instrument_range(track: &crate::state::ProjectTrack, index: usize, value: f32) -> f32 {
    let descriptor = track
        .instrument_kind
        .and_then(|kind| foniq_instruments::descriptors_for(kind).get(index));
    match descriptor {
        Some(d) if value.is_finite() => value.clamp(d.min, d.max),
        Some(d) => d.default,
        None => value,
    }
}

fn store_instrument_values(track: &mut crate::state::ProjectTrack, updates: &[(usize, f32)]) {
    let descriptors = track
        .instrument_kind
        .map_or(&[][..], foniq_instruments::descriptors_for);
    for &(index, value) in updates {
        let stored = track.instrument_params.len();
        if index >= stored && index < descriptors.len() {
            track
                .instrument_params
                .extend(descriptors[stored..].iter().map(|d| d.default));
        }
        if let Some(slot) = track.instrument_params.get_mut(index) {
            *slot = value;
        }
    }
}

pub fn default_instrument_params(kind: InstrumentKind, sample_rate: f32) -> Vec<f32> {
    let instrument = foniq_instruments::create_instrument(kind, sample_rate);
    instrument
        .param_descriptors()
        .iter()
        .map(|descriptor| descriptor.default)
        .collect()
}

fn find_track_mut<'a>(
    tracks: &'a mut [ProjectTrack],
    master: &'a mut ProjectTrack,
    buses: &'a mut [ProjectTrack],
    track_id: TrackId,
) -> Option<&'a mut ProjectTrack> {
    if track_id.is_master() {
        return Some(master);
    }
    tracks
        .iter_mut()
        .chain(buses.iter_mut())
        .find(|t| t.id == track_id)
}

/// Send the engine a pad's full state (single source of truth for
/// pad edits).
fn sync_pad(
    tracks: &[ProjectTrack],
    track_id: TrackId,
    pad_index: usize,
    engine: &mut impl EngineHandle,
) {
    let state = tracks
        .iter()
        .find(|t| t.id == track_id)
        .and_then(|track| track.drum_rack_pads.get(pad_index))
        .map(UiDrumPad::to_state);
    if let Some(state) = state {
        engine.send(EngineCommand::set_drum_rack_pad_state(
            track_id, pad_index, state,
        ));
    }
}

pub const DEVICE_CHAIN_FULL: &str = "This channel's device chain is full";

/// What the status bar says when `channel` is offered the instrument
/// `device_name`, or `None` when the channel takes it. Only MIDI tracks
/// qualify, because the engine plays an audio track's instrument in place
/// of its clips, and buses and the master receive no notes.
pub fn instrument_refusal(channel: Option<&ProjectTrack>, device_name: &str) -> Option<String> {
    if channel.is_some_and(|channel| channel.kind.is_midi()) {
        return None;
    }
    Some(format!(
        "{device_name} is an instrument; only MIDI tracks take instruments"
    ))
}

#[derive(Default)]
pub struct DevicesCtx<'a> {
    pub sample_rate: u32,
    pub routing: Option<&'a [foniq_core::routing::RoutingChannel]>,
}

mod update_msg;

#[cfg(test)]
mod tests;
