//! Copying a Clip with a mouse gesture: a drag places the copy, and a click
//! may put it right after the Clip.

use iced::Point;

use super::*;

type Update = (canvas::event::Status, Option<Message>);

impl TrackClipCanvas {
    /// Whether pressing `button` now copies a Clip, and if so whether a
    /// click duplicates it.
    pub(super) fn copy_gesture(
        &self,
        state: &ClipInteractionState,
        button: iced::mouse::Button,
    ) -> Option<bool> {
        self.copy_gestures
            .matching(button, state.modifiers, cfg!(target_os = "macos"))
    }

    /// Holds the Clip under a copy gesture of the right button, selecting it
    /// if it was not.
    pub(super) fn begin_right_copy(
        &self,
        state: &mut ClipInteractionState,
        pos: Point,
        selection: ArrangementSelection,
        origin: ClipSpan,
        duplicate_on_click: bool,
    ) -> Update {
        let (ArrangementSelection::AudioClip { clip_id, .. }
        | ArrangementSelection::NoteClip { clip_id, .. }) = selection;
        state.double_click.clear();
        state.drag = Some(ClipDragAction::MoveClip {
            undo_gesture: UndoGestureId::new(),
            clip_id,
            start_local_x: pos.x,
            start_scroll_beats: self.scroll_offset_beats,
            origin,
            start_y: pos.y,
            collapse_to: None,
            copy: true,
            button: iced::mouse::Button::Right,
            duplicate_on_click,
            phase: DragPhase::Pending,
        });
        let select = (!self.selected_clips.contains(&clip_id)).then_some(Message::Arrangement(
            ArrangementMsg::SelectArrangementClip {
                selection,
                shift_held: false,
            },
        ));
        (canvas::event::Status::Captured, select)
    }
}

/// What letting go of the right button does with a held copy.
pub(super) fn right_copy_release(drag: &ClipDragAction) -> Option<Message> {
    let ClipDragAction::MoveClip {
        undo_gesture,
        clip_id,
        duplicate_on_click,
        phase,
        ..
    } = drag
    else {
        return None;
    };
    match phase {
        DragPhase::Pending => duplicate_on_click
            .then_some(Message::Arrangement(ArrangementMsg::DuplicateSelectedClip)),
        DragPhase::Dragging => Some(
            Message::Arrangement(ArrangementMsg::DropClips { anchor: *clip_id })
                .in_undo_gesture(*undo_gesture),
        ),
    }
}
