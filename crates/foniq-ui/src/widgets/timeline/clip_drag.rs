//! Pointer gestures that can own the per-track Clip canvas.

use crate::state::{ArrangementSelection, ClipEdge, ClipSpan, UndoGestureId};
use crate::widgets::drag_phase::DragPhase;
use foniq_core::id::ClipId;

use super::fade_drag::{CrossfadeCurveDrag, FadeClipDrag, FadeCurveDrag, GainDrag};
use super::stretch_handle::StretchDrag;

#[derive(Debug, Clone)]
pub enum ClipDragAction {
    MoveClip {
        undo_gesture: UndoGestureId,
        clip_id: ClipId,
        start_local_x: f32,
        start_scroll_beats: f64,
        origin: ClipSpan,
        start_y: f32,
        /// Set when the press landed on an already-selected Clip: the
        /// selection stays for a group drag, and a click without a drag
        /// narrows it to this Clip on release.
        collapse_to: Option<ArrangementSelection>,
        /// A copy gesture: the Clips stay where they were and copies travel.
        copy: bool,
        /// The button that began it, which also ends it.
        button: iced::mouse::Button,
        /// A click without a drag duplicates the Clip after itself.
        duplicate_on_click: bool,
        /// Pending until the pointer travels past the click slop, so a
        /// shaky click never moves the Clip.
        phase: DragPhase,
    },
    ResizeClip {
        undo_gesture: UndoGestureId,
        anchor: ArrangementSelection,
        edge: ClipEdge,
        origin: ClipSpan,
        start_local_x: f32,
        /// Pending until the pointer travels past the click slop, so a
        /// shaky click never changes the Clip's length.
        phase: DragPhase,
    },
    StretchClip(StretchDrag),
    ClipGain(GainDrag),
    FadeClip(FadeClipDrag),
    FadeCurve(FadeCurveDrag),
    CrossfadeCurve(CrossfadeCurveDrag),
    PendingSeek {
        beat: f64,
        start_x: f32,
        anchor_column_y: f32,
    },
    RegionSelect {
        anchor_beat: f64,
        anchor_column_y: f32,
    },
    PanViewport {
        start_local_x: f32,
        start_scroll_beats: f64,
    },
}
