//! The one channel whose native device meters the engine reports: the
//! visible device chain, while it holds a metered native device.

use std::time::Instant;

use foniq_core::effect::{AnalyzerMeter, DynamicsMeter};
use foniq_core::id::{EffectId, TrackId};
use foniq_engine::metering::MeterValues;

use crate::domains::auto_pan::is_native_auto_pan;
use crate::domains::bitcrush::is_native_bitcrush;
use crate::domains::compressor::is_native_compressor;
use crate::domains::delay::is_native_delay;
use crate::domains::device_levels::MeteredPanel;
use crate::domains::drive::is_native_drive;
use crate::domains::echo::is_native_echo;
use crate::domains::eq::{is_native_eq, is_native_parametric_eq};
use crate::domains::filter::is_native_filter;
use crate::domains::gain::is_native_gain;
use crate::domains::gate::is_native_gate;
use crate::domains::limiter::is_native_limiter;
use crate::domains::multiband_dynamics::is_native_multiband_dynamics;
use crate::domains::reverb::is_native_reverb;
use crate::domains::saturator::is_native_saturator;
use crate::state::UiEffect;

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Metered {
    Gain,
    Eq,
    Filter,
    Compressor,
    Gate,
    Multiband,
    /// A device whose card has only an Advanced switch.
    Card,
}

fn is_maximizer(effect: &UiEffect) -> bool {
    super::views_devices::is_native_type(effect, foniq_core::effect::EffectType::Maximizer)
}

fn is_spyglass(effect: &UiEffect) -> bool {
    super::views_devices::is_native_type(effect, foniq_core::effect::EffectType::Spyglass)
}

fn is_imager(effect: &UiEffect) -> bool {
    super::views_devices::is_native_type(effect, foniq_core::effect::EffectType::Imager)
}

fn is_key_finder(effect: &UiEffect) -> bool {
    super::views_devices::is_native_type(effect, foniq_core::effect::EffectType::KeyFinder)
}

fn is_key_match(effect: &UiEffect) -> bool {
    super::views_devices::is_native_type(effect, foniq_core::effect::EffectType::KeyMatch)
}

fn is_de_esser(effect: &UiEffect) -> bool {
    super::views_devices::is_native_type(effect, foniq_core::effect::EffectType::DeEsser)
}

fn is_vocoder(effect: &UiEffect) -> bool {
    super::views_devices::is_native_type(effect, foniq_core::effect::EffectType::Vocoder)
}

fn is_duck(effect: &UiEffect) -> bool {
    super::views_devices::is_native_type(effect, foniq_core::effect::EffectType::Duck)
}

#[derive(Default)]
pub(super) struct DeviceMeters {
    pub channel: Option<TrackId>,
    pub generation: u64,
    /// Where the shown Sampler is reading.
    pub playheads: foniq_instruments::sampler_slices::Playheads,
}

fn is_metered(effect: &UiEffect) -> bool {
    is_native_gain(effect)
        || is_native_eq(effect)
        || is_native_parametric_eq(effect)
        || is_native_compressor(effect)
        || is_native_limiter(effect)
        || is_maximizer(effect)
        || is_spyglass(effect)
        || is_duck(effect)
        || is_vocoder(effect)
        || is_imager(effect)
        || is_key_finder(effect)
        || is_key_match(effect)
        || is_de_esser(effect)
        || is_native_filter(effect)
        || is_native_gate(effect)
        || is_native_drive(effect)
        || is_native_saturator(effect)
        || is_native_bitcrush(effect)
        || is_native_delay(effect)
        || is_native_echo(effect)
        || is_native_reverb(effect)
        || is_native_auto_pan(effect)
        || is_native_multiband_dynamics(effect)
}

impl App {
    pub(super) fn poll_device_meters(&mut self) {
        // A rack hidden under Arrange shows no meter: none is asked for.
        let wanted = self
            .rack_shown()
            .then(|| self.state.active_timeline_editor().selected_track)
            .flatten()
            .filter(|track_id| {
                self.state.find_track(*track_id).is_some_and(|track| {
                    // A Sampler reports where it is reading, the Granular
                    // Synth where its grains are.
                    matches!(
                        track.instrument_kind,
                        Some(
                            foniq_core::midi::InstrumentKind::Sampler
                                | foniq_core::midi::InstrumentKind::GranularSynth
                        )
                    ) || track.effects.iter().any(is_metered)
                })
            });
        if wanted != self.device_meters.channel {
            self.device_meters.channel = wanted;
            self.restart_device_metering();
        }
        self.poll_gain_devices(wanted);
        let now = Instant::now();
        for panel in self.eq_devices.panels.values_mut() {
            panel.reset_stale(now);
        }
        self.poll_compressor_devices();
        let state = &self.state;
        self.filter_panels.retain_existing(state);
        for panel in self.filter_panels.values_mut() {
            panel.reset_stale(now);
        }
        self.gate_panels.retain_existing(state);
        for panel in self.gate_panels.values_mut() {
            panel.reset_stale(now);
        }
        self.card_panels.retain_existing(state);
        self.multiband_panels.retain_existing(state);
        self.instrument_panels.retain(|track_id, _| {
            state
                .find_track(*track_id)
                .is_some_and(crate::domains::instrument_card::has_native_instrument)
        });
        for panel in self.card_panels.values_mut() {
            panel.reset_stale(now);
        }
        for panel in self.multiband_panels.values_mut() {
            panel.reset_stale(now);
        }
    }

    /// Metering restarts under a new generation after undo or redo (which
    /// re-add every channel) and on a channel change, while each panel keeps
    /// its open controls.
    pub(super) fn restart_device_metering(&mut self) {
        self.device_meters.generation = self.device_meters.generation.wrapping_add(1);
        self.device_meters.playheads = Default::default();
        for panel in self.gain_devices.panels.values_mut() {
            panel.restart_metering();
        }
        for panel in self.eq_devices.panels.values_mut() {
            panel.clear_readings();
        }
        for panel in self.compressor_devices.panels.values_mut() {
            panel.clear_readings();
        }
        for panel in self.filter_panels.values_mut() {
            panel.clear_readings();
        }
        for panel in self.gate_panels.values_mut() {
            panel.clear_readings();
        }
        for panel in self.card_panels.values_mut() {
            panel.clear_readings();
        }
        for panel in self.multiband_panels.values_mut() {
            panel.clear_readings();
        }
        self.send_command(EngineCommand::SetEffectMeterChannel {
            track_id: self.device_meters.channel,
            generation: self.device_meters.generation,
        });
    }

    pub(super) fn reset_device_meters(&mut self) {
        self.device_meters.channel = None;
        self.device_meters.playheads = Default::default();
        self.device_meters.generation = self.device_meters.generation.wrapping_add(1);
        self.gain_devices.panels.clear();
        self.eq_devices.panels.clear();
        self.compressor_devices.panels.clear();
        self.filter_panels.clear();
        self.gate_panels.clear();
        self.card_panels.clear();
        self.multiband_panels.clear();
        self.send_command(EngineCommand::SetEffectMeterChannel {
            track_id: None,
            generation: self.device_meters.generation,
        });
    }

    /// Which native device a reading is for, if it belongs to the
    /// visible chain's current metering.
    fn metered(&self, track_id: TrackId, effect_id: EffectId, generation: u64) -> Option<Metered> {
        if self.device_meters.channel != Some(track_id)
            || self.device_meters.generation != generation
        {
            return None;
        }
        let effect = self
            .state
            .find_track(track_id)?
            .effects
            .iter()
            .find(|effect| effect.id == effect_id)?;
        if is_native_gain(effect) {
            Some(Metered::Gain)
        } else if is_native_eq(effect) || is_native_parametric_eq(effect) {
            Some(Metered::Eq)
        } else if is_native_filter(effect) {
            Some(Metered::Filter)
        } else if is_native_compressor(effect) {
            Some(Metered::Compressor)
        } else if is_native_gate(effect) {
            Some(Metered::Gate)
        } else if is_native_multiband_dynamics(effect) {
            Some(Metered::Multiband)
        } else if is_native_drive(effect)
            || is_native_limiter(effect)
            || is_maximizer(effect)
            || is_spyglass(effect)
            || is_duck(effect)
            || is_vocoder(effect)
            || is_imager(effect)
            || is_key_finder(effect)
            || is_key_match(effect)
            || is_de_esser(effect)
            || is_native_saturator(effect)
            || is_native_bitcrush(effect)
            || is_native_delay(effect)
            || is_native_echo(effect)
            || is_native_reverb(effect)
            || is_native_auto_pan(effect)
        {
            Some(Metered::Card)
        } else {
            None
        }
    }

    pub(super) fn accept_device_meter(
        &mut self,
        track_id: TrackId,
        effect_id: EffectId,
        generation: u64,
        input: MeterValues,
        output: MeterValues,
    ) {
        let now = Instant::now();
        match self.metered(track_id, effect_id, generation) {
            Some(Metered::Gain) => self
                .gain_devices
                .panels
                .entry(effect_id)
                .or_default()
                .accept_meter(input, output, now),
            Some(Metered::Eq) => self
                .eq_devices
                .panels
                .entry(effect_id)
                .accept_levels(input, output, now),
            Some(Metered::Filter) => self
                .filter_panels
                .entry(effect_id)
                .accept_levels(input, output, now),
            Some(Metered::Compressor) => self
                .compressor_devices
                .panels
                .entry(effect_id)
                .accept_levels(input, output, now),
            Some(Metered::Gate) => self
                .gate_panels
                .entry(effect_id)
                .accept_levels(input, output, now),
            Some(Metered::Card) => self
                .card_panels
                .entry(effect_id)
                .accept_levels(input, output, now),
            Some(Metered::Multiband) => self
                .multiband_panels
                .entry(effect_id)
                .accept_levels(input, output, now),
            None => {}
        }
    }

    pub(super) fn accept_device_analysis(
        &mut self,
        track_id: TrackId,
        effect_id: EffectId,
        generation: u64,
        meter: AnalyzerMeter,
    ) {
        if self.metered(track_id, effect_id, generation) == Some(Metered::Card) {
            self.card_panels
                .entry(effect_id)
                .accept_analysis(meter, Instant::now());
        }
    }

    pub(super) fn accept_device_band_spectra(
        &mut self,
        track_id: TrackId,
        effect_id: EffectId,
        generation: u64,
        meter: foniq_core::effect::BandSpectraMeter,
    ) {
        match self.metered(track_id, effect_id, generation) {
            Some(Metered::Card) => self
                .card_panels
                .entry(effect_id)
                .accept_band_spectra(meter, Instant::now()),
            Some(Metered::Multiband) => self
                .multiband_panels
                .entry(effect_id)
                .accept_band_spectra(meter, Instant::now()),
            _ => {}
        }
    }

    pub(super) fn accept_device_key(
        &mut self,
        track_id: TrackId,
        effect_id: EffectId,
        generation: u64,
        meter: foniq_core::effect::KeyMeter,
    ) {
        if self.metered(track_id, effect_id, generation) == Some(Metered::Card) {
            self.card_panels
                .entry(effect_id)
                .accept_key(meter, Instant::now());
        }
    }

    pub(super) fn accept_device_scope(
        &mut self,
        track_id: TrackId,
        effect_id: EffectId,
        generation: u64,
        meter: foniq_core::effect::ScopeMeter,
    ) {
        if self.metered(track_id, effect_id, generation) == Some(Metered::Card) {
            self.card_panels
                .entry(effect_id)
                .accept_scope(meter, Instant::now());
        }
    }

    pub(super) fn accept_device_dynamics(
        &mut self,
        track_id: TrackId,
        effect_id: EffectId,
        generation: u64,
        meter: DynamicsMeter,
    ) {
        let now = Instant::now();
        match self.metered(track_id, effect_id, generation) {
            Some(Metered::Compressor) => self
                .compressor_devices
                .panels
                .entry(effect_id)
                .accept_dynamics(meter, now),
            Some(Metered::Gate) => self
                .gate_panels
                .entry(effect_id)
                .accept_dynamics(meter, now),
            Some(Metered::Card) => self
                .card_panels
                .entry(effect_id)
                .accept_dynamics(meter, now),
            Some(Metered::Multiband) => self
                .multiband_panels
                .entry(effect_id)
                .accept_dynamics(meter, now),
            _ => {}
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

    #[test]
    fn a_native_eq_on_the_visible_chain_is_metered() {
        let mut app = super::super::test_support::app();
        let track = ProjectTrack::new(TrackId::new(), "Vocals".into(), 2);
        let id = track.id;
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
        let _ = app.update(Message::Devices(DevicesMsg::AddEffect(id, EffectType::Eq)));
        app.state.arrangement.selected_track = Some(id);
        app.state.view.detail_panel_tab = DetailPanelTab::Devices;
        app.poll_device_meters();
        assert_eq!(app.device_meters.channel, Some(id));

        let eq = app.state.find_track(id).unwrap().effects[0].id;
        let level = MeterValues {
            peak_l: 0.5,
            peak_r: 0.25,
            rms_l: 0.3,
            rms_r: 0.15,
        };
        let generation = app.device_meters.generation;
        app.accept_device_meter(id, eq, generation.wrapping_sub(1), level, level);
        assert_eq!(app.eq_devices.panel(eq).output, MeterValues::SILENT);
        app.accept_device_meter(id, eq, generation, level, level);
        assert_eq!(app.eq_devices.panel(eq).output, level);
    }

    #[test]
    fn a_visible_duck_receives_the_input_it_heard() {
        let mut app = super::super::test_support::app();
        let track = ProjectTrack::new(TrackId::new(), "Bass".into(), 2);
        let id = track.id;
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
        let _ = app.update(Message::Devices(DevicesMsg::AddEffect(
            id,
            EffectType::Duck,
        )));
        app.state.arrangement.selected_track = Some(id);
        app.state.view.detail_panel_tab = DetailPanelTab::Devices;
        app.poll_device_meters();
        assert_eq!(app.device_meters.channel, Some(id));

        let duck = app.state.find_track(id).unwrap().effects[0].id;
        let heard = foniq_core::effect::ScopeMeter {
            peaks: [200; foniq_core::effect::SCOPE_SLICES],
            head: 3,
        };
        app.accept_device_scope(id, duck, app.device_meters.generation, heard);
        assert_eq!(app.card_panels.panel(duck).scope, Some(heard));
    }

    #[test]
    fn a_visible_vocoder_receives_the_level_of_its_bands() {
        let mut app = super::super::test_support::app();
        let track = ProjectTrack::new(TrackId::new(), "Voice".into(), 2);
        let id = track.id;
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
        let _ = app.update(Message::Devices(DevicesMsg::AddEffect(
            id,
            EffectType::Vocoder,
        )));
        app.state.arrangement.selected_track = Some(id);
        app.state.view.detail_panel_tab = DetailPanelTab::Devices;
        app.poll_device_meters();

        let vocoder = app.state.find_track(id).unwrap().effects[0].id;
        let generation = app.device_meters.generation;
        let heard = foniq_core::effect::ScopeMeter {
            peaks: [90; foniq_core::effect::SCOPE_SLICES],
            head: 16,
        };
        app.accept_device_scope(id, vocoder, generation.wrapping_sub(1), heard);
        assert_eq!(app.card_panels.panel(vocoder).scope, None);
        app.accept_device_scope(id, vocoder, generation, heard);
        assert_eq!(app.card_panels.panel(vocoder).scope, Some(heard));
        // Once the readings stop, the bands are not left standing.
        app.card_panels.entry(vocoder).clear_readings();
        assert_eq!(app.card_panels.panel(vocoder).scope, None);
    }
}
