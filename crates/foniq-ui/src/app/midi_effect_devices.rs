//! The MIDI effects card, at the head of an instrument track's devices.

use foniq_core::midi_effects::{
    ArpPattern, ArpRate, Arpeggiator, Humanize, MidiEffects, VelocityShape,
};
use foniq_core::scale::{ChordKind, Scale, ScaleKind, ROOT_NAMES};
use iced::widget::{button, column, container, pick_list, row, text};
use iced::{Element, Length};

use crate::domains::arrangement::ArrangementMsg;
use crate::message::Message;
use crate::state::UiTrack;
use crate::theme as th;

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
#[derive(Debug, Clone, Copy, PartialEq)]
struct Labelled<T> {
    value: T,
    label: &'static str,
}

impl<T> std::fmt::Display for Labelled<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label)
    }
}

/// A small menu of `choices`, showing the one equal to `now`.
fn menu<'a, T: Copy + PartialEq + 'static>(
    choices: &'static [Labelled<T>],
    now: T,
    on_pick: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message> {
    let shown = choices.iter().copied().find(|choice| choice.value == now);
    pick_list(choices, shown, move |choice: Labelled<T>| {
        on_pick(choice.value)
    })
    .text_size(10)
    .style(crate::widgets::control_style::list(th::accent()))
    .padding([2, 6])
    .into()
}

const DRIVES: &[Labelled<i8>] = &[
    Labelled {
        value: -60,
        label: "Curve -60",
    },
    Labelled {
        value: -30,
        label: "Curve -30",
    },
    Labelled {
        value: 0,
        label: "Curve 0",
    },
    Labelled {
        value: 30,
        label: "Curve +30",
    },
    Labelled {
        value: 60,
        label: "Curve +60",
    },
];
const LOWS: &[Labelled<u8>] = &[
    Labelled {
        value: 1,
        label: "Low 1",
    },
    Labelled {
        value: 20,
        label: "Low 20",
    },
    Labelled {
        value: 40,
        label: "Low 40",
    },
    Labelled {
        value: 64,
        label: "Low 64",
    },
    Labelled {
        value: 100,
        label: "Low 100",
    },
];
const HIGHS: &[Labelled<u8>] = &[
    Labelled {
        value: 64,
        label: "High 64",
    },
    Labelled {
        value: 90,
        label: "High 90",
    },
    Labelled {
        value: 110,
        label: "High 110",
    },
    Labelled {
        value: 127,
        label: "High 127",
    },
];
const RANDOMS: &[Labelled<u8>] = &[
    Labelled {
        value: 0,
        label: "Random 0",
    },
    Labelled {
        value: 5,
        label: "Random 5",
    },
    Labelled {
        value: 10,
        label: "Random 10",
    },
    Labelled {
        value: 20,
        label: "Random 20",
    },
];
const TIMINGS: &[Labelled<u8>] = &[
    Labelled {
        value: 0,
        label: "Timing off",
    },
    Labelled {
        value: 5,
        label: "Timing 5 ms",
    },
    Labelled {
        value: 10,
        label: "Timing 10 ms",
    },
    Labelled {
        value: 20,
        label: "Timing 20 ms",
    },
    Labelled {
        value: 40,
        label: "Timing 40 ms",
    },
];
const SPREADS: &[Labelled<u8>] = &[
    Labelled {
        value: 0,
        label: "Force off",
    },
    Labelled {
        value: 5,
        label: "Force 5",
    },
    Labelled {
        value: 10,
        label: "Force 10",
    },
    Labelled {
        value: 20,
        label: "Force 20",
    },
];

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

        let velocity = effects.velocity;
        let with_velocity = move |velocity: VelocityShape| {
            set(MidiEffects {
                velocity,
                ..effects
            })
        };
        let humanize = effects.humanize;
        let with_humanize = move |humanize: Humanize| {
            set(MidiEffects {
                humanize,
                ..effects
            })
        };
        let velocity_rows = column![
            row![
                menu(DRIVES, velocity.drive, move |drive| {
                    with_velocity(VelocityShape { drive, ..velocity })
                }),
                menu(RANDOMS, velocity.random, move |random| {
                    with_velocity(VelocityShape { random, ..velocity })
                }),
            ]
            .spacing(4),
            row![
                menu(LOWS, velocity.low, move |low| {
                    with_velocity(VelocityShape { low, ..velocity })
                }),
                menu(HIGHS, velocity.high, move |high| {
                    with_velocity(VelocityShape { high, ..velocity })
                }),
            ]
            .spacing(4),
        ]
        .spacing(4);
        let humanize_row = row![
            menu(TIMINGS, humanize.timing_ms, move |timing_ms| {
                with_humanize(Humanize {
                    timing_ms,
                    ..humanize
                })
            }),
            menu(SPREADS, humanize.velocity, move |spread| {
                with_humanize(Humanize {
                    velocity: spread,
                    ..humanize
                })
            }),
        ]
        .spacing(4);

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
