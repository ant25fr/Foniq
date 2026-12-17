//! External MIDI input support via [`midir`].
//!
//! Exposes a tiny API over the cross-platform midir crate:
//!
//! - [`list_midi_input_ports`] returns the names of available MIDI
//!   inputs the OS is advertising (USB keyboards, virtual MIDI cables,
//!   Ableton Push, etc.).
//! - [`open_midi_input_with`] connects to a named port and returns a
//!   [`MidiInputHandle`] whose `rx` channel yields parsed
//!   [`MidiEvent`]s from a midir-managed background thread.
//!
//! The parser handles the handful of status bytes the DAW cares about
//! right now: Note On / Note Off (treating velocity-0 Note On as Note
//! Off, as most hardware does), Control Change, pitch bend and channel
//! pressure. Per-key aftertouch, program changes and SysEx are ignored.
//!
//! Consumers (the UI layer) drain the receiver on every frame tick and
//! forward the events to the engine as `EngineCommand::ExternalNoteOn` /
//! `ExternalNoteOff`.

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, RwLock};
use std::time::Instant;

use midir::{Ignore, MidiInput, MidiInputConnection};

/// What is called, from the thread of the MIDI driver, as soon as an event
/// has been queued: the interface learns of it at once instead of at its next
/// tick, which is up to a frame away.
type Wake = Arc<dyn Fn() + Send + Sync>;

static WAKE: RwLock<Option<Wake>> = RwLock::new(None);

/// Sets, or with `None` removes, what is called when an event arrives. It
/// must not block: it runs on the driver's thread.
pub fn set_midi_wake(wake: Option<Wake>) {
    if let Ok(mut slot) = WAKE.write() {
        *slot = wake;
    }
}

fn wake_listener() {
    // A lock held by a writer, or poisoned, only delays the wake to the tick.
    if let Ok(slot) = WAKE.try_read() {
        if let Some(wake) = slot.as_ref() {
            wake();
        }
    }
}

/// What the interface hands over to play an event on the spot, from the
/// thread of the MIDI driver: the notes it sent straight to the engine, or
/// `None` when it left the event to the interface.
pub type DirectHook =
    Arc<dyn Fn(Instant, MidiEvent) -> Option<Vec<foniq_engine::live_midi::LiveNote>> + Send + Sync>;

/// An event as it reached this process, and what was done with it already.
pub type Heard = (
    Instant,
    MidiEvent,
    Option<Vec<foniq_engine::live_midi::LiveNote>>,
);

/// A parsed, high-level MIDI event the DAW acts on.
#[derive(Debug, Clone, Copy)]
pub enum MidiEvent {
    /// Note pressed. Velocity 1..=127 — velocity 0 is normalised to
    /// `NoteOff` by the parser because that is how most hardware
    /// encodes note-off.
    NoteOn {
        pitch: u8,
        velocity: u8,
    },
    NoteOff {
        pitch: u8,
    },
    ControlChange {
        cc: u8,
        value: u8,
    },
    /// The pitch wheel, -8192..=8191 with 0 at rest.
    PitchBend {
        value: i16,
    },
    /// How hard the keys are pressed after they went down, for the whole
    /// channel.
    ChannelPressure {
        value: u8,
    },
    /// A gesture of one held note, from an MPE controller: the wheel,
    /// pressure or slide of the channel that note was played on.
    NoteExpression {
        pitch: u8,
        expression: foniq_core::mpe::NoteExpression,
    },
}

/// What one message becomes: at most a note and the three gestures it
/// starts with.
pub type Translated = [Option<MidiEvent>; 4];

/// Reads `message` as an MPE controller sends it: on a member channel, the
/// wheel, pressure and CC 74 are the gestures of the note held there, not
/// of the whole keyboard. Anything else is read as it always was.
pub fn translate_mpe(
    tracker: &mut foniq_core::mpe::MpeTracker,
    settings: foniq_core::mpe::MpeSettings,
    message: &[u8],
) -> Translated {
    use foniq_core::mpe::{MpeTracker, NoteGesture, SLIDE_CC};
    let mut out: Translated = [None; 4];
    let Some(event) = parse_midi_message(message) else {
        return out;
    };
    let channel = message[0] & 0x0F;
    if !settings.enabled || !MpeTracker::is_member(channel) {
        out[0] = Some(event);
        return out;
    }
    let as_event = |gesture: Option<NoteGesture>| {
        gesture.map(|gesture| MidiEvent::NoteExpression {
            pitch: gesture.pitch,
            expression: gesture.expression,
        })
    };
    match event {
        MidiEvent::NoteOn { .. } => {
            let MidiEvent::NoteOn { pitch, .. } = event else {
                return out;
            };
            out[0] = Some(event);
            for (slot, gesture) in out[1..].iter_mut().zip(tracker.note_on(channel, pitch)) {
                *slot = as_event(gesture);
            }
        }
        MidiEvent::NoteOff { .. } => {
            tracker.note_off(channel);
            out[0] = Some(event);
        }
        MidiEvent::PitchBend { value } => {
            out[0] = as_event(tracker.bend(channel, value, settings.bend_semitones));
        }
        MidiEvent::ChannelPressure { value } => out[0] = as_event(tracker.pressure(channel, value)),
        MidiEvent::ControlChange { cc: SLIDE_CC, value } => {
            out[0] = as_event(tracker.slide(channel, value));
        }
        other => out[0] = Some(other),
    }
    out
}

/// Active MIDI input connection. Dropping this closes the port and
/// stops the background listener thread.
pub struct MidiInputHandle {
    // Keep the connection alive for the handle's lifetime. midir tears
    // down the listener thread on drop.
    _conn: MidiInputConnection<()>,
    pub port_name: String,
    /// Each event with the moment it reached this process, and the notes
    /// already played from the driver's thread for it, if any.
    pub rx: Receiver<Heard>,
}

/// Enumerate MIDI input ports visible to the OS right now. The names
/// returned are what should be passed to [`open_midi_input_with`].
pub fn list_midi_input_ports() -> Result<Vec<String>, String> {
    let input = MidiInput::new("foniq-midi-scan").map_err(|e| e.to_string())?;
    let ports = input.ports();
    let mut names = Vec::with_capacity(ports.len());
    for port in ports {
        if let Ok(name) = input.port_name(&port) {
            names.push(name);
        }
    }
    Ok(names)
}

/// A port's name without the numbers ALSA appends to it, which change each
/// time the device is plugged in again.
pub fn stable_port_name(name: &str) -> &str {
    match name.rsplit_once(' ') {
        Some((stable, numbers))
            if numbers.split_once(':').is_some_and(|(client, port)| {
                !client.is_empty()
                    && !port.is_empty()
                    && client
                        .bytes()
                        .chain(port.bytes())
                        .all(|b| b.is_ascii_digit())
            }) =>
        {
            stable
        }
        _ => name,
    }
}

/// Connects to the port named `target_name`, offering each event to `direct`
/// first, on the driver's thread: what it plays reaches the engine without
/// waiting for the interface, which is told of it all the same.
pub fn open_midi_input_with(
    target_name: &str,
    direct: Option<DirectHook>,
) -> Result<MidiInputHandle, String> {
    open_midi_input_mpe(target_name, direct, Arc::default())
}

/// As [`open_midi_input_with`], reading MPE gestures when `mpe` says so; the
/// settings may change while the port is open.
pub fn open_midi_input_mpe(
    target_name: &str,
    direct: Option<DirectHook>,
    mpe: Arc<foniq_core::mpe::SharedMpe>,
) -> Result<MidiInputHandle, String> {
    let mut input = MidiInput::new("foniq-midi-in").map_err(|e| e.to_string())?;
    // Ignore SysEx, time, and active-sensing clutter: keeps the
    // parser focused on playing notes.
    input.ignore(Ignore::All);

    let ports = input.ports();
    let port = ports
        .into_iter()
        .find(|p| {
            input
                .port_name(p)
                .map(|name| name == target_name)
                .unwrap_or(false)
        })
        .ok_or_else(|| format!("MIDI port not found: {target_name}"))?;

    let resolved_name = input
        .port_name(&port)
        .unwrap_or_else(|_| target_name.to_string());
    let (tx, rx) = mpsc::channel::<Heard>();

    let mut tracker = foniq_core::mpe::MpeTracker::default();
    let conn = input
        .connect(
            &port,
            "foniq-midi-listener",
            move |_timestamp, message, _user_data| {
                let settings = mpe.get();
                if !settings.enabled {
                    // A tracker left over from an MPE session must not
                    // hold notes of its own into the next.
                    tracker.reset();
                }
                for event in translate_mpe(&mut tracker, settings, message)
                    .into_iter()
                    .flatten()
                {
                    let arrived = Instant::now();
                    let played = direct.as_ref().and_then(|direct| direct(arrived, event));
                    // If the receiver is gone the send silently fails;
                    // the listener thread exits on next drop.
                    let _ = tx.send((arrived, event, played));
                    wake_listener();
                }
            },
            (),
        )
        .map_err(|e| e.to_string())?;

    Ok(MidiInputHandle {
        _conn: conn,
        port_name: resolved_name,
        rx,
    })
}

fn parse_midi_message(message: &[u8]) -> Option<MidiEvent> {
    if message.is_empty() {
        return None;
    }
    // Data bytes are seven-bit: one with the top bit set is a status byte, so
    // the message is broken (a faulty controller, a dropped byte). Reading
    // it would hand on pitches or controllers past 127, which no per-key or
    // per-controller table holds.
    if message.iter().skip(1).take(2).any(|byte| byte & 0x80 != 0) {
        return None;
    }
    let status = message[0] & 0xF0;
    match status {
        0x90 => {
            // Note On. Vel 0 → Note Off, per convention.
            let pitch = *message.get(1)?;
            let velocity = *message.get(2)?;
            if velocity == 0 {
                Some(MidiEvent::NoteOff { pitch })
            } else {
                Some(MidiEvent::NoteOn { pitch, velocity })
            }
        }
        0x80 => {
            let pitch = *message.get(1)?;
            Some(MidiEvent::NoteOff { pitch })
        }
        0xB0 => {
            let cc = *message.get(1)?;
            let value = *message.get(2)?;
            Some(MidiEvent::ControlChange { cc, value })
        }
        0xD0 => Some(MidiEvent::ChannelPressure {
            value: *message.get(1)? & 0x7F,
        }),
        0xE0 => {
            // 14 bits, least significant seven first.
            let low = i16::from(*message.get(1)? & 0x7F);
            let high = i16::from(*message.get(2)? & 0x7F);
            Some(MidiEvent::PitchBend {
                value: (high << 7 | low) - 8192,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_keeps_its_name_across_replugging() {
        let name = "Keystation 49:Keystation 49 MIDI 1";
        assert_eq!(stable_port_name(&format!("{name} 24:0")), name);
        assert_eq!(stable_port_name(&format!("{name} 128:1")), name);
        // Names without such numbers are left whole.
        for plain in ["IAC Driver Bus 1", "MPK mini 3", "a 1:b", "x :0", ""] {
            assert_eq!(stable_port_name(plain), plain);
        }
    }

    #[test]
    fn a_wake_is_called_when_set_and_not_once_removed() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&calls);
        set_midi_wake(Some(Arc::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        })));
        wake_listener();
        wake_listener();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        set_midi_wake(None);
        wake_listener();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn parses_note_on() {
        let ev = parse_midi_message(&[0x90, 60, 100]);
        assert!(matches!(
            ev,
            Some(MidiEvent::NoteOn {
                pitch: 60,
                velocity: 100
            })
        ));
    }

    #[test]
    fn parses_note_on_velocity_zero_as_note_off() {
        let ev = parse_midi_message(&[0x90, 60, 0]);
        assert!(matches!(ev, Some(MidiEvent::NoteOff { pitch: 60 })));
    }

    #[test]
    fn parses_note_off() {
        let ev = parse_midi_message(&[0x80, 62, 40]);
        assert!(matches!(ev, Some(MidiEvent::NoteOff { pitch: 62 })));
    }

    #[test]
    fn parses_cc() {
        let ev = parse_midi_message(&[0xB0, 7, 127]);
        assert!(matches!(
            ev,
            Some(MidiEvent::ControlChange { cc: 7, value: 127 })
        ));
    }

    #[test]
    fn parses_pitch_bend_around_its_centre() {
        for (bytes, expected) in [
            ([0xE0, 0x00, 0x40], 0),
            ([0xE2, 0x00, 0x00], -8192),
            ([0xE0, 0x7F, 0x7F], 8191),
        ] {
            assert!(matches!(
                parse_midi_message(&bytes),
                Some(MidiEvent::PitchBend { value }) if value == expected
            ));
        }
        assert!(parse_midi_message(&[0xE0, 0x00]).is_none());
    }

    #[test]
    fn parses_channel_variants() {
        // Channel 4 note-on should parse the same as channel 1.
        let ev = parse_midi_message(&[0x93, 64, 80]);
        assert!(matches!(
            ev,
            Some(MidiEvent::NoteOn {
                pitch: 64,
                velocity: 80
            })
        ));
    }

    #[test]
    fn refuses_data_bytes_with_the_top_bit_set() {
        assert!(parse_midi_message(&[0x90, 0xC8, 100]).is_none());
        assert!(parse_midi_message(&[0x90, 60, 0xFF]).is_none());
        assert!(parse_midi_message(&[0x80, 0x90]).is_none());
        assert!(parse_midi_message(&[0xB0, 0x85, 1]).is_none());
        assert!(parse_midi_message(&[0xE0, 0x80, 0x80]).is_none());
    }

    #[test]
    fn every_byte_sequence_parses_into_midi_range_values() {
        for status in 0x80..=0xFFu8 {
            for first in 0..=0xFFu8 {
                for second in [0u8, 1, 64, 127, 128, 255] {
                    match parse_midi_message(&[status, first, second]) {
                        Some(MidiEvent::NoteOn { pitch, velocity }) => {
                            assert!(pitch < 128 && (1..128).contains(&velocity))
                        }
                        Some(MidiEvent::NoteOff { pitch }) => assert!(pitch < 128),
                        Some(MidiEvent::ControlChange { cc, value }) => {
                            assert!(cc < 128 && value < 128)
                        }
                        Some(MidiEvent::ChannelPressure { value }) => assert!(value < 128),
                        Some(MidiEvent::PitchBend { value }) => {
                            assert!((-8192..=8191).contains(&value))
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    fn mpe_on() -> foniq_core::mpe::MpeSettings {
        foniq_core::mpe::MpeSettings {
            enabled: true,
            bend_semitones: 48.0,
        }
    }

    fn events(
        tracker: &mut foniq_core::mpe::MpeTracker,
        settings: foniq_core::mpe::MpeSettings,
        message: &[u8],
    ) -> Vec<MidiEvent> {
        translate_mpe(tracker, settings, message)
            .into_iter()
            .flatten()
            .collect()
    }

    #[test]
    fn on_a_member_channel_the_wheel_bends_the_note_held_there() {
        use foniq_core::mpe::NoteExpression;
        let mut tracker = foniq_core::mpe::MpeTracker::default();
        let on = events(&mut tracker, mpe_on(), &[0x91, 60, 100]);
        assert!(matches!(on[..], [MidiEvent::NoteOn { pitch: 60, velocity: 100 }]));
        // Full wheel up on that channel: 48 semitones on that note alone.
        let bent = events(&mut tracker, mpe_on(), &[0xE1, 0x7F, 0x7F]);
        assert!(matches!(
            bent[..],
            [MidiEvent::NoteExpression {
                pitch: 60,
                expression: NoteExpression::Bend(b)
            }] if (b - 48.0).abs() < 1e-3
        ));
        let slid = events(&mut tracker, mpe_on(), &[0xB1, 74, 127]);
        assert!(matches!(
            slid[..],
            [MidiEvent::NoteExpression { pitch: 60, expression: NoteExpression::Slide(s) }] if s == 1.0
        ));
        let pressed = events(&mut tracker, mpe_on(), &[0xD1, 127]);
        assert!(matches!(
            pressed[..],
            [MidiEvent::NoteExpression { pitch: 60, expression: NoteExpression::Pressure(p) }] if p == 1.0
        ));
        let off = events(&mut tracker, mpe_on(), &[0x81, 60, 0]);
        assert!(matches!(off[..], [MidiEvent::NoteOff { pitch: 60 }]));
        // With the note gone, the channel's wheel has nothing to bend.
        assert!(events(&mut tracker, mpe_on(), &[0xE1, 0x7F, 0x7F]).is_empty());
    }

    #[test]
    fn the_master_channel_and_a_keyboard_without_mpe_read_as_before() {
        let mut tracker = foniq_core::mpe::MpeTracker::default();
        // Channel 1 is the master: its wheel is the keyboard's.
        let master = events(&mut tracker, mpe_on(), &[0xE0, 0x7F, 0x7F]);
        assert!(matches!(master[..], [MidiEvent::PitchBend { value: 8191 }]));
        // MPE off: a note on channel 2 and its wheel are the plain events.
        let off = foniq_core::mpe::MpeSettings::default();
        let plain = events(&mut tracker, off, &[0xE1, 0x7F, 0x7F]);
        assert!(matches!(plain[..], [MidiEvent::PitchBend { value: 8191 }]));
        let note = events(&mut tracker, off, &[0x91, 60, 90]);
        assert!(matches!(note[..], [MidiEvent::NoteOn { pitch: 60, velocity: 90 }]));
        assert!(events(&mut tracker, off, &[0xF0, 1, 2]).is_empty());
    }

    #[test]
    fn a_gesture_sent_before_its_note_comes_after_the_note_on() {
        use foniq_core::mpe::NoteExpression;
        let mut tracker = foniq_core::mpe::MpeTracker::default();
        assert!(events(&mut tracker, mpe_on(), &[0xE2, 0x00, 0x60]).is_empty());
        let on = events(&mut tracker, mpe_on(), &[0x92, 64, 80]);
        assert!(matches!(on[0], MidiEvent::NoteOn { pitch: 64, .. }));
        assert!(matches!(
            on[1],
            MidiEvent::NoteExpression { pitch: 64, expression: NoteExpression::Bend(_) }
        ));
        assert_eq!(on.len(), 2);
    }

    #[test]
    fn ignores_unknown_status() {
        assert!(parse_midi_message(&[0xF0, 1, 2, 3]).is_none());
        assert!(parse_midi_message(&[]).is_none());
    }

    #[test]
    fn list_ports_never_panics() {
        // May legitimately return Err on CI without an ALSA seq / core
        // MIDI service. The important bit is that it doesn't panic.
        let _ = list_midi_input_ports();
    }
}
