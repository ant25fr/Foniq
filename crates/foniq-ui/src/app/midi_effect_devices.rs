//! The MIDI effects card, at the head of an instrument track's devices.

use foniq_core::midi_effects::{ArpPattern, ArpRate, Arpeggiator, MidiEffects};
use foniq_core::scale::{ChordKind, Scale, ScaleKind, ROOT_NAMES};
use iced::widget::{button, canvas, column, container, pick_list, row, text};
use iced::{Element, Length};

use crate::domains::arrangement::{ArrangementMsg, MidiEffectField};
use crate::message::Message;
use crate::state::UiTrack;
use crate::theme as th;
use crate::widgets::effect_knob::{EffectKnobWidget, KnobTarget};

use super::*;

pub(super) const MIDI_CARD_W: f32 = 200.0;

/// Where the Scale effect takes its scale from.
#[derive(Debug, Clone, Copy, PartialEq)]
enum ScaleSource {
    Off,
    ProjectKey,
    Root(u8),
}

impl std::fmt::Display for ScaleSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Off => "Off",
            Self::ProjectKey => "Project key",
            Self::Root(root) => ROOT_NAMES[usize::from(root % 12)],
        })
    }
}

/// A menu entry that may be "Off".
#[derive(Debug, Clone, Copy, PartialEq)]
struct Optional<T>(Option<T>);

impl std::fmt::Display for Optional<ArpRate> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            Some(rate) => rate.fmt(f),
            None => f.write_str("Off"),
        }
    }
}

fn heading(label: &str) -> Element<'_, Message> {
    text(label).size(10).color(th::text_dim()).into()
}

/// A value of a menu, shown with what it sets.
/// Knob diameter of the Velocity and Humanize controls.
const FIELD_KNOB: f32 = 26.0;

/// A Velocity or Humanize knob with its name above and value below.
fn field_knob<'a>(
    track_id: foniq_core::id::TrackId,
    effects: &MidiEffects,
    field: MidiEffectField,
) -> Element<'a, Message> {
    let (min, max, default) = field.range();
    let value = field.value(effects);
    let mut knob =
        EffectKnobWidget::for_instrument(track_id, 0, value, min, max, default, th::accent());
    knob.target = KnobTarget::MidiEffect(field);
    // Whole numbers: velocity and milliseconds step one at a time.
    knob.format = Some(crate::domains::param_entry::ParamFormat::Number {
        decimals: 0,
        unit: "",
    });
    knob.bipolar = field == MidiEffectField::Drive;
    column![
        text(field.label()).size(9).color(th::text_dim()),
        canvas(knob)
            .width(Length::Fixed(FIELD_KNOB))
            .height(Length::Fixed(FIELD_KNOB)),
        text(field.value_text(value)).size(9).color(th::text()),
    ]
    .spacing(1)
    .align_x(iced::Alignment::Center)
    .width(Length::FillPortion(1))
    .into()
}

impl App {
    pub(super) fn view_midi_effects_card(&self, track: &UiTrack) -> Element<'_, Message> {
        let effects = track.midi_effects;
        let id = track.id;
        let set = move |effects: MidiEffects| {
            Message::Arrangement(ArrangementMsg::SetMidiEffects(id, effects))
        };
        let chord = pick_list(ChordKind::ALL, Some(effects.chord), move |chord| {
            set(MidiEffects { chord, ..effects })
        })
        .text_size(10)
        .style(crate::widgets::control_style::list(th::accent()))
        .padding([2, 6]);

        let kind = effects.scale.map(|scale| scale.kind).unwrap_or_default();
        let sources: Vec<ScaleSource> = [ScaleSource::Off, ScaleSource::ProjectKey]
            .into_iter()
            .chain((0..12).map(ScaleSource::Root))
            .collect();
        let source = match effects.scale {
            _ if effects.follow_key => ScaleSource::ProjectKey,
            Some(scale) => ScaleSource::Root(scale.root),
            None => ScaleSource::Off,
        };
        let mut scale_row = row![pick_list(sources, Some(source), move |choice| {
            let (scale, follow_key) = match choice {
                ScaleSource::Off => (None, false),
                ScaleSource::ProjectKey => (effects.scale, true),
                ScaleSource::Root(root) => (Some(Scale { root, kind }), false),
            };
            set(MidiEffects {
                scale,
                follow_key,
                ..effects
            })
        })
        .text_size(10)
        .style(crate::widgets::control_style::list(th::accent()))
        .padding([2, 6])]
        .spacing(4);
        if let Some(scale) = effects.scale.filter(|_| !effects.follow_key) {
            scale_row = scale_row.push(
                pick_list(ScaleKind::ALL, Some(scale.kind), move |kind| {
                    set(MidiEffects {
                        scale: Some(Scale { kind, ..scale }),
                        ..effects
                    })
                })
                .text_size(10)
                .style(crate::widgets::control_style::list(th::accent()))
                .padding([2, 6]),
            );
        }

        let arp = effects.arpeggiator;
        let rates: Vec<Optional<ArpRate>> = std::iter::once(Optional(None))
            .chain(ArpRate::ALL.into_iter().map(|rate| Optional(Some(rate))))
            .collect();
        let mut arp_column = column![pick_list(
            rates,
            Some(Optional(arp.map(|arp| arp.rate))),
            move |choice: Optional<ArpRate>| {
                set(MidiEffects {
                    arpeggiator: choice.0.map(|rate| Arpeggiator {
                        rate,
                        ..arp.unwrap_or_default()
                    }),
                    ..effects
                })
            },
        )
        .text_size(10)
        .style(crate::widgets::control_style::list(th::accent()))
        .padding([2, 6])]
        .spacing(4);
        if let Some(arp) = arp {
            let with = move |arp: Arpeggiator| {
                set(MidiEffects {
                    arpeggiator: Some(arp),
                    ..effects
                })
            };
            let pattern = pick_list(ArpPattern::ALL, Some(arp.pattern), move |pattern| {
                with(Arpeggiator { pattern, ..arp })
            })
            .text_size(10)
            .style(crate::widgets::control_style::list(th::accent()))
            .padding([2, 6]);
            let octaves = pick_list([1u8, 2, 3, 4], Some(arp.octaves), move |octaves| {
                with(Arpeggiator { octaves, ..arp })
            })
            .text_size(10)
            .style(crate::widgets::control_style::list(th::accent()))
            .padding([2, 6]);
            let mut gates = row![].spacing(2);
            for gate in [25u8, 50, 75, 100] {
                gates = gates.push(
                    button(text(format!("{gate}%")).size(9))
                        .on_press(with(Arpeggiator { gate, ..arp }))
                        .padding([2, 4])
                        .style(crate::widgets::control_style::style(
                            (arp.gate == gate).then(th::accent),
                        )),
                );
            }
            arp_column = arp_column
                .push(row![pattern, octaves].spacing(4))
                .push(gates);
        }

        let velocity_rows = row![
            field_knob(id, &effects, MidiEffectField::Drive),
            field_knob(id, &effects, MidiEffectField::Low),
            field_knob(id, &effects, MidiEffectField::High),
            field_knob(id, &effects, MidiEffectField::Random),
        ]
        .spacing(2);
        let humanize_row = row![
            field_knob(id, &effects, MidiEffectField::Timing),
            field_knob(id, &effects, MidiEffectField::Spread),
        ]
        .spacing(2);

        container(iced::widget::scrollable(
            column![
                crate::widgets::hint::with_hint(
                    iced::widget::mouse_area(text("MIDI Effects").size(11).color(th::text()))
                        .on_press(Message::DeviceTitlePressed(
                            foniq_core::effect::FoldedDevice::midi_effects(id),
                        )),
                    "Double-click to fold",
                ),
                heading("Chord"),
                chord,
                heading("Scale"),
                scale_row,
                heading("Arpeggiator"),
                arp_column,
                heading("Velocity"),
                velocity_rows,
                heading("Humanize"),
                humanize_row,
            ]
            .spacing(4),
        ))
        .padding(8)
        .width(MIDI_CARD_W)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(th::bg_elevated().into()),
            border: iced::Border {
                color: th::border(),
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        })
        .into()
    }
}
