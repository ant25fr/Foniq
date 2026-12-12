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
    /// The end of a list the pointer is at: -1 the top, 1 the bottom, of the
    /// track list; -2 and 2 of the returns and master under it.
    edge: i8,
}

/// How tall the strips at the ends of the track list are, and how far the
/// list scrolls each tick of the interface.
const LIST_EDGE: f32 = 32.0;
const LIST_STEP: f32 = 14.0;

/// The edge value of the lower list's ends, and how tall their strips are:
/// that list is short.
const FOOTER: i8 = 2;
const FOOTER_EDGE: f32 = 14.0;

/// The scroll of Arrange's returns, groups and master.
pub(super) fn channel_footer_scroll_id() -> iced::widget::scrollable::Id {
    iced::widget::scrollable::Id::new("arrange-channels")
}

/// The list a held header scrolls, and which way.
fn scrolled_by_edge(edge: i8) -> (bool, f32) {
    (edge.abs() == FOOTER, f32::from(edge.signum()) * LIST_STEP)
}

/// The scroll of Arrange's track list.
pub(super) fn track_list_scroll_id() -> iced::widget::scrollable::Id {
    iced::widget::scrollable::Id::new("arrange-tracks")
}

impl App {
    pub(super) fn press_header(&mut self, track_id: TrackId) -> Task<Message> {
        self.dragged_header = Some(HeaderDrag {
            source: track_id,
            target: None,
            travelled: false,
            edge: 0,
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

    /// The pointer came to an end of the list, or left it (0).
    pub(super) fn drag_header_to_edge(&mut self, edge: i8) {
        if let Some(drag) = &mut self.dragged_header {
            drag.edge = edge.clamp(-FOOTER, FOOTER);
        }
    }

    /// Scrolls the list under a header held at one of its ends. A still
    /// pointer sends no events, so the tick asks.
    pub(super) fn scroll_dragged_header(&self) -> Task<Message> {
        match self.dragged_header {
            Some(drag) if drag.travelled && drag.edge != 0 => {
                let (footer, y) = scrolled_by_edge(drag.edge);
                iced::widget::scrollable::scroll_by(
                    if footer {
                        channel_footer_scroll_id()
                    } else {
                        track_list_scroll_id()
                    },
                    iced::widget::scrollable::AbsoluteOffset { x: 0.0, y },
                )
            }
            _ => Task::none(),
        }
    }

    /// `list` with a strip at each end that notices a held header.
    pub(super) fn with_list_edges<'a>(
        &self,
        list: iced::Element<'a, Message>,
        footer: bool,
    ) -> iced::Element<'a, Message> {
        use iced::widget::{column, mouse_area, vertical_space, Space};
        use iced::Length;

        let (scale, height) = if footer {
            (FOOTER, FOOTER_EDGE)
        } else {
            (1, LIST_EDGE)
        };
        let strip = |edge: i8| {
            let edge = edge * scale;
            mouse_area(Space::new(Length::Fill, Length::Fixed(height)))
                .on_enter(Message::HeaderAtEdge(edge))
                .on_exit(Message::HeaderAtEdge(0))
        };
        // Always stacked, so that the list keeps its scroll when a drag
        // starts; the strips are there only during one.
        let strips: iced::Element<'a, Message> = if self.dragging_header() {
            column![strip(-1), vertical_space(), strip(1)].into()
        } else {
            Space::new(0, 0).into()
        };
        iced::widget::stack![list, strips].into()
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
