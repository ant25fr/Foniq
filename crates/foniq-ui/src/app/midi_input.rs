//! MIDI delivery and timing eligibility share the existing configured destination.

use foniq_audio_io::midi_input::MidiEvent;

use crate::domains::hardware_keys::{PortId, MODULATION_WHEEL, SILENCE_CONTROLLERS, SUSTAIN_PEDAL};

use super::*;
use crate::domains::piano_roll::PianoRollMsg;

/// The track the keyboards play: the armed one, or else the selected one.
pub(super) fn configured_target(state: &crate::state::AppState) -> Option<foniq_core::id::TrackId> {
    let playable = |id: &foniq_core::id::TrackId| {
        state
            .find_track(*id)
            .is_some_and(|track| track.is_playable_midi_target())
    };
    state
        .midi_recording
        .armed
        .filter(playable)
        .or_else(|| state.arrangement.selected_track.filter(playable))
}

/// With `FONIQ_MIDI_LATENCY=1`, says how long the oldest event of each poll
/// waited between the driver and the interface.
fn report_midi_delay(arrivals: impl Iterator<Item = std::time::Instant>) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("FONIQ_MIDI_LATENCY").is_some_and(|v| v == "1")) {
        return;
    }
    if let Some(waited) = arrivals.map(|at| at.elapsed()).max() {
        eprintln!(
            "foniq: MIDI waited {:.2} ms for the interface",
            waited.as_secs_f64() * 1000.0
        );
    }
}

impl App {
    /// Tells the driver's thread where the keys go, and whether the pedal is
    /// the pedal, as of now: it plays them from there, without the interface.
    pub(super) fn publish_midi_route(&self) {
        let mapped = self
            .state
            .project_tracks
            .midi_mappings
            .iter()
            .any(|mapping| mapping.cc == SUSTAIN_PEDAL);
        self.direct_midi.publish(super::live_midi::Route {
            target: configured_target(&self.state),
            pedal: !self.midi_learn.active && !mapped,
        });
    }

    /// Drain pending MIDI events from the open input ports and play them on
    /// the configured MIDI target. Called on every UI tick.
    pub(super) fn poll_midi_input(&mut self) {
        let mut events = Vec::new();
        for port in &self.midi_ports.open {
            while let Ok((at, event, played)) = port.handle.rx.try_recv() {
                events.push((port.id, at, event, played));
            }
        }
        if events.is_empty() {
            return;
        }
        report_midi_delay(events.iter().map(|(_, at, _, _)| *at));
        let target = configured_target(&self.state);
        // Controllers send a stream: only each one's latest value matters.
        let mut controllers: Vec<(u8, u8)> = Vec::new();
        // A controller given another job, or being learnt, is not played.
        let mapped: Vec<u8> = self
            .state
            .project_tracks
            .midi_mappings
            .iter()
            .map(|mapping| mapping.cc)
            .collect();
        for (port, at, event, played) in events {
            // A key or the pedal already played from the driver's thread
            // only joins the take and step input.
            if let Some(notes) = played {
                self.take_keys_played_directly(&notes, at);
                self.write_step_key(event);
                continue;
            }
            self.direct_midi.handled(event);
            // The pedal and the modulation wheel act in their place among
            // the keys, unless given something else to do.
            let performed = matches!(
                event,
                MidiEvent::ControlChange {
                    cc: SUSTAIN_PEDAL | MODULATION_WHEEL,
                    ..
                } if !self.midi_learn.active
            ) && !matches!(
                event,
                MidiEvent::ControlChange { cc, .. } if mapped.contains(&cc)
            );
            // So do the panic buttons, which are never given another job.
            let panic = matches!(
                event,
                MidiEvent::ControlChange { cc, .. } if SILENCE_CONTROLLERS.contains(&cc)
            );
            if let MidiEvent::ControlChange { cc, value } = event {
                if performed || panic {
                    let released = if panic {
                        self.direct_midi.keys().held_pitches(port)
                    } else {
                        Vec::new()
                    };
                    self.take_played_keys(
                        |keys, engine| keys.play(port, event, target, engine),
                        at,
                    );
                    self.release_step_keys(released);
                    continue;
                }
                // A pedal let go lets its keys go, whatever it does now.
                if cc == SUSTAIN_PEDAL && value < 64 {
                    self.take_played_keys(|keys, engine| keys.lift_pedal(port, engine), at);
                }
                // A button pressed and released between two polls keeps both:
                // only values on the same side of the middle replace each
                // other.
                match controllers.iter_mut().rev().find(|(known, _)| *known == cc) {
                    Some(entry) if (entry.1 >= 64) == (value >= 64) => entry.1 = value,
                    _ => controllers.push((cc, value)),
                }
            } else {
                self.take_played_keys(|keys, engine| keys.play(port, event, target, engine), at);
                self.write_step_key(event);
            }
        }
        let now = std::time::Instant::now();
        for (cc, value) in controllers {
            self.handle_controller(cc, value, now);
        }
    }

    /// Step input writes the key as well as playing it.
    fn write_step_key(&mut self, event: MidiEvent) {
        let step = match event {
            MidiEvent::NoteOn { pitch, velocity } => Some(PianoRollMsg::StepNoteOn {
                pitch,
                velocity,
                audition: false,
            }),
            MidiEvent::NoteOff { pitch } => Some(PianoRollMsg::StepNoteOff {
                pitch,
                audition: false,
            }),
            _ => None,
        };
        // A release counts even once the Clip is out of sight, or its
        // key would stay down for step input.
        if let Some(step) = step.filter(|step| {
            self.state.piano_roll.step.is_some()
                // A key being recorded is written by the take alone.
                && !self.state.midi_recording.is_recording()
                && (matches!(step, PianoRollMsg::StepNoteOff { .. })
                    || self.step_input_is_shown())
        }) {
            let _ = self.update(Message::PianoRoll(step));
        }
    }

    /// Releases every key of `port`, whose key-ups will never come: the
    /// instruments and step input alike.
    /// The panic button, as Cubase's MIDI Reset: the keys held on every
    /// input are let go (a key still down will not sound again on its own
    /// release), then every instrument lets every note go, a stuck one
    /// included.
    pub(super) fn panic(&mut self) {
        let now = std::time::Instant::now();
        let ports: Vec<PortId> = self.midi_ports.open.iter().map(|port| port.id).collect();
        for port in ports {
            self.release_midi_port(port, now);
        }
        self.release_computer_keyboard();
        self.send_command(EngineCommand::AllNotesOff);
        self.state.status_text = "Panic: all notes off".into();
    }

    pub(super) fn release_midi_port(&mut self, port: PortId, at: std::time::Instant) {
        let released = self.direct_midi.keys().held_pitches(port);
        self.take_played_keys(|keys, engine| keys.release_port(port, engine), at);
        self.release_step_keys(released);
    }

    fn release_step_keys(&mut self, pitches: Vec<u8>) {
        if self.state.piano_roll.step.is_none() {
            return;
        }
        for pitch in pitches {
            let _ = self.update(Message::PianoRoll(PianoRollMsg::StepNoteOff {
                pitch,
                audition: false,
            }));
        }
    }
}
