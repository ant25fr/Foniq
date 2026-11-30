//! Routing keys to step input: whether it is on screen, its arrow keys and
//! the sound of keys clicked in the piano roll.

use iced::keyboard::key::{Code, Named, Physical};
use iced::keyboard::{Key, Modifiers};

use crate::domains::piano_roll::PianoRollMsg;
use crate::message::Message;
use crate::state::Workspace;

use super::*;

/// The semitone above the first key that a key's position plays.
fn typed_semitone(code: Code) -> Option<u8> {
    const KEYS: [Code; 17] = [
        Code::KeyA,
        Code::KeyW,
        Code::KeyS,
        Code::KeyE,
        Code::KeyD,
        Code::KeyF,
        Code::KeyT,
        Code::KeyG,
        Code::KeyY,
        Code::KeyH,
        Code::KeyU,
        Code::KeyJ,
        Code::KeyK,
        Code::KeyO,
        Code::KeyL,
        Code::KeyP,
        Code::Semicolon,
    ];
    KEYS.iter()
        .position(|&key| key == code)
        .map(|semitone| semitone as u8)
}

/// What names a key from its press to its release, whatever the case.
fn typed_key_id(key: &Key) -> String {
    match key {
        Key::Character(text) => text.to_lowercase(),
        other => format!("{other:?}"),
    }
}

impl App {
    /// Whether the Clip in step input is the one open in the piano roll, so
    /// keys never write into a Clip out of sight.
    pub(super) fn step_input_is_shown(&self) -> bool {
        if self.state.view.workspace == Workspace::Mix {
            return false;
        }
        let open = self.visible_piano_roll_clip();
        self.state
            .piano_roll
            .step
            .as_ref()
            .is_some_and(|step| open == Some((step.track_id, step.clip_id)))
    }

    /// The step input command a key stands for while it is shown.
    pub(super) fn step_input_key(&self, key: &Key, modifiers: Modifiers) -> Option<Message> {
        if !modifiers.is_empty() || !self.step_input_is_shown() {
            return None;
        }
        let msg = match key {
            Key::Named(Named::ArrowRight) => PianoRollMsg::StepMove { forward: true },
            Key::Named(Named::ArrowLeft) => PianoRollMsg::StepMove { forward: false },
            Key::Named(Named::Backspace) => PianoRollMsg::StepDelete,
            _ => return None,
        };
        Some(Message::PianoRoll(msg))
    }

    /// Step input from the computer keyboard, laid out as a piano on the
    /// keys' positions, as Live's computer MIDI keyboard: A is C, the row
    /// above holds the black keys, Z and X move the octave, C and V the
    /// velocity. `None` when the key is not step input's.
    pub(super) fn step_input_typing(
        &mut self,
        event: &iced::keyboard::Event,
    ) -> Option<Option<Message>> {
        match event {
            iced::keyboard::Event::KeyPressed {
                key,
                physical_key,
                modifiers,
                ..
            } if modifiers.is_empty() && self.step_input_is_shown() => {
                let Physical::Code(code) = physical_key else {
                    return None;
                };
                let state = &mut self.state.piano_roll;
                match code {
                    Code::KeyZ | Code::KeyX => {
                        let up = *code == Code::KeyX;
                        let base = i16::from(state.step_base) + if up { 12 } else { -12 };
                        state.step_base = base.clamp(0, 108) as u8;
                        let octave = i16::from(state.step_base / 12) - 2;
                        self.state.status_text = format!("Step input octave C{octave}");
                        Some(None)
                    }
                    Code::KeyC | Code::KeyV => {
                        let step = if *code == Code::KeyV { 20 } else { -20 };
                        let velocity = i16::from(state.step_velocity) + step;
                        state.step_velocity = velocity.clamp(1, 127) as u8;
                        self.state.status_text =
                            format!("Step input velocity {}", state.step_velocity);
                        Some(None)
                    }
                    _ => {
                        let pitch = state
                            .step_base
                            .checked_add(typed_semitone(*code)?)?
                            .min(127);
                        let id = typed_key_id(key);
                        // A held key repeats: it wrote its note already.
                        if state.step_keys.iter().any(|(held, _)| *held == id) {
                            return Some(None);
                        }
                        state.step_keys.push((id, pitch));
                        Some(Some(Message::PianoRoll(PianoRollMsg::StepNoteOn {
                            pitch,
                            velocity: state.step_velocity,
                            audition: true,
                        })))
                    }
                }
            }
            iced::keyboard::Event::KeyReleased { key, .. } => {
                let id = typed_key_id(key);
                let keys = &mut self.state.piano_roll.step_keys;
                let index = keys.iter().position(|(held, _)| *held == id)?;
                let (_, pitch) = keys.remove(index);
                Some(Some(Message::PianoRoll(PianoRollMsg::StepNoteOff {
                    pitch,
                    audition: true,
                })))
            }
            _ => None,
        }
    }

    pub(super) fn audition_step_key(&mut self, msg: &PianoRollMsg) {
        let (pitch, on) = match *msg {
            PianoRollMsg::StepNoteOn {
                pitch,
                audition: true,
                ..
            } => (pitch, true),
            PianoRollMsg::StepNoteOff {
                pitch,
                audition: true,
            } => (pitch, false),
            _ => return,
        };
        let Some(track_id) = self.state.piano_roll.step.as_ref().map(|s| s.track_id) else {
            return;
        };
        let _ = self.update(Message::audition_note(track_id, pitch, on));
    }
}
