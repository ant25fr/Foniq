//! Dragging a track or group header in Arrange moves it, with the rest of
//! the selection: dropped between rows it takes that place, in the group
//! found there, and dropped on a group it joins it.

use foniq_core::id::TrackId;

use crate::domains::arrangement::{movable, ArrangementMsg};
use crate::message::HeaderDropTarget;
use crate::state::TrackPlace;
use crate::widgets::track_header::header_click;

use super::*;

/// A header held down, and where it would land if released now.
#[derive(Debug, Clone, Copy)]
pub(super) struct HeaderDrag {
    source: TrackId,
    target: Option<HeaderDropTarget>,
    /// The pointer left the pressed row, so this is no longer a click.
    travelled: bool,
}

impl App {
    pub(super) fn press_header(&mut self, track_id: TrackId) -> Task<Message> {
        self.dragged_header = Some(HeaderDrag {
            source: track_id,
            target: None,
            travelled: false,
        });
        let held = self.state.view.held_modifiers;
        // Pressing a selected header keeps the selection, to drag it whole.
        let selected = self.state.arrangement.selected_channels.contains(&track_id);
        if selected && held.is_empty() {
            return Task::none();
        }
        self.update(header_click(track_id, held))
    }

    pub(super) fn drag_header_over(&mut self, target: HeaderDropTarget) {
        if let Some(drag) = &mut self.dragged_header {
            drag.target = Some(target);
            drag.travelled |= target.row() != Some(drag.source);
        }
    }

    pub(super) fn drag_header_off(&mut self, row: Option<TrackId>) {
        if let Some(drag) = &mut self.dragged_header {
            // The next row may report itself before this one is left.
            if drag.target.is_some_and(|target| target.row() == row) {
                drag.target = None;
                drag.travelled = true;
            }
        }
    }

    /// Whether a header is being dragged, so rows follow the pointer.
    pub(super) fn dragging_header(&self) -> bool {
        self.dragged_header.is_some()
    }

    /// Whether the pointer has carried the held header off its own row.
    pub(super) fn header_drag_travelled(&self) -> bool {
        self.dragged_header.is_some_and(|drag| drag.travelled)
    }

    /// The place on `row` a release would move the dragged header to.
    pub(super) fn header_drop_on(&self, row: Option<TrackId>) -> Option<HeaderDropTarget> {
        let drag = self.dragged_header?;
        let target = drag.target.filter(|target| target.row() == row)?;
        self.header_move(drag.source, target).map(|_| target)
    }

    /// The edit dropping `source` on `target` makes, if it changes anything.
    fn header_move(&self, source: TrackId, target: HeaderDropTarget) -> Option<ArrangementMsg> {
        let project = &self.state.project_tracks;
        let selection = &self.state.arrangement.selected_channels;
        // A modified press may have taken the header out of the selection.
        if !selection.contains(&source) {
            return None;
        }
        let moving = movable(project, selection);
        match target {
            HeaderDropTarget::Place(place) => project
                .placement(&moving, place)
                .map(|_| ArrangementMsg::MoveSelectionTo(place)),
            HeaderDropTarget::Into(group) => {
                let around = project.ancestors(group);
                (!selection.contains(&group)
                    && moving.iter().any(|&id| {
                        !around.contains(&id)
                            && project
                                .sender(id)
                                .is_some_and(|channel| channel.output != Some(group))
                    }))
                .then_some(ArrangementMsg::AddSelectionToGroup(group))
            }
        }
    }

    pub(super) fn drop_header(&mut self) -> Task<Message> {
        let Some(drag) = self.dragged_header.take() else {
            return Task::none();
        };
        if let Some(edit) = drag
            .target
            .and_then(|target| self.header_move(drag.source, target))
        {
            return self.update(Message::Arrangement(edit));
        }
        // A click on one of several selected headers selects it alone.
        let selection = &self.state.arrangement.selected_channels;
        if !drag.travelled
            && self.state.view.held_modifiers.is_empty()
            && selection.len() > 1
            && selection.contains(&drag.source)
        {
            return self.update(Message::select_track(drag.source));
        }
        Task::none()
    }
}

/// Where a header held `y` down a track's row, `height` tall, would land.
pub(super) fn track_row_target(track: TrackId, y: f32, height: f32) -> HeaderDropTarget {
    HeaderDropTarget::Place(if y < height / 2.0 {
        TrackPlace::Before(track)
    } else {
        TrackPlace::After(track)
    })
}

/// As [`track_row_target`] for a group's row: its top edge goes above the
/// group, the rest of it inside.
pub(super) fn group_row_target(group: TrackId, y: f32, height: f32) -> HeaderDropTarget {
    if y < height / 4.0 {
        HeaderDropTarget::Place(TrackPlace::Before(group))
    } else {
        HeaderDropTarget::Into(group)
    }
}

#[cfg(test)]
#[path = "header_drag_tests.rs"]
mod tests;
