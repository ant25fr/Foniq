//! Renders device cards with fixed data so their layout can be checked by
//! screenshot without driving the full application.

use foniq_core::effect::{EffectType, PluginDeviceInfo};
use foniq_core::id::{EffectId, TrackId};
use foniq_core::routing::{
    ExternalInputDescriptor, ExternalInputId, SidechainAssignment, SourceTap,
};
use iced::widget::{column, container, row, text};
use iced::{Element, Length, Theme};

use crate::domains::devices::DevicesState;
use crate::message::Message;
use crate::state::{ProjectTrack, UiEffect};
use crate::theme as th;
use crate::widgets::effect_slot::{view_effect_slot, view_sidechain};

struct Gallery {
    receiver: TrackId,
    sources: Vec<ProjectTrack>,
    effects: Vec<UiEffect>,
    devices: DevicesState,
}

fn plugin(name: &str, format: &str) -> PluginDeviceInfo {
    PluginDeviceInfo {
        format: format.into(),
        uid: name.into(),
        path: std::path::PathBuf::new(),
        name: name.into(),
        state_b64: None,
    }
}

fn effect(
    effect_type: EffectType,
    plugin_ref: Option<PluginDeviceInfo>,
    has_plugin_gui: bool,
    sidechain_input: bool,
    sidechain_source: Option<&ProjectTrack>,
    latency_samples: u32,
) -> UiEffect {
    let builtin = foniq_dsp::factory::create_effect(effect_type, 48_000.0);
    let external_inputs = if plugin_ref.is_some() {
        sidechain_input
            .then(|| ExternalInputDescriptor {
                id: ExternalInputId(1),
                name: "Sidechain".into(),
                channels: 2,
            })
            .into_iter()
            .collect()
    } else {
        builtin.external_inputs().to_vec()
    };
    let sidechains = sidechain_source
        .zip(external_inputs.first())
        .map(|(source, input)| SidechainAssignment {
            input_id: input.id,
            input_name: input.name.clone(),
            source: source.id,
            source_name: source.name.clone(),
            tap: SourceTap::AfterEffects,
        })
        .into_iter()
        .collect();
    UiEffect {
        reconfiguration_failed: false,
        latency_samples: Some(latency_samples),
        id: EffectId::new(),
        effect_type,
        bypass: false,
        params: Vec::new(),
        descriptors: if plugin_ref.is_some() {
            &[]
        } else {
            builtin.param_descriptors()
        },
        plugin_name: plugin_ref.as_ref().map(|device| device.name.clone()),
        has_plugin_gui,
        plugin_ref,
        sidechains,
        inactive_sidechains: Vec::new(),
        external_inputs,
        rack: None,
    }
}

impl Gallery {
    fn new() -> Self {
        let kick = ProjectTrack::new(TrackId::new(), "Kick".into(), 1);
        let effects = vec![
            effect(EffectType::Compressor, None, false, true, Some(&kick), 0),
            effect(
                EffectType::Compressor,
                Some(plugin("ZeroComp", "clap")),
                true,
                true,
                None,
                0,
            ),
            effect(
                EffectType::Compressor,
                Some(plugin("ZL Compressor", "vst3")),
                true,
                true,
                Some(&kick),
                507,
            ),
            effect(
                EffectType::Compressor,
                Some(plugin("Long Named Linear Phase Equalizer", "clap")),
                true,
                false,
                None,
                2048,
            ),
            effect(
                EffectType::Compressor,
                Some(plugin("Headless", "clap")),
                false,
                false,
                None,
                0,
            ),
        ];
        let mut devices = DevicesState::default();
        for effect in &effects {
            for input in &effect.external_inputs {
                devices.sidechain_choices.insert(
                    (effect.id, input.id),
                    vec![foniq_core::routing::InputSourceChoice {
                        source: kick.id,
                        taps: vec![
                            SourceTap::BeforeEffects,
                            SourceTap::AfterEffects,
                            SourceTap::AfterFader,
                        ],
                    }],
                );
                devices
                    .sidechain_meters
                    .insert((effect.id, input.id), (0.4, 0.3));
            }
        }
        Self {
            receiver: TrackId::new(),
            sources: vec![kick],
            effects,
            devices,
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let color = th::track_color(3);
        let mut cards = row![crate::widgets::device_chrome::plugin_instrument_card(
            self.receiver,
            "Surge XT",
            Some("clap"),
            true,
            crate::domains::device_latency::latency_label(Some(0), 48_000),
            color,
        )]
        .spacing(6);
        for effect in &self.effects {
            let sidechain =
                view_sidechain(self.receiver, effect, &self.sources, &[], &self.devices);
            cards = cards.push(view_effect_slot(
                self.receiver,
                effect,
                color,
                None,
                sidechain,
                48_000,
            ));
        }
        container(column![text("Bass - Devices").size(13).color(th::text()), cards].spacing(6))
            .padding(8)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_theme: &Theme| container::Style {
                background: Some(th::bg_dark().into()),
                ..Default::default()
            })
            .into()
    }
}

pub fn run() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Device card gallery",
        |_: &mut Gallery, _: Message| {},
        Gallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1900.0, 300.0))
    .run_with(|| (Gallery::new(), iced::Task::none()))
}

/// A device card as the device section would hold it, `section` wide and
/// tall, under a caption naming the case.
fn effect_card<'a>(
    card_width: f32,
    track: TrackId,
    effect: &'a UiEffect,
    accent: iced::Color,
    body: Element<'a, Message>,
    advanced: crate::widgets::device_chrome::Action,
) -> Element<'a, Message> {
    let card = view_effect_slot(
        track,
        effect,
        accent,
        Some(crate::widgets::effect_slot::DeviceBody {
            content: body,
            width: card_width,
            padding: iced::Padding::ZERO,
            preset: Some(Box::new(move |selector_w| {
                crate::widgets::device_preset_bar::view(track, effect, None, accent, selector_w)
            })),
            advanced: Some(advanced),
            scope: None,
        }),
        None,
        48_000,
    );
    card
}

/// `card` in a dark section `section` big under `label`.
fn gallery_section<'a>(
    label: &'static str,
    section: (f32, f32),
    card: Element<'a, Message>,
) -> Element<'a, Message> {
    column![
        text(label).size(11).color(th::text_dim()),
        container(row![card].height(Length::Fill))
            .padding(8)
            .width(section.0)
            .height(section.1)
            .style(|_theme: &Theme| container::Style {
                background: Some(th::bg_dark().into()),
                border: iced::Border {
                    color: th::border(),
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            }),
    ]
    .spacing(4)
    .into()
}

/// An instrument card titled `name` and `card_width` wide, its header
/// carrying `device`'s presets.
fn instrument_card<'a>(
    name: &'a str,
    track_id: TrackId,
    device: crate::domains::device_params::DeviceParams<'a>,
    accent: iced::Color,
    card_width: f32,
    body: Element<'a, Message>,
) -> Element<'a, Message> {
    use crate::widgets::device_chrome::{shell, Action, Header};
    let header = Header::new(name, accent, String::new())
        .preset(move |selector_w| {
            crate::widgets::device_preset_bar::view(track_id, device, None, accent, selector_w)
        })
        .action(Action::new(
            crate::icons::X,
            "Remove instrument",
            Message::remove_track_instrument(track_id),
        ));
    shell(header, body, card_width)
}


mod effects;
mod effects_time;
mod instruments;
mod racks;
pub use effects::*;
pub use effects_time::*;
pub use instruments::*;
pub use racks::*;
