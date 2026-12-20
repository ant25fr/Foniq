//! Project Track lifecycle and channel controls exposed by Arrange.

use super::*;

impl ArrangementState {
    /// The channels an edit on `track_id` reaches: the selected set when the
    /// channel is part of it, otherwise the channel alone.
    pub(crate) fn channel_group(&self, track_id: TrackId) -> Vec<TrackId> {
        if self.selected_channels.contains(&track_id) {
            self.selected_channels.clone()
        } else {
            vec![track_id]
        }
    }

    fn select_channels(
        &mut self,
        project_tracks: &ProjectTracksState,
        keep: impl Fn(TrackId) -> bool,
    ) {
        self.selected_channels = project_tracks
            .channel_ids()
            .filter(|id| keep(*id))
            .collect();
    }

    fn remove_project_track(
        &mut self,
        project_tracks: &mut ProjectTracksState,
        track_id: TrackId,
        engine: &mut impl EngineHandle,
    ) -> ArrangementAction {
        let mut action = ArrangementAction::default();
        if track_id.is_master()
            || !project_tracks
                .tracks
                .iter()
                .any(|track| track.id == track_id)
        {
            return action;
        }

        self.pending_project_track_deletion = None;
        let removed_name = project_tracks
            .tracks
            .iter()
            .find(|track| track.id == track_id)
            .map(|track| track.name.clone())
            .unwrap_or_else(|| format!("{track_id}"));
        engine.send(EngineCommand::RemoveTrack(track_id));
        project_tracks.tracks.retain(|track| track.id != track_id);
        for track in &mut project_tracks.tracks {
            if track.audio_input_route.resample_source() == Some(track_id) {
                track.audio_input_route = AudioInputRoute::default();
                track.input_monitoring = InputMonitoring::Off;
            }
            if track.midi_from.map(foniq_core::midi_from::MidiFrom::source) == Some(track_id) {
                track.midi_from = None;
            }
        }
        // Its controllers are free again, the sustain pedal included.
        project_tracks
            .midi_mappings
            .retain(|mapping| mapping.track_id != track_id);
        Arc::make_mut(&mut self.timeline).remove(track_id);
        self.selected_channels.retain(|id| *id != track_id);
        if self.selected_track == Some(track_id) {
            self.selected_track = project_tracks.tracks.first().map(|track| track.id);
        }
        if self
            .selected_note_clip
            .is_some_and(|(id, _)| id == track_id)
        {
            self.selected_note_clip = None;
        }
        self.selected_clips.retain(|selection| match selection {
            ArrangementSelection::AudioClip { track_id: id, .. }
            | ArrangementSelection::NoteClip { track_id: id, .. } => *id != track_id,
        });
        action.close_track_guis = Some(track_id);
        action.remove_track_from_sections = Some(track_id);
        action.status = Some(format!(
            "Removed {removed_name}. {} track(s) remain.",
            project_tracks.tracks.len()
        ));
        action
    }

    /// Removes a bus or a group; what it held goes up to the group around it.
    fn remove_bus(
        &mut self,
        project_tracks: &mut ProjectTracksState,
        bus_id: TrackId,
        engine: &mut impl EngineHandle,
        action: &mut ArrangementAction,
    ) {
        engine.send(EngineCommand::RemoveBus(bus_id));
        let parent = project_tracks
            .buses
            .iter()
            .find(|bus| bus.id == bus_id)
            .and_then(|bus| bus.output);
        project_tracks.buses.retain(|bus| bus.id != bus_id);
        Arc::make_mut(&mut self.timeline).remove(bus_id);
        for track in &mut project_tracks.tracks {
            track.sends.retain(|(id, _)| *id != bus_id);
            track.pre_fader_sends.retain(|id| *id != bus_id);
        }
        for channel in project_tracks
            .tracks
            .iter_mut()
            .chain(project_tracks.buses.iter_mut())
        {
            if channel.output == Some(bus_id) {
                channel.output = parent;
            }
        }
        for bus in &mut project_tracks.buses {
            bus.sends.retain(|(id, _)| *id != bus_id);
            bus.pre_fader_sends.retain(|id| *id != bus_id);
        }
        for channel in project_tracks
            .tracks
            .iter_mut()
            .chain(project_tracks.buses.iter_mut())
        {
            crate::domains::modulation::drop_send_links(engine, channel, bus_id);
        }
        for content in Arc::make_mut(&mut self.timeline).by_track.values_mut() {
            content.automation.retain(|lane| {
                lane.target != foniq_core::automation::AutomationTarget::Send { bus_id }
            });
        }
        // The sends to it are gone too, with their controllers.
        project_tracks.midi_mappings.retain(|mapping| {
            mapping.track_id != bus_id
                && mapping.target != foniq_core::automation::AutomationTarget::Send { bus_id }
        });
        self.selected_channels.retain(|id| *id != bus_id);
        if self.selected_track == Some(bus_id) {
            self.selected_track = project_tracks.tracks.first().map(|track| track.id);
        }
        action.close_track_guis = Some(bus_id);
        action.remove_track_from_sections = Some(bus_id);
        action.status = Some("Removed bus".to_string());
    }

    /// Removes the groups of `held` left with nothing in them, and so the
    /// ones holding only such groups, after a track was removed or moved out.
    fn remove_emptied_groups(
        &mut self,
        project_tracks: &mut ProjectTracksState,
        held: &[TrackId],
        engine: &mut impl EngineHandle,
        action: &mut ArrangementAction,
    ) {
        while let Some(group) = project_tracks.empty_group_among(held) {
            let (guis, sections) = (action.close_track_guis, action.remove_track_from_sections);
            self.remove_bus(project_tracks, group, engine, action);
            // One slot each: what the track removal asked for stays.
            action.close_track_guis = guis.or(action.close_track_guis);
            action.remove_track_from_sections = sections.or(action.remove_track_from_sections);
            action.status = Some("Removed the empty group".to_string());
        }
    }

    /// Adds a track at the bottom of the list and selects it, or says why not.
    fn add_track(
        &mut self,
        project_tracks: &mut ProjectTracksState,
        midi: bool,
        engine: &mut impl EngineHandle,
        action: &mut ArrangementAction,
    ) -> Option<TrackId> {
        let (prefix, kind) = if midi {
            ("MIDI", TrackKind::Midi)
        } else {
            ("Track", TrackKind::Audio)
        };
        let Some(id) = project_tracks.add_numbered_track(prefix, kind, engine) else {
            action.status = Some(super::PROJECT_TRACKS_FULL.to_string());
            return None;
        };
        if midi {
            if let Some(track) = project_tracks.find_mut(id) {
                track.has_instrument = false;
            }
        }
        Arc::make_mut(&mut self.timeline).ensure(id);
        self.selected_track = Some(id);
        self.selected_channels = vec![id];
        action.added_track = Some(id);
        action.status = Some(format!("{} tracks", project_tracks.tracks.len()));
        Some(id)
    }

    /// Arrange owns Project Track controls and resolves its local timeline
    /// before forwarding editor messages to the shared boundary.
    pub fn update(
        &mut self,
        project_tracks: &mut ProjectTracksState,
        msg: ArrangementMsg,
        engine: &mut impl EngineHandle,
        ctx: ArrangementCtx,
    ) -> ArrangementAction {
        // A group left without a channel removes itself.
        let may_empty_a_group = matches!(
            msg,
            ArrangementMsg::RemoveTrack(_)
                | ArrangementMsg::ConfirmRemoveTrack(_)
                | ArrangementMsg::GroupSelectedTracks
                | ArrangementMsg::AddSelectionToGroup(_)
                | ArrangementMsg::RemoveSelectionFromGroup
                | ArrangementMsg::MoveSelectionTo(_)
        );
        // Only a group this edit empties goes: one a project already held
        // empty stays, as the user left it.
        let held: Vec<TrackId> = if may_empty_a_group {
            project_tracks.groups_with_members()
        } else {
            Vec::new()
        };
        let mut action = self.update_channels(project_tracks, msg, engine, ctx);
        if may_empty_a_group {
            self.remove_emptied_groups(project_tracks, &held, engine, &mut action);
        }
        action
    }

    fn update_channels(
        &mut self,
        project_tracks: &mut ProjectTracksState,
        msg: ArrangementMsg,
        engine: &mut impl EngineHandle,
        ctx: ArrangementCtx,
    ) -> ArrangementAction {
        if msg.is_timeline_editor_message() {
            return self
                .resolve_timeline_mut()
                .editor
                .update(project_tracks, msg, engine, ctx);
        }

        let mut action = ArrangementAction::default();
        // Ungrouping is removing the group bus.
        let msg = match msg {
            ArrangementMsg::UngroupSelected => {
                let group = self.selected_track.and_then(|id| {
                    let selected = project_tracks.sender(id)?;
                    if selected.is_group {
                        Some(id)
                    } else {
                        selected.output
                    }
                });
                match group {
                    Some(group) => ArrangementMsg::RemoveBus(group),
                    None => {
                        action.status = Some("Select a group or one of its tracks".to_string());
                        return action;
                    }
                }
            }
            other => other,
        };
        match msg {
            ArrangementMsg::AddTrack => {
                self.add_track(project_tracks, false, engine, &mut action);
            }
            ArrangementMsg::AddMidiTrack | ArrangementMsg::AddInstrumentTrack => {
                self.add_track(project_tracks, true, engine, &mut action);
            }
            ArrangementMsg::InsertTrack { after, midi } => {
                if let Some(id) = self.add_track(project_tracks, midi, engine, &mut action) {
                    move_channels(project_tracks, &[id], TrackPlace::After(after), engine);
                }
            }
            ArrangementMsg::RequestRemoveTrack(track_id) => {
                if !track_id.is_master()
                    && project_tracks
                        .tracks
                        .iter()
                        .any(|track| track.id == track_id)
                {
                    self.pending_project_track_deletion = Some(track_id);
                }
            }
            ArrangementMsg::CancelRemoveTrack => {
                self.pending_project_track_deletion = None;
            }
            ArrangementMsg::ConfirmRemoveTrack(track_id) => {
                if self.pending_project_track_deletion != Some(track_id) {
                    return action;
                }
                return self.remove_project_track(project_tracks, track_id, engine);
            }
            ArrangementMsg::RemoveTrack(track_id) => {
                return self.remove_project_track(project_tracks, track_id, engine);
            }
            // A press that arrives after its track is gone selects nothing.
            ArrangementMsg::SelectTrack(track_id)
                if !track_id.is_master()
                    && !project_tracks.channel_ids().any(|id| id == track_id) => {}
            ArrangementMsg::SelectTrack(track_id) => {
                self.selected_track = Some(track_id);
                self.select_channels(project_tracks, |id| id == track_id);
            }
            ArrangementMsg::ToggleChannelSelection(track_id) => {
                if !track_id.is_master() {
                    let selected = std::mem::take(&mut self.selected_channels);
                    let joins = !selected.contains(&track_id);
                    self.select_channels(project_tracks, |id| {
                        if id == track_id {
                            joins
                        } else {
                            selected.contains(&id)
                        }
                    });
                    self.selected_track = Some(track_id);
                }
            }
            ArrangementMsg::SelectChannelRange(track_id) => {
                let order: Vec<_> = project_tracks.channel_ids().collect();
                let at = |id| order.iter().position(|channel| *channel == id);
                match (self.selected_track.and_then(at), at(track_id)) {
                    (Some(anchor), Some(end)) => {
                        let range = anchor.min(end)..=anchor.max(end);
                        self.selected_channels = order[range].to_vec();
                    }
                    _ => {
                        self.selected_track = Some(track_id);
                        self.select_channels(project_tracks, |id| id == track_id);
                    }
                }
            }
            ArrangementMsg::SelectAllChannels => self.select_channels(project_tracks, |_| true),
            ArrangementMsg::RenameTrack(track_id, new_name) => {
                if let Some(track) = project_tracks.find_mut(track_id) {
                    track.name = new_name;
                }
            }
            ArrangementMsg::MoveSelectedTrackUp => {
                if let Some(track_id) = self.selected_track {
                    project_tracks.move_track(track_id, true, engine);
                }
            }
            ArrangementMsg::MoveSelectedTrackDown => {
                if let Some(track_id) = self.selected_track {
                    project_tracks.move_track(track_id, false, engine);
                }
            }
            // A number that is no number (a typed "nan", a broken controller)
            // moves nothing: it would reach the mix and the saved file.
            ArrangementMsg::SetTrackGain(_, value)
            | ArrangementMsg::SetTrackPan(_, value)
            | ArrangementMsg::SetSend { amount: value, .. }
                if !value.is_finite() => {}
            ArrangementMsg::SetTrackGain(track_id, gain) => {
                let gain = gain.clamp(0.0, 2.0);
                // The rest of the set moves by the same dB. The floor keeps a
                // fader leaving silence from multiplying the others by
                // infinity.
                let floor = foniq_core::level::db_to_amplitude(-60.0);
                let ratio = project_tracks
                    .find(track_id)
                    .map_or(1.0, |track| gain.max(floor) / track.gain.max(floor));
                for id in self.channel_group(track_id) {
                    if let Some(track) = project_tracks.find_mut(id) {
                        track.gain = if id == track_id {
                            gain
                        } else {
                            (track.gain * ratio).clamp(0.0, 2.0)
                        };
                        engine.send(EngineCommand::SetTrackGain(id, track.gain));
                    }
                }
            }
            ArrangementMsg::SetTrackPan(track_id, pan) => {
                let pan = pan.clamp(0.0, 1.0);
                let shift = project_tracks
                    .find(track_id)
                    .map_or(0.0, |track| pan - track.pan);
                for id in self.channel_group(track_id) {
                    if let Some(track) = project_tracks.find_mut(id) {
                        track.pan = if id == track_id {
                            pan
                        } else {
                            (track.pan + shift).clamp(0.0, 1.0)
                        };
                        engine.send(EngineCommand::SetTrackPan(id, track.pan));
                    }
                }
            }
            ArrangementMsg::SetTrackDelay(track_id, milliseconds) => {
                let milliseconds = foniq_core::track::clamp_track_delay_ms(milliseconds);
                let shift = project_tracks
                    .find(track_id)
                    .map_or(0.0, |track| milliseconds - track.track_delay_ms);
                for id in self.channel_group(track_id) {
                    // Only tracks have a Track Delay: a return or the Master
                    // selected along would sound late with nothing to show it.
                    if let Some(track) = project_tracks.tracks.iter_mut().find(|t| t.id == id) {
                        track.track_delay_ms = if id == track_id {
                            milliseconds
                        } else {
                            foniq_core::track::clamp_track_delay_ms(track.track_delay_ms + shift)
                        };
                        engine.send(EngineCommand::SetTrackDelay(id, track.track_delay_ms));
                    }
                }
            }
            ArrangementMsg::SetTrackMute(track_id) => {
                if let Some(mute) = project_tracks.find(track_id).map(|track| !track.mute) {
                    for id in self.channel_group(track_id) {
                        if let Some(track) = project_tracks.find_mut(id) {
                            track.mute = mute;
                            engine.send(EngineCommand::SetTrackMute(id, mute));
                        }
                    }
                }
            }
            ArrangementMsg::SetTrackSolo(track_id) => {
                if let Some(solo) = project_tracks.find(track_id).map(|track| !track.solo) {
                    for id in self.channel_group(track_id) {
                        if let Some(track) = project_tracks.find_mut(id) {
                            track.solo = solo;
                            engine.send(EngineCommand::SetTrackSolo(id, solo));
                        }
                    }
                }
            }
            ArrangementMsg::GroupSelectedTracks => {
                let selected: Vec<TrackId> = if self.selected_channels.is_empty() {
                    self.selected_track.into_iter().collect()
                } else {
                    self.selected_channels.clone()
                };
                // Tracks and groups can be grouped; returns and the master
                // cannot. A channel inside a selected group goes with it.
                let members = movable(project_tracks, &selected);
                if members.is_empty() {
                    action.status = Some("Select the tracks to group".to_string());
                    return action;
                }
                // Grouping inside a group nests the new one there.
                let mut parents = members
                    .iter()
                    .map(|&id| project_tracks.sender(id).and_then(|c| c.output));
                let first = parents.next().flatten();
                let parent = parents
                    .all(|other| other == first)
                    .then_some(first)
                    .flatten();
                if project_tracks.buses.len() >= foniq_engine::mixer::CHANNEL_CAPACITY {
                    action.status = Some(super::PROJECT_BUSES_FULL.to_string());
                    return action;
                }
                let number = 1 + project_tracks.buses.iter().filter(|b| b.is_group).count();
                let id = TrackId::new();
                let name = format!("Group {number}");
                engine.send(EngineCommand::add_bus(id));
                let color_index = ((project_tracks.buses.len() + 2) % 8) as u8;
                let mut group = ProjectTrack::new(id, name.clone(), color_index);
                group.is_group = true;
                group.output = parent;
                attach_channel_eq(engine, &mut group);
                project_tracks.buses.push(group);
                for &member in &members {
                    if let Some(channel) = project_tracks.sender_mut(member) {
                        channel.output = Some(id);
                    }
                }
                gather(project_tracks, engine);
                Arc::make_mut(&mut self.timeline).ensure(id);
                self.selected_track = Some(id);
                self.selected_channels = vec![id];
                action.status = Some(format!("Grouped {} channel(s) into {name}", members.len()));
            }
            ArrangementMsg::SetMidiEffects(track_id, effects) => {
                let key = project_tracks.key;
                if let Some(track) = project_tracks
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                {
                    track.midi_effects = effects;
                    engine.send(EngineCommand::SetMidiEffects(track_id, effects.in_key(key)));
                }
            }
            ArrangementMsg::SetMidiEffectField(track_id, field, value) => {
                let key = project_tracks.key;
                if let Some(track) = project_tracks
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                {
                    let effects = field.set(track.midi_effects, value);
                    if effects != track.midi_effects {
                        track.midi_effects = effects;
                        engine.send(EngineCommand::SetMidiEffects(track_id, effects.in_key(key)));
                    }
                }
            }
            ArrangementMsg::AddSelectionToGroup(group) => {
                if !project_tracks
                    .buses
                    .iter()
                    .any(|bus| bus.id == group && bus.is_group)
                {
                    return action;
                }
                // The group itself and the groups around it cannot move in.
                let around = project_tracks.ancestors(group);
                let moving: Vec<TrackId> = movable(project_tracks, &self.selected_channels)
                    .into_iter()
                    .filter(|id| *id != group && !around.contains(id))
                    .collect();
                if moving.is_empty() {
                    action.status = Some("Select the tracks to move into the group".to_string());
                    return action;
                }
                for &id in &moving {
                    if let Some(channel) = project_tracks.sender_mut(id) {
                        channel.output = Some(group);
                    }
                }
                gather(project_tracks, engine);
                action.status = Some(format!("Moved {} channel(s) into the group", moving.len()));
            }
            ArrangementMsg::RemoveSelectionFromGroup => {
                let selected: Vec<TrackId> = if self.selected_channels.is_empty() {
                    self.selected_track.into_iter().collect()
                } else {
                    self.selected_channels.clone()
                };
                let moves: Vec<(TrackId, Option<TrackId>)> = movable(project_tracks, &selected)
                    .into_iter()
                    .filter_map(|id| {
                        let group = project_tracks.sender(id)?.output?;
                        let up = project_tracks.sender(group).and_then(|g| g.output);
                        Some((id, up))
                    })
                    .collect();
                if moves.is_empty() {
                    action.status = Some("Select tracks that are in a group".to_string());
                    return action;
                }
                for (id, up) in &moves {
                    if let Some(channel) = project_tracks.sender_mut(*id) {
                        channel.output = *up;
                    }
                }
                gather(project_tracks, engine);
                action.status = Some(format!("Moved {} channel(s) out", moves.len()));
            }
            ArrangementMsg::MoveSelectionTo(place) => {
                let moving = movable(project_tracks, &self.selected_channels);
                move_channels(project_tracks, &moving, place, engine);
            }
            ArrangementMsg::ToggleGroupFold(group) => {
                if let Some(bus) = project_tracks.buses.iter_mut().find(|bus| bus.id == group) {
                    bus.folded = !bus.folded;
                }
            }
            ArrangementMsg::AddBus => {
                if project_tracks.buses.len() >= foniq_engine::mixer::CHANNEL_CAPACITY {
                    action.status = Some(super::PROJECT_BUSES_FULL.to_string());
                    return action;
                }
                // The first letter no Return carries: counting the buses
                // would repeat one after a removal, and skip one for a group.
                let letter = (b'A'..=b'Z')
                    .map(char::from)
                    .find(|letter| {
                        let name = format!("{letter} Return");
                        !project_tracks.buses.iter().any(|bus| bus.name == name)
                    })
                    .unwrap_or('Z');
                let id = TrackId::new();
                let name = format!("{letter} Return");
                engine.send(EngineCommand::add_bus(id));
                let color_index = ((project_tracks.buses.len() + 4) % 8) as u8;
                let mut bus = ProjectTrack::new(id, name.clone(), color_index);
                attach_channel_eq(engine, &mut bus);
                project_tracks.buses.push(bus);
                Arc::make_mut(&mut self.timeline).ensure(id);
                self.selected_track = Some(id);
                self.selected_channels = vec![id];
                action.status = Some(format!("Added {name}"));
            }
            ArrangementMsg::RemoveBus(bus_id) => {
                self.remove_bus(project_tracks, bus_id, engine, &mut action);
            }
            ArrangementMsg::ToggleSendPreFader { track_id, bus_id } => {
                let Some(pre_fader) = project_tracks
                    .sender(track_id)
                    .map(|track| !track.pre_fader_sends.contains(&bus_id))
                else {
                    return action;
                };
                // Selected tracks follow, like the send levels.
                for id in self.channel_group(track_id) {
                    let Some(track) = project_tracks.sender_mut(id) else {
                        continue;
                    };
                    track.pre_fader_sends.retain(|bus| *bus != bus_id);
                    if pre_fader {
                        track.pre_fader_sends.push(bus_id);
                    }
                    engine.send(EngineCommand::SetSendPreFader {
                        track_id: id,
                        bus_id,
                        pre_fader,
                    });
                }
            }
            ArrangementMsg::SetSend {
                track_id,
                bus_id,
                amount,
            } => {
                let amount = amount.clamp(0.0, 1.0);
                let send_of = |track: &ProjectTrack| {
                    track
                        .sends
                        .iter()
                        .find(|(id, _)| *id == bus_id)
                        .map_or(0.0, |(_, amount)| *amount)
                };
                let shift = project_tracks
                    .sender(track_id)
                    .map_or(0.0, |track| amount - send_of(track));
                for id in self.channel_group(track_id) {
                    // Selected channels follow, unless that would loop.
                    // Groups take their members, not sends.
                    if project_tracks.send_would_loop(id, bus_id)
                        || project_tracks
                            .buses
                            .iter()
                            .any(|bus| bus.id == bus_id && bus.is_group)
                    {
                        continue;
                    }
                    let Some(track) = project_tracks.sender_mut(id) else {
                        continue;
                    };
                    let level = if id == track_id {
                        amount
                    } else {
                        (send_of(track) + shift).clamp(0.0, 1.0)
                    };
                    match track.sends.iter_mut().find(|(bus, _)| *bus == bus_id) {
                        Some(send) => send.1 = level,
                        None => track.sends.push((bus_id, level)),
                    }
                    engine.send(EngineCommand::SetSend {
                        track_id: id,
                        bus_id,
                        amount: level,
                    });
                }
            }
            // Editor messages are delegated before Arrange track handling.
            _ => {}
        }
        action
    }
}

/// Moves `moving`, tracks and groups, to `place`, if they can go there.
fn move_channels(
    project_tracks: &mut ProjectTracksState,
    moving: &[TrackId],
    place: TrackPlace,
    engine: &mut impl EngineHandle,
) {
    let Some(placement) = project_tracks.placement(moving, place) else {
        return;
    };
    if project_tracks.place(moving, placement) {
        let order = project_tracks.tracks.iter().map(|t| t.id).collect();
        engine.send(EngineCommand::ReorderTracks(order));
    }
}

/// The tracks and groups among `selected`, leaving out those already inside
/// another selected group.
pub(crate) fn movable(project_tracks: &ProjectTracksState, selected: &[TrackId]) -> Vec<TrackId> {
    let groupable = |id: TrackId| {
        project_tracks.tracks.iter().any(|track| track.id == id)
            || project_tracks
                .buses
                .iter()
                .any(|bus| bus.id == id && bus.is_group)
    };
    selected
        .iter()
        .copied()
        .filter(|&id| groupable(id))
        .filter(|&id| {
            !project_tracks
                .ancestors(id)
                .iter()
                .any(|group| selected.contains(group))
        })
        .collect()
}

/// Keeps group members together, telling the engine the new order.
fn gather(project_tracks: &mut ProjectTracksState, engine: &mut impl EngineHandle) {
    if project_tracks.gather_groups() {
        let order = project_tracks.tracks.iter().map(|t| t.id).collect();
        engine.send(EngineCommand::ReorderTracks(order));
    }
}
