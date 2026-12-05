//! The computer keyboard as a MIDI keyboard, with Ableton Live's layout:
//! two rows of letters as the white and black keys, Z and X for the octave,
//! C and V for the velocity.

use std::collections::HashMap;

use foniq_audio_io::midi_input::MidiEvent;
use iced::keyboard::key::Code;

use super::hardware_keys::PortId;

/// The input its keys are said to come from, which no hardware port takes.
pub const COMPUTER_PORT: PortId = PortId::MAX;
/// Semitones above the octave's C, by the key's place on the keyboard, so
/// the layout holds on QWERTY and AZERTY alike.
const KEYS: [(Code, u8); 17] = [
    (Code::KeyA, 0),
    (Code::KeyW, 1),
    (Code::KeyS, 2),
    (Code::KeyE, 3),
    (Code::KeyD, 4),
    (Code::KeyF, 5),
    (Code::KeyT, 6),
    (Code::KeyG, 7),
    (Code::KeyY, 8),
    (Code::KeyH, 9),
    (Code::KeyU, 10),
    (Code::KeyJ, 11),
    (Code::KeyK, 12),
    (Code::KeyO, 13),
    (Code::KeyL, 14),
    (Code::KeyP, 15),
    (Code::Semicolon, 16),
];
const HIGHEST_OCTAVE: u8 = 8;
const VELOCITY_STEP: u8 = 20;

/// What a key press did.
#[derive(Debug, Clone, Copy)]
pub enum Pressed {
    /// A note to play.
    Play(MidiEvent),
    /// The octave or the velocity changed, or the key is still down.
    Taken,
}

#[derive(Debug)]
pub struct ComputerKeyboard {
    pub on: bool,
    /// The octave of the first key; 4 puts it on middle C.
    pub octave: u8,
    pub velocity: u8,
    /// The pitch each key down played, which its release lets go.
    held: HashMap<Code, u8>,
    /// The key each character stands for while down: a release names the
    /// character only.
    named: HashMap<String, Code>,
}

impl Default for ComputerKeyboard {
    fn default() -> Self {
        Self {
            on: false,
            octave: 4,
            velocity: 100,
            held: HashMap::new(),
            named: HashMap::new(),
        }
    }
}

impl ComputerKeyboard {
    /// Takes a key going down, or `None` for one that is not part of the
    /// keyboard.
    pub fn press(&mut self, code: Code) -> Option<Pressed> {
        match code {
            Code::KeyZ => self.octave = self.octave.saturating_sub(1),
            Code::KeyX => self.octave = (self.octave + 1).min(HIGHEST_OCTAVE),
            Code::KeyC => {
                self.velocity = self
                    .velocity
                    .saturating_sub(VELOCITY_STEP)
                    .max(VELOCITY_STEP);
            }
            Code::KeyV => {
                self.velocity = self.velocity.saturating_add(VELOCITY_STEP).min(127);
            }
            _ => {
                let (_, step) = KEYS.iter().find(|(key, _)| *key == code)?;
                // The system repeats a key held down.
                if self.held.contains_key(&code) {
                    return Some(Pressed::Taken);
                }
                // Octave 4 starts on note 60.
                let pitch = (u16::from(self.octave) + 1) * 12 + u16::from(*step);
                let pitch = u8::try_from(pitch).ok().filter(|pitch| *pitch <= 127)?;
                self.held.insert(code, pitch);
                return Some(Pressed::Play(MidiEvent::NoteOn {
                    pitch,
                    velocity: self.velocity,
                }));
            }
        }
        Some(Pressed::Taken)
    }

    /// The release of a key that is down, if `code` is one.
    pub fn release(&mut self, code: Code) -> Option<MidiEvent> {
        self.held
            .remove(&code)
            .map(|pitch| MidiEvent::NoteOff { pitch })
    }

    /// Remembers that the key `code` types `name`, for its release.
    pub fn name_key(&mut self, name: String, code: Code) {
        if self.held.contains_key(&code) {
            self.named.insert(name, code);
        }
    }

    /// The release of the key typing `name`, if it is one that is down.
    pub fn release_named(&mut self, name: &str) -> Option<MidiEvent> {
        let code = self.named.remove(name)?;
        self.release(code)
    }

    /// Forgets the keys down, once something else has released their notes.
    pub fn forget_held(&mut self) {
        self.held.clear();
        self.named.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pitch(pressed: Option<Pressed>) -> Option<u8> {
        match pressed {
            Some(Pressed::Play(MidiEvent::NoteOn { pitch, .. })) => Some(pitch),
            _ => None,
        }
    }

    #[test]
    fn the_first_key_is_middle_c_and_the_octave_moves_it() {
        let mut keys = ComputerKeyboard::default();
        assert_eq!(pitch(keys.press(Code::KeyA)), Some(60));
        assert_eq!(pitch(keys.press(Code::KeyA)), None, "a repeat");
        keys.press(Code::KeyX);

        // The release lets go of what was played, not of the new octave.
        assert!(matches!(
            keys.release(Code::KeyA),
            Some(MidiEvent::NoteOff { pitch: 60 })
        ));
        assert_eq!(pitch(keys.press(Code::KeyW)), Some(73));
    }

    #[test]
    fn velocity_and_octave_stay_in_range_and_other_keys_pass_by() {
        let mut keys = ComputerKeyboard::default();
        for _ in 0..20 {
            keys.press(Code::KeyV);
            keys.press(Code::KeyX);
        }
        assert_eq!((keys.velocity, keys.octave), (127, 8));
        // The highest key of the highest octave is still a MIDI note.
        assert_eq!(pitch(keys.press(Code::Semicolon)), Some(124));
        assert!(keys.press(Code::Space).is_none());
        assert!(keys.release(Code::Space).is_none());
    }
}
