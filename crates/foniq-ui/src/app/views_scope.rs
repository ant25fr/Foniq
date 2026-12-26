//! A device's scope sent over the arrangement: its plot alone, as big as the
//! workspace, to set the device on while its card keeps the controls and the
//! meters, as in Bitwig. The Parametric EQ, the Multiband Dynamics, the Duck
//! and the Sampler have one.

use foniq_core::effect::EffectType;
use foniq_core::id::TrackId;
use foniq_core::midi::InstrumentKind;
use iced::widget::{container, opaque, responsive};
use iced::Element;

use crate::domains::device_params::DeviceParams;
use crate::domains::eq::is_native_parametric_eq;
use crate::domains::multiband_dynamics::is_native_multiband_dynamics;
use crate::message::Message;
use crate::state::{DetailPanelTab, ProjectTrack, UiEffect};
use crate::theme as th;
use crate::widgets::shell_card::shell_card;

use super::App;

/// The room round the plot.
const PAD: f32 = 10.0;

impl App {
    /// The scope drawn over the workspace, while a device has been sent there
    /// and its card is in the rack. The card holds the only button that takes
    /// the scope back, and the analyser follows the rack: elsewhere the scope
    /// would cover the workspace with no way out and a still spectrum.
    pub(super) fn view_scope(&self) -> Option<Element<'_, Message>> {
        if let Some(track_id) = self.sampler_scope {
            return self.view_sampler_scope(track_id);
        }
        let id = self.scope?;
        let project = &self.state.project_tracks;
        let (track, effect) = project
            .tracks
            .iter()
            .chain(&project.buses)
            .chain(std::iter::once(&project.master))
            .find_map(|track| {
                track
                    .effects
                    .iter()
                    .find(|effect| effect.id == id)
                    .map(|effect| (track, effect))
            })?;
        if self.state.view.detail_panel_tab != DetailPanelTab::Devices
            || self.state.active_timeline_editor().selected_track != Some(track.id)
        {
            return None;
        }
        let plot = self.scope_plot(track, effect)?;
        // No button here: the one on the card in the rack takes the scope back,
        // and nothing covers a point at the plot's corner.
        // Opaque, so the arrangement under it takes no press or scroll.
        Some(opaque(shell_card(plot)))
    }

    /// A Sampler's waveform, or its zones while the card shows them, under
    /// the same conditions as an effect's scope.
    fn view_sampler_scope(&self, track_id: TrackId) -> Option<Element<'_, Message>> {
        let track = self.state.find_track(track_id)?;
        if self.state.view.detail_panel_tab != DetailPanelTab::Devices
            || self.state.active_timeline_editor().selected_track != Some(track_id)
            || track.instrument_kind != Some(InstrumentKind::Sampler)
        {
            return None;
        }
        let device = DeviceParams::instrument(track)?;
        let accent = th::track_color(track.color_index);
        let plot = responsive(move |size| {
            let height = (size.height - PAD * 2.0).max(0.0);
            padded(
                self.sampler_view(track_id, track, device, accent)
                    .scope(height),
            )
        });
        let plot: Element<'_, Message> = plot.into();
        Some(opaque(shell_card(plot)))
    }

    /// The plot of `effect`, or none when its kind has no scope to send.
    fn scope_plot<'a>(
        &'a self,
        track: &'a ProjectTrack,
        effect: &'a UiEffect,
    ) -> Option<Element<'a, Message>> {
        let track_id = track.id;
        let accent = th::track_color(track.color_index);
        let id = effect.id;
        if is_native_parametric_eq(effect) {
            let panel = self.card_panels.panel(id);
            let entry = self.param_entry.as_ref();
            let spectrum = self.eq_devices.spectrum_for(id);
            let eq = self.eq_devices.panel(id);
            return Some(
                responsive(move |_| {
                    padded(
                        crate::widgets::parametric_eq_device::ParametricEqView {
                            track_id,
                            effect,
                            accent,
                            panel,
                            entry,
                            eq,
                            spectrum,
                        }
                        .scope(),
                    )
                })
                .into(),
            );
        }
        if is_native_multiband_dynamics(effect) {
            let panel = self.multiband_panels.panel(id);
            let now = std::time::Instant::now();
            return Some(
                responsive(move |size| {
                    let view = crate::widgets::multiband_dynamics_device::MultibandDynamicsView {
                        track_id,
                        effect,
                        accent,
                        panel,
                        now,
                    };
                    padded(view.scope((size.height - PAD * 2.0).max(0.0)))
                })
                .into(),
            );
        }
        if effect.effect_type == EffectType::Duck
            && effect.plugin_ref.is_none()
            && effect.plugin_name.is_none()
        {
            let panel = self.card_panels.panel(id);
            let entry = self.param_entry.as_ref();
            let bpm = self.state.transport.bpm;
            return Some(
                responsive(move |_| {
                    padded(
                        crate::widgets::duck_device::DuckView {
                            track_id,
                            effect,
                            accent,
                            panel,
                            entry,
                            bpm,
                        }
                        .scope(),
                    )
                })
                .into(),
            );
        }
        None
    }
}

fn padded<'a>(plot: Element<'a, Message>) -> Element<'a, Message> {
    container(plot).padding(PAD).into()
}
