//! Keys and wheel of the hardware MIDI inputs play the configured MIDI
//! target Track.

use std::collections::{HashMap, HashSet};

use foniq_audio_io::midi_input::MidiEvent;
use foniq_core::id::TrackId;
use foniq_core::midi_expression::MidiExpression;
use foniq_engine::commands::EngineCommand;
use foniq_instruments::PITCH_BEND_RANGE_SEMITONES;

use super::EngineHandle;

/// Which open input an event came from.
pub type PortId = u32;

/// The keys held down on the open hardware MIDI inputs, each with the Track
/// it played, so selecting another Track cannot redirect its release.
#[derive(Debug, Default)]
pub struct HardwareKeys {
    held: HashMap<(PortId, u8), TrackId>,
    /// The Track each port's wheel is holding away from rest.
    bent: HashMap<PortId, TrackId>,
    /// Ports whose sustain pedal is down.
    sustaining: HashSet<PortId>,
    /// Each port's modulation wheel and channel pressure.
    modulation: HashMap<PortId, (u8, u8)>,
    /// The Track each port's modulation is swinging.
    swung: HashMap<PortId, TrackId>,
    /// Keys let go while their pedal held them sounding.
    sustained: HashSet<(PortId, u8)>,
}

/// "All sound off" and "all notes off", a controller's panic buttons.
pub const SILENCE_CONTROLLERS: [u8; 2] = [120, 123];
/// The controller number of the sustain pedal, down from half-way.
pub const SUSTAIN_PEDAL: u8 = 64;
/// The controller number of the modulation wheel.
pub const MODULATION_WHEEL: u8 = 1;
const PEDAL_DOWN_FROM: u8 = 64;

impl HardwareKeys {
    /// Plays a key-down on `target`, the configured MIDI target Track now,
    /// and a key-up on the Track its key-down played. A key-down with no
    /// target and a key-up with no key-down it played are dropped.
    pub fn play(
        &mut self,
        port: PortId,
        event: MidiEvent,
        target: Option<TrackId>,
        engine: &mut impl EngineHandle,
    ) {
        match event {
            MidiEvent::NoteOn { pitch, velocity } => {
                let Some(track_id) = target else {
                    return;
                };
                self.sustained.remove(&(port, pitch));
                if let Some(previous) = self.held.insert((port, pitch), track_id) {
                    engine.send(EngineCommand::ExternalNoteOff {
                        track_id: previous,
                        pitch,
                    });
                }
                engine.send(EngineCommand::ExternalNoteOn {
                    track_id,
                    pitch,
                    velocity,
                });
            }
            MidiEvent::NoteOff { pitch } => {
                if self.sustaining.contains(&port) {
                    if self.held.contains_key(&(port, pitch)) {
                        self.sustained.insert((port, pitch));
                    }
                } else if let Some(track_id) = self.held.remove(&(port, pitch)) {
                    engine.send(EngineCommand::ExternalNoteOff { track_id, pitch });
                }
            }
            MidiEvent::PitchBend { value } => {
                // A Track left bent by this wheel goes back to rest first.
                if let Some(previous) = self.bent.get(&port).copied() {
                    if Some(previous) != target {
                        self.rest(port, engine);
                    }
                }
                let Some(track_id) = target else {
                    return;
                };
                // The two directions have 8192 and 8191 steps.
                let full = if value < 0 { 8192.0 } else { 8191.0 };
                engine.send(EngineCommand::ExternalPitchBend {
                    track_id,
                    semitones: f32::from(value) / full * PITCH_BEND_RANGE_SEMITONES,
                });
                engine.send(EngineCommand::ExternalExpression {
                    track_id,
                    expression: MidiExpression::PitchBend(value),
                });
                if value == 0 {
                    self.bent.remove(&port);
                } else {
                    self.bent.insert(port, track_id);
                }
            }
            MidiEvent::ControlChange {
                cc: SUSTAIN_PEDAL,
                value,
            } => {
                if value >= PEDAL_DOWN_FROM {
                    self.sustaining.insert(port);
                } else {
                    self.lift_pedal(port, engine);
                }
            }
            MidiEvent::ControlChange { cc, .. } if SILENCE_CONTROLLERS.contains(&cc) => {
                self.release_port(port, engine);
            }
            MidiEvent::ControlChange {
                cc: MODULATION_WHEEL,
                value,
            } => {
                self.modulation.entry(port).or_default().0 = value;
                self.swing(port, target, MidiExpression::ModWheel(value), engine);
            }
            MidiEvent::NoteExpression { pitch, expression } => {
                // Only to the Track this note went down on.
                if let Some(&track_id) = self.held.get(&(port, pitch)) {
                    engine.send(EngineCommand::ExternalNoteExpression {
                        track_id,
                        pitch,
                        expression,
                    });
                }
            }
            MidiEvent::ChannelPressure { value } => {
                self.modulation.entry(port).or_default().1 = value;
                self.swing(port, target, MidiExpression::Pressure(value), engine);
            }
            MidiEvent::ControlChange { .. } => {
                // Other controllers are mapped by the app (MIDI learn).
            }
        }
    }

    /// Swings `target` by the larger of the port's wheel and pressure, and
    /// stills the Track they were swinging before. A plugin on `target`
    /// takes `gesture` itself, wheel and pressure apart.
    fn swing(
        &mut self,
        port: PortId,
        target: Option<TrackId>,
        gesture: MidiExpression,
        engine: &mut impl EngineHandle,
    ) {
        if self.swung.get(&port).copied() != target {
            self.still(port, engine);
        }
        let Some(track_id) = target else {
            return;
        };
        engine.send(EngineCommand::ExternalExpression {
            track_id,
            expression: gesture,
        });
        let (wheel, pressure) = self.modulation.get(&port).copied().unwrap_or_default();
        let amount = f32::from(wheel.max(pressure).min(127)) / 127.0;
        engine.send(EngineCommand::ExternalModulation { track_id, amount });
        if amount > 0.0 {
            self.swung.insert(port, track_id);
        } else {
            self.swung.remove(&port);
        }
    }

    fn still(&mut self, port: PortId, engine: &mut impl EngineHandle) {
        if let Some(track_id) = self.swung.remove(&port) {
            engine.send(EngineCommand::ExternalModulation {
                track_id,
                amount: 0.0,
            });
            for expression in [MidiExpression::ModWheel(0), MidiExpression::Pressure(0)] {
                engine.send(EngineCommand::ExternalExpression {
                    track_id,
                    expression,
                });
            }
        }
    }

    /// The keys `port` holds down or its pedal keeps sounding.
    pub fn held_pitches(&self, port: PortId) -> Vec<u8> {
        let mut pitches: Vec<u8> = self
            .held
            .keys()
            .filter(|(held, _)| *held == port)
            .map(|(_, pitch)| *pitch)
            .collect();
        pitches.sort_unstable();
        pitches
    }

    /// Releases what only the pedal of `port` still holds.
    pub fn lift_pedal(&mut self, port: PortId, engine: &mut impl EngineHandle) {
        self.sustaining.remove(&port);
        let mut let_go: Vec<(PortId, u8)> = self
            .sustained
            .iter()
            .filter(|(held, _)| *held == port)
            .copied()
            .collect();
        let_go.sort_unstable();
        for key in let_go {
            self.sustained.remove(&key);
            if let Some(track_id) = self.held.remove(&key) {
                engine.send(EngineCommand::ExternalNoteOff {
                    track_id,
                    pitch: key.1,
                });
            }
        }
    }

    fn rest(&mut self, port: PortId, engine: &mut impl EngineHandle) {
        if let Some(track_id) = self.bent.remove(&port) {
            engine.send(EngineCommand::ExternalPitchBend {
                track_id,
                semitones: 0.0,
            });
            engine.send(EngineCommand::ExternalExpression {
                track_id,
                expression: MidiExpression::PitchBend(0),
            });
        }
    }

    /// Releases everything `port` is holding, as it closes: its key-ups will
    /// never arrive.
    pub fn release_port(&mut self, port: PortId, engine: &mut impl EngineHandle) {
        self.sustaining.remove(&port);
        self.sustained.retain(|(held, _)| *held != port);
        let keys: Vec<(PortId, u8)> = self
            .held
            .keys()
            .filter(|(held, _)| *held == port)
            .copied()
            .collect();
        for key in keys {
            if let Some(track_id) = self.held.remove(&key) {
                engine.send(EngineCommand::ExternalNoteOff {
                    track_id,
                    pitch: key.1,
                });
            }
        }
        self.rest(port, engine);
        self.modulation.remove(&port);
        self.still(port, engine);
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::RecordingEngine;
    use super::*;

    const C4: u8 = 60;

    /// The live notes sent, as (track, pitch, on).
    fn notes(engine: &RecordingEngine) -> Vec<(TrackId, u8, bool)> {
        engine
            .0
            .iter()
            .filter_map(|command| match command {
                EngineCommand::ExternalNoteOn {
                    track_id, pitch, ..
                } => Some((*track_id, *pitch, true)),
                EngineCommand::ExternalNoteOff { track_id, pitch } => {
                    Some((*track_id, *pitch, false))
                }
                _ => None,
            })
            .collect()
    }

    fn press(pitch: u8) -> MidiEvent {
        MidiEvent::NoteOn {
            pitch,
            velocity: 100,
        }
    }

    fn release(pitch: u8) -> MidiEvent {
        MidiEvent::NoteOff { pitch }
    }

    fn pedal(value: u8) -> MidiEvent {
        MidiEvent::ControlChange {
            cc: SUSTAIN_PEDAL,
            value,
        }
    }

    #[test]
    fn the_pedal_holds_released_keys_until_it_comes_up() {
        let a = TrackId::new();
        let mut keys = HardwareKeys::default();
        let mut engine = RecordingEngine::default();

        keys.play(0, pedal(127), Some(a), &mut engine);
        keys.play(0, press(C4), Some(a), &mut engine);
        keys.play(0, press(C4 + 4), Some(a), &mut engine);
        keys.play(0, release(C4), Some(a), &mut engine);
        assert_eq!(notes(&engine).len(), 2, "still sounding");
        // Struck again under the pedal, it is released then pressed.
        keys.play(0, press(C4), Some(a), &mut engine);
        keys.play(0, release(C4), Some(a), &mut engine);
        keys.play(0, pedal(0), Some(a), &mut engine);

        // The key still under a finger stays down.
        assert_eq!(
            notes(&engine)[2..],
            [(a, C4, false), (a, C4, true), (a, C4, false)]
        );
        keys.play(0, release(C4 + 4), Some(a), &mut engine);
        assert_eq!(notes(&engine).last(), Some(&(a, C4 + 4, false)));
    }

    #[test]
    fn a_panic_button_releases_every_key_of_its_port() {
        let a = TrackId::new();
        for cc in SILENCE_CONTROLLERS {
            let mut keys = HardwareKeys::default();
            let mut engine = RecordingEngine::default();
            keys.play(0, press(C4), Some(a), &mut engine);
            keys.play(1, press(C4 + 1), Some(a), &mut engine);
            keys.play(
                0,
                MidiEvent::ControlChange { cc, value: 0 },
                Some(a),
                &mut engine,
            );
            assert_eq!(notes(&engine).last(), Some(&(a, C4, false)), "{cc}");
            assert_eq!(notes(&engine).len(), 3, "the other port plays on");
        }
    }

    #[test]
    fn closing_a_port_under_its_pedal_releases_everything() {
        let a = TrackId::new();
        let mut keys = HardwareKeys::default();
        let mut engine = RecordingEngine::default();
        keys.play(0, pedal(127), Some(a), &mut engine);
        keys.play(0, press(C4), Some(a), &mut engine);
        keys.play(0, release(C4), Some(a), &mut engine);
        keys.release_port(0, &mut engine);
        keys.play(0, press(C4), Some(a), &mut engine);
        keys.play(0, release(C4), Some(a), &mut engine);
        let ons_and_offs: Vec<bool> = notes(&engine).iter().map(|note| note.2).collect();
        assert_eq!(ons_and_offs, [true, false, true, false]);
    }

    #[test]
    fn a_key_released_after_selecting_another_track_releases_where_it_was_pressed() {
        let (a, b) = (TrackId::new(), TrackId::new());
        let mut keys = HardwareKeys::default();
        let mut engine = RecordingEngine::default();

        keys.play(0, press(C4), Some(a), &mut engine);
        keys.play(0, release(C4), Some(b), &mut engine);

        assert_eq!(notes(&engine), [(a, C4, true), (a, C4, false)]);
    }

    #[test]
    fn a_key_released_with_no_target_left_still_releases() {
        let a = TrackId::new();
        let mut keys = HardwareKeys::default();
        let mut engine = RecordingEngine::default();

        keys.play(0, press(C4), Some(a), &mut engine);
        keys.play(0, release(C4), None, &mut engine);

        assert_eq!(notes(&engine), [(a, C4, true), (a, C4, false)]);
    }

    #[test]
    fn a_key_pressed_again_on_another_track_first_releases_the_first() {
        let (a, b) = (TrackId::new(), TrackId::new());
        let mut keys = HardwareKeys::default();
        let mut engine = RecordingEngine::default();

        keys.play(0, press(C4), Some(a), &mut engine);
        keys.play(0, press(C4), Some(b), &mut engine);
        keys.play(0, release(C4), Some(b), &mut engine);

        assert_eq!(
            notes(&engine),
            [(a, C4, true), (a, C4, false), (b, C4, true), (b, C4, false)]
        );
    }

    #[test]
    fn a_key_up_without_a_press_it_played_is_dropped() {
        let b = TrackId::new();
        let mut keys = HardwareKeys::default();
        let mut engine = RecordingEngine::default();

        keys.play(0, press(C4), None, &mut engine);
        keys.play(0, release(C4), Some(b), &mut engine);

        assert_eq!(notes(&engine), []);
    }

    #[test]
    fn the_wheel_bends_the_target_and_rests_the_track_it_leaves() {
        let (first, second) = (TrackId::new(), TrackId::new());
        let mut keys = HardwareKeys::default();
        let mut engine = RecordingEngine::default();
        keys.play(
            0,
            MidiEvent::PitchBend { value: 8191 },
            Some(first),
            &mut engine,
        );
        keys.play(
            0,
            MidiEvent::PitchBend { value: -8192 },
            Some(second),
            &mut engine,
        );
        let bends: Vec<_> = engine
            .0
            .iter()
            .filter_map(|command| match command {
                EngineCommand::ExternalPitchBend {
                    track_id,
                    semitones,
                } => Some((*track_id, *semitones)),
                _ => None,
            })
            .collect();
        assert_eq!(bends, [(first, 2.0), (first, 0.0), (second, -2.0)]);
    }

    #[test]
    fn a_note_gesture_goes_to_the_track_its_note_went_down_on_and_only_then() {
        use foniq_core::mpe::NoteExpression;
        let (a, b) = (TrackId::new(), TrackId::new());
        let mut keys = HardwareKeys::default();
        let mut engine = RecordingEngine::default();
        let bend = MidiEvent::NoteExpression {
            pitch: C4,
            expression: NoteExpression::Bend(3.0),
        };
        // Nothing held: nothing to bend.
        keys.play(0, bend, Some(a), &mut engine);
        keys.play(0, press(C4), Some(a), &mut engine);
        // The target changed since: the note keeps its own track.
        keys.play(0, bend, Some(b), &mut engine);
        let got: Vec<_> = engine
            .0
            .iter()
            .filter_map(|command| match command {
                EngineCommand::ExternalNoteExpression {
                    track_id, pitch, ..
                } => Some((*track_id, *pitch)),
                _ => None,
            })
            .collect();
        assert_eq!(got, [(a, C4)]);
        keys.play(0, release(C4), Some(b), &mut engine);
        keys.play(0, bend, Some(a), &mut engine);
        assert_eq!(
            engine
                .0
                .iter()
                .filter(|c| matches!(c, EngineCommand::ExternalNoteExpression { .. }))
                .count(),
            1
        );
    }

    #[test]
    fn closing_a_port_releases_only_its_own_keys() {
        let track = TrackId::new();
        let mut keys = HardwareKeys::default();
        let mut engine = RecordingEngine::default();
        keys.play(1, press(C4), Some(track), &mut engine);
        keys.play(2, press(C4 + 1), Some(track), &mut engine);
        keys.release_port(1, &mut engine);
        assert_eq!(
            notes(&engine),
            [(track, C4, true), (track, C4 + 1, true), (track, C4, false)]
        );
    }

    #[test]
    fn the_modulation_wheel_and_pressure_swing_the_target_and_rest_with_the_port() {
        let a = TrackId::new();
        let mut keys = HardwareKeys::default();
        let mut engine = RecordingEngine::default();
        let wheel = MidiEvent::ControlChange {
            cc: MODULATION_WHEEL,
            value: 127,
        };

        keys.play(0, wheel, Some(a), &mut engine);
        keys.play(
            0,
            MidiEvent::ChannelPressure { value: 10 },
            Some(a),
            &mut engine,
        );
        keys.release_port(0, &mut engine);

        let amounts: Vec<f32> = engine
            .0
            .iter()
            .filter_map(|command| match command {
                EngineCommand::ExternalModulation { amount, .. } => Some(*amount),
                _ => None,
            })
            .collect();
        assert_eq!(amounts, [1.0, 1.0, 0.0]);
    }

    #[test]
    fn plugins_get_each_gesture_as_midi_and_back_at_rest() {
        let (a, b) = (TrackId::new(), TrackId::new());
        let mut keys = HardwareKeys::default();
        let mut engine = RecordingEngine::default();
        keys.play(
            0,
            MidiEvent::PitchBend { value: 4096 },
            Some(a),
            &mut engine,
        );
        keys.play(
            0,
            MidiEvent::ControlChange {
                cc: MODULATION_WHEEL,
                value: 90,
            },
            Some(a),
            &mut engine,
        );
        keys.play(
            0,
            MidiEvent::ChannelPressure { value: 30 },
            Some(a),
            &mut engine,
        );
        // Another track takes the keyboard: the first is left at rest.
        keys.play(
            0,
            MidiEvent::ChannelPressure { value: 40 },
            Some(b),
            &mut engine,
        );
        keys.play(0, MidiEvent::PitchBend { value: 100 }, Some(b), &mut engine);
        let gestures: Vec<_> = engine
            .0
            .iter()
            .filter_map(|command| match command {
                EngineCommand::ExternalExpression {
                    track_id,
                    expression,
                } => Some((*track_id, *expression)),
                _ => None,
            })
            .collect();
        assert_eq!(
            gestures,
            [
                (a, MidiExpression::PitchBend(4096)),
                (a, MidiExpression::ModWheel(90)),
                (a, MidiExpression::Pressure(30)),
                (a, MidiExpression::ModWheel(0)),
                (a, MidiExpression::Pressure(0)),
                (b, MidiExpression::Pressure(40)),
                (a, MidiExpression::PitchBend(0)),
                (b, MidiExpression::PitchBend(100)),
            ]
        );
    }
}
