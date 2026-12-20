//! Router-level message policies kept separate from the exhaustive update
//! dispatch so policy growth cannot turn `update.rs` back into a megafile.

use crate::domains::arrangement::ArrangementMsg;
use crate::message::{BrowserImportTarget, Message};

pub(super) fn apply_project_track_deletion_policy(message: Message, confirm: bool) -> Message {
    match message {
        Message::Arrangement(ArrangementMsg::RequestRemoveTrack(track_id)) if !confirm => {
            Message::Arrangement(ArrangementMsg::RemoveTrack(track_id))
        }
        message => message,
    }
}

/// Whether `message` carries a number that is no number (NaN or infinite): a
/// typed "nan", a broken controller or a corrupt macro. Such a number would
/// reach the mix and the saved file, which then does not load, so the router
/// drops the message. Only messages that carry plain numbers are listed.
pub(super) fn carries_non_finite_number(message: &Message) -> bool {
    use crate::domains::devices::DevicesMsg;
    use crate::domains::piano_roll::PianoRollMsg;
    use crate::domains::transport::TransportMsg;
    let pairs = |values: &[(usize, f32)]| values.iter().any(|(_, value)| !value.is_finite());
    match message {
        Message::UndoGesture { edit, .. } => carries_non_finite_number(edit),
        Message::Arrangement(message) => match message {
            ArrangementMsg::MoveSelectedClips {
                new_position_beats: value,
                ..
            }
            | ArrangementMsg::ResizeSelectedClips {
                new_duration_beats: value,
                ..
            }
            | ArrangementMsg::TrimSelectedClipsStart {
                new_start_beats: value,
                ..
            }
            | ArrangementMsg::CreateNoteClipAt {
                position_beats: value,
                ..
            } => !value.is_finite(),
            ArrangementMsg::DeleteClipsInRegion {
                start_beats,
                end_beats,
                ..
            }
            | ArrangementMsg::SplitClipsAtRegion {
                start_beats,
                end_beats,
                ..
            }
            | ArrangementMsg::MarqueeSelect {
                start_beats,
                end_beats,
                ..
            } => !start_beats.is_finite() || !end_beats.is_finite(),
            ArrangementMsg::DragClips { edit, .. } => {
                carries_non_finite_number(&Message::Arrangement((**edit).clone()))
            }
            _ => false,
        },
        Message::Devices(message) => match message {
            DevicesMsg::SetEffectParam(_, _, _, value)
            | DevicesMsg::SetInstrumentParam(_, _, value) => !value.is_finite(),
            DevicesMsg::SetEffectParams(_, _, values)
            | DevicesMsg::SetInstrumentParams(_, values)
            | DevicesMsg::SetDrumPadParams(_, _, values) => pairs(values),
            _ => false,
        },
        Message::PianoRoll(message) => match message {
            PianoRollMsg::AddNote {
                start_beat,
                duration_beats,
                ..
            } => !start_beat.is_finite() || !duration_beats.is_finite(),
            PianoRollMsg::NudgeSelectedNotes { delta_beats, .. } => !delta_beats.is_finite(),
            _ => false,
        },
        Message::Transport(message) => match message {
            TransportMsg::SeekToBeat(value) | TransportMsg::NudgeBpm(value) => !value.is_finite(),
            TransportMsg::SetMetronomeVolume(value) | TransportMsg::NudgeMetronomeVolume(value) => {
                !value.is_finite()
            }
            TransportMsg::SetArrangementLoopRegion {
                start_beats,
                end_beats,
            } => !start_beats.is_finite() || !end_beats.is_finite(),
            TransportMsg::QueueJump { at, to } => !at.is_finite() || !to.is_finite(),
            _ => false,
        },
        _ => false,
    }
}

/// Whether `message` drops the Browser drag in flight on a target, as a
/// button release over it does; an empty audio Clip slot's plain click sends
/// one of these too.
pub(super) fn drops_dragged_media(message: &Message) -> bool {
    matches!(
        message,
        Message::DropSampleOnArrangement { .. }
            | Message::DropSampleOnEmptyArrangement
            | Message::DropSampleOnDrumPad { .. }
            | Message::DropSampleOnSampler { .. }
            | Message::DropSampleOnDrumRack { .. }
            | Message::DropSampleOnDevicePanel { .. }
            | Message::ImportLauncherClip { .. }
            | Message::ImportLauncherClipOnNewTrack { .. }
    )
}

/// Whether `message` may take an instrument away, so the undo step before it
/// records the live plugin state.
pub(super) fn may_remove_an_instrument(message: &Message) -> bool {
    match message {
        Message::Devices(msg) => msg.instrument_change_track().is_some(),
        Message::BrowserImportPrepared { target, .. } => {
            matches!(target, BrowserImportTarget::ImpliedSampler(_))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domains::devices::DevicesMsg;
    use crate::message::PreparedBrowserImport;
    use crate::state::{AuditionImportInput, AuditionMode};
    use foniq_core::audio_buffer::DecodedAudio;
    use foniq_core::id::TrackId;
    use foniq_core::midi::InstrumentKind;
    use foniq_core::track::MediaSourceRef;
    use std::sync::Arc;

    fn prepared(target: BrowserImportTarget) -> Message {
        Message::BrowserImportPrepared {
            target,
            generation: 0,
            payload: PreparedBrowserImport {
                treatment: AuditionImportInput {
                    mode: AuditionMode::Raw,
                    source_bpm: None,
                },
                audio: Arc::new(DecodedAudio {
                    channels: Vec::new(),
                    sample_rate: 44_100,
                }),
                original_audio: None,
                name: String::new(),
                source: MediaSourceRef::LocalFile {
                    path: Default::default(),
                },
            },
        }
    }

    #[test]
    fn instrument_changes_and_panel_sampler_imports_may_remove_an_instrument() {
        let track_id = TrackId::new();
        let set = DevicesMsg::SetTrackInstrument(track_id, InstrumentKind::Sampler);
        assert!(may_remove_an_instrument(&Message::Devices(set)));
        let remove = DevicesMsg::RemoveTrackInstrument(track_id);
        assert!(may_remove_an_instrument(&Message::Devices(remove)));
        assert!(may_remove_an_instrument(&prepared(
            BrowserImportTarget::ImpliedSampler(track_id)
        )));
        assert!(!may_remove_an_instrument(&prepared(
            BrowserImportTarget::Sampler(track_id)
        )));
        let param = DevicesMsg::SetInstrumentParam(track_id, 0, 0.5);
        assert!(!may_remove_an_instrument(&Message::Devices(param)));
    }

    #[test]
    fn project_track_deletion_policy_defaults_to_the_direct_undoable_command() {
        let track_id = TrackId::new();
        let direct = apply_project_track_deletion_policy(
            Message::Arrangement(ArrangementMsg::RequestRemoveTrack(track_id)),
            false,
        );
        assert!(matches!(
            direct,
            Message::Arrangement(ArrangementMsg::RemoveTrack(id)) if id == track_id
        ));

        let confirmed = apply_project_track_deletion_policy(
            Message::Arrangement(ArrangementMsg::RequestRemoveTrack(track_id)),
            true,
        );
        assert!(matches!(
            confirmed,
            Message::Arrangement(ArrangementMsg::RequestRemoveTrack(id)) if id == track_id
        ));
    }
}
