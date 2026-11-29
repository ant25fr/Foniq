//! MIDI delivery and timing eligibility share the existing configured destination.

use vibez_audio_io::midi_input::MidiEvent;

use crate::domains::hardware_keys::{SILENCE_CONTROLLERS, SUSTAIN_PEDAL};

use super::*;
use crate::domains::piano_roll::PianoRollMsg;

/// The track the keyboards play: the armed one, or else the selected one.
pub(super) fn configured_target(state: &crate::state::AppState) -> Option<vibez_core::id::TrackId> {
    let playable = |id: &vibez_core::id::TrackId| {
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

impl App {
    /// Drain pending MIDI events from the open input ports and play them on
    /// the configured MIDI target. Called on every UI tick.
    pub(super) fn poll_midi_input(&mut self) {
        let mut events = Vec::new();
        for port in &self.midi_ports.open {
            while let Ok((at, event)) = port.handle.rx.try_recv() {
                events.push((port.id, at, event));
            }
        }
        if events.is_empty() {
            return;
        }
        let target = configured_target(&self.state);
        // Controllers send a stream: only each one's latest value matters.
        let mut controllers: Vec<(u8, u8)> = Vec::new();
        let sustain_mapped = self
            .state
            .project_tracks
            .midi_mappings
            .iter()
            .any(|mapping| mapping.cc == SUSTAIN_PEDAL);
        for (port, at, event) in events {
            // The pedal acts in its place among the keys, unless it was
            // given something else to do or is being learnt.
            let pedal = matches!(
                event,
                MidiEvent::ControlChange {
                    cc: SUSTAIN_PEDAL,
                    ..
                }
            ) && !sustain_mapped
                && !self.midi_learn.active;
            // So do the panic buttons, which are never given another job.
            let panic = matches!(
                event,
                MidiEvent::ControlChange { cc, .. } if SILENCE_CONTROLLERS.contains(&cc)
            );
            if let MidiEvent::ControlChange { cc, value } = event {
                if pedal || panic {
                    self.take_played_keys(
                        |keys, engine| keys.play(port, event, target, engine),
                        at,
                    );
                    continue;
                }
                match controllers.iter_mut().find(|(known, _)| *known == cc) {
                    Some(entry) => entry.1 = value,
                    None => controllers.push((cc, value)),
                }
            } else {
                self.take_played_keys(|keys, engine| keys.play(port, event, target, engine), at);
                // Step input writes the key as well as playing it.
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
        }
        let now = std::time::Instant::now();
        for (cc, value) in controllers {
            self.handle_controller(cc, value, now);
        }
    }
}
