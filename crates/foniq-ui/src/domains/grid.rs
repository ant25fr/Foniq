//! Editing a Grid patch, on an instrument or an effect, and keeping the
//! running device in step with it.

use std::sync::Arc;

use foniq_core::grid::{amount_param, module_param, Cable, GridPatch, GridSample, ModuleKind};
use foniq_core::id::{EffectId, TrackId};
use foniq_core::midi::InstrumentKind;
use foniq_dsp::grid::GridEffect;
use foniq_engine::commands::EngineCommand;

use crate::domains::EngineHandle;
use crate::state::ProjectTracksState;

/// The size of a place a new module takes.
const CELL: (f32, f32) = (170.0, 190.0);
/// How far apart two modules' corners must be, across or down, to not overlap.
const APART: (f32, f32) = (150.0, 180.0);

/// The device whose patch is edited: a track's instrument, or one effect of a
/// channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridTarget {
    pub track_id: TrackId,
    pub effect_id: Option<EffectId>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum GridEdit {
    Add(ModuleKind),
    /// A module put where the editor shows the patch, as `(x, y)` of its top
    /// left corner.
    AddAt(ModuleKind, f32, f32),
    Remove(u8),
    Move {
        id: u8,
        x: f32,
        y: f32,
    },
    /// Parameters of one module, as `(index, value)`.
    SetParams {
        id: u8,
        values: Vec<(usize, f32)>,
    },
    Connect(Cable),
    Disconnect {
        to: u8,
        input: u8,
    },
    /// An output wired onto a parameter.
    Modulate {
        from: u8,
        output: u8,
        to: u8,
        param: usize,
    },
    Unmodulate {
        to: u8,
        param: usize,
    },
    /// How far a modulation swings its parameter.
    SetDepth {
        to: u8,
        param: usize,
        amount: f32,
    },
    /// Replace the patch with one of the examples.
    Load(usize),
    /// The file a Sampler module plays, decoded.
    SetSample(GridSample),
    /// Take a patch loaded from a file in place of this one.
    Replace(Box<foniq_core::grid::GridPatch>),
}

/// A cable of the patch, found by what it ends on: an input has one cable, a
/// parameter one modulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wire {
    Cable { to: u8, input: u8 },
    Modulation { to: u8, param: usize },
}

impl Wire {
    /// Whether the patch still holds this cable.
    pub fn exists_in(self, patch: &GridPatch) -> bool {
        match self {
            Self::Cable { to, input } => patch.cable_into(to, input).is_some(),
            Self::Modulation { to, param } => patch.modulation(to, param).is_some(),
        }
    }

    /// The edit that takes the cable out.
    pub fn removal(self) -> GridEdit {
        match self {
            Self::Cable { to, input } => GridEdit::Disconnect { to, input },
            Self::Modulation { to, param } => GridEdit::Unmodulate { to, param },
        }
    }
}

/// What the surface has picked, for the Delete key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Wire(Wire),
    Module(u8),
}

impl Pick {
    /// Whether the patch still holds it.
    pub fn exists_in(self, patch: &GridPatch) -> bool {
        match self {
            Self::Wire(wire) => wire.exists_in(patch),
            Self::Module(id) => patch.module(id).is_some(),
        }
    }

    /// The edit that takes it out.
    pub fn removal(self) -> GridEdit {
        match self {
            Self::Wire(wire) => wire.removal(),
            Self::Module(id) => GridEdit::Remove(id),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum GridMsg {
    /// The cable or module picked on the surface, or none. Not an edit.
    Select(Option<(GridTarget, Pick)>),
    Open(GridTarget),
    Close,
    Edit(GridTarget, GridEdit),
    /// Ask for the file of Sampler module `id`; the application opens the
    /// dialog, and answers with [`GridEdit::SetSample`].
    PickSample(GridTarget, u8),
    /// Ask where to save the patch, and which to load; the application's to
    /// do, as [`GridMsg::PickSample`].
    SavePatch(GridTarget),
    LoadPatch(GridTarget),
    /// Bring the whole patch into the middle of the surface.
    Fit(GridTarget),
}

/// Whether a module has no use on this device: an instrument hears nothing
/// coming in, an effect no key.
pub fn is_useless_here(kind: ModuleKind, target: GridTarget) -> bool {
    match kind {
        ModuleKind::AudioIn => target.effect_id.is_none(),
        ModuleKind::NoteIn => target.effect_id.is_some(),
        _ => false,
    }
}

pub fn patch_of(tracks: &ProjectTracksState, target: GridTarget) -> Option<&GridPatch> {
    let track = tracks.find(target.track_id)?;
    match target.effect_id {
        Some(effect_id) => track
            .effects
            .iter()
            .find(|effect| effect.id == effect_id)?
            .grid
            .as_ref(),
        None if track.instrument_kind == Some(InstrumentKind::Grid) => track.grid.as_ref(),
        None => None,
    }
}

/// What of a patch the editor shows, in the patch's own coordinates, as the
/// editor last drew it. A new module is put in it, not wherever the view was
/// moved away from.
pub type SeenArea = Arc<std::sync::Mutex<Vec<Looked>>>;

/// Where one patch's surface was last looked at.
#[derive(Debug, Clone, Copy)]
pub struct Looked {
    pub target: GridTarget,
    pub area: iced::Rectangle,
    /// Counts the times "Fit" asked for the whole patch.
    pub fits: u32,
}

/// A free place for a new module, from the top left of the patch.
fn free_place(patch: &GridPatch) -> (f32, f32) {
    free_place_in(
        patch,
        iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(f32::MAX, f32::MAX)),
    )
}

/// A free place for a new module inside `seen`, as far as it holds one.
fn free_place_in(patch: &GridPatch, seen: iced::Rectangle) -> (f32, f32) {
    // The view may have slid left of or above the patch's origin.
    let left = seen.x.clamp(-3_900.0, 3_900.0);
    let top = seen.y.clamp(-3_900.0, 3_900.0);
    let columns = ((seen.width / CELL.0) as usize).clamp(1, 4);
    (0..64)
        .map(|slot| {
            (
                left + 20.0 + (slot % columns) as f32 * CELL.0,
                top + 40.0 + (slot / columns) as f32 * CELL.1,
            )
        })
        .find(|&(x, y)| {
            patch
                .modules
                .iter()
                .all(|m| (m.x - x).abs() >= APART.0 || (m.y - y).abs() >= APART.1)
        })
        .unwrap_or((20.0, 40.0))
}

impl GridMsg {
    /// The patch after this message, when it changes it.
    pub fn edited(&self, tracks: &ProjectTracksState) -> Option<GridPatch> {
        let Self::Edit(target, edit) = self else {
            return None;
        };
        let current = patch_of(tracks, *target)?;
        let mut next = current.clone();
        let changed = match *edit {
            GridEdit::Add(kind) => {
                let (x, y) = free_place(current);
                next.add(kind, x, y).is_some()
            }
            GridEdit::AddAt(kind, x, y) => next.add(kind, x, y).is_some(),
            GridEdit::Remove(id) => next.remove(id),
            GridEdit::Move { id, x, y } => next.move_to(id, x, y),
            GridEdit::SetParams { id, ref values } => {
                let mut changed = false;
                for &(param, value) in values {
                    changed |= next.set_param(id, param, value);
                }
                changed
            }
            GridEdit::Connect(cable) => {
                next.connect(cable.from, cable.output, cable.to, cable.input)
            }
            GridEdit::Disconnect { to, input } => next.disconnect(to, input),
            GridEdit::Modulate {
                from,
                output,
                to,
                param,
            } => next.modulate(from, output, to, param),
            GridEdit::Unmodulate { to, param } => next.unmodulate(to, param),
            GridEdit::SetDepth { to, param, amount } => next.set_amount(to, param, amount),
            GridEdit::SetSample(ref sample) => next.set_sample(sample.clone()),
            GridEdit::Replace(ref patch) => {
                next = patch.sanitized();
                next != *current
            }
            GridEdit::Load(index) => {
                let examples = GridPatch::examples(target.effect_id.is_none());
                next = examples.into_iter().nth(index)?.1;
                next != *current
            }
        };
        changed.then_some(next)
    }
}

/// Which patch is on screen. Not saved with the project.
#[derive(Debug, Default)]
pub struct GridEditorState {
    pub open: Option<GridTarget>,
    /// The cable the Delete key takes out.
    pub selected: Option<(GridTarget, Pick)>,
    /// What the editor shows of it, written by the editor as it draws.
    pub seen: SeenArea,
}

impl GridEditorState {
    /// Applies `msg`; returns whether the device was rebuilt, which needs the
    /// routing prepared again.
    pub fn update(
        &mut self,
        msg: GridMsg,
        engine: &mut impl EngineHandle,
        tracks: &mut Arc<ProjectTracksState>,
        sample_rate: u32,
    ) -> bool {
        match msg {
            GridMsg::Open(target) => {
                if patch_of(tracks, target).is_some() {
                    self.open = Some(target);
                }
                false
            }
            GridMsg::Close => {
                self.open = None;
                self.selected = None;
                false
            }
            GridMsg::Select(wire) => {
                self.selected = wire;
                false
            }
            // The dialog is the application's to open.
            GridMsg::PickSample(..) | GridMsg::SavePatch(_) | GridMsg::LoadPatch(_) => false,
            GridMsg::Fit(target) => {
                if let Ok(mut seen) = self.seen.lock() {
                    if let Some(looked) = seen.iter_mut().find(|kept| kept.target == target) {
                        looked.fits = looked.fits.wrapping_add(1);
                    }
                }
                false
            }
            GridMsg::Edit(target, GridEdit::Add(kind)) => {
                let seen = self
                    .seen
                    .lock()
                    .ok()
                    .and_then(|seen| seen.iter().find(|kept| kept.target == target).copied())
                    .map(|looked| looked.area);
                let Some(current) = patch_of(tracks, target) else {
                    return false;
                };
                let (x, y) =
                    seen.map_or_else(|| free_place(current), |area| free_place_in(current, area));
                self.update(
                    GridMsg::Edit(target, GridEdit::AddAt(kind, x, y)),
                    engine,
                    tracks,
                    sample_rate,
                )
            }
            GridMsg::Edit(target, ref edit) => {
                let Some(patch) = msg.edited(tracks) else {
                    return false;
                };
                // A knob turn reaches the running device.
                let live: Vec<(usize, f32)> = match edit {
                    GridEdit::SetParams { id, values } => {
                        patch.module(*id).map_or_else(Vec::new, |module| {
                            values
                                .iter()
                                .filter(|(param, _)| *param < module.kind.params().len())
                                .map(|&(param, _)| (module_param(*id, param), module.params[param]))
                                .collect()
                        })
                    }
                    GridEdit::SetDepth { to, param, .. } => patch
                        .modulation(*to, *param)
                        .map(|held| (amount_param(*to, *param), held.amount))
                        .into_iter()
                        .collect(),
                    _ => Vec::new(),
                };
                let moved = matches!(edit, GridEdit::Move { .. });
                apply(engine, tracks, target, patch, live, moved, sample_rate)
            }
        }
    }
}

fn apply(
    engine: &mut impl EngineHandle,
    tracks: &mut Arc<ProjectTracksState>,
    target: GridTarget,
    patch: GridPatch,
    live: Vec<(usize, f32)>,
    moved: bool,
    sample_rate: u32,
) -> bool {
    let tracks = Arc::make_mut(tracks);
    let key = tracks.key;
    let Some(track) = tracks.find_mut(target.track_id) else {
        return false;
    };
    let track_id = target.track_id;
    let rebuild = live.is_empty() && !moved;
    let Some(effect_id) = target.effect_id else {
        for (param_index, value) in live {
            engine.send(EngineCommand::SetInstrumentParam {
                track_id,
                param_index,
                value,
            });
        }
        if rebuild {
            engine.send(EngineCommand::SetInstrument {
                track_id,
                instrument: foniq_instruments::create_grid(
                    &patch,
                    sample_rate as f32,
                    &track.instrument_params,
                ),
            });
            if !track.midi_effects.is_neutral() {
                engine.send(EngineCommand::SetMidiEffects(
                    track_id,
                    track.midi_effects.in_key(key),
                ));
            }
        }
        track.grid = Some(patch);
        return rebuild;
    };
    let Some(position) = track
        .effects
        .iter()
        .position(|effect| effect.id == effect_id)
    else {
        return false;
    };
    let effect = &mut track.effects[position];
    for (param_index, value) in live {
        engine.send(EngineCommand::SetEffectParam {
            track_id,
            effect_id,
            param_index,
            value,
        });
    }
    if rebuild {
        engine.send(EngineCommand::RemoveEffect(track_id, effect_id));
        engine.send(EngineCommand::InsertEffect {
            track_id,
            effect_id,
            effect: Box::new(GridEffect::new(&patch, sample_rate as f32, &effect.params)),
            position: Some(position),
        });
        engine.send(EngineCommand::SetEffectBypass {
            track_id,
            effect_id,
            bypass: effect.bypass,
        });
    }
    effect.grid = Some(patch);
    rebuild
}

#[cfg(test)]
#[path = "grid_domain_tests.rs"]
mod tests;
