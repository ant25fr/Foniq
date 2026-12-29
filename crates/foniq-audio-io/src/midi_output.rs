//! Sends the engine's MIDI to hardware ports.
//!
//! The audio thread writes to a ring (`foniq_engine::midi_out`); one thread
//! here reads it and hands each message to its port at the moment it is due.
//! The ports are named by the interface, in a list of slots a message points
//! into, so a project that names "Port 2" keeps meaning the same device.
//!
//! Timing is the driver's, plus this thread's: a message is sent within about
//! a millisecond of when it is due, never earlier. How close that is to the
//! sound of the same block depends on the audio device's buffer, which is why
//! the delay can be set.

use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use foniq_engine::midi_out::{MidiOutMessage, MidiOutReceiver, MIDI_OUT_SLOTS};
use midir::{MidiOutput, MidiOutputConnection};

/// Names of the MIDI output ports visible to the system right now.
pub fn list_midi_output_ports() -> Result<Vec<String>, String> {
    let output = MidiOutput::new("foniq-midi-out-scan").map_err(|e| e.to_string())?;
    let mut names = Vec::new();
    for port in output.ports() {
        if let Ok(name) = output.port_name(&port) {
            names.push(name);
        }
    }
    Ok(names)
}

/// What the thread is told.
enum Order {
    /// The port name each slot sends to, or none.
    Ports(Vec<Option<String>>),
    /// How long after its block was rendered a message is sent.
    Delay(Duration),
    Stop,
}

/// What the thread reports back, for the settings dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputReport {
    Connected {
        slot: usize,
        port: String,
    },
    Failed {
        slot: usize,
        port: String,
        reason: String,
    },
}

/// Longest a message may be held back, as a bound on a stuck clock.
const MAX_HOLD: Duration = Duration::from_secs(2);
/// How often the thread looks at the ring when nothing is due.
const IDLE_WAIT: Duration = Duration::from_micros(500);
/// Closer than this to a due time, the thread stops sleeping and waits busily.
const SPIN_WINDOW: Duration = Duration::from_micros(1500);

pub struct MidiOutputHost {
    orders: Sender<Order>,
    reports: Receiver<OutputReport>,
    thread: Option<JoinHandle<()>>,
}

impl MidiOutputHost {
    pub fn start(ring: MidiOutReceiver) -> Self {
        let (orders, order_rx) = mpsc::channel();
        let (report_tx, reports) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("foniq-midi-out".into())
            .spawn(move || run(ring, order_rx, report_tx))
            .ok();
        Self {
            orders,
            reports,
            thread,
        }
    }

    /// Connects slot `n` to `ports[n]`; a slot with `None` sends nowhere.
    pub fn set_ports(&self, ports: Vec<Option<String>>) {
        let _ = self.orders.send(Order::Ports(ports));
    }

    pub fn set_delay(&self, delay: Duration) {
        let _ = self.orders.send(Order::Delay(delay));
    }

    /// What happened to the last connections, until none is left.
    pub fn take_reports(&self) -> Vec<OutputReport> {
        self.reports.try_iter().collect()
    }
}

impl Drop for MidiOutputHost {
    fn drop(&mut self) {
        let _ = self.orders.send(Order::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// What a port was left sounding: the keys down and the pedals held, a bit
/// a key and a bit a channel.
#[derive(Debug, Default)]
struct Held {
    keys: [u128; 16],
    pedals: u16,
}

impl Held {
    const PEDAL: u8 = 64;

    fn note(&mut self, message: &[u8]) {
        let &[status, first, second] = message else {
            return;
        };
        let channel = usize::from(status & 0x0F);
        let key = 1u128 << (first & 0x7F);
        match status & 0xF0 {
            0x90 if second > 0 => self.keys[channel] |= key,
            0x80 | 0x90 => self.keys[channel] &= !key,
            0xB0 if first == Self::PEDAL => {
                if second >= 64 {
                    self.pedals |= 1 << channel;
                } else {
                    self.pedals &= !(1 << channel);
                }
            }
            _ => {}
        }
    }

    /// The messages that let everything go.
    fn releases(&mut self) -> Vec<[u8; 3]> {
        let mut out = Vec::new();
        for (channel, keys) in (0u8..).zip(self.keys.iter_mut()) {
            if self.pedals & (1 << channel) != 0 {
                out.push([0xB0 | channel, Self::PEDAL, 0]);
            }
            out.extend(
                (0..128u8)
                    .filter(|key| *keys & (1u128 << key) != 0)
                    .map(|key| [0x80 | channel, key, 0]),
            );
            *keys = 0;
        }
        self.pedals = 0;
        out
    }
}

/// A message too late to be worth sending: a note or a clock tick from
/// nowhere. A release is sent however late, or its note would never end.
fn drop_when_stale(message: &[u8]) -> bool {
    matches!(message, [status, _, velocity] if status & 0xF0 == 0x90 && *velocity > 0)
        || matches!(message, [0xF8])
}

struct Port {
    name: String,
    connection: MidiOutputConnection,
    held: Held,
}

impl Port {
    fn send(&mut self, message: &[u8]) {
        if self.connection.send(message).is_ok() {
            self.held.note(message);
        }
    }

    /// Lets go of what still sounds: the device would hold it for ever once
    /// nothing is sent to it any more.
    fn release(&mut self) {
        for message in self.held.releases() {
            let _ = self.connection.send(&message);
        }
    }
}

/// What identifies a port across a replug: the name without what the system
/// numbers by plug position. Windows puts "2- " before the name of a second
/// device of a kind or one on another socket, and ALSA ends it with the
/// client and port numbers ("20:0"), both of which change.
pub fn port_identity(name: &str) -> String {
    let mut name = name.trim();
    // "2- Name", "10- Name".
    if let Some((number, rest)) = name.split_once("- ") {
        if !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()) {
            name = rest.trim_start();
        }
    }
    // "Name 20:0".
    if let Some((rest, ids)) = name.rsplit_once(' ') {
        let numbers = ids.split_once(':');
        if numbers.is_some_and(|(client, port)| {
            !client.is_empty()
                && !port.is_empty()
                && client
                    .chars()
                    .chain(port.chars())
                    .all(|c| c.is_ascii_digit())
        }) {
            name = rest.trim_end();
        }
    }
    name.to_lowercase()
}

/// The index of the port `wanted` names among `available`: the same name, or
/// else the only one with the same identity (see [`port_identity`]), so a
/// device replugged under a new number is found again, and two alike are not
/// mistaken for one another.
pub fn find_port(available: &[String], wanted: &str) -> Option<usize> {
    if let Some(exact) = available.iter().position(|name| name == wanted) {
        return Some(exact);
    }
    let identity = port_identity(wanted);
    let mut like = available
        .iter()
        .enumerate()
        .filter(|(_, name)| port_identity(name) == identity)
        .map(|(index, _)| index);
    let first = like.next()?;
    like.next().is_none().then_some(first)
}

fn connect(name: &str) -> Result<MidiOutputConnection, String> {
    let output = MidiOutput::new("foniq-midi-out").map_err(|e| e.to_string())?;
    let ports = output.ports();
    let names: Vec<String> = ports
        .iter()
        .map(|port| output.port_name(port).unwrap_or_default())
        .collect();
    let port = find_port(&names, name)
        .and_then(|index| ports.get(index))
        .ok_or_else(|| format!("MIDI port not found: {name}"))?;
    output
        .connect(port, "foniq-midi-sender")
        .map_err(|e| e.to_string())
}

/// Puts `message` among those waiting. The ring takes a block's messages
/// track after track, not in time order: one behind a later one would wait
/// for it. Blocks stay in the order they were rendered.
fn queue(pending: &mut VecDeque<MidiOutMessage>, message: MidiOutMessage) {
    let at = pending
        .iter()
        .rposition(|held| held.block_start != message.block_start || held.frame <= message.frame)
        .map_or(0, |before| before + 1);
    pending.insert(at, message);
}

fn run(mut ring: MidiOutReceiver, orders: Receiver<Order>, reports: Sender<OutputReport>) {
    timer::raise_resolution();
    let mut slots: Vec<Option<Port>> = (0..MIDI_OUT_SLOTS).map(|_| None).collect();
    let mut delay = Duration::ZERO;
    let mut pending: VecDeque<MidiOutMessage> = VecDeque::new();
    loop {
        loop {
            match orders.try_recv() {
                Ok(Order::Stop) | Err(TryRecvError::Disconnected) => {
                    slots.iter_mut().flatten().for_each(Port::release);
                    timer::restore_resolution();
                    return;
                }
                Ok(Order::Delay(wanted)) => delay = wanted,
                Ok(Order::Ports(wanted)) => reconnect(&mut slots, &wanted, &reports),
                Err(TryRecvError::Empty) => break,
            }
        }
        while let Ok(message) = ring.pop() {
            queue(&mut pending, message);
        }
        let now = Instant::now();
        let mut next_due: Option<Instant> = None;
        while let Some(message) = pending.front() {
            let due = message.due(delay);
            if due > now {
                next_due = Some(due);
                break;
            }
            // Something that waited far too long is stale: playing it now would
            // be a note out of nowhere, a clock out of step.
            let stale =
                now.saturating_duration_since(due) > MAX_HOLD && drop_when_stale(message.bytes());
            if !stale {
                if let Some(Some(port)) = slots.get_mut(usize::from(message.slot)) {
                    port.send(message.bytes());
                }
            }
            pending.pop_front();
        }
        match next_due {
            Some(due) if due.saturating_duration_since(Instant::now()) <= SPIN_WINDOW => {
                std::hint::spin_loop();
            }
            _ => std::thread::sleep(IDLE_WAIT),
        }
    }
}

fn reconnect(
    slots: &mut [Option<Port>],
    wanted: &[Option<String>],
    reports: &Sender<OutputReport>,
) {
    for (slot, place) in slots.iter_mut().enumerate() {
        let target = wanted.get(slot).and_then(|name| name.as_deref());
        match (place.as_ref().map(|port| port.name.as_str()), target) {
            (Some(held), Some(wanted)) if held == wanted => continue,
            (None, None) => continue,
            _ => {}
        }
        // The old connection closes as it is dropped, once its notes are let
        // go.
        if let Some(mut old) = place.take() {
            old.release();
        }
        let Some(name) = target else { continue };
        match connect(name) {
            Ok(connection) => {
                *place = Some(Port {
                    name: name.to_owned(),
                    connection,
                    held: Held::default(),
                });
                let _ = reports.send(OutputReport::Connected {
                    slot,
                    port: name.to_owned(),
                });
            }
            Err(reason) => {
                let _ = reports.send(OutputReport::Failed {
                    slot,
                    port: name.to_owned(),
                    reason,
                });
            }
        }
    }
}

/// Windows sleeps in steps of 15 ms unless the program asks for finer ones; a
/// MIDI clock cannot live with that.
#[cfg(target_os = "windows")]
mod timer {
    #[link(name = "winmm")]
    extern "system" {
        fn timeBeginPeriod(period: u32) -> u32;
        fn timeEndPeriod(period: u32) -> u32;
    }

    pub fn raise_resolution() {
        // SAFETY: plain calls into winmm with a constant argument.
        unsafe {
            timeBeginPeriod(1);
        }
    }

    pub fn restore_resolution() {
        // SAFETY: pairs the call of `raise_resolution`.
        unsafe {
            timeEndPeriod(1);
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod timer {
    pub fn raise_resolution() {}
    pub fn restore_resolution() {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use foniq_engine::midi_out::{midi_out_ring, MidiOutWriter};

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn the_messages_of_a_block_are_sent_in_time_order_and_blocks_as_they_came() {
        let message = |block_start, frame, pitch| MidiOutMessage {
            slot: 0,
            len: 3,
            bytes: [0x90, pitch, 100, 0, 0, 0, 0, 0, 0, 0],
            block_start,
            frame,
            sample_rate: 48_000,
        };
        let first = Instant::now();
        let second = first + Duration::from_millis(1);
        let mut pending = VecDeque::new();
        for held in [
            message(first, 500, 1),
            message(first, 0, 2),
            message(first, 500, 3),
            message(second, 0, 4),
        ] {
            queue(&mut pending, held);
        }
        let pitches: Vec<u8> = pending.iter().map(|held| held.bytes[1]).collect();
        assert_eq!(pitches, [2, 1, 3, 4]);
    }

    #[test]
    fn what_a_port_was_left_sounding_is_let_go() {
        let mut held = Held::default();
        for message in [
            [0x90, 60, 100],
            [0x91, 62, 100],
            [0x90, 64, 100],
            [0x90, 64, 0],
            [0xB0, 64, 127],
        ] {
            held.note(&message);
        }
        assert_eq!(
            held.releases(),
            [[0xB0, 64, 0], [0x80, 60, 0], [0x81, 62, 0]]
        );
        assert!(held.releases().is_empty());
    }

    #[test]
    fn a_late_release_is_still_sent_and_a_late_note_is_not() {
        assert!(drop_when_stale(&[0x90, 60, 100]));
        assert!(drop_when_stale(&[0xF8]));
        assert!(!drop_when_stale(&[0x80, 60, 0]));
        assert!(!drop_when_stale(&[0x90, 60, 0]));
        assert!(!drop_when_stale(&[0xB0, 64, 0]));
        assert!(!drop_when_stale(&[0xFC]));
    }

    #[test]
    fn a_port_replugged_under_a_new_number_is_found_again() {
        // Windows numbers the sockets, ALSA the clients.
        let windows = names(&["Microsoft GS Wavetable Synth", "3- USB MIDI Interface"]);
        assert_eq!(find_port(&windows, "2- USB MIDI Interface"), Some(1));
        assert_eq!(find_port(&windows, "USB MIDI Interface"), Some(1));
        let alsa = names(&[
            "Midi Through:Midi Through Port-0 14:0",
            "Synth:Synth MIDI 1 28:0",
        ]);
        assert_eq!(find_port(&alsa, "Synth:Synth MIDI 1 24:0"), Some(1));
    }

    #[test]
    fn the_same_name_wins_and_two_alike_are_not_guessed() {
        let two = names(&["2- Pad", "3- Pad"]);
        assert_eq!(find_port(&two, "3- Pad"), Some(1));
        // Neither is the one asked for: leave it unfound rather than pick.
        assert_eq!(find_port(&two, "4- Pad"), None);
        assert_eq!(find_port(&two, "Other"), None);
        assert_eq!(port_identity("Pad 2"), "pad 2");
        assert_eq!(port_identity("5- 2- odd"), "2- odd");
    }

    #[test]
    fn listing_ports_does_not_panic_without_a_device() {
        // A machine with no MIDI port is a normal machine.
        let _ = list_midi_output_ports();
    }

    #[test]
    fn a_host_with_no_port_swallows_messages_and_stops_cleanly() {
        let (tx, rx) = midi_out_ring();
        let mut writer = MidiOutWriter::new(tx);
        let host = MidiOutputHost::start(rx);
        host.set_ports(vec![None; MIDI_OUT_SLOTS]);
        writer.write(0, &[0xF8], 0, Instant::now(), 48_000);
        std::thread::sleep(Duration::from_millis(20));
        assert!(host.take_reports().is_empty());
        drop(host);
    }

    #[test]
    fn a_port_that_is_not_there_is_reported_and_does_not_stop_the_host() {
        let (_tx, rx) = midi_out_ring();
        let host = MidiOutputHost::start(rx);
        host.set_ports(vec![Some("No such port".into())]);
        let mut report = None;
        for _ in 0..100 {
            std::thread::sleep(Duration::from_millis(10));
            if let Some(found) = host.take_reports().pop() {
                report = Some(found);
                break;
            }
        }
        assert!(matches!(report, Some(OutputReport::Failed { slot: 0, .. })));
    }
}
