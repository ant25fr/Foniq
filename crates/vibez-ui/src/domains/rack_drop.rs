//! What a device dragged from the Browser onto a channel's rack does there:
//! an effect joins the end of the chain, an instrument takes the instrument's
//! place.

use vibez_core::midi::TrackKind;

use crate::domains::drop_zone::{DropAction, DropZone};
use crate::state::ProjectTrack;

/// The dragged device as the rack sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dragged {
    Instrument,
    Effect,
}

/// The zone to mark on `channel`'s rack while `name` is over it.
pub fn zone(device: Dragged, name: &str, channel: &ProjectTrack) -> DropZone {
    let (action, label) = match device {
        Dragged::Instrument if channel.kind != TrackKind::Midi => (
            DropAction::Refuse,
            format!("{name} is an instrument; only MIDI tracks take instruments"),
        ),
        Dragged::Instrument if channel.has_instrument => (
            DropAction::Replace,
            format!("Replace the instrument with {name}"),
        ),
        Dragged::Instrument => (DropAction::Add, format!("Add {name}")),
        Dragged::Effect if !channel.has_device_room() => (
            DropAction::Refuse,
            super::devices::DEVICE_CHAIN_FULL.to_string(),
        ),
        Dragged::Effect => (DropAction::Add, format!("Add {name} to {}", channel.name)),
    };
    DropZone {
        action,
        label: Some(label),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibez_core::id::TrackId;

    fn midi() -> ProjectTrack {
        ProjectTrack::new_instrument(TrackId::new(), "Keys".into(), TrackKind::Midi, 0)
    }

    #[test]
    fn an_instrument_adds_replaces_or_is_refused() {
        let mut track = midi();
        let instrument = |track: &ProjectTrack| zone(Dragged::Instrument, "Synth", track).action;
        assert_eq!(instrument(&track), DropAction::Add);
        track.has_instrument = true;
        assert_eq!(instrument(&track), DropAction::Replace);
        let audio = ProjectTrack::new(TrackId::new(), "Voice".into(), 0);
        assert_eq!(instrument(&audio), DropAction::Refuse);
        assert_eq!(
            instrument(&crate::state::new_master_track()),
            DropAction::Refuse
        );
    }

    #[test]
    fn an_effect_joins_any_channel_with_room() {
        for track in [midi(), crate::state::new_master_track()] {
            let zone = zone(Dragged::Effect, "Reverb", &track);
            assert_eq!(zone.action, DropAction::Add);
            assert!(zone.label.unwrap().starts_with("Add Reverb to "));
        }
    }
}
