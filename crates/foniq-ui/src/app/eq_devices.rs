//! Native EQ cards on the visible device chain: their panel state and the
//! analyser that listens to one EQ's own input or output.

use foniq_core::id::{EffectId, TrackId};
use foniq_engine::effect_spectrum::{
    EffectSpectrumPosition, EffectSpectrumSample, EffectSpectrumTarget,
};
use rtrb::Consumer;

use crate::domains::eq::{
    is_native_eq, is_native_parametric_eq, EqMsg, EqPanelState, SpectrumSide,
};
use crate::spectrum::SpectrumState;
use crate::state::DetailPanelTab;

use super::*;

/// One analyser: the ring of an engine listener, what it is aimed at, and the
/// bins drawn from it. The EQ cards and the Parametric EQ cards each own one,
/// so both can be seen on one track at the same time.
#[derive(Default)]
pub(super) struct Analyser {
    pub spectrum_rx: Option<Consumer<EffectSpectrumSample>>,
    pub target: Option<EffectSpectrumTarget>,
    pub generation: u64,
    pub bins: SpectrumState,
}

#[derive(Default)]
pub(super) struct EqDevices {
    pub panels: super::device_panels::DevicePanels<EqPanelState>,
    /// The device last touched; each analyser listens to it when it is of its
    /// kind, else to the first of its kind.
    pub focus: Option<EffectId>,
    /// Listens to the native EQs.
    pub native: Analyser,
    /// Listens to the Parametric EQs.
    pub parametric: Analyser,
}

impl EqDevices {
    pub fn panel(&self, effect_id: EffectId) -> &EqPanelState {
        self.panels.panel(effect_id)
    }

    /// Analyser bins for this card, when it is the one being listened to.
    pub fn spectrum_for(&self, effect_id: EffectId) -> Option<&SpectrumState> {
        [&self.native, &self.parametric]
            .into_iter()
            .find(|analyser| analyser.target.map(|target| target.effect_id) == Some(effect_id))
            .map(|analyser| &analyser.bins)
    }
}

impl App {
    pub(super) fn update_eq(&mut self, message: EqMsg) -> Task<Message> {
        let effect_id = message.effect_id();
        self.eq_devices.panels.entry(effect_id).update(message);
        self.eq_devices.focus = Some(effect_id);
        Task::none()
    }

    /// The device `parametric`'s analyser should listen to.
    fn wanted_eq_tap(&self, parametric: bool) -> Option<(TrackId, EffectId, SpectrumSide)> {
        if self.state.view.detail_panel_tab != DetailPanelTab::Devices {
            return None;
        }
        let track_id = self.state.active_timeline_editor().selected_track?;
        let track = self.state.find_track(track_id)?;
        let mut eqs = track.effects.iter().filter(|effect| {
            if parametric {
                is_native_parametric_eq(effect)
            } else {
                is_native_eq(effect)
            }
        });
        let effect = eqs
            .clone()
            .find(|effect| Some(effect.id) == self.eq_devices.focus)
            .or_else(|| eqs.next())?;
        Some((track_id, effect.id, self.eq_devices.panel(effect.id).side))
    }

    pub(super) fn poll_eq_devices(&mut self) {
        let state = &self.state;
        self.eq_devices.panels.retain_existing(state);
        if self
            .eq_devices
            .focus
            .is_some_and(|id| !state.has_effect(id))
        {
            self.eq_devices.focus = None;
        }
        self.poll_analyser(false);
        self.poll_analyser(true);
    }

    fn poll_analyser(&mut self, parametric: bool) {
        let wanted = self.wanted_eq_tap(parametric);
        let analyser = if parametric {
            &self.eq_devices.parametric
        } else {
            &self.eq_devices.native
        };
        let current = analyser
            .target
            .map(|target| (target.track_id, target.effect_id, target.position));
        let wanted_position = wanted.map(|(track_id, effect_id, side)| {
            let position = match side {
                SpectrumSide::Pre => EffectSpectrumPosition::Input,
                SpectrumSide::Post => EffectSpectrumPosition::Output,
            };
            (track_id, effect_id, position)
        });
        if wanted_position != current {
            let analyser = if parametric {
                &mut self.eq_devices.parametric
            } else {
                &mut self.eq_devices.native
            };
            analyser.generation = analyser.generation.wrapping_add(1);
            let generation = analyser.generation;
            analyser.target =
                wanted_position.map(|(track_id, effect_id, position)| EffectSpectrumTarget {
                    track_id,
                    effect_id,
                    position,
                    generation,
                });
            analyser.bins.reset();
            let target = analyser.target;
            self.send_command(if parametric {
                EngineCommand::SetSecondEffectSpectrumTap(target)
            } else {
                EngineCommand::SetEffectSpectrumTap(target)
            });
        }
        let frozen = if parametric {
            &self.eq_devices.parametric
        } else {
            &self.eq_devices.native
        }
        .target
        .is_some_and(|target| self.eq_devices.panel(target.effect_id).frozen);
        let sample_rate = self.state.transport.sample_rate as f32;
        let analyser = if parametric {
            &mut self.eq_devices.parametric
        } else {
            &mut self.eq_devices.native
        };
        let generation = analyser.generation;
        if let Some(rx) = analyser.spectrum_rx.as_mut() {
            let mut chunk = [0.0f32; 512];
            loop {
                let mut filled = 0;
                while filled < chunk.len() {
                    let Ok(sample) = rx.pop() else {
                        break;
                    };
                    if sample.generation == generation {
                        chunk[filled] = sample.value;
                        filled += 1;
                    }
                }
                if !frozen {
                    analyser.bins.ingest(&chunk[..filled]);
                }
                if filled < chunk.len() {
                    break;
                }
            }
        }
        if !frozen {
            analyser.bins.analyse(sample_rate);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domains::devices::DevicesMsg;
    use crate::state::ProjectTrack;
    use foniq_core::effect::EffectType;

    fn eq_app() -> (App, TrackId, EffectId, EffectId) {
        let mut app = super::super::test_support::app();
        let track = ProjectTrack::new(TrackId::new(), "Bus".into(), 2);
        let id = track.id;
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
        for _ in 0..2 {
            let _ = app.update(Message::Devices(DevicesMsg::AddEffect(id, EffectType::Eq)));
        }
        let effects = &app.state.find_track(id).unwrap().effects;
        let (first, second) = (effects[0].id, effects[1].id);
        app.state.arrangement.selected_track = Some(id);
        app.state.view.detail_panel_tab = DetailPanelTab::Devices;
        (app, id, first, second)
    }

    #[test]
    fn the_analyser_listens_after_the_first_eq_until_another_is_touched() {
        let (mut app, track, first, second) = eq_app();
        app.poll_eq_devices();
        let target = app.eq_devices.native.target.unwrap();
        assert_eq!((target.track_id, target.effect_id), (track, first));
        assert_eq!(target.position, EffectSpectrumPosition::Output);

        let _ = app.update(Message::Eq(EqMsg::SetSpectrumSide(
            second,
            SpectrumSide::Pre,
        )));
        app.poll_eq_devices();
        let moved = app.eq_devices.native.target.unwrap();
        assert_eq!(moved.effect_id, second);
        assert_eq!(moved.position, EffectSpectrumPosition::Input);
        assert!(moved.generation != target.generation);
        assert!(app.eq_devices.spectrum_for(first).is_none());
        assert!(app.eq_devices.spectrum_for(second).is_some());
    }

    #[test]
    fn the_analyser_listens_to_a_parametric_eq_too() {
        let mut app = super::super::test_support::app();
        let track = ProjectTrack::new(TrackId::new(), "Bus".into(), 2);
        let id = track.id;
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
        let _ = app.update(Message::Devices(DevicesMsg::AddEffect(
            id,
            EffectType::ParametricEq,
        )));
        let effect = app.state.find_track(id).unwrap().effects[0].id;
        app.state.arrangement.selected_track = Some(id);
        app.state.view.detail_panel_tab = DetailPanelTab::Devices;
        app.poll_eq_devices();
        assert_eq!(
            app.eq_devices.parametric.target.map(|t| t.effect_id),
            Some(effect)
        );
        assert!(app.eq_devices.spectrum_for(effect).is_some());
    }

    #[test]
    fn an_eq_and_a_parametric_eq_on_one_track_each_have_their_own_analyser() {
        let (mut app, track, eq, _) = eq_app();
        let _ = app.update(Message::Devices(DevicesMsg::AddEffect(
            track,
            EffectType::ParametricEq,
        )));
        let parametric = app
            .state
            .find_track(track)
            .unwrap()
            .effects
            .iter()
            .find(|effect| effect.effect_type == EffectType::ParametricEq)
            .unwrap()
            .id;
        app.poll_eq_devices();
        assert_eq!(
            app.eq_devices.native.target.map(|t| t.effect_id),
            Some(eq)
        );
        assert_eq!(
            app.eq_devices.parametric.target.map(|t| t.effect_id),
            Some(parametric)
        );
        assert!(app.eq_devices.spectrum_for(eq).is_some());
        assert!(app.eq_devices.spectrum_for(parametric).is_some());
        // Touching one card does not take the analyser away from the other.
        let _ = app.update(Message::Eq(EqMsg::ToggleAdvanced(parametric)));
        app.poll_eq_devices();
        assert!(app.eq_devices.spectrum_for(eq).is_some());
        assert!(app.eq_devices.spectrum_for(parametric).is_some());
    }

    #[test]
    fn a_removed_eq_forgets_its_panel_and_focus() {
        let (mut app, track, first, _) = eq_app();
        let _ = app.update(Message::Eq(EqMsg::ToggleAdvanced(first)));
        let _ = app.update(Message::Devices(DevicesMsg::RemoveEffect(track, first)));
        app.poll_eq_devices();
        assert!(!app.eq_devices.panels.contains(first));
        assert_eq!(app.eq_devices.focus, None);
    }

    #[test]
    fn the_analyser_stops_listening_when_devices_are_hidden() {
        let (mut app, ..) = eq_app();
        app.poll_eq_devices();
        app.state.view.detail_panel_tab = DetailPanelTab::Clip;
        app.poll_eq_devices();
        assert!(app.eq_devices.native.target.is_none());
    }
}
