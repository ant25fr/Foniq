//! Edits that would leave the project as it is: they run, to say why nothing
//! happened, but make no undo step, which would also throw the redo away.
//!
//! Each rule repeats the condition under which its command does nothing, and
//! says no when in doubt: a missed step is worse than an empty one.

use foniq_core::id::TrackId;
use foniq_core::midi::InstrumentKind;

use crate::domains::arrangement::{movable, ArrangementMsg as Edit};
use crate::domains::automation::AutomationMsg;
use crate::domains::devices::DevicesMsg;
use crate::domains::perform::{ClipMsg, PerformMsg};
use crate::domains::transport::TransportMsg;
use crate::state::ProjectTrack;

use super::*;

impl App {
    pub(super) fn changes_nothing(&self, message: &Message) -> bool {
        match message {
            Message::Arrangement(edit) => self.arrangement_changes_nothing(edit),
            Message::Devices(edit) => self.devices_change_nothing(edit),
            Message::Automation(edit) => self.automation_changes_nothing(edit),
            Message::Perform(PerformMsg::Clips(edit)) => self.clips_change_nothing(edit),
            Message::Transport(TransportMsg::BpmSubmit) => self.tempo_entry_changes_nothing(),
            _ => false,
        }
    }

    /// Refused, unreadable or the tempo already set.
    fn tempo_entry_changes_nothing(&self) -> bool {
        let ctx = self.transport_ctx();
        let transport = &self.state.transport;
        let typed = transport.bpm_text.trim().replace(',', ".");
        ctx.perform_tempo_locked
            || ctx.tempo_automated
            || ctx.tempo_frozen
            || typed
                .parse::<f64>()
                .ok()
                .filter(|bpm| !bpm.is_nan())
                .is_none_or(|bpm| (bpm.clamp(20.0, 999.0) - transport.bpm).abs() <= f64::EPSILON)
    }

    fn arrangement_changes_nothing(&self, edit: &Edit) -> bool {
        let project = &self.state.project_tracks;
        let editor = self.state.active_timeline_editor();
        let arrangement = &self.state.arrangement;
        let channels = &arrangement.selected_channels;
        let channels_or_track = || -> Vec<TrackId> {
            if channels.is_empty() {
                arrangement.selected_track.into_iter().collect()
            } else {
                channels.clone()
            }
        };
        let output = |id: TrackId| project.sender(id).and_then(|channel| channel.output);
        // A value set on one of several selected channels moves the others.
        let alone = |id: TrackId| !channels.contains(&id) || channels.len() == 1;
        let channel = |id: TrackId| self.state.find_track(id);
        let moves_in_list = |id: TrackId, up: bool| {
            let mut copy = (**project).clone();
            copy.move_among_siblings(id, up)
        };
        let no_clip_selected = editor.selected_clips.is_empty();

        match *edit {
            Edit::SetMidiEffects(id, effects) => {
                channel(id).is_some_and(|track| track.midi_effects == effects)
            }
            Edit::GroupSelectedTracks => movable(project, &channels_or_track()).is_empty(),
            Edit::UngroupSelected => arrangement.selected_track.is_none_or(|id| {
                project
                    .sender(id)
                    .is_none_or(|track| !track.is_group && track.output.is_none())
            }),
            Edit::AddSelectionToGroup(group) => {
                !project
                    .buses
                    .iter()
                    .any(|bus| bus.id == group && bus.is_group)
                    || movable(project, channels)
                        .into_iter()
                        .all(|id| id == group || output(id) == Some(group))
            }
            Edit::RemoveSelectionFromGroup => movable(project, &channels_or_track())
                .into_iter()
                .all(|id| output(id).is_none()),
            Edit::MoveSelectedTrackUp => arrangement
                .selected_track
                .is_none_or(|id| !moves_in_list(id, true)),
            Edit::MoveSelectedTrackDown => arrangement
                .selected_track
                .is_none_or(|id| !moves_in_list(id, false)),
            Edit::DeleteSelectedClip
            | Edit::ToggleSelectedClipLoop
            | Edit::TrimSelectedByTrackMutes => no_clip_selected,
            Edit::CrossfadeSelectedAudioClips => editor.selected_clips.len() != 2,
            Edit::CreateClipFromSelection => {
                !editor.time_selection_active
                    || editor.selection_end_beats <= editor.selection_start_beats
                    || arrangement
                        .selected_track
                        .and_then(channel)
                        .is_none_or(|track| !track.kind.is_midi())
            }
            Edit::RenameTrack(id, ref name) => channel(id).is_some_and(|t| t.name == *name),
            Edit::SetTrackColor {
                track_id,
                color_index,
            } => channel(track_id).is_some_and(|t| t.color_index == color_index),
            // Leaving silence is a ratio of its own, so zero is not compared.
            Edit::SetTrackGain(id, gain) => {
                alone(id) && gain > 0.0 && channel(id).is_some_and(|t| t.gain == gain)
            }
            Edit::SetTrackPan(id, pan) => alone(id) && channel(id).is_some_and(|t| t.pan == pan),
            Edit::SetTrackDelay(id, delay) => {
                alone(id) && channel(id).is_some_and(|t| t.track_delay_ms == delay)
            }
            Edit::SetSend {
                track_id,
                bus_id,
                amount,
            } => {
                alone(track_id)
                    && channel(track_id).is_some_and(|t| t.sends.contains(&(bus_id, amount)))
            }
            Edit::SetNoteClipColor {
                track_id,
                clip_id,
                color_index,
            } => editor.timeline.get(track_id).is_some_and(|content| {
                content
                    .note_clips
                    .iter()
                    .any(|clip| clip.id == clip_id && clip.color_index == color_index)
            }),
            Edit::DeleteClipsInRegion {
                start_beats,
                end_beats,
                track_id,
            }
            | Edit::SplitClipsAtRegion {
                start_beats,
                end_beats,
                track_id,
            } => self.region_is_empty(start_beats, end_beats, track_id),
            _ => false,
        }
    }

    /// Whether no Clip of `only`, or of any track, reaches into the region. A
    /// sample of slack keeps a Clip that ends at its edge counted in.
    fn region_is_empty(&self, start: f64, end: f64, only: Option<TrackId>) -> bool {
        let per_beat = self.state.transport.samples_per_beat();
        if per_beat <= 0.0 {
            return false;
        }
        let sample = 1.0 / per_beat;
        let reaches = |from: f64, to: f64| from < end + sample && to > start - sample;
        !self
            .state
            .active_timeline_editor()
            .timeline
            .by_track
            .iter()
            .filter(|(id, _)| only.is_none_or(|only| **id == only))
            .any(|(_, content)| {
                content.note_clips.iter().any(|clip| {
                    reaches(
                        clip.position_beats,
                        clip.position_beats + clip.duration_beats,
                    )
                }) || content.clips.iter().any(|clip| {
                    reaches(
                        clip.position as f64 / per_beat,
                        (clip.position + clip.duration) as f64 / per_beat,
                    )
                })
            })
    }

    fn devices_change_nothing(&self, edit: &DevicesMsg) -> bool {
        let channel = |id: TrackId| self.state.find_track(id);
        let place =
            |track: &ProjectTrack, effect| track.effects.iter().position(|slot| slot.id == effect);
        match *edit {
            DevicesMsg::SetDrumPadChokeGroup {
                track_id,
                pad_index,
                choke_group,
            } => channel(track_id)
                .and_then(|t| t.drum_rack_pads.get(pad_index))
                .is_some_and(|pad| pad.choke_group == choke_group),
            DevicesMsg::MoveEffectUp(id, effect) => {
                channel(id).is_some_and(|t| place(t, effect) == Some(0))
            }
            DevicesMsg::MoveEffectDown(id, effect) => channel(id)
                .is_some_and(|t| place(t, effect).is_some_and(|at| at + 1 == t.effects.len())),
            DevicesMsg::MoveEffect {
                track_id,
                effect_id,
                to,
            } => channel(track_id).is_some_and(|t| {
                place(t, effect_id).is_some_and(|at| at == to.min(t.effects.len() - 1))
            }),
            DevicesMsg::RemoveTrackInstrument(id) => channel(id).is_some_and(|t| {
                !t.has_instrument
                    && t.instrument_kind.is_none()
                    && t.plugin_instrument_ref.is_none()
            }),
            DevicesMsg::ClearDrumRackPad(id, _) => {
                channel(id).is_some_and(|t| t.instrument_kind != Some(InstrumentKind::DrumRack))
            }
            _ => false,
        }
    }

    fn clips_change_nothing(&self, edit: &ClipMsg) -> bool {
        let clips = &self.state.perform.clips;
        match *edit {
            ClipMsg::CreateMidi { track_id, row } => {
                clips.at(track_id, row).is_some()
                    || self
                        .state
                        .find_track(track_id)
                        .is_none_or(|track| !track.kind.is_midi())
            }
            ClipMsg::Delete(id) | ClipMsg::Duplicate(id) | ClipMsg::ToggleLoop(id) => {
                clips.by_id(id).is_none()
            }
            _ => false,
        }
    }

    fn automation_changes_nothing(&self, edit: &AutomationMsg) -> bool {
        let timeline = &self.state.active_timeline_editor().timeline;
        match *edit {
            AutomationMsg::AddLane { track_id, target } => timeline
                .get(track_id)
                .is_some_and(|content| content.automation.iter().any(|lane| lane.target == target)),
            AutomationMsg::RemovePointsInRange {
                track_id,
                lane_id,
                start_beat,
                end_beat,
            } => timeline.get(track_id).is_some_and(|content| {
                let range = start_beat.min(end_beat)..=start_beat.max(end_beat);
                content.automation.iter().any(|lane| {
                    lane.id == lane_id
                        && !lane.points.iter().any(|point| range.contains(&point.beat))
                })
            }),
            AutomationMsg::DeletePickedClip | AutomationMsg::DuplicatePickedClip => {
                self.state.automation_ui.picked_clip.is_none()
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domains::project::ProjectMsg;

    #[test]
    fn an_edit_that_changes_nothing_keeps_the_redo_and_stays_clean() {
        let mut app = super::super::test_support::app();
        let _ = app.update(Message::Arrangement(Edit::AddTrack));
        let track = app.state.project_tracks.tracks.last().unwrap().id;
        let _ = app.update(Message::Arrangement(Edit::SetTrackPan(track, 0.2)));
        let _ = app.update(Message::Project(ProjectMsg::Undo));
        assert!(app.state.project.history.can_redo());
        app.state.project.dirty = false;
        app.state.arrangement.selected_clips.clear();
        let name = app.state.find_track(track).unwrap().name.clone();

        for edit in [
            Edit::UngroupSelected,
            Edit::DeleteSelectedClip,
            Edit::ToggleSelectedClipLoop,
            Edit::RenameTrack(track, name),
            Edit::SetTrackPan(track, 0.5),
            Edit::DeleteClipsInRegion {
                start_beats: 40.0,
                end_beats: 44.0,
                track_id: Some(track),
            },
        ] {
            let _ = app.update(Message::Arrangement(edit.clone()));
            assert!(app.state.project.history.can_redo(), "{edit:?}");
            assert!(!app.state.project.dirty, "{edit:?}");
        }
        let gone = foniq_core::id::ClipId::new();
        for edit in [ClipMsg::Delete(gone), ClipMsg::ToggleLoop(gone)] {
            let _ = app.update(Message::Perform(PerformMsg::Clips(edit.clone())));
            assert!(app.state.project.history.can_redo(), "{edit:?}");
            assert!(!app.state.project.dirty, "{edit:?}");
        }
    }
}
