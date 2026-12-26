//! The MIDI section: the hardware inputs and the controller mappings.

use iced::widget::{button, column, row, text, Space};
use iced::{Element, Length};

use crate::i18n::{tr, tr_args};
use crate::icons;
use crate::message::Message;
use crate::theme as th;

use super::midi_mapping::MidiMapMsg;
use super::views_settings_rows::{action, group, hint, setting_row, switch};
use super::*;

impl App {
    pub(super) fn view_settings_midi_tab(&self) -> Element<'_, Message> {
        let open = self.midi_ports.open.len();
        let mut midi: Vec<Element<'_, Message>> = vec![setting_row(
            tr("midi-inputs"),
            Some(
                column![
                    hint(tr("midi-inputs-hint")),
                    hint(tr_args("midi-inputs-on", |a| a.set("count", open))),
                ]
                .spacing(2)
                .into(),
            ),
            row![
                action(tr("midi-rescan"), Some(Message::RescanMidiInputs), false),
                action(
                    tr("midi-disconnect"),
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

        let keyboard = self.state.computer_keyboard.on;
        midi.push(setting_row(
            tr("midi-keyboard"),
            Some(hint(tr("midi-keyboard-hint")).into()),
            switch(keyboard, Message::ToggleComputerKeyboard),
        ));
        let peers = self.link.session.as_ref().map(|session| session.peers());
        midi.push(setting_row(
            tr("midi-link"),
            Some(
                hint(match (self.link.on, peers) {
                    (false, _) => tr("midi-link-hint"),
                    (true, count) => {
                        tr_args("midi-link-on", |a| a.set("count", count.unwrap_or(0)))
                    }
                })
                .into(),
            ),
            switch(self.link.on, Message::SetLink(!self.link.on)),
        ));
        let mpe = self.midi_ports.mpe().get();
        midi.push(setting_row(
            tr("midi-mpe"),
            Some(hint(tr("midi-mpe-hint")).into()),
            row![
                switch(
                    mpe.enabled,
                    Message::SetMpe(foniq_core::mpe::MpeSettings {
                        enabled: !mpe.enabled,
                        ..mpe
                    })
                ),
                action(
                    "±48",
                    Some(Message::SetMpe(foniq_core::mpe::MpeSettings {
                        bend_semitones: 48.0,
                        ..mpe
                    })),
                    (mpe.bend_semitones - 48.0).abs() < 0.5,
                ),
                action(
                    "±24",
                    Some(Message::SetMpe(foniq_core::mpe::MpeSettings {
                        bend_semitones: 24.0,
                        ..mpe
                    })),
                    (mpe.bend_semitones - 24.0).abs() < 0.5,
                ),
            ]
            .spacing(6),
        ));
        midi.push(setting_row(
            tr("midi-overdub"),
            Some(
                hint(tr(if self.state.record_overdub {
                    "midi-overdub-hint"
                } else {
                    "midi-replace-hint"
                }))
                .into(),
            ),
            action(
                tr(if self.state.record_overdub {
                    "midi-use-replace"
                } else {
                    "midi-use-overdub"
                }),
                Some(Message::ToggleRecordOverdub),
                false,
            ),
        ));
        let count_in = crate::ui_settings::RECORD_COUNT_INS.map(|bars| {
            let label = tr_args("midi-count-in-bars", |a| a.set("count", bars));
            action(
                label,
                Some(Message::SetRecordCountIn(bars)),
                self.state.record_count_in == bars,
            )
        });
        midi.push(setting_row(
            tr("midi-count-in"),
            Some(hint(tr("midi-count-in-hint")).into()),
            iced::widget::Row::with_children(count_in).spacing(6),
        ));
        midi.push(setting_row(
            tr("midi-offset"),
            Some(
                hint(tr_args("midi-offset-hint", |a| {
                    a.set("ms", format!("{:+}", self.state.midi_timing_offset_ms))
                }))
                .into(),
            ),
            row![
                action("-5 ms", Some(Message::NudgeMidiTimingOffset(-5)), false),
                action("+5 ms", Some(Message::NudgeMidiTimingOffset(5)), false),
            ]
            .spacing(6),
        ));

        midi.push(setting_row(
            tr("midi-mappings"),
            Some(hint(tr("midi-mappings-hint")).into()),
            action(
                tr(if self.midi_learn.active {
                    "midi-stop-learning"
                } else {
                    "midi-learn"
                }),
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
                        tr("midi-remove"),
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

        let out = self.view_midi_out_section();
        column![group(midi), group(out)].spacing(16).into()
    }
}
