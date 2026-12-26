//! Playing and recording instrument tracks from the computer keyboard, in
//! every workspace.

use std::time::Instant;

use iced::keyboard::key::Physical;
use iced::keyboard::{Event, Key};

use crate::domains::computer_keyboard::{Pressed, COMPUTER_PORT};

use super::midi_input::configured_target;
use super::*;

/// What a key types, whatever Shift or Caps Lock make of it.
fn key_name(key: &Key) -> String {
    match key {
        Key::Character(character) => character.to_lowercase(),
        other => format!("{other:?}"),
    }
}

impl App {
    pub(super) fn toggle_computer_keyboard(&mut self) {
        let on = !self.state.computer_keyboard.on;
        if !on {
            self.release_computer_keyboard();
        }
        self.state.computer_keyboard.on = on;
        self.state.status_text = if on {
            "Computer MIDI keyboard on · A to ; play, Z X octave, C V velocity".into()
        } else {
            "Computer MIDI keyboard off".into()
        };
    }

    /// Lets go of every note the keyboard holds, as when its releases may
    /// never arrive.
    pub(super) fn release_computer_keyboard(&mut self) {
        self.state.computer_keyboard.forget_held();
        self.silence_computer_keyboard();
    }

    /// Lets go of the notes but remembers the keys still down, whose releases
    /// will come: the system's repeats must not strike them again.
    pub(super) fn silence_computer_keyboard(&mut self) {
        self.release_midi_port(COMPUTER_PORT, Instant::now());
        // Step input's typed keys lose their release the same way.
        for (_, pitch) in std::mem::take(&mut self.state.piano_roll.step_keys) {
            let _ = self.update(Message::PianoRoll(
                crate::domains::piano_roll::PianoRollMsg::StepNoteOff {
                    pitch,
                    audition: true,
                },
            ));
        }
    }

    /// Plays `event` when it belongs to the computer keyboard; its keys then
    /// do nothing else.
    pub(super) fn play_computer_keyboard(&mut self, event: &Event, at: Instant) -> bool {
        match event {
            Event::KeyReleased { key, .. } => {
                let name = key_name(key);
                let Some(release) = self.state.computer_keyboard.release_named(&name) else {
                    return false;
                };
                self.take_played_keys(
                    |keys, engine| keys.play(COMPUTER_PORT, release, None, engine),
                    at,
                );
                true
            }
            Event::KeyPressed {
                key,
                physical_key: Physical::Code(code),
                modifiers,
                ..
            } => {
                let listens = self.state.computer_keyboard.on
                    && modifiers.is_empty()
                    // A Perform key waiting for its binding takes the press.
                    && self.state.perform.key_rebind_target.is_none()
                    && !self.step_input_is_shown();
                if !listens {
                    return false;
                }
                let Some(pressed) = self.state.computer_keyboard.press(*code) else {
                    return false;
                };
                match pressed {
                    Pressed::Play(note) => {
                        self.state.computer_keyboard.name_key(key_name(key), *code);
                        let target = configured_target(&self.state);
                        self.take_played_keys(
                            |keys, engine| keys.play(COMPUTER_PORT, note, target, engine),
                            at,
                        );
                    }
                    Pressed::Taken => {
                        let keyboard = &self.state.computer_keyboard;
                        self.state.status_text = format!(
                            "Computer keyboard · octave {} · velocity {}",
                            keyboard.octave, keyboard.velocity
                        );
                    }
                }
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
#[path = "computer_keyboard_tests.rs"]
mod tests;
