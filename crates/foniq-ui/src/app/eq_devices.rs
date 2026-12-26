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

    /// Sends a device's scope over the arrangement, or takes it back. Only one
    /// is out at a time; a Parametric EQ's analyser follows the one sent.
    pub(super) fn toggle_scope(&mut self, effect_id: EffectId) -> Task<Message> {
        self.scope = (self.scope != Some(effect_id)).then_some(effect_id);
        self.sampler_scope = None;
        if self.scope.is_some() && self.state.has_effect(effect_id) {
            self.eq_devices.focus = Some(effect_id);
        }
        Task::none()
    }

    /// `toggle_scope` for a Sampler's waveform.
    pub(super) fn toggle_sampler_scope(&mut self, track_id: TrackId) {
        self.sampler_scope = (self.sampler_scope != Some(track_id)).then_some(track_id);
        self.scope = None;
    }

    /// The device `parametric`'s analyser should listen to.
    fn wanted_eq_tap(&self, parametric: bool) -> Option<(TrackId, EffectId, SpectrumSide)> {
        if !self.rack_shown() {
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
        if self.scope.is_some_and(|id| !self.state.has_effect(id)) {
            self.scope = None;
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
    use crate::state::DetailPanelTab;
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
        assert_eq!(app.eq_devices.native.target.map(|t| t.effect_id), Some(eq));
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

    fn app_with_two_parametric_eqs() -> (App, TrackId, EffectId, EffectId) {
        let mut app = super::super::test_support::app();
        let track = ProjectTrack::new(TrackId::new(), "Bus".into(), 2);
        let id = track.id;
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
        for _ in 0..2 {
            let _ = app.update(Message::Devices(DevicesMsg::AddEffect(
                id,
                EffectType::ParametricEq,
            )));
        }
        let effects = &app.state.find_track(id).unwrap().effects;
        let (first, second) = (effects[0].id, effects[1].id);
        app.state.arrangement.selected_track = Some(id);
        app.state.view.detail_panel_tab = DetailPanelTab::Devices;
        (app, id, first, second)
    }

    #[test]
    fn the_scope_goes_over_the_arrangement_and_back_one_eq_at_a_time() {
        let (mut app, _, first, second) = app_with_two_parametric_eqs();
        assert!(app.scope.is_none());
        assert!(app.view_scope().is_none());

        let _ = app.update(Message::ToggleScope(first));
        assert_eq!(app.scope, Some(first));
        assert!(app.view_scope().is_some());

        // Sending another one takes the first one's place.
        let _ = app.update(Message::ToggleScope(second));
        assert_eq!(app.scope, Some(second));
        // The analyser follows the scope that was last touched.
        app.poll_eq_devices();
        assert_eq!(
            app.eq_devices.parametric.target.map(|t| t.effect_id),
            Some(second)
        );

        let _ = app.update(Message::ToggleScope(second));
        assert!(app.scope.is_none());
        assert!(app.view_scope().is_none());
    }

    #[test]
    fn the_scope_leaves_with_its_card_and_comes_back_with_it() {
        let (mut app, track, first, _) = app_with_two_parametric_eqs();
        let _ = app.update(Message::ToggleScope(first));
        // Another tab or another track: no button would take it back.
        app.state.view.detail_panel_tab = DetailPanelTab::Clip;
        assert!(app.view_scope().is_none());
        app.state.view.detail_panel_tab = DetailPanelTab::Devices;
        app.state.arrangement.selected_track = Some(TrackId::MASTER);
        assert!(app.view_scope().is_none());
        app.state.arrangement.selected_track = Some(track);
        assert!(app.view_scope().is_some());
    }

    #[test]
    fn removing_the_eq_whose_scope_is_out_takes_the_scope_back() {
        let (mut app, track, first, _) = app_with_two_parametric_eqs();
        let _ = app.update(Message::ToggleScope(first));
        let _ = app.update(Message::Devices(DevicesMsg::RemoveEffect(track, first)));
        // Not a frame is drawn for an effect that is gone.
        assert!(app.view_scope().is_none());
        app.poll_eq_devices();
        assert!(app.scope.is_none());
    }

    #[test]
    fn a_duck_and_a_multiband_dynamics_can_send_their_scope_out_too() {
        let mut app = super::super::test_support::app();
        let track = ProjectTrack::new(TrackId::new(), "Bus".into(), 2);
        let id = track.id;
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
        app.state.arrangement.selected_track = Some(id);
        app.state.view.detail_panel_tab = DetailPanelTab::Devices;
        for kind in [EffectType::Duck, EffectType::MultibandDynamics] {
            let _ = app.update(Message::Devices(DevicesMsg::AddEffect(id, kind)));
        }
        let effects: Vec<EffectId> = app
            .state
            .find_track(id)
            .unwrap()
            .effects
            .iter()
            .map(|effect| effect.id)
            .collect();
        for effect in effects {
            let _ = app.update(Message::ToggleScope(effect));
            assert_eq!(app.scope, Some(effect));
            assert!(app.view_scope().is_some());
        }
    }

    #[test]
    fn the_scope_of_a_plain_eq_is_not_offered() {
        let (mut app, _, eq, _) = eq_app();
        let _ = app.update(Message::ToggleScope(eq));
        assert!(app.view_scope().is_none());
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
