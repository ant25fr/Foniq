//! The open hardware MIDI inputs: any number at once, remembered by name so
//! an unplugged device is reopened the next time it is there.

use std::time::{Duration, Instant};

use foniq_audio_io::midi_input::{
    list_midi_input_ports, open_midi_input_mpe, stable_port_name, MidiInputHandle,
};

use crate::domains::hardware_keys::PortId;

use super::*;

pub(crate) struct MidiPort {
    pub id: PortId,
    pub handle: MidiInputHandle,
}

#[derive(Default)]
pub(crate) struct MidiPorts {
    pub open: Vec<MidiPort>,
    /// Names of the inputs the user enabled, open or not.
    pub wanted: Vec<String>,
    next_id: PortId,
    /// MPE as the open inputs read it, shared with their drivers' threads.
    mpe: std::sync::Arc<foniq_core::mpe::SharedMpe>,
    /// What plays the keys from the driver's thread, for each port opened.
    direct: super::live_midi::DirectMidi,
    checked_at: Option<Instant>,
}

/// How often the inputs present are compared with those wanted.
const CHECK_EVERY: Duration = Duration::from_secs(2);

/// The input turned on before any was chosen: the preferred one if present,
/// else the first that is a device. ALSA's "Midi Through" is a loop back to
/// the computer, which plays nothing.
fn first_choice(preferred: Option<&str>, present: &[String]) -> Option<String> {
    preferred
        .and_then(|name| present.iter().find(|there| *there == name))
        .or_else(|| present.iter().find(|name| !name.contains("Midi Through")))
        .cloned()
}

/// What plugging and unplugging asks for: the open ports that are gone, and
/// each wanted name now present under `present`, to open as that.
pub(crate) fn port_changes(
    wanted: &[String],
    open: &[&str],
    present: &[String],
) -> (Vec<String>, Vec<(String, String)>) {
    let gone = open
        .iter()
        .filter(|name| !present.iter().any(|there| there == *name))
        .map(|name| name.to_string())
        .collect();
    // A name taken by one wanted port is not offered to another, as with two
    // keyboards of a kind.
    let mut taken: Vec<&String> = present
        .iter()
        .filter(|there| open.contains(&there.as_str()))
        .collect();
    let mut back = Vec::new();
    for name in wanted {
        if open.contains(&name.as_str()) && present.contains(name) {
            continue;
        }
        let found = present
            .iter()
            .find(|there| *there == name && !taken.contains(there))
            .or_else(|| {
                present.iter().find(|there| {
                    stable_port_name(there) == stable_port_name(name) && !taken.contains(there)
                })
            });
        if let Some(found) = found {
            taken.push(found);
            back.push((name.clone(), found.clone()));
        }
    }
    (gone, back)
}

impl MidiPorts {
    /// Opens the saved inputs that are present. With nothing saved yet
    /// (`saved` empty and never chosen), opens `preferred`, else the first.
    pub fn restore(
        mpe: foniq_core::mpe::MpeSettings,
        saved: Option<&[String]>,
        preferred: Option<&str>,
        direct: super::live_midi::DirectMidi,
    ) -> Self {
        let mut ports = Self {
            mpe: std::sync::Arc::new(foniq_core::mpe::SharedMpe::new(mpe)),
            direct,
            ..Self::default()
        };
        let wanted: Vec<String> = match saved {
            Some(saved) => saved.to_vec(),
            None => {
                let present = list_midi_input_ports().unwrap_or_default();
                first_choice(preferred, &present).into_iter().collect()
            }
        };
        let present = list_midi_input_ports().unwrap_or_default();
        ports.wanted = wanted;
        // A missing device stays wanted.
        let (_, back) = port_changes(&ports.wanted, &[], &present);
        for (name, there) in back {
            ports.reopen(&name, &there);
        }
        ports
    }

    pub fn mpe(&self) -> &foniq_core::mpe::SharedMpe {
        &self.mpe
    }

    pub fn is_open(&self, name: &str) -> bool {
        self.open.iter().any(|port| port.handle.port_name == name)
    }

    pub fn open(&mut self, name: &str) -> Result<(), String> {
        if self.is_open(name) {
            return Ok(());
        }
        self.direct.reset_order();
        let id = self.next_id + 1;
        let handle = open_midi_input_mpe(name, self.direct.hook(id), self.mpe.clone())?;
        self.next_id = id;
        if !self.wanted.contains(&handle.port_name) {
            self.wanted.push(handle.port_name.clone());
        }
        self.open.push(MidiPort {
            id: self.next_id,
            handle,
        });
        Ok(())
    }

    /// Opens the wanted port `name`, found under `there`.
    fn reopen(&mut self, name: &str, there: &str) -> bool {
        // The new name replaces the old, which will not come back.
        self.wanted.retain(|wanted| wanted != name);
        let opened = self.open(there).is_ok();
        if !opened {
            self.wanted.push(name.to_string());
        }
        opened
    }

    /// Whether it is time to look for plugged and unplugged inputs.
    fn check_due(&mut self, now: Instant) -> bool {
        let due = !self.wanted.is_empty()
            && self
                .checked_at
                .is_none_or(|then| now.saturating_duration_since(then) >= CHECK_EVERY);
        if due {
            self.checked_at = Some(now);
        }
        due
    }

    /// Closes and forgets `name`, returning its id if it was open.
    pub fn close(&mut self, name: &str) -> Option<PortId> {
        self.wanted.retain(|wanted| wanted != name);
        self.direct.reset_order();
        let index = self
            .open
            .iter()
            .position(|port| port.handle.port_name == name)?;
        Some(self.open.remove(index).id)
    }
}

impl App {
    /// Follows the inputs as they are plugged and unplugged: those gone let
    /// their keys go, and wanted ones come back by themselves.
    pub(super) fn follow_midi_plugs(&mut self, now: Instant) {
        if !self.midi_ports.check_due(now) {
            return;
        }
        let Ok(present) = list_midi_input_ports() else {
            return;
        };
        let open: Vec<&str> = self
            .midi_ports
            .open
            .iter()
            .map(|port| port.handle.port_name.as_str())
            .collect();
        let (gone, back) = port_changes(&self.midi_ports.wanted, &open, &present);
        if gone.is_empty() && back.is_empty() {
            return;
        }
        for name in gone {
            if let Some(index) = self
                .midi_ports
                .open
                .iter()
                .position(|port| port.handle.port_name == name)
            {
                let port = self.midi_ports.open.remove(index);
                self.direct_midi.reset_order();
                self.release_midi_port(port.id, now);
                self.state.status_text = format!("MIDI input unplugged: {name}");
            }
        }
        for (name, there) in back {
            if self.midi_ports.reopen(&name, &there) {
                self.state.status_text = format!("MIDI input back: {there}");
                self.persist_ui_settings();
            }
        }
        self.midi_input_ports = present;
    }
    pub(super) fn on_close_midi_port(&mut self, name: &str) {
        if let Some(id) = self.midi_ports.close(name) {
            self.release_midi_port(id, Instant::now());
        }
        self.state.status_text = format!("MIDI input off: {name}");
        self.persist_ui_settings();
    }

    pub(super) fn on_close_all_midi_ports(&mut self) {
        let open: Vec<String> = self
            .midi_ports
            .open
            .iter()
            .map(|port| port.handle.port_name.clone())
            .collect();
        for name in open {
            if let Some(id) = self.midi_ports.close(&name) {
                self.release_midi_port(id, Instant::now());
            }
        }
        self.midi_ports.wanted.clear();
        self.state.status_text = "MIDI inputs off".into();
        self.persist_ui_settings();
    }
}

#[cfg(test)]
mod tests {
    use super::{first_choice, port_changes};

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn an_unplugged_port_is_dropped_and_comes_back_under_new_numbers() {
        let wanted = names(&["Keys:Keys MIDI 1 24:0"]);
        let (gone, back) = port_changes(&wanted, &["Keys:Keys MIDI 1 24:0"], &[]);
        assert_eq!(gone, wanted);
        assert!(back.is_empty());

        let present = names(&["Keys:Keys MIDI 1 28:0"]);
        let (gone, back) = port_changes(&wanted, &[], &present);
        assert!(gone.is_empty());
        assert_eq!(back, [(wanted[0].clone(), present[0].clone())]);
    }

    #[test]
    fn two_keyboards_of_a_kind_each_get_their_own() {
        let wanted = names(&["K 20:0", "K 24:0"]);
        let present = names(&["K 24:0", "K 28:0"]);
        let (_, back) = port_changes(&wanted, &["K 24:0"], &present);
        assert_eq!(back, [("K 20:0".to_string(), "K 28:0".to_string())]);
    }

    #[test]
    fn the_first_choice_is_a_device_not_the_loop_back() {
        let present = names(&["Midi Through:Midi Through Port-0 14:0", "MicroLab 24:0"]);
        assert_eq!(first_choice(None, &present), Some(present[1].clone()));
        assert_eq!(
            first_choice(Some("gone"), &present),
            Some(present[1].clone())
        );
        assert_eq!(
            first_choice(Some(&present[0]), &present),
            Some(present[0].clone())
        );
        assert_eq!(first_choice(None, &present[..1]), None);
    }

    #[test]
    fn nothing_changes_while_all_wanted_ports_stay() {
        let wanted = names(&["A 20:0"]);
        let (gone, back) = port_changes(&wanted, &["A 20:0"], &wanted);
        assert!(gone.is_empty() && back.is_empty());
    }
}
