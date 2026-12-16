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
    Connected { slot: usize, port: String },
    Failed { slot: usize, port: String, reason: String },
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

struct Port {
    name: String,
    connection: MidiOutputConnection,
}

fn connect(name: &str) -> Result<MidiOutputConnection, String> {
    let output = MidiOutput::new("foniq-midi-out").map_err(|e| e.to_string())?;
    let port = output
        .ports()
        .into_iter()
        .find(|port| output.port_name(port).is_ok_and(|n| n == name))
        .ok_or_else(|| format!("MIDI port not found: {name}"))?;
    output
        .connect(&port, "foniq-midi-sender")
        .map_err(|e| e.to_string())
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
                    timer::restore_resolution();
                    return;
                }
                Ok(Order::Delay(wanted)) => delay = wanted,
                Ok(Order::Ports(wanted)) => reconnect(&mut slots, &wanted, &reports),
                Err(TryRecvError::Empty) => break,
            }
        }
        while let Ok(message) = ring.pop() {
            pending.push_back(message);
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
            let stale = now.saturating_duration_since(due) > MAX_HOLD;
            if !stale {
                if let Some(Some(port)) = slots.get_mut(usize::from(message.slot)) {
                    let _ = port.connection.send(message.bytes());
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
        // The old connection closes as it is dropped.
        *place = None;
        let Some(name) = target else { continue };
        match connect(name) {
            Ok(connection) => {
                *place = Some(Port {
                    name: name.to_owned(),
                    connection,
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
        assert!(matches!(
            report,
            Some(OutputReport::Failed { slot: 0, .. })
        ));
    }
}
