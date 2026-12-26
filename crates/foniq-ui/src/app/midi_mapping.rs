//! MIDI learn: touch a control, move a hardware controller, and the two are
//! bound. Bound controllers then edit the parameter like the mouse would.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use foniq_core::automation::AutomationTarget;
use foniq_core::id::{EffectId, TrackId};
use foniq_core::midi_map::{bind, MidiMapping};

use crate::domains::arrangement::ArrangementMsg;
use crate::domains::automation::{target_descriptor, target_label_with_buses};
use crate::domains::devices::DevicesMsg;
use crate::state::UndoGestureId;

use super::*;

/// Moves of one controller closer together than this are one undo step.
const GESTURE_PAUSE: Duration = Duration::from_secs(1);

#[derive(Debug, Clone)]
pub enum MidiMapMsg {
    ToggleLearn,
    /// Bind a controller to a parameter.
    Bind(MidiMapping),
    /// Forget the mapping of a controller number.
    Remove(u8),
}

#[derive(Default)]
pub(crate) struct MidiLearn {
    pub active: bool,
    /// The parameter last touched while learning, waiting for a controller.
    pub pending: Option<(TrackId, AutomationTarget)>,
    /// A controller is editing, so its own edit is not a touch.
    applying: bool,
    gestures: HashMap<u8, (UndoGestureId, Instant)>,
}

impl App {
    pub(super) fn update_midi_map(&mut self, message: MidiMapMsg) -> Task<Message> {
        match message {
            MidiMapMsg::ToggleLearn => {
                self.midi_learn.active = !self.midi_learn.active;
                self.midi_learn.pending = None;
                self.state.status_text = if !self.midi_learn.active {
                    "MIDI learn off".into()
                } else if self.midi_ports.open.is_empty() {
                    "MIDI learn on, but no MIDI input is open (Settings, Audio)".into()
                } else {
                    "MIDI learn: move a fader or knob, then your controller".into()
                };
            }
            MidiMapMsg::Bind(mapping) => {
                let label = self.midi_mapping_label(mapping.track_id, mapping.target);
                bind(
                    &mut Arc::make_mut(&mut self.state.project_tracks).midi_mappings,
                    mapping,
                );
                self.state.status_text = format!("CC {} now controls {label}", mapping.cc);
            }
            MidiMapMsg::Remove(cc) => {
                Arc::make_mut(&mut self.state.project_tracks)
                    .midi_mappings
                    .retain(|mapping| mapping.cc != cc);
                self.state.status_text = format!("Removed the mapping of CC {cc}");
            }
        }
        Task::none()
    }

    /// "Channel: parameter", for the status bar and the mapping list.
    pub(super) fn midi_mapping_label(&self, track_id: TrackId, target: AutomationTarget) -> String {
        let tracks = &self.state.project_tracks;
        match tracks.find(track_id) {
            Some(track) => format!(
                "{}: {}",
                track.name,
                target_label_with_buses(&target, track, &tracks.buses)
            ),
            None => crate::i18n::tr("midi-removed-channel"),
        }
    }

    /// While learning, remembers which parameter `message` edits.
    pub(super) fn observe_midi_learn(&mut self, message: &Message) {
        if !self.midi_learn.active || self.midi_learn.applying {
            return;
        }
        let Some((track_id, target)) = self.edited_parameter(message) else {
            return;
        };
        if self.midi_learn.pending != Some((track_id, target)) {
            self.midi_learn.pending = Some((track_id, target));
            self.state.status_text = format!(
                "MIDI learn: move a controller for {}",
                self.midi_mapping_label(track_id, target)
            );
        }
    }

    fn edited_parameter(&self, message: &Message) -> Option<(TrackId, AutomationTarget)> {
        match message {
            Message::Arrangement(ArrangementMsg::SetTrackGain(track, _)) => {
                Some((*track, AutomationTarget::TrackGain))
            }
            Message::Arrangement(ArrangementMsg::SetTrackPan(track, _)) => {
                Some((*track, AutomationTarget::TrackPan))
            }
            Message::Arrangement(ArrangementMsg::SetSend {
                track_id, bus_id, ..
            }) => Some((*track_id, AutomationTarget::Send { bus_id: *bus_id })),
            Message::Devices(DevicesMsg::SetEffectParam(track, effect_id, param_index, _)) => {
                Some((
                    *track,
                    AutomationTarget::EffectParam {
                        effect_id: *effect_id,
                        param_index: *param_index,
                    },
                ))
            }
            Message::Devices(DevicesMsg::SetInstrumentParam(track, param_index, _)) => Some((
                *track,
                AutomationTarget::InstrumentParam {
                    param_index: *param_index,
                },
            )),
            _ => None,
        }
    }

    /// The edit that sets `target` to `value` (0..=127), or `None` when the
    /// parameter no longer exists.
    fn controller_edit(
        &self,
        track_id: TrackId,
        target: AutomationTarget,
        value: u8,
    ) -> Option<Message> {
        let track = self.state.project_tracks.find(track_id)?;
        let normal = f32::from(value.min(127)) / 127.0;
        let scaled = || {
            let d = target_descriptor(&target, track)?;
            Some(d.min + normal * (d.max - d.min))
        };
        Some(match target {
            AutomationTarget::TrackGain => {
                Message::Arrangement(ArrangementMsg::SetTrackGain(track_id, normal * 2.0))
            }
            AutomationTarget::TrackPan => {
                // 64 is the controller's centre detent.
                let pan = if value == 64 { 0.5 } else { normal };
                Message::Arrangement(ArrangementMsg::SetTrackPan(track_id, pan))
            }
            AutomationTarget::Send { bus_id } => {
                self.state.project_tracks.find(bus_id)?;
                Message::set_send(track_id, bus_id, normal)
            }
            AutomationTarget::EffectParam {
                effect_id,
                param_index,
            } => Message::set_effect_param(track_id, effect_id, param_index, scaled()?),
            AutomationTarget::InstrumentParam { param_index } => {
                Message::set_instrument_param(track_id, param_index, scaled()?)
            }
            _ => return None,
        })
    }

    /// One controller move from the hardware input.
    pub(super) fn handle_controller(&mut self, cc: u8, value: u8, now: Instant) {
        if self.midi_learn.active {
            if let Some((track_id, target)) = self.midi_learn.pending.take() {
                let _ = self.update_and_refresh_clips(Message::MidiMap(MidiMapMsg::Bind(
                    MidiMapping {
                        cc,
                        track_id,
                        target,
                    },
                )));
                return;
            }
        }
        let Some(mapping) = self
            .state
            .project_tracks
            .midi_mappings
            .iter()
            .find(|mapping| mapping.cc == cc)
            .copied()
        else {
            return;
        };
        let Some(edit) = self.controller_edit(mapping.track_id, mapping.target, value) else {
            return;
        };
        let id = match self.midi_learn.gestures.get(&cc) {
            Some((id, last)) if now.saturating_duration_since(*last) < GESTURE_PAUSE => *id,
            _ => UndoGestureId::new(),
        };
        self.midi_learn.gestures.insert(cc, (id, now));
        // A controller moves the channel it is bound to, not the others
        // selected with it as the mouse would.
        let selected = self.state.arrangement.selected_channels.clone();
        self.state
            .arrangement
            .selected_channels
            .retain(|channel| *channel != mapping.track_id);
        self.midi_learn.applying = true;
        let _ = self.update_and_refresh_clips(Message::UndoGesture {
            id,
            edit: Box::new(edit),
        });
        self.midi_learn.applying = false;
        self.state.arrangement.selected_channels = selected;
    }
}

impl App {
    /// Lets go of the controllers bound to a device that left its channel:
    /// `effect`, or the instrument. They would otherwise stay taken, the
    /// sustain pedal included, or move another instrument's parameter.
    pub(super) fn forget_device_controls(&mut self, track_id: TrackId, effect: Option<EffectId>) {
        Arc::make_mut(&mut self.state.project_tracks)
            .midi_mappings
            .retain(|mapping| {
                mapping.track_id != track_id
                    || !match (effect, mapping.target) {
                        (Some(gone), AutomationTarget::EffectParam { effect_id, .. }) => {
                            effect_id == gone
                        }
                        (None, AutomationTarget::InstrumentParam { .. }) => true,
                        _ => false,
                    }
            });
    }
}

impl App {
    /// A plugin instrument loaded in the place of another instrument has other
    /// parameters: free what moved the old ones. A project reloading its own
    /// plugin keeps them.
    pub(super) fn release_replaced_instrument(
        &mut self,
        track_id: TrackId,
        incoming: &foniq_core::effect::PluginDeviceInfo,
    ) {
        let replaced = self.state.find_track(track_id).is_some_and(|track| {
            track.instrument_kind.is_some()
                || track
                    .plugin_instrument_ref
                    .as_ref()
                    .is_some_and(|old| old.format != incoming.format || old.uid != incoming.uid)
        });
        if !replaced {
            return;
        }
        self.forget_device_controls(track_id, None);
        self.release_instrument_lanes(track_id);
        let mut engine = crate::domains::EngineTx(&mut self.cmd_tx);
        if let Some(track) = Arc::make_mut(&mut self.state.project_tracks)
            .tracks
            .iter_mut()
            .find(|track| track.id == track_id)
        {
            crate::domains::modulation::drop_instrument_links(&mut engine, track);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domains::project::ProjectMsg;
    use crate::state::ProjectTrack;

    #[test]
    fn a_removed_instrument_or_return_frees_its_controllers() {
        let (mut app, bass) = app_with_track();
        let keys = ProjectTrack::new_instrument(
            TrackId::new(),
            "Keys".into(),
            foniq_core::midi::TrackKind::Midi,
            0,
        );
        let bus = ProjectTrack::new(TrackId::new(), "Return".into(), 1);
        let (keys_id, bus_id) = (keys.id, bus.id);
        let project = Arc::make_mut(&mut app.state.project_tracks);
        project.tracks.push(keys);
        project.buses.push(bus);
        for (cc, track_id, target) in [
            (
                20,
                keys_id,
                AutomationTarget::InstrumentParam { param_index: 0 },
            ),
            (21, bass, AutomationTarget::Send { bus_id }),
            (22, bass, AutomationTarget::TrackGain),
        ] {
            project.midi_mappings.push(MidiMapping {
                cc,
                track_id,
                target,
            });
        }

        let _ = app.update(Message::Devices(DevicesMsg::RemoveTrackInstrument(keys_id)));
        let _ = app.update(Message::Arrangement(ArrangementMsg::RemoveBus(bus_id)));

        let left = &app.state.project_tracks.midi_mappings;
        assert_eq!(left.iter().map(|m| m.cc).collect::<Vec<_>>(), [22]);
    }

    #[test]
    fn removing_a_return_unlinks_the_modulators_of_its_send() {
        let (mut app, track) = app_with_track();
        let bus = ProjectTrack::new(TrackId::new(), "Return".into(), 1);
        let bus_id = bus.id;
        let project = Arc::make_mut(&mut app.state.project_tracks);
        project.buses.push(bus);
        let link = |target| foniq_core::modulation::ModulationLink {
            target,
            amount: 0.5,
        };
        project.tracks[0]
            .modulators
            .push(foniq_core::modulation::Modulator {
                settings: Default::default(),
                links: vec![
                    link(AutomationTarget::Send { bus_id }),
                    link(AutomationTarget::TrackPan),
                ],
            });

        let _ = app.update(Message::Arrangement(ArrangementMsg::RemoveBus(bus_id)));

        let links = &app.state.find_track(track).unwrap().modulators[0].links;
        assert_eq!(
            links.iter().map(|link| link.target).collect::<Vec<_>>(),
            [AutomationTarget::TrackPan]
        );
    }

    fn app_with_track() -> (App, TrackId) {
        let mut app = super::super::test_support::app();
        let track = ProjectTrack::new(TrackId::new(), "Bass".into(), 2);
        let id = track.id;
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
        (app, id)
    }

    #[test]
    fn a_touched_fader_is_learned_and_then_follows_the_controller() {
        let (mut app, track) = app_with_track();
        let _ = app.update(Message::MidiMap(MidiMapMsg::ToggleLearn));
        let _ = app.update(Message::Arrangement(ArrangementMsg::SetTrackGain(
            track, 0.7,
        )));
        let start = Instant::now();
        app.handle_controller(21, 10, start);
        let mappings = &app.state.project_tracks.midi_mappings;
        assert_eq!(mappings.len(), 1);
        assert_eq!(
            (mappings[0].cc, mappings[0].track_id, mappings[0].target),
            (21, track, AutomationTarget::TrackGain)
        );
        // The binding move itself changes nothing.
        assert_eq!(app.state.find_track(track).unwrap().gain, 0.7);

        app.handle_controller(21, 127, start);
        assert_eq!(app.state.find_track(track).unwrap().gain, 2.0);
        app.handle_controller(21, 0, start + Duration::from_millis(100));
        assert_eq!(app.state.find_track(track).unwrap().gain, 0.0);

        // The two quick moves undo together.
        let _ = app.update(Message::Project(ProjectMsg::Undo));
        assert_eq!(app.state.find_track(track).unwrap().gain, 0.7);
    }

    #[test]
    fn a_controller_leaves_the_other_selected_channels() {
        let (mut app, first) = app_with_track();
        let second = ProjectTrack::new(TrackId::new(), "Lead".into(), 1);
        let second_id = second.id;
        let project = Arc::make_mut(&mut app.state.project_tracks);
        project.tracks.push(second);
        project.midi_mappings.push(MidiMapping {
            cc: 21,
            track_id: first,
            target: AutomationTarget::TrackGain,
        });
        app.state.arrangement.selected_channels = vec![first, second_id];
        let before = app.state.find_track(second_id).unwrap().gain;

        app.handle_controller(21, 127, Instant::now());

        assert_eq!(app.state.find_track(first).unwrap().gain, 2.0);
        assert_eq!(app.state.find_track(second_id).unwrap().gain, before);
        assert_eq!(app.state.arrangement.selected_channels, [first, second_id]);
    }

    #[test]
    fn an_unbound_controller_and_a_removed_mapping_do_nothing() {
        let (mut app, track) = app_with_track();
        app.handle_controller(7, 0, Instant::now());
        let _ = app.update(Message::MidiMap(MidiMapMsg::Bind(MidiMapping {
            cc: 7,
            track_id: track,
            target: AutomationTarget::TrackPan,
        })));
        app.handle_controller(7, 64, Instant::now());
        assert_eq!(app.state.find_track(track).unwrap().pan, 0.5);
        app.handle_controller(7, 0, Instant::now());
        assert_eq!(app.state.find_track(track).unwrap().pan, 0.0);
        let _ = app.update(Message::MidiMap(MidiMapMsg::Remove(7)));
        app.handle_controller(7, 127, Instant::now());
        assert_eq!(app.state.find_track(track).unwrap().pan, 0.0);
    }

    #[test]
    fn only_another_instrument_releases_the_controllers() {
        let (mut app, bass) = app_with_track();
        let plugin = |uid: &str| foniq_core::effect::PluginDeviceInfo {
            format: "clap".into(),
            uid: uid.into(),
            path: Default::default(),
            name: uid.into(),
            state_b64: None,
        };
        Arc::make_mut(&mut app.state.project_tracks).tracks[0].plugin_instrument_ref =
            Some(plugin("one"));
        let mapping = MidiMapping {
            cc: 20,
            track_id: bass,
            target: AutomationTarget::InstrumentParam { param_index: 0 },
        };
        Arc::make_mut(&mut app.state.project_tracks)
            .midi_mappings
            .push(mapping);

        app.release_replaced_instrument(bass, &plugin("one"));
        assert_eq!(app.state.project_tracks.midi_mappings.len(), 1);

        app.release_replaced_instrument(bass, &plugin("two"));
        assert!(app.state.project_tracks.midi_mappings.is_empty());
    }
}
