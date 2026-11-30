//! The MIDI section: the hardware inputs and the controller mappings.

use iced::widget::{button, column, row, text, Space};
use iced::{Element, Length};

use crate::icons;
use crate::message::Message;
use crate::theme as th;

use super::midi_mapping::MidiMapMsg;
use super::views_settings_rows::{action, group, hint, setting_row};
use super::*;

impl App {
    pub(super) fn view_settings_midi_tab(&self) -> Element<'_, Message> {
        let open = self.midi_ports.open.len();
        let mut midi: Vec<Element<'_, Message>> = vec![setting_row(
            "MIDI inputs",
            Some(
                column![
                    hint(
                        "External MIDI plays the armed instrument track, or else the \
                         selected one. Turn on each port you use; one plugged in later \
                         is picked up by itself once enabled."
                    ),
                    hint(match open {
                        0 => "None on".to_string(),
                        1 => "1 input on".to_string(),
                        count => format!("{count} inputs on"),
                    }),
                ]
                .spacing(2)
                .into(),
            ),
            row![
                action("Rescan ports", Some(Message::RescanMidiInputs), false),
                action(
                    "Disconnect all",
                    (open > 0).then_some(Message::CloseMidiInput),
                    false
                ),
            ]
            .spacing(6),
        )];
        for name in &self.midi_input_ports {
            let current = self.midi_ports.is_open(name);
            midi.push(
                button(
                    row![
                        icons::icon(if current {
                            icons::CIRCLE_DOT
                        } else {
                            icons::CIRCLE
                        })
                        .size(11)
                        .color(if current {
                            th::accent()
                        } else {
                            th::text_muted()
                        }),
                        text(name.clone()).size(11.5).color(th::text()),
                        Space::with_width(Length::Fill),
                    ]
                    .spacing(8)
                    .align_y(iced::Alignment::Center),
                )
                .on_press(if current {
                    Message::CloseMidiPort(name.clone())
                } else {
                    Message::OpenMidiInput(name.clone())
                })
                .padding([5, 8])
                .width(Length::Fill)
                .style(move |_theme: &Theme, status| {
                    super::views_browser_style::browser_place_button_style(current, status)
                })
                .into(),
            );
        }

        midi.push(setting_row(
            "MIDI mappings",
            Some(
                hint(
                    "Turn on learn (the Map button), move a fader or knob, then move \
                     your controller. Mappings are saved in the project.",
                )
                .into(),
            ),
            action(
                if self.midi_learn.active {
                    "Stop learning"
                } else {
                    "Learn"
                },
                Some(Message::MidiMap(MidiMapMsg::ToggleLearn)),
                false,
            ),
        ));
        for mapping in &self.state.project_tracks.midi_mappings {
            midi.push(
                row![
                    text(format!(
                        "CC {}  \u{2192}  {}",
                        mapping.cc,
                        self.midi_mapping_label(mapping.track_id, mapping.target)
                    ))
                    .size(11.5)
                    .color(th::text()),
                    Space::with_width(Length::Fill),
                    action(
                        "Remove",
                        Some(Message::MidiMap(MidiMapMsg::Remove(mapping.cc))),
                        false
                    ),
                ]
                .spacing(8)
                .padding([4, 8])
                .align_y(iced::Alignment::Center)
                .into(),
            );
        }

        column![group(midi)].spacing(16).into()
    }
}
