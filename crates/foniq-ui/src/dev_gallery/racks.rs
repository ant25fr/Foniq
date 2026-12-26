//! Galleries of the Rack and Convolution cards.

use super::*;
use iced::widget::column;

/// The Effect Rack with two chains and a mapped macro.
struct RackGallery {
    track: TrackId,
    effect: UiEffect,
}

impl RackGallery {
    fn new() -> Self {
        use foniq_core::rack::{MacroMapping, RackChain, RackDevice, RackState, RACK_PARAMS};
        let device = |effect_type| RackDevice {
            effect_type,
            params: Vec::new(),
            bypass: false,
        };
        let mut effect = effect(EffectType::Rack, None, false, false, None, 0);
        effect.params = RACK_PARAMS.iter().map(|d| d.default).collect();
        effect.params[0] = 0.6;
        effect.rack = Some(RackState {
            chains: vec![
                RackChain {
                    devices: vec![device(EffectType::Compressor), device(EffectType::Delay)],
                },
                RackChain::default(),
            ],
            mappings: vec![MacroMapping {
                macro_index: 0,
                chain: 0,
                device: 0,
                param: 0,
                min: -60.0,
                max: 0.0,
            }],
        });
        Self {
            track: TrackId::new(),
            effect,
        }
    }

    fn scene(&self, label: &'static str, height: f32) -> Element<'_, Message> {
        use crate::widgets::rack_device::{body, RACK_CARD_W};
        let accent = th::track_color(2);
        let rack = self.effect.rack.as_ref().expect("the gallery's rack");
        let content = body(self.track, &self.effect, rack, accent, (0, 0));
        let card = view_effect_slot(
            self.track,
            &self.effect,
            accent,
            Some(crate::widgets::effect_slot::DeviceBody {
                content,
                width: RACK_CARD_W,
                padding: iced::Padding::ZERO,
                preset: None,
                advanced: None,
                scope: None,
            }),
            None,
            48_000,
        );
        gallery_section(label, (RACK_CARD_W + 16.0, height), card)
    }

    fn view(&self) -> Element<'_, Message> {
        container(
            column![
                self.scene("Normal height", 320.0),
                self.scene("Minimum height", 220.0),
            ]
            .spacing(16),
        )
        .padding(16)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_theme: &Theme| container::Style {
            background: Some(th::bg_surface().into()),
            ..Default::default()
        })
        .into()
    }
}

pub fn run_rack() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Rack device gallery",
        |_: &mut RackGallery, _: Message| {},
        RackGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((620.0, 640.0))
    .run_with(|| (RackGallery::new(), iced::Task::none()))
}

/// Native Convolution Reverb, wide and compact, tall and short, on the
/// Big Hall preset's settings with a cut in the wet lows.
struct ConvolutionGallery {
    track: TrackId,
    effect: UiEffect,
    /// The Tremolo, DeEsser and Transient Shaper, on the simple card.
    simple: Vec<(UiEffect, crate::widgets::simple_fx_device::SimpleKind)>,
}

impl ConvolutionGallery {
    fn new() -> Self {
        use foniq_dsp::convolution::param;
        let mut effect = effect(EffectType::Convolution, None, false, false, None, 0);
        effect.params = effect.descriptors.iter().map(|d| d.default).collect();
        effect.params[param::PRE_DELAY] = 30.0;
        effect.params[param::TIME] = 1.4;
        effect.params[param::LOW_GAIN] = -8.0;
        effect.params[param::HIGH_GAIN] = 4.0;
        use crate::widgets::simple_fx_device::SimpleKind;
        let simple = [
            (
                EffectType::Tremolo,
                SimpleKind::Tremolo,
                vec![(0, 3.0), (3, 120.0)],
            ),
            (EffectType::DeEsser, SimpleKind::DeEsser, vec![]),
            (
                EffectType::TransientShaper,
                SimpleKind::TransientShaper,
                vec![(0, 9.0), (2, -8.0)],
            ),
        ]
        .into_iter()
        .map(|(effect_type, kind, edits)| {
            let mut fx = crate::dev_gallery::effect(effect_type, None, false, false, None, 0);
            fx.params = fx.descriptors.iter().map(|d| d.default).collect();
            for (index, value) in edits {
                fx.params[index] = value;
            }
            (fx, kind)
        })
        .collect();
        Self {
            track: TrackId::new(),
            effect,
            simple,
        }
    }

    fn scene(
        &self,
        label: &'static str,
        card_width: f32,
        section: (f32, f32),
    ) -> Element<'_, Message> {
        let accent = th::track_color(4);
        let (track, effect) = (self.track, &self.effect);
        let body = iced::widget::responsive(move |size| {
            crate::widgets::picture_fx_device::PictureFxView {
                picture: crate::widgets::picture_fx_device::Picture::Convolution,
                track_id: track,
                device: crate::domains::device_params::DeviceParams::from(effect),
                accent,
                entry: None,
                seconds: 0.0,
                scope: None,
            }
            .view(size)
        });
        let card = view_effect_slot(
            track,
            effect,
            accent,
            Some(crate::widgets::effect_slot::DeviceBody {
                content: body.into(),
                width: card_width,
                padding: iced::Padding::ZERO,
                preset: Some(Box::new(move |selector_w| {
                    crate::widgets::device_preset_bar::view(track, effect, None, accent, selector_w)
                })),
                advanced: None,
                scope: None,
            }),
            None,
            48_000,
        );
        gallery_section(label, section, card)
    }

    fn simple_scene<'a>(
        &'a self,
        fx: &'a (UiEffect, crate::widgets::simple_fx_device::SimpleKind),
    ) -> Element<'a, Message> {
        let accent = th::track_color(1);
        let (track, (effect, kind)) = (self.track, (&fx.0, fx.1));
        let width =
            crate::widgets::simple_fx_device::SimpleKind::widths(effect.descriptors.len()).expanded;
        let body = iced::widget::responsive(move |size| {
            crate::widgets::simple_fx_device::SimpleFxView {
                kind,
                track_id: track,
                device: crate::domains::device_params::DeviceParams::from(effect),
                accent,
                entry: None,
                band_spectra: None,
                key: None,
                bpm: 120.0,
                reduction_db: 0.0,
            }
            .view(size)
        });
        let card = view_effect_slot(
            track,
            effect,
            accent,
            Some(crate::widgets::effect_slot::DeviceBody {
                content: body.into(),
                width,
                padding: iced::Padding::ZERO,
                preset: Some(Box::new(move |selector_w| {
                    crate::widgets::device_preset_bar::view(track, effect, None, accent, selector_w)
                })),
                advanced: None,
                scope: None,
            }),
            None,
            48_000,
        );
        gallery_section("Simple card", (width + 16.0, 280.0), card)
    }

    fn view(&self) -> Element<'_, Message> {
        let widths = crate::widgets::picture_fx_device::Picture::Convolution.widths();
        let mut simple = row![].spacing(16);
        for fx in &self.simple {
            simple = simple.push(self.simple_scene(fx));
        }
        container(
            column![
                simple,
                self.scene("Wide, tall", 1000.0, (1016.0, 380.0)),
                row![
                    self.scene(
                        "Compact, tall",
                        widths.compact,
                        (widths.compact + 16.0, 340.0)
                    ),
                    self.scene(
                        "Compact, short",
                        widths.compact,
                        (widths.compact + 16.0, 170.0)
                    ),
                ]
                .spacing(24),
            ]
            .spacing(16),
        )
        .padding(16)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_theme: &Theme| container::Style {
            background: Some(th::bg_surface().into()),
            ..Default::default()
        })
        .into()
    }
}

pub fn run_convolution() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Convolution Reverb device gallery",
        |_: &mut ConvolutionGallery, _: Message| {},
        ConvolutionGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1700.0, 1040.0))
    .run_with(|| (ConvolutionGallery::new(), iced::Task::none()))
}
