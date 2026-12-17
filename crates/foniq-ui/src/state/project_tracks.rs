use super::{new_master_track, ProjectTrack, TrackId};

/// Project-owned tracks and channels shared by every musical timeline.
/// A column of Perform's launcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LauncherColumn {
    Track(TrackId),
    Group(TrackId),
}

#[derive(Debug, Clone)]
pub struct ProjectTracksState {
    pub reduced_latency_monitoring: bool,
    /// Hardware controllers bound to parameters, saved with the project.
    pub midi_mappings: Vec<foniq_core::midi_map::MidiMapping>,
    pub cue_markers: foniq_core::cue_marker::CueMarkers,
    /// The project's key, saved with it.
    pub key: Option<foniq_core::scale::Scale>,
    pub tracks: Vec<ProjectTrack>,
    /// The master bus channel (see [`new_master_track`]).
    pub master: ProjectTrack,
    /// Return channels: mixer-only tracks fed by per-track sends.
    pub buses: Vec<ProjectTrack>,
    pub next_track_number: u32,
}

impl Default for ProjectTracksState {
    fn default() -> Self {
        Self {
            reduced_latency_monitoring: false,
            midi_mappings: Vec::new(),
            cue_markers: Default::default(),
            key: None,
            tracks: Vec::new(),
            master: new_master_track(),
            buses: Vec::new(),
            next_track_number: 0,
        }
    }
}

/// Where tracks and groups land when they are moved in the track list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackPlace {
    /// Above this track or group, in the group that holds it.
    Before(TrackId),
    /// Below this track or group, in the group that holds it.
    After(TrackId),
    /// At the bottom of the list, outside every group.
    End,
}

/// What a move gives: the group the moved channels join, and the tracks in
/// their new order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub parent: Option<TrackId>,
    pub order: Vec<TrackId>,
}

/// [`ProjectTracksState::send_would_loop`] for views that hold the buses.
pub fn send_would_loop(buses: &[ProjectTrack], from: TrackId, to: TrackId) -> bool {
    let mut pending = vec![to];
    let mut seen = Vec::new();
    while let Some(id) = pending.pop() {
        if id == from {
            return true;
        }
        if !seen.contains(&id) {
            seen.push(id);
            if let Some(bus) = buses.iter().find(|bus| bus.id == id) {
                pending.extend(bus.sends.iter().map(|(target, _)| *target));
            }
        }
    }
    false
}

impl ProjectTracksState {
    pub fn find(&self, id: TrackId) -> Option<&ProjectTrack> {
        if id.is_master() {
            return Some(&self.master);
        }
        self.tracks
            .iter()
            .chain(self.buses.iter())
            .find(|t| t.id == id)
    }

    /// Whether a track or a group is routed to `group`.
    fn has_members(&self, group: TrackId) -> bool {
        self.tracks
            .iter()
            .chain(self.buses.iter())
            .any(|channel| channel.output == Some(group))
    }

    /// The groups something is routed to.
    pub fn groups_with_members(&self) -> Vec<TrackId> {
        self.buses
            .iter()
            .filter(|bus| bus.is_group && self.has_members(bus.id))
            .map(|bus| bus.id)
            .collect()
    }

    /// A group of `among` that nothing is routed to.
    pub fn empty_group_among(&self, among: &[TrackId]) -> Option<TrackId> {
        self.buses
            .iter()
            .filter(|bus| bus.is_group && among.contains(&bus.id))
            .map(|bus| bus.id)
            .find(|&group| !self.has_members(group))
    }

    /// The groups holding `id`, the nearest first.
    pub fn ancestors(&self, id: TrackId) -> Vec<TrackId> {
        let mut found = Vec::new();
        let mut at = id;
        while let Some(group) = self.sender(at).and_then(|channel| channel.output) {
            // A broken file could point in a circle.
            if group == id || found.contains(&group) {
                break;
            }
            if !self.buses.iter().any(|bus| bus.id == group) {
                break;
            }
            found.push(group);
            at = group;
        }
        found
    }

    /// How many of the groups around `id`, the nearest first, have nothing
    /// listed after it.
    pub fn groups_ending_at(&self, id: TrackId) -> usize {
        // The last track `channel` is or holds.
        let last = |channel: TrackId| {
            self.tracks.iter().rposition(|track| {
                track.id == channel || self.ancestors(track.id).contains(&channel)
            })
        };
        let Some(own) = last(id) else {
            return 0;
        };
        self.ancestors(id)
            .into_iter()
            .take_while(|&group| last(group) == Some(own))
            .count()
    }

    /// Whether a folded group hides `id` in Arrange.
    pub fn is_folded_away(&self, id: TrackId) -> bool {
        self.ancestors(id)
            .iter()
            .any(|group| self.buses.iter().any(|bus| bus.id == *group && bus.folded))
    }

    /// Perform's columns from its `first` shown track on: each track not
    /// folded away, every group ahead of the first of its tracks. A folded
    /// group keeps its column. `first` counts the tracks shown.
    pub fn launcher_columns(&self, first: usize) -> Vec<LauncherColumn> {
        let first = first.min(self.shown_tracks().count().saturating_sub(1));
        let mut columns = Vec::new();
        let mut led: Vec<TrackId> = Vec::new();
        // The groups met since the last track shown, which lead the next one.
        let mut leading = Vec::new();
        let mut shown = 0;
        for track in &self.tracks {
            for id in self.ancestors(track.id).into_iter().rev() {
                let group = self.buses.iter().any(|bus| bus.id == id && bus.is_group);
                if group && !led.contains(&id) && !self.is_folded_away(id) {
                    led.push(id);
                    leading.push(LauncherColumn::Group(id));
                }
            }
            if self.is_folded_away(track.id) {
                continue;
            }
            if shown >= first {
                columns.append(&mut leading);
                columns.push(LauncherColumn::Track(track.id));
            }
            leading.clear();
            shown += 1;
        }
        // Folded groups after the last track shown.
        columns.append(&mut leading);
        columns
    }

    /// The tracks no folded group hides, in order.
    pub fn shown_tracks(&self) -> impl Iterator<Item = TrackId> + '_ {
        self.tracks
            .iter()
            .map(|track| track.id)
            .filter(|&id| !self.is_folded_away(id))
    }

    /// The tracks a group holds, through the groups inside it, in order.
    pub fn group_members(&self, group: TrackId) -> impl Iterator<Item = TrackId> + '_ {
        self.tracks
            .iter()
            .map(|track| track.id)
            .filter(move |&id| self.ancestors(id).contains(&group))
    }

    /// Moves a track, or a group with all its tracks, past its neighbour
    /// inside the same group. Returns whether anything moved.
    pub fn move_among_siblings(&mut self, id: TrackId, up: bool) -> bool {
        let Some(parent) = self.sender(id).map(|channel| channel.output) else {
            return false;
        };
        // What stands for each track at the moved item's level: itself, or
        // the sibling group holding it; `None` outside the parent.
        let units: Vec<Option<TrackId>> = self
            .tracks
            .iter()
            .map(|track| {
                let mut chain = self.ancestors(track.id);
                chain.reverse();
                chain.push(track.id);
                match parent {
                    Some(parent) => {
                        let at = chain.iter().position(|&step| step == parent)?;
                        chain.get(at + 1).copied()
                    }
                    None => chain.first().copied(),
                }
            })
            .collect();
        let block = |unit: TrackId| {
            let start = units.iter().position(|&u| u == Some(unit))?;
            let len = units[start..]
                .iter()
                .take_while(|&&u| u == Some(unit))
                .count();
            Some(start..start + len)
        };
        let Some(moved) = block(id) else {
            return false;
        };
        let neighbour = if up {
            moved.start.checked_sub(1)
        } else {
            Some(moved.end)
        };
        let Some(other) = neighbour
            .and_then(|at| units.get(at).copied().flatten())
            .and_then(block)
        else {
            return false;
        };
        if up {
            self.tracks[other.start..moved.end].rotate_left(other.len());
        } else {
            self.tracks[moved.start..other.end].rotate_left(moved.len());
        }
        true
    }

    /// How the tracks and groups of `moving`, none inside another, would
    /// land at `place`. `None` when they cannot go there or are already
    /// there.
    pub fn placement(&self, moving: &[TrackId], place: TrackPlace) -> Option<Placement> {
        let holds =
            |track: TrackId, unit: TrackId| track == unit || self.ancestors(track).contains(&unit);
        let parent = match place {
            TrackPlace::Before(anchor) | TrackPlace::After(anchor) => {
                if moving.iter().any(|&unit| holds(anchor, unit)) {
                    return None;
                }
                self.sender(anchor)?.output
            }
            TrackPlace::End => None,
        };
        if moving.is_empty() {
            return None;
        }
        let current: Vec<TrackId> = self.tracks.iter().map(|track| track.id).collect();
        let (moved, mut order): (Vec<TrackId>, Vec<TrackId>) = current
            .iter()
            .copied()
            .partition(|&track| moving.iter().any(|&unit| holds(track, unit)));
        // An empty group has no place among the tracks: it counts as the end.
        let at = match place {
            TrackPlace::Before(anchor) => order.iter().position(|&track| holds(track, anchor)),
            TrackPlace::After(anchor) => order
                .iter()
                .rposition(|&track| holds(track, anchor))
                .map(|at| at + 1),
            TrackPlace::End => None,
        }
        .unwrap_or(order.len());
        order.splice(at..at, moved);
        let regrouped = moving.iter().any(|&unit| {
            self.sender(unit)
                .is_some_and(|channel| channel.output != parent)
        });
        (regrouped || order != current).then_some(Placement { parent, order })
    }

    /// Moves `moving` as [`Self::placement`] says. Returns whether the track
    /// order changed.
    pub fn place(&mut self, moving: &[TrackId], placement: Placement) -> bool {
        let before: Vec<TrackId> = self.tracks.iter().map(|track| track.id).collect();
        for &unit in moving {
            if let Some(channel) = self.sender_mut(unit) {
                channel.output = placement.parent;
            }
        }
        self.tracks.sort_by_key(|track| {
            placement
                .order
                .iter()
                .position(|&id| id == track.id)
                .unwrap_or(usize::MAX)
        });
        self.gather_groups();
        self.tracks.iter().map(|track| track.id).ne(before)
    }

    /// Reorders the tracks so each group's members sit together, where its
    /// first member is. Returns whether anything moved.
    pub fn gather_groups(&mut self) -> bool {
        let chains: Vec<Vec<TrackId>> = self
            .tracks
            .iter()
            .map(|track| {
                let mut chain = self.ancestors(track.id);
                chain.reverse();
                chain
            })
            .collect();
        let first_of = |group: TrackId| {
            chains
                .iter()
                .position(|chain| chain.contains(&group))
                .unwrap_or(usize::MAX)
        };
        // Outermost group first: members of one group compare equal until
        // their own place inside it.
        let keys: Vec<Vec<usize>> = chains
            .iter()
            .enumerate()
            .map(|(index, chain)| {
                chain
                    .iter()
                    .map(|&group| first_of(group))
                    .chain(std::iter::once(index))
                    .collect()
            })
            .collect();
        let mut order: Vec<usize> = (0..self.tracks.len()).collect();
        order.sort_by(|&a, &b| keys[a].cmp(&keys[b]));
        if order.iter().enumerate().all(|(at, &from)| at == from) {
            return false;
        }
        let mut taken: Vec<Option<ProjectTrack>> = std::mem::take(&mut self.tracks)
            .into_iter()
            .map(Some)
            .collect();
        self.tracks = order
            .into_iter()
            .filter_map(|index| taken[index].take())
            .collect();
        true
    }

    /// A channel that can send to a bus: a track or a bus.
    pub fn sender(&self, id: TrackId) -> Option<&ProjectTrack> {
        self.tracks
            .iter()
            .chain(self.buses.iter())
            .find(|t| t.id == id)
    }

    pub fn sender_mut(&mut self, id: TrackId) -> Option<&mut ProjectTrack> {
        self.tracks
            .iter_mut()
            .chain(self.buses.iter_mut())
            .find(|t| t.id == id)
    }

    /// Whether a send from `from` to the bus `to` would feed `from` back
    /// into itself, directly or through other buses' sends.
    pub fn send_would_loop(&self, from: TrackId, to: TrackId) -> bool {
        send_would_loop(&self.buses, from, to)
    }

    /// Every channel but the master, in mixer order: tracks, then buses.
    pub fn channel_ids(&self) -> impl Iterator<Item = TrackId> + '_ {
        self.tracks
            .iter()
            .chain(self.buses.iter())
            .map(|track| track.id)
    }

    /// Every channel the engine mixes: tracks, the master, then buses.
    pub fn channels(&self) -> impl Iterator<Item = &ProjectTrack> {
        self.tracks
            .iter()
            .chain(std::iter::once(&self.master))
            .chain(&self.buses)
    }

    pub fn find_mut(&mut self, id: TrackId) -> Option<&mut ProjectTrack> {
        if id.is_master() {
            return Some(&mut self.master);
        }
        self.tracks
            .iter_mut()
            .chain(self.buses.iter_mut())
            .find(|t| t.id == id)
    }
}

#[cfg(test)]
#[path = "launcher_column_tests.rs"]
mod launcher_column_tests;
