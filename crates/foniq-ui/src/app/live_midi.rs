//! Keys played from the thread of the MIDI driver. A note on or off, and the
//! sustain pedal, reach the engine from there, without waiting for the
//! interface: the interface only draws, records and writes step input. The
//! keys' state is one, behind a lock, for the driver's thread and the
//! interface alike.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;
use std::sync::{Arc, Mutex, MutexGuard};

use foniq_audio_io::midi_input::{DirectHook, MidiEvent};
use foniq_core::id::TrackId;
use foniq_engine::commands::EngineCommand;
use foniq_engine::live_midi::{LiveClock, LiveNote, LiveNoteSender};

use crate::domains::hardware_keys::{HardwareKeys, PortId, SUSTAIN_PEDAL};
use crate::domains::EngineHandle;

/// The notes one key event can ask for at most: a pitch each.
const MOST_NOTES_PER_EVENT: usize = 128;

/// What the interface tells the driver's thread, to play as it would.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(crate) struct Route {
    /// The Track the keys play.
    pub target: Option<TrackId>,
    /// The sustain pedal is the pedal: it is not mapped, nor being learnt.
    pub pedal: bool,
}

/// The notes a key event asked for, as they go to the engine.
struct Notes(Vec<LiveNote>);

impl EngineHandle for Notes {
    fn send(&mut self, command: EngineCommand) {
        match command {
            EngineCommand::ExternalNoteOn {
                track_id,
                pitch,
                velocity,
            } => self.0.push(LiveNote::on(track_id, pitch, velocity)),
            EngineCommand::ExternalNoteOff { track_id, pitch } => {
                self.0.push(LiveNote::off(track_id, pitch));
            }
            // Wheels and the like are left to the interface; a key or the
            // pedal asks for nothing else.
            _ => {}
        }
    }

    fn sample_rate(&self) -> u32 {
        0
    }
}

#[derive(Clone, Default)]
pub(crate) struct DirectMidi {
    keys: Arc<Mutex<HardwareKeys>>,
    route: Arc<Mutex<Route>>,
    sender: Arc<Mutex<Option<LiveNoteSender>>>,
    /// Where the engine's block started, to place a key inside the next one.
    clock: Option<Arc<LiveClock>>,
    /// Key events left to the interface and not yet handled by it. While
    /// there are any, the driver's thread plays none: a key-up must not
    /// overtake the key-down the interface has yet to play.
    unhandled: Arc<AtomicUsize>,
}

/// Events that go through the keys' state, in order: a key and the pedal.
fn is_key_event(event: MidiEvent) -> bool {
    matches!(
        event,
        MidiEvent::NoteOn { .. }
            | MidiEvent::NoteOff { .. }
            | MidiEvent::ControlChange {
                cc: SUSTAIN_PEDAL,
                ..
            }
    )
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic elsewhere must not stop the keys: the state is plain data.
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl DirectMidi {
    /// With the sender to the engine, or without: nothing is then played
    /// from the driver's thread.
    pub fn new(sender: Option<LiveNoteSender>, clock: Option<Arc<LiveClock>>) -> Self {
        Self {
            sender: Arc::new(Mutex::new(sender)),
            clock,
            ..Self::default()
        }
    }

    /// The keys held down on the open inputs.
    pub fn keys(&self) -> MutexGuard<'_, HardwareKeys> {
        locked(&self.keys)
    }

    /// Tells the driver's thread where the keys go now.
    pub fn publish(&self, route: Route) {
        *locked(&self.route) = route;
    }

    /// Whether keys can be played from the driver's thread at all.
    pub fn is_live(&self) -> bool {
        locked(&self.sender).is_some()
    }

    /// What plays the events of `port` from the driver's thread.
    pub fn hook(&self, port: PortId) -> Option<DirectHook> {
        if !self.is_live() {
            return None;
        }
        let direct = self.clone();
        Some(Arc::new(move |at, event| direct.play(port, event, at)))
    }

    /// The interface has handled a key event it was left: the driver's
    /// thread may play again once it has handled all of them.
    pub fn handled(&self, event: MidiEvent) {
        if is_key_event(event) {
            let mut left = self.unhandled.load(Ordering::Acquire);
            while left > 0 {
                match self.unhandled.compare_exchange_weak(
                    left,
                    left - 1,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                ) {
                    Ok(_) => break,
                    Err(now) => left = now,
                }
            }
        }
    }

    /// Forgets the events left to the interface, when the inputs change and
    /// some will never reach it.
    pub fn reset_order(&self) {
        self.unhandled.store(0, Ordering::Release);
    }

    /// Plays a key, or the pedal, on the route the interface published.
    /// `None` when the event is left to the interface: any other event, or
    /// the keys busy with it right now.
    fn play(&self, port: PortId, event: MidiEvent, at: Instant) -> Option<Vec<LiveNote>> {
        if !is_key_event(event) {
            return None;
        }
        let played = self.play_now(port, event, at);
        if played.is_none() {
            self.unhandled.fetch_add(1, Ordering::AcqRel);
        }
        played
    }

    fn play_now(&self, port: PortId, event: MidiEvent, at: Instant) -> Option<Vec<LiveNote>> {
        let route = *locked(&self.route);
        if matches!(event, MidiEvent::ControlChange { .. }) && !route.pedal {
            return None;
        }
        if self.unhandled.load(Ordering::Acquire) > 0 {
            return None;
        }
        let mut sender = self.sender.try_lock().ok()?;
        let sender = sender.as_mut()?;
        // Room for every note one event can ask for (a lifted pedal lets go
        // of all the pitches it held), checked before the keys' state moves:
        // a key the ring cannot take is left whole to the interface, never
        // dropped after the keys have counted it, a release included.
        if sender.slots() < MOST_NOTES_PER_EVENT {
            return None;
        }
        let mut keys = self.keys.try_lock().ok()?;
        let mut notes = Notes(Vec::new());
        keys.play(port, event, route.target, &mut notes);
        // Placed where in its block the key came, as the engine's clock says.
        let frame = self.clock.as_ref().map_or(0, |clock| clock.frame_for(at));
        let mut notes = notes.0;
        for note in &mut notes {
            *note = note.at(frame);
            // The driver's thread never blocks; there is room, as checked.
            let _ = sender.push(*note);
        }
        Some(notes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn live() -> (DirectMidi, rtrb::Consumer<LiveNote>) {
        let (sender, notes) = foniq_engine::live_midi::live_note_ring();
        (DirectMidi::new(Some(sender), None), notes)
    }

    fn played(notes: &mut rtrb::Consumer<LiveNote>) -> Vec<LiveNote> {
        std::iter::from_fn(|| notes.pop().ok()).collect()
    }

    #[test]
    fn a_key_is_played_from_the_drivers_thread_on_the_published_track() {
        let (direct, mut notes) = live();
        let track = TrackId::new();
        direct.publish(Route {
            target: Some(track),
            pedal: true,
        });
        let hook = direct.hook(1).expect("a hook");

        let down = hook(
            Instant::now(),
            MidiEvent::NoteOn {
                pitch: 60,
                velocity: 90,
            },
        );
        assert_eq!(down, Some(vec![LiveNote::on(track, 60, 90)]));
        // The target moves on while the key is down: it still goes up where
        // it went down.
        direct.publish(Route {
            target: Some(TrackId::new()),
            pedal: true,
        });
        let up = hook(Instant::now(), MidiEvent::NoteOff { pitch: 60 });
        assert_eq!(up, Some(vec![LiveNote::off(track, 60)]));
        assert_eq!(
            played(&mut notes),
            vec![LiveNote::on(track, 60, 90), LiveNote::off(track, 60)]
        );
    }

    #[test]
    fn the_pedal_holds_a_key_and_its_lift_lets_it_go() {
        let (direct, mut notes) = live();
        let track = TrackId::new();
        direct.publish(Route {
            target: Some(track),
            pedal: true,
        });
        let hook = direct.hook(1).unwrap();
        let at = Instant::now();
        let _ = hook(
            at,
            MidiEvent::ControlChange {
                cc: SUSTAIN_PEDAL,
                value: 127,
            },
        );
        let _ = hook(
            at,
            MidiEvent::NoteOn {
                pitch: 64,
                velocity: 80,
            },
        );
        let held = hook(at, MidiEvent::NoteOff { pitch: 64 });
        assert_eq!(held, Some(vec![]), "the pedal keeps it sounding");
        let lifted = hook(
            at,
            MidiEvent::ControlChange {
                cc: SUSTAIN_PEDAL,
                value: 0,
            },
        );
        assert_eq!(lifted, Some(vec![LiveNote::off(track, 64)]));
        assert_eq!(played(&mut notes).len(), 2);
    }

    #[test]
    fn what_is_not_a_key_or_the_pedal_is_left_to_the_interface() {
        let (direct, mut notes) = live();
        direct.publish(Route {
            target: Some(TrackId::new()),
            pedal: false,
        });
        let hook = direct.hook(1).unwrap();
        let at = Instant::now();
        assert_eq!(hook(at, MidiEvent::PitchBend { value: 100 }), None);
        assert_eq!(hook(at, MidiEvent::ControlChange { cc: 1, value: 5 }), None);
        // A pedal that is mapped to something else, or being learnt, is not one.
        assert_eq!(
            hook(
                at,
                MidiEvent::ControlChange {
                    cc: SUSTAIN_PEDAL,
                    value: 127
                }
            ),
            None
        );
        assert!(played(&mut notes).is_empty());
    }

    #[test]
    fn with_no_track_a_key_is_left_to_nobody_and_with_no_engine_there_is_no_hook() {
        let (direct, mut notes) = live();
        let hook = direct.hook(1).unwrap();
        let none = hook(
            Instant::now(),
            MidiEvent::NoteOn {
                pitch: 60,
                velocity: 90,
            },
        );
        assert_eq!(none, Some(vec![]));
        assert!(played(&mut notes).is_empty());
        assert!(DirectMidi::default().hook(1).is_none());
    }

    #[test]
    fn a_full_ring_never_blocks_the_drivers_thread() {
        let (direct, _notes) = live();
        let track = TrackId::new();
        direct.publish(Route {
            target: Some(track),
            pedal: true,
        });
        let hook = direct.hook(1).unwrap();
        for pitch in 0..127 {
            for _ in 0..4 {
                let _ = hook(
                    Instant::now(),
                    MidiEvent::NoteOn {
                        pitch,
                        velocity: 50,
                    },
                );
            }
        }
    }

    #[test]
    fn a_key_up_never_overtakes_a_key_down_left_to_the_interface() {
        let (direct, mut notes) = live();
        let track = TrackId::new();
        direct.publish(Route {
            target: Some(track),
            pedal: true,
        });
        let hook = direct.hook(1).unwrap();
        let down = MidiEvent::NoteOn {
            pitch: 60,
            velocity: 90,
        };
        let up = MidiEvent::NoteOff { pitch: 60 };
        // The interface holds the keys: the key-down is left to it.
        let busy = direct.keys();
        assert_eq!(hook(Instant::now(), down), None);
        drop(busy);
        // Free again, but the key-down is not played yet: the key-up waits.
        assert_eq!(hook(Instant::now(), up), None);
        // The interface plays both, then the driver's thread goes on.
        direct.handled(down);
        direct.handled(up);
        assert!(hook(Instant::now(), down).is_some());
        assert!(played(&mut notes).len() <= 1);
        // A count that is lost with an input is forgotten.
        let busy = direct.keys();
        assert_eq!(hook(Instant::now(), down), None);
        drop(busy);
        direct.reset_order();
        assert!(hook(Instant::now(), up).is_some());
    }

    #[test]
    fn the_keys_are_left_to_the_interface_while_it_holds_them() {
        let (direct, _notes) = live();
        direct.publish(Route {
            target: Some(TrackId::new()),
            pedal: true,
        });
        let hook = direct.hook(1).unwrap();
        let busy = direct.keys();
        let left = hook(
            Instant::now(),
            MidiEvent::NoteOn {
                pitch: 60,
                velocity: 90,
            },
        );
        drop(busy);
        assert_eq!(left, None);
    }

    #[test]
    fn a_key_takes_the_frame_the_engines_clock_gives_it() {
        use std::time::Duration;
        let (sender, mut notes) = foniq_engine::live_midi::live_note_ring();
        let clock = LiveClock::new();
        let start = Instant::now();
        clock.stamp(start, 256, 48_000);
        let direct = DirectMidi::new(Some(sender), Some(clock));
        let track = TrackId::new();
        direct.publish(Route {
            target: Some(track),
            pedal: true,
        });
        let hook = direct.hook(1).unwrap();
        let down = hook(
            start + Duration::from_millis(1),
            MidiEvent::NoteOn {
                pitch: 60,
                velocity: 90,
            },
        );
        assert_eq!(down, Some(vec![LiveNote::on(track, 60, 90).at(48)]));
        assert_eq!(played(&mut notes), [LiveNote::on(track, 60, 90).at(48)]);
    }

    #[test]
    fn a_full_ring_leaves_a_release_to_the_interface_without_losing_it() {
        let (direct, mut notes) = live();
        let track = TrackId::new();
        direct.publish(Route {
            target: Some(track),
            pedal: true,
        });
        let hook = direct.hook(1).unwrap();
        assert!(hook(
            Instant::now(),
            MidiEvent::NoteOn {
                pitch: 60,
                velocity: 90
            }
        )
        .is_some());
        let _ = played(&mut notes);
        // The ring fills up: the engine is not taking keys.
        {
            let mut sender = direct.sender.lock().unwrap();
            let sender = sender.as_mut().unwrap();
            while sender.slots() > 0 {
                let _ = sender.push(LiveNote::on(track, 1, 1));
            }
        }
        let up = hook(Instant::now(), MidiEvent::NoteOff { pitch: 60 });
        // Left whole to the interface, the key still counted as held, so
        // the interface's own release finds it and lets it go.
        assert_eq!(up, None);
        assert_eq!(direct.keys().held_pitches(1), vec![60]);
    }
}
