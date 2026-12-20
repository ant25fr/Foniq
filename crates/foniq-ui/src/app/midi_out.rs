//! MIDI to hardware: the output ports, the clock, the transport messages and
//! the time code Foniq sends, and the port and channel each track plays on.

use std::time::Duration;

use foniq_audio_io::midi_output::{list_midi_output_ports, MidiOutputHost, OutputReport};
use foniq_core::id::TrackId;
use foniq_core::midi_sync::{SyncSettings, TimecodeRate};
use foniq_core::track::TrackMidiOutput;
use foniq_engine::midi_out::{MidiOutReceiver, MIDI_OUT_SLOTS};
use iced::{Element, Length};
use serde::{Deserialize, Serialize};

use crate::message::Message;
use crate::theme as th;

use super::*;

/// Longest delay the settings allow, in milliseconds.
pub(crate) const MAX_DELAY_MS: u32 = 200;
/// What one press of a nudge button moves the time code offset, in seconds.
const OFFSET_STEP_SECONDS: f64 = 0.040;

/// What is saved with the application's settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MidiOutSettings {
    /// The port name each of the eight outputs sends to.
    pub ports: Vec<Option<String>>,
    pub sync: SyncSettings,
    /// The outputs the clock, transport messages and time code go to, one
    /// bit each.
    pub sync_slots: u8,
    /// How long after its block a message is sent, to line MIDI up with the
    /// audio that reaches the speakers.
    pub delay_ms: u32,
}

impl Default for MidiOutSettings {
    fn default() -> Self {
        Self {
            ports: vec![None; MIDI_OUT_SLOTS],
            sync: SyncSettings::default(),
            sync_slots: 0,
            delay_ms: 0,
        }
    }
}

impl MidiOutSettings {
    fn port(&self, slot: usize) -> Option<&String> {
        self.ports.get(slot).and_then(Option::as_ref)
    }
}

#[derive(Debug, Clone)]
pub enum MidiOutMsg {
    Rescan,
    SetPort(usize, Option<String>),
    ToggleSyncSlot(usize),
    SetClock(bool),
    SetTransport(bool),
    SetTimeCode(Option<TimecodeRate>),
    NudgeTimeCodeOffset(i32),
    NudgeDelay(i32),
    SetTrackOutput(TrackId, Option<TrackMidiOutput>),
}

/// The output side as the application holds it.
#[derive(Default)]
pub(crate) struct MidiOut {
    host: Option<MidiOutputHost>,
    pub settings: MidiOutSettings,
    /// Port names seen at the last scan.
    pub present: Vec<String>,
}

impl MidiOut {
    pub fn start(ring: Option<MidiOutReceiver>, mut settings: MidiOutSettings) -> Self {
        settings.ports.resize(MIDI_OUT_SLOTS, None);
        settings.delay_ms = settings.delay_ms.min(MAX_DELAY_MS);
        let host = ring.map(MidiOutputHost::start);
        let out = Self {
            host,
            settings,
            present: list_midi_output_ports().unwrap_or_default(),
        };
        out.push_to_host();
        out
    }

    fn push_to_host(&self) {
        if let Some(host) = &self.host {
            host.set_ports(self.settings.ports.clone());
            host.set_delay(Duration::from_millis(u64::from(self.settings.delay_ms)));
        }
    }

    /// The command that tells the engine what to send.
    pub fn sync_command(&self) -> EngineCommand {
        EngineCommand::SetMidiSync {
            settings: self.settings.sync,
            slots: self.settings.sync_slots,
        }
    }

    pub fn reports(&self) -> Vec<OutputReport> {
        self.host
            .as_ref()
            .map_or_else(Vec::new, MidiOutputHost::take_reports)
    }
}

/// An output of the track picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SlotChoice(pub Option<u8>);

impl std::fmt::Display for SlotChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            None => f.write_str("No output"),
            Some(slot) => write!(f, "Output {}", slot + 1),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ChannelChoice(pub u8);

impl std::fmt::Display for ChannelChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Ch {}", self.0 + 1)
    }
}

impl App {
    pub(super) fn update_midi_out(&mut self, message: MidiOutMsg) -> Task<Message> {
        match message {
            MidiOutMsg::Rescan => {
                self.midi_out.present = list_midi_output_ports().unwrap_or_default();
                self.state.status_text =
                    format!("Found {} MIDI output port(s)", self.midi_out.present.len());
            }
            MidiOutMsg::SetPort(slot, port) => {
                if let Some(entry) = self.midi_out.settings.ports.get_mut(slot) {
                    *entry = port;
                    self.midi_out.push_to_host();
                }
            }
            MidiOutMsg::ToggleSyncSlot(slot) if slot < MIDI_OUT_SLOTS => {
                self.midi_out.settings.sync_slots ^= 1 << slot;
                self.send_midi_sync();
            }
            MidiOutMsg::ToggleSyncSlot(_) => {}
            MidiOutMsg::SetClock(on) => {
                self.midi_out.settings.sync.clock = on;
                self.send_midi_sync();
            }
            MidiOutMsg::SetTransport(on) => {
                self.midi_out.settings.sync.transport = on;
                self.send_midi_sync();
            }
            MidiOutMsg::SetTimeCode(rate) => {
                self.midi_out.settings.sync.mtc = rate;
                self.send_midi_sync();
            }
            MidiOutMsg::NudgeTimeCodeOffset(steps) => {
                let sync = &mut self.midi_out.settings.sync;
                sync.mtc_offset_seconds = (sync.mtc_offset_seconds
                    + f64::from(steps) * OFFSET_STEP_SECONDS)
                    .clamp(-3600.0, 3600.0);
                self.send_midi_sync();
            }
            MidiOutMsg::NudgeDelay(steps) => {
                let next = i64::from(self.midi_out.settings.delay_ms) + i64::from(steps);
                self.midi_out.settings.delay_ms = next.clamp(0, i64::from(MAX_DELAY_MS)) as u32;
                self.midi_out.push_to_host();
            }
            MidiOutMsg::SetTrackOutput(track_id, output) => {
                let current = self
                    .state
                    .project_tracks
                    .tracks
                    .iter()
                    .find(|track| track.id == track_id)
                    .map(|track| track.midi_output);
                if current.is_none() || current == Some(output) {
                    return Task::none();
                }
                self.push_undo_snapshot(None);
                if let Some(track) = Arc::make_mut(&mut self.state.project_tracks)
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                {
                    track.midi_output = output;
                }
                self.send_command(EngineCommand::SetTrackMidiOutput(track_id, output));
                self.mark_project_dirty();
            }
        }
        Task::none()
    }

    fn send_midi_sync(&mut self) {
        let command = self.midi_out.sync_command();
        self.send_command(command);
    }

    /// Shows what the output thread says about a port it could not open.
    pub(super) fn show_midi_out_reports(&mut self) {
        for report in self.midi_out.reports() {
            match report {
                OutputReport::Connected { slot, port } => {
                    self.state.status_text = format!("MIDI output {}: {port}", slot + 1);
                }
                OutputReport::Failed { slot, port, reason } => {
                    self.state.status_text =
                        format!("MIDI output {} could not open {port}: {reason}", slot + 1);
                }
            }
        }
    }

    pub(super) fn midi_out_settings(&self) -> MidiOutSettings {
        self.midi_out.settings.clone()
    }

    pub(super) fn view_midi_out_section(&self) -> Vec<Element<'_, Message>> {
        use super::views_settings_rows::{action, hint, pick, setting_row, switch};
        use iced::widget::{column, row, text, Space};
        let settings = &self.midi_out.settings;
        let mut rows: Vec<Element<'_, Message>> = vec![setting_row(
            "MIDI outputs",
            Some(
                hint(
                    "Eight outputs, each sent to a port of your choice: hardware synths, \
                     a drum machine, a DAW in sync. A track plays on one of them from \
                     its row below.",
                )
                .into(),
            ),
            action(
                "Rescan ports",
                Some(Message::MidiOut(MidiOutMsg::Rescan)),
                false,
            ),
        )];
        let mut names: Vec<String> = self.midi_out.present.clone();
        names.insert(0, "None".into());
        for slot in 0..MIDI_OUT_SLOTS {
            let chosen = settings
                .port(slot)
                .cloned()
                .unwrap_or_else(|| "None".into());
            let synced = settings.sync_slots & (1 << slot) != 0;
            // A port that is saved but unplugged stays in the list.
            let mut options = names.clone();
            if !options.contains(&chosen) {
                options.push(chosen.clone());
            }
            rows.push(
                row![
                    text(format!("Output {}", slot + 1))
                        .size(11.5)
                        .color(th::text()),
                    Space::with_width(Length::Fill),
                    pick(
                        options,
                        Some(chosen),
                        move |name| Message::MidiOut(MidiOutMsg::SetPort(
                            slot,
                            (name != "None").then_some(name)
                        )),
                        240.0
                    ),
                    action(
                        "Sync",
                        Some(Message::MidiOut(MidiOutMsg::ToggleSyncSlot(slot))),
                        synced
                    ),
                ]
                .spacing(8)
                .padding([4, 8])
                .align_y(iced::Alignment::Center)
                .into(),
            );
        }
        rows.push(setting_row(
            "MIDI clock",
            Some(
                hint(
                    "24 pulses per beat while the song plays, to the outputs marked \
                     Sync. Follows the tempo, tempo automation included.",
                )
                .into(),
            ),
            switch(
                settings.sync.clock,
                Message::MidiOut(MidiOutMsg::SetClock(!settings.sync.clock)),
            ),
        ));
        rows.push(setting_row(
            "Start, Stop and Song Position",
            Some(
                hint(
                    "Starts and stops the gear that follows, and places it when you \
                     move the playhead.",
                )
                .into(),
            ),
            switch(
                settings.sync.transport,
                Message::MidiOut(MidiOutMsg::SetTransport(!settings.sync.transport)),
            ),
        ));
        let rates: Vec<Element<'_, Message>> = std::iter::once(action(
            "Off",
            Some(Message::MidiOut(MidiOutMsg::SetTimeCode(None))),
            settings.sync.mtc.is_none(),
        ))
        .chain(TimecodeRate::ALL.into_iter().map(|rate| {
            action(
                rate.label(),
                Some(Message::MidiOut(MidiOutMsg::SetTimeCode(Some(rate)))),
                settings.sync.mtc == Some(rate),
            )
        }))
        .collect();
        rows.push(setting_row(
            "MIDI time code",
            Some(
                column![
                    hint(
                        "Quarter-frame time code from the start of the song, for gear \
                         and video that chase it."
                    ),
                    hint(format!(
                        "Offset {:+.3} s: the time code reads this much past the start.",
                        settings.sync.mtc_offset_seconds
                    )),
                ]
                .spacing(2)
                .into(),
            ),
            column![
                iced::widget::Row::with_children(rates).spacing(6),
                row![
                    action(
                        "-40 ms",
                        Some(Message::MidiOut(MidiOutMsg::NudgeTimeCodeOffset(-1))),
                        false
                    ),
                    action(
                        "+40 ms",
                        Some(Message::MidiOut(MidiOutMsg::NudgeTimeCodeOffset(1))),
                        false
                    ),
                    action(
                        "-1 s",
                        Some(Message::MidiOut(MidiOutMsg::NudgeTimeCodeOffset(-25))),
                        false
                    ),
                    action(
                        "+1 s",
                        Some(Message::MidiOut(MidiOutMsg::NudgeTimeCodeOffset(25))),
                        false
                    ),
                ]
                .spacing(6),
            ]
            .spacing(6),
        ));
        rows.push(setting_row(
            "Output delay",
            Some(
                hint(format!(
                    "{} ms. MIDI leaves with the block that holds it; delay it to \
                     match audio that takes a buffer to reach the speakers.",
                    settings.delay_ms
                ))
                .into(),
            ),
            row![
                action(
                    "-5 ms",
                    Some(Message::MidiOut(MidiOutMsg::NudgeDelay(-5))),
                    false
                ),
                action(
                    "+5 ms",
                    Some(Message::MidiOut(MidiOutMsg::NudgeDelay(5))),
                    false
                ),
            ]
            .spacing(6),
        ));
        for track in self
            .state
            .project_tracks
            .tracks
            .iter()
            .filter(|track| track.is_playable_midi_target())
        {
            let id = track.id;
            let current = track.midi_output;
            let slots: Vec<SlotChoice> = std::iter::once(SlotChoice(None))
                .chain((0..MIDI_OUT_SLOTS as u8).map(|slot| SlotChoice(Some(slot))))
                .collect();
            let channels: Vec<ChannelChoice> = (0..16).map(ChannelChoice).collect();
            let channel = current.map_or(0, |output| output.channel);
            let mut line = row![
                text(track.name.clone()).size(11.5).color(th::text()),
                Space::with_width(Length::Fill),
                pick(
                    slots,
                    Some(SlotChoice(current.map(|output| output.slot))),
                    move |choice| Message::MidiOut(MidiOutMsg::SetTrackOutput(
                        id,
                        choice.0.map(|slot| TrackMidiOutput::new(slot, channel))
                    )),
                    130.0
                ),
            ]
            .spacing(8)
            .padding([4, 8])
            .align_y(iced::Alignment::Center);
            if let Some(output) = current {
                line = line.push(pick(
                    channels,
                    Some(ChannelChoice(output.channel)),
                    move |choice| {
                        Message::MidiOut(MidiOutMsg::SetTrackOutput(
                            id,
                            Some(TrackMidiOutput::new(output.slot, choice.0)),
                        ))
                    },
                    90.0,
                ));
            }
            rows.push(line.into());
        }
        rows
    }
}
