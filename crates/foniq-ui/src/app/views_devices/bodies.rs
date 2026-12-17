//! The body of each native device card.


use iced::{Color, Element};

use foniq_core::id::TrackId;

use crate::message::Message;
use crate::widgets::effect_slot::DeviceBody;

use super::*;


impl App {
    /// The Stereo Widener's body: the fan scope above its two knobs.
    pub(in crate::app) fn stereo_widener_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let device = crate::domains::device_params::DeviceParams::from(effect);
        let view = move || crate::widgets::stereo_widener_device::StereoWidenerView {
            track_id,
            device,
            accent,
            entry: self.param_entry.as_ref(),
            spectrum: self.widener_devices.spectrum_for(effect.id),
        };
        DeviceBody {
            content: iced::widget::responsive(move |size| view().view(size)).into(),
            width,
            padding: iced::Padding::ZERO,
            preset: Some(Box::new(move |selector_w| {
                self.view_device_preset_bar(track_id, effect, accent, selector_w)
            })),
            advanced: None,
            scope: None,
        }
    }

    /// The Vocoder's, the Cabinet's or Vinyl's body: its picture over its
    /// knobs.
    pub(in crate::app) fn picture_fx_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
        picture: crate::widgets::picture_fx_device::Picture,
    ) -> DeviceBody<'a> {
        let device = crate::domains::device_params::DeviceParams::from(effect);
        // The record turns with the song, and stands where it stopped.
        let transport = &self.state.transport;
        let played = if self.state.view.workspace == crate::state::Workspace::Perform {
            self.state.perform.performance_position_samples
        } else {
            transport.position_samples
        };
        let seconds = played as f64 / f64::from(transport.sample_rate.max(1));
        let view = move || crate::widgets::picture_fx_device::PictureFxView {
            picture,
            track_id,
            device,
            accent,
            entry: self.param_entry.as_ref(),
            seconds,
            scope: self.card_panels.panel(effect.id).scope,
        };
        DeviceBody {
            content: iced::widget::responsive(move |size| view().view(size)).into(),
            width,
            padding: iced::Padding::ZERO,
            preset: Some(Box::new(move |selector_w| {
                self.view_device_preset_bar(track_id, effect, accent, selector_w)
            })),
            advanced: None,
            scope: None,
        }
    }

    /// A simple built-in effect's body: one knob column per parameter.
    pub(in crate::app) fn simple_fx_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
        kind: crate::widgets::simple_fx_device::SimpleKind,
    ) -> DeviceBody<'a> {
        let device = crate::domains::device_params::DeviceParams::from(effect);
        let view = move || crate::widgets::simple_fx_device::SimpleFxView {
            kind,
            track_id,
            device,
            accent,
            entry: self.param_entry.as_ref(),
            band_spectra: self.card_panels.panel(effect.id).band_spectra.as_ref(),
            key: self.card_panels.panel(effect.id).key,
            bpm: self.state.transport.bpm,
            reduction_db: self.card_panels.panel(effect.id).reduction_db,
        };
        DeviceBody {
            content: iced::widget::responsive(move |size| view().view(size)).into(),
            width,
            padding: iced::Padding::ZERO,
            preset: Some(Box::new(move |selector_w| {
                self.view_device_preset_bar(track_id, effect, accent, selector_w)
            })),
            advanced: None,
            scope: None,
        }
    }

    pub(in crate::app) fn gain_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let panel = self
            .gain_devices
            .panels
            .get(&effect.id)
            .unwrap_or(&self.gain_devices.empty_panel);
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            crate::widgets::gain_device::advanced(effect, panel.advanced, accent),
            move |size| {
                crate::widgets::gain_device::view(
                    track_id,
                    effect,
                    accent,
                    panel,
                    self.param_entry.as_ref(),
                    size,
                )
            },
        )
    }

    /// A native effect's body, its preset controls and its Advanced switch
    /// for the card's header.
    pub(in crate::app) fn native_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
        advanced: crate::widgets::device_chrome::Action,
        body: impl Fn(iced::Size) -> Element<'a, Message> + 'a,
    ) -> DeviceBody<'a> {
        DeviceBody {
            content: iced::widget::responsive(body).into(),
            width,
            padding: iced::Padding::ZERO,
            preset: Some(Box::new(move |selector_w| {
                self.view_device_preset_bar(track_id, effect, accent, selector_w)
            })),
            advanced: Some(advanced),
            scope: None,
        }
    }

    pub(in crate::app) fn compressor_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::compressor_device::CompressorView {
            track_id,
            effect,
            accent,
            panel: self.compressor_devices.panel(effect.id),
            entry: self.param_entry.as_ref(),
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    pub(in crate::app) fn reverb_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::reverb_device::ReverbView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            bpm: self.state.transport.bpm,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    pub(in crate::app) fn phaser_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::phaser_device::PhaserView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            bpm: self.state.transport.bpm,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    pub(in crate::app) fn auto_pan_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::auto_pan_device::AutoPanView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            bpm: self.state.transport.bpm,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    pub(in crate::app) fn parametric_eq_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let panel = self.card_panels.panel(effect.id);
        let entry = self.param_entry.as_ref();
        let spectrum = self.eq_devices.spectrum_for(effect.id);
        let eq = self.eq_devices.panel(effect.id);
        DeviceBody {
            content: iced::widget::responsive(move |size| {
                crate::widgets::parametric_eq_device::ParametricEqView {
                    track_id,
                    effect,
                    accent,
                    panel,
                    entry,
                    eq,
                    spectrum,
                }
                .view(size)
            })
            .into(),
            width,
            padding: iced::Padding::ZERO,
            preset: Some(Box::new(move |selector_w| {
                self.view_device_preset_bar(track_id, effect, accent, selector_w)
            })),
            advanced: None,
            scope: Some(crate::widgets::device_chrome::scope(
                effect.id,
                self.scope == Some(effect.id),
                accent,
            )),
        }
    }

    pub(in crate::app) fn duck_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::duck_device::DuckView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            bpm: self.state.transport.bpm,
        };
        let mut body = self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        );
        body.scope = Some(crate::widgets::device_chrome::scope(
            effect.id,
            self.scope == Some(effect.id),
            accent,
        ));
        body
    }

    pub(in crate::app) fn delay_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::delay_device::DelayView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            bpm: self.state.transport.bpm,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    pub(in crate::app) fn limiter_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let now = std::time::Instant::now();
        let view = move || crate::widgets::limiter_device::LimiterView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            now,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    pub(in crate::app) fn maximizer_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let now = std::time::Instant::now();
        let view = move || crate::widgets::maximizer_device::MaximizerView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            now,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    pub(in crate::app) fn spyglass_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let now = std::time::Instant::now();
        let view = move || crate::widgets::spyglass_device::SpyglassView {
            now,
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
        };
        DeviceBody {
            content: iced::widget::responsive(move |size| view().view(size)).into(),
            width,
            padding: iced::Padding::ZERO,
            preset: Some(Box::new(move |selector_w| {
                self.view_device_preset_bar(track_id, effect, accent, selector_w)
            })),
            advanced: None,
            scope: None,
        }
    }

    pub(in crate::app) fn multiband_dynamics_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let now = std::time::Instant::now();
        let view = move || crate::widgets::multiband_dynamics_device::MultibandDynamicsView {
            track_id,
            effect,
            accent,
            panel: self.multiband_panels.panel(effect.id),
            now,
        };
        DeviceBody {
            content: iced::widget::responsive(move |size| view().view(size)).into(),
            width,
            padding: iced::Padding::ZERO,
            preset: Some(Box::new(move |selector_w| {
                self.view_device_preset_bar(track_id, effect, accent, selector_w)
            })),
            advanced: None,
            scope: Some(crate::widgets::device_chrome::scope(
                effect.id,
                self.scope == Some(effect.id),
                accent,
            )),
        }
    }

    pub(in crate::app) fn echo_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::echo_device::EchoView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            bpm: self.state.transport.bpm,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    pub(in crate::app) fn saturator_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::saturator_device::SaturatorView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    pub(in crate::app) fn bitcrush_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::bitcrush_device::BitcrushView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            host_rate: self.state.transport.sample_rate,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    pub(in crate::app) fn drive_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::drive_device::DriveView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    pub(in crate::app) fn gate_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::gate_device::GateView {
            track_id,
            effect,
            accent,
            panel: self.gate_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    pub(in crate::app) fn filter_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::filter_device::FilterView {
            track_id,
            effect,
            accent,
            panel: self.filter_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            sample_rate: self.state.transport.sample_rate as f32,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    pub(in crate::app) fn eq_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::eq_device::EqView {
            track_id,
            effect,
            accent,
            panel: self.eq_devices.panel(effect.id),
            entry: self.param_entry.as_ref(),
            spectrum: self.eq_devices.spectrum_for(effect.id),
            sample_rate: self.state.transport.sample_rate as f32,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }
}
