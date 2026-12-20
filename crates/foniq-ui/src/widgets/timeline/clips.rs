//! Per-track clip lane canvas: clip drawing, drag/resize/split
//! interaction, sample drop targets.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Renderer, Theme};

use crate::domains::arrangement::ArrangementMsg;
use crate::domains::browser::BrowserMsg;
use crate::domains::transport::TransportMsg;
use crate::domains::view::ViewMsg;
use crate::message::Message;
use crate::state::{
    ArrangementMarqueeRect, ArrangementSelection, AudioClipRotaryField, ClipDragPreview, ClipSpan,
    ContextMenuTarget, GridConfig, ProjectTrack, TrackTimelineContent, UndoGestureId,
};
use crate::timeline_geometry::TimelineGeometry;
use crate::timeline_snap::{SnapContext, SnapTargets};
use crate::widgets::double_click::DoubleClick;
use crate::widgets::drag_phase::{past_click_slop, DragPhase, CLICK_SLOP_PX};
use crate::widgets::local_drag::LocalDrag;
use crate::widgets::timeline::marquee;
use foniq_core::id::{ClipId, TrackId};

use super::clip_drag::ClipDragAction;
use super::lane_layers::StaticLayer;
use super::lane_timing;
use super::note_summary::note_clip_summary;
use super::*;

mod copy_drag;
mod drag_steps;
mod hit_test;

use copy_drag::right_copy_release;
use hit_test::ClipHit;

/// Vertical travel before a clip drag may change lane. Without it a
/// horizontal drag near a row boundary would flicker between tracks.
const CROSS_TRACK_MIN_PX: f32 = 20.0;

/// Max delay between two left-presses on an empty lane for them to count
/// as one double-click (which drops a new pattern at that beat).
const DOUBLE_CLICK_WINDOW: Duration = Duration::from_millis(300);

/// Interaction state for clip canvas.
#[derive(Debug, Default)]
pub struct ClipInteractionState {
    pub drag: Option<ClipDragAction>,
    pub shift_held: bool,
    /// Every modifier held, which the copy gestures are matched against.
    pub modifiers: iced::keyboard::Modifiers,
    /// Quick second press on an empty lane: drops a new pattern there.
    pub double_click: DoubleClick,
    /// Bypasses all snapping, read live through drags, as Alt does in
    /// Ableton.
    pub alt_held: bool,
    pub(super) static_layer: StaticLayer,
}

/// Canvas for ONE track's clip area (waveforms, borders, names, playhead overlay).
pub struct TrackClipCanvas {
    pub track_id: TrackId,
    pub track_ids: Vec<TrackId>,
    /// True vertical layout of every row in this column, so a rubber-band
    /// spans lanes correctly even with automation lanes expanded. Empty
    /// when the surface has not opted into box selection.
    pub row_spans: Vec<TrackRowSpan>,
    /// Live rubber-band, shared by every lane so each draws its own slice
    /// of one continuous box.
    pub marquee: Option<ArrangementMarqueeRect>,
    pub selected_clips: HashSet<ClipId>,
    pub clips: Vec<TimelineClip>,
    pub crossfades: Vec<TimelineCrossfade>,
    pub note_clips: Vec<TimelineNoteClip>,
    /// Transient Section Record visualization. It is deliberately excluded
    /// from hit testing and edit messages.
    pub recording_preview: Option<TimelineNoteClip>,
    /// Transient Audio Track Recording waveform. Like Section Record, it is
    /// display-only until Stop commits one canonical Clip.
    pub audio_recording_preview: Option<TimelineClip>,
    /// Primary edit cursor (or Arrange's shared transport/edit cursor).
    pub playhead_beats: f64,
    pub zoom_level: f32,
    pub grid: GridConfig,
    pub scroll_offset_beats: f64,
    pub total_beats: f64,
    pub sample_rate: u32,
    pub bpm: f64,
    /// The time signatures the grid follows.
    pub meter: foniq_core::meter::MeterMap,
    pub selected: bool,
    pub track_color: Color,
    pub muted: bool,
    pub is_instrument: bool,
    pub loop_enabled: bool,
    pub loop_start_beats: f64,
    pub loop_end_beats: f64,
    pub time_selection_active: bool,
    pub selection_start_beats: f64,
    pub selection_end_beats: f64,
    /// Track the selection originated on. `None` means arrangement-wide
    /// (selection was drawn on the ruler); `Some` means show it only on
    /// that lane.
    pub time_selection_track: Option<TrackId>,
    /// True while a sample is being drag-dropped from the browser.
    /// Controls whether mouse-up on this lane emits `DropSampleOnArrangement`.
    pub sample_drop_active: bool,
    /// Why this lane turns the Browser drag away, which a release reports.
    pub sample_drop_refusal: Option<String>,
    /// Clip edges and markers on every lane that drags and clicks lock onto.
    pub snap_targets: Arc<SnapTargets>,
    /// The Clip drag in flight on this lane's timeline, whichever lane it
    /// began on.
    pub clip_drag: Option<ClipDragPreview>,
    /// The zone a Browser drag hovering this lane marks.
    pub drop_zone: Option<crate::domains::drop_zone::DropZone>,
    /// The Clip a Browser drag would land on this lane.
    pub drop_ghost: Option<super::LaneGhost>,
    /// Wheel-zoom bindings (rebindable, Ctrl+Wheel by default) plus the
    /// modifiers currently held: a matching wheel turn zooms around the
    /// cursor, as Shift+wheel already does.
    pub wheel_zoom: crate::shortcuts::WheelZoom,
    /// The mouse gestures that copy a Clip.
    pub copy_gestures: crate::shortcuts::CopyGestures,
}

#[path = "clips/reading.rs"]
mod reading;



impl TrackClipCanvas {
    fn clip_gain_message(&self, clip_id: ClipId, db: f32) -> Message {
        Message::Arrangement(ArrangementMsg::SetAudioClipRotaryValue {
            track_id: self.track_id,
            clip_id,
            field: AudioClipRotaryField::Gain,
            value: db,
        })
    }
}

impl canvas::Program<Message> for TrackClipCanvas {
    type State = ClipInteractionState;

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let timing = lane_timing::start();
        let stretching = match &state.drag {
            Some(ClipDragAction::StretchClip(drag)) => Some(drag),
            _ => None,
        };
        let geometry = self.draw_impl(&state.static_layer, renderer, bounds, cursor, stretching);
        lane_timing::finish(timing, lane_timing::Phase::Draw);
        geometry
    }
    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if let Some(ref drag) = state.drag {
            return match drag {
                ClipDragAction::MoveClip { .. } => mouse::Interaction::Grabbing,
                ClipDragAction::ResizeClip { .. } | ClipDragAction::StretchClip(_) => {
                    mouse::Interaction::ResizingHorizontally
                }
                ClipDragAction::FadeClip(_) => mouse::Interaction::ResizingHorizontally,
                ClipDragAction::FadeCurve(_) | ClipDragAction::ClipGain(_) => {
                    mouse::Interaction::ResizingVertically
                }
                ClipDragAction::CrossfadeCurve(_) => mouse::Interaction::ResizingVertically,
                ClipDragAction::RegionSelect { .. } => mouse::Interaction::Crosshair,
                ClipDragAction::PendingSeek { .. } => mouse::Interaction::Text,
                ClipDragAction::PanViewport { .. } => mouse::Interaction::Grabbing,
            };
        }

        if let Some(pos) = cursor.position_in(bounds) {
            if self.stretch_handle_hit(pos, bounds.height).is_some() {
                return mouse::Interaction::ResizingHorizontally;
            }
            if let Some(control) = self.fade_control_hit(pos, bounds.height) {
                return match control {
                    fade_drag::FadeControlDrag::Length(_) => {
                        mouse::Interaction::ResizingHorizontally
                    }
                    fade_drag::FadeControlDrag::Gain(_)
                    | fade_drag::FadeControlDrag::Curve(_)
                    | fade_drag::FadeControlDrag::CrossfadeCurve(_) => {
                        mouse::Interaction::ResizingVertically
                    }
                };
            }
            if let Some(hit) = self.hit_test(pos.x) {
                let in_title_bar = pos.y < CLIP_Y + CLIP_TITLE_HEIGHT;
                if hit.edge.is_some() {
                    return mouse::Interaction::ResizingHorizontally;
                }
                if in_title_bar {
                    return mouse::Interaction::Grab;
                }
            }
            // A click on a clip body or an empty lane seeks and a drag
            // selects time, so both show the same I-beam.
            return mouse::Interaction::Text;
        }

        mouse::Interaction::default()
    }

    fn update(
        &self,
        state: &mut Self::State,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        let track_id = self.track_id;

        match event {
            // -- Middle drag: pan the timeline without changing selection --
            canvas::Event::Mouse(iced::mouse::Event::ButtonPressed(
                iced::mouse::Button::Middle,
            )) => {
                if let Some(pos) = cursor.position_in(bounds) {
                    state.drag = Some(ClipDragAction::PanViewport {
                        start_local_x: pos.x,
                        start_scroll_beats: self.scroll_offset_beats,
                    });
                    return (canvas::event::Status::Captured, None);
                }
            }

            // -- Left click: select clip, start drag, or seek --
            // Clip zones (Ableton-style):
            //   Either edge, full height: resize from that edge
            //   Title bar (top ~18px):    move
            //   Body (below title):       seek / region-select
            canvas::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)) => {
                if matches!(
                    state.drag,
                    Some(ClipDragAction::MoveClip {
                        button: iced::mouse::Button::Right,
                        ..
                    })
                ) {
                    return (canvas::event::Status::Captured, None);
                }
                if let Some(pos) = cursor.position_in(bounds) {
                    if let Some(drag) = self.stretch_handle_hit(pos, bounds.height) {
                        state.double_click.clear();
                        let selection = ArrangementSelection::AudioClip {
                            track_id,
                            clip_id: drag.clip_id,
                        };
                        let select = (!self.selected_clips.contains(&drag.clip_id)).then_some(
                            Message::Arrangement(ArrangementMsg::SelectArrangementClip {
                                selection,
                                shift_held: false,
                            }),
                        );
                        state.drag = Some(ClipDragAction::StretchClip(drag));
                        return (canvas::event::Status::Captured, select);
                    }
                    if let Some(control) = self.fade_control_hit(pos, bounds.height) {
                        // A double-click on the gain handle returns to 0 dB.
                        if let fade_drag::FadeControlDrag::Gain(drag) = &control {
                            if state.double_click.press(
                                Instant::now(),
                                pos,
                                DOUBLE_CLICK_WINDOW,
                                Some(CLICK_SLOP_PX),
                            ) {
                                state.double_click.clear();
                                state.drag = None;
                                let reset = (drag.current() != 0.0).then(|| {
                                    self.clip_gain_message(drag.clip_id, 0.0)
                                        .in_undo_gesture(drag.undo_gesture)
                                });
                                return (canvas::event::Status::Captured, reset);
                            }
                        } else {
                            state.double_click.clear();
                        }
                        state.drag = Some(match control {
                            fade_drag::FadeControlDrag::Gain(drag) => {
                                ClipDragAction::ClipGain(drag)
                            }
                            fade_drag::FadeControlDrag::Length(drag) => {
                                ClipDragAction::FadeClip(drag)
                            }
                            fade_drag::FadeControlDrag::Curve(drag) => {
                                ClipDragAction::FadeCurve(drag)
                            }
                            fade_drag::FadeControlDrag::CrossfadeCurve(drag) => {
                                ClipDragAction::CrossfadeCurve(drag)
                            }
                        });
                        return (canvas::event::Status::Captured, None);
                    }
                    if let Some(ClipHit {
                        clip_id,
                        is_note_clip,
                        edge,
                        position_beats: pos_beats,
                        duration_beats: dur_beats,
                    }) = self.hit_test(pos.x)
                    {
                        // A second press on the clip opens its editor, even
                        // with the pane under Arrange hidden.
                        if edge.is_none()
                            && state.double_click.press(
                                Instant::now(),
                                pos,
                                DOUBLE_CLICK_WINDOW,
                                Some(CLICK_SLOP_PX),
                            )
                        {
                            state.double_click.clear();
                            state.drag = None;
                            let selection = if is_note_clip {
                                ArrangementSelection::NoteClip { track_id, clip_id }
                            } else {
                                ArrangementSelection::AudioClip { track_id, clip_id }
                            };
                            return (
                                canvas::event::Status::Captured,
                                Some(Message::Batch(vec![
                                    Message::Arrangement(ArrangementMsg::SelectArrangementClip {
                                        selection,
                                        shift_held: false,
                                    }),
                                    Message::View(crate::domains::view::ViewMsg::ShowClipEditor),
                                ])),
                            );
                        }
                        let in_title_bar = pos.y < CLIP_Y + CLIP_TITLE_HEIGHT;
                        let copy = self.copy_gesture(state, iced::mouse::Button::Left);
                        let grabbed = in_title_bar || edge.is_some() || copy.is_some();

                        // Build selection message
                        let selection = if is_note_clip {
                            ArrangementSelection::NoteClip { track_id, clip_id }
                        } else {
                            ArrangementSelection::AudioClip { track_id, clip_id }
                        };

                        let origin = ClipSpan {
                            start_beats: pos_beats,
                            length_beats: dur_beats,
                        };
                        if let Some(edge) = edge {
                            state.drag = Some(ClipDragAction::ResizeClip {
                                undo_gesture: UndoGestureId::new(),
                                anchor: selection,
                                edge,
                                origin,
                                start_local_x: pos.x,
                                phase: DragPhase::Pending,
                            });
                        } else if in_title_bar || copy.is_some() {
                            // Title bar → move clip; a copy gesture, anywhere
                            state.drag = Some(ClipDragAction::MoveClip {
                                undo_gesture: UndoGestureId::new(),
                                clip_id,
                                start_local_x: pos.x,
                                start_scroll_beats: self.scroll_offset_beats,
                                origin,
                                start_y: pos.y,
                                collapse_to: (self.selected_clips.contains(&clip_id)
                                    && !state.shift_held)
                                    .then_some(selection),
                                copy: copy.is_some(),
                                button: iced::mouse::Button::Left,
                                duplicate_on_click: copy == Some(true),
                                phase: DragPhase::Pending,
                            });
                        } else {
                            // Body → seek / region-select (like empty space)
                            let beat = self.x_to_beat(pos.x);
                            state.drag = Some(ClipDragAction::PendingSeek {
                                beat,
                                start_x: pos.x,
                                anchor_column_y: self.row_top() + pos.y,
                            });
                        }

                        return (
                            canvas::event::Status::Captured,
                            if grabbed
                                && self.selected_clips.contains(&clip_id)
                                && !state.shift_held
                            {
                                None
                            } else {
                                Some(Message::Arrangement(
                                    ArrangementMsg::SelectArrangementClip {
                                        selection,
                                        shift_held: state.shift_held,
                                    },
                                ))
                            },
                        );
                    }

                    // No clip hit. Start a PendingSeek (may become RegionSelect on drag).
                    // Also surface the track as the selection target so subsequent
                    // browser imports / dropdowns know which lane is "active".
                    if bounds.width > 0.0 {
                        let beat = self.geometry().x_to_beat(pos.x);
                        if state.double_click.press(
                            Instant::now(),
                            pos,
                            DOUBLE_CLICK_WINDOW,
                            Some(CLICK_SLOP_PX),
                        ) {
                            // Double-click on empty lane: drop a new one-bar
                            // pattern starting at the clicked beat.
                            state.double_click.clear();
                            state.drag = None;
                            return (
                                canvas::event::Status::Captured,
                                Some(Message::Arrangement(ArrangementMsg::CreateNoteClipAt {
                                    track_id,
                                    position_beats: self.snapped_beat(beat),
                                })),
                            );
                        }
                        state.drag = Some(ClipDragAction::PendingSeek {
                            beat,
                            start_x: pos.x,
                            anchor_column_y: self.row_top() + pos.y,
                        });
                        return (
                            canvas::event::Status::Captured,
                            Some(Message::select_track(track_id)),
                        );
                    }
                }
            }

            // -- Right-click: context menu --
            canvas::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Right)) => {
                // A drag underway keeps the pointer until it ends: taking it
                // over would leave its Clips never dropped.
                if state.drag.is_some() {
                    return (canvas::event::Status::Captured, None);
                }
                if let Some(pos) = cursor.position_in(bounds) {
                    // Inside a scrollable `bounds` is in the scrolled content: the
                    // menu opens where the window's pointer is.
                    let (screen_x, screen_y) = (
                        crate::domains::view::AT_POINTER,
                        crate::domains::view::AT_POINTER,
                    );

                    // Hit test for clip
                    if let Some(ClipHit {
                        clip_id,
                        is_note_clip,
                        position_beats,
                        duration_beats,
                        ..
                    }) = self.hit_test(pos.x)
                    {
                        // A copy gesture takes the place of the menu.
                        if let Some(duplicates) =
                            self.copy_gesture(state, iced::mouse::Button::Right)
                        {
                            let selection = if is_note_clip {
                                ArrangementSelection::NoteClip { track_id, clip_id }
                            } else {
                                ArrangementSelection::AudioClip { track_id, clip_id }
                            };
                            let origin = ClipSpan {
                                start_beats: position_beats,
                                length_beats: duration_beats,
                            };
                            return self
                                .begin_right_copy(state, pos, selection, origin, duplicates);
                        }
                        return (
                            canvas::event::Status::Captured,
                            Some(Message::View(ViewMsg::ShowContextMenu {
                                x: screen_x,
                                y: screen_y,
                                target: ContextMenuTarget::Clip {
                                    track_id,
                                    clip_id,
                                    is_note_clip,
                                },
                            })),
                        );
                    }

                    // No clip hit — check if within active time selection
                    if self.time_selection_active
                        && self.selection_end_beats > self.selection_start_beats
                    {
                        let beat = self.geometry().x_to_beat(pos.x);
                        if beat >= self.selection_start_beats && beat <= self.selection_end_beats {
                            return (
                                canvas::event::Status::Captured,
                                Some(Message::View(ViewMsg::ShowContextMenu {
                                    x: screen_x,
                                    y: screen_y,
                                    target: ContextMenuTarget::TimeSelection {
                                        start_beats: self.selection_start_beats,
                                        end_beats: self.selection_end_beats,
                                        track_id: Some(self.track_id),
                                    },
                                })),
                            );
                        }
                    }

                    // No clip, no time selection — show the lane's own menu
                    return (
                        canvas::event::Status::Captured,
                        Some(Message::View(ViewMsg::ShowContextMenu {
                            x: screen_x,
                            y: screen_y,
                            target: ContextMenuTarget::ArrangementLane { track_id },
                        })),
                    );
                }
            }

            // -- Drag: move, resize, or region select --
            canvas::Event::Mouse(iced::mouse::Event::CursorMoved { .. }) => {
                if let Some(drag) = &mut state.drag {
                    if let Some(local) = LocalDrag::unclamped().position(cursor, bounds) {
                        let local_x = local.x;
                        let geometry = self.geometry();

                        match drag {
                            ClipDragAction::PendingSeek {
                                beat: anchor,
                                start_x,
                                anchor_column_y,
                            } => {
                                let column_y = self.row_top() + local.y;
                                // Vertical travel promotes too: a drag
                                // straight down the lanes is a valid box.
                                if past_click_slop(
                                    Point::new(*start_x, *anchor_column_y),
                                    Point::new(local_x, column_y),
                                ) {
                                    state.double_click.clear();
                                    let anchor_snapped = self.snapped_beat(*anchor);
                                    let anchor_y = *anchor_column_y;
                                    state.drag = Some(ClipDragAction::RegionSelect {
                                        anchor_beat: anchor_snapped,
                                        anchor_column_y: anchor_y,
                                    });
                                    return (
                                        canvas::event::Status::Captured,
                                        Some(self.marquee_message(
                                            anchor_snapped,
                                            anchor_y,
                                            local_x,
                                            column_y,
                                            state.shift_held,
                                        )),
                                    );
                                }
                                return (canvas::event::Status::Captured, None);
                            }
                            ClipDragAction::RegionSelect {
                                anchor_beat,
                                anchor_column_y,
                            } => {
                                return (
                                    canvas::event::Status::Captured,
                                    Some(self.marquee_message(
                                        *anchor_beat,
                                        *anchor_column_y,
                                        local_x,
                                        self.row_top() + local.y,
                                        state.shift_held,
                                    )),
                                );
                            }
                            ClipDragAction::MoveClip { .. } => {
                                return (
                                    canvas::event::Status::Captured,
                                    self.move_step(state, local),
                                );
                            }
                            ClipDragAction::ResizeClip { .. } => {
                                return (
                                    canvas::event::Status::Captured,
                                    self.edge_step(state, local),
                                );
                            }
                            ClipDragAction::StretchClip(drag) => {
                                self.follow_stretch(drag, local_x, state.alt_held);
                                return (canvas::event::Status::Captured, None);
                            }
                            ClipDragAction::ClipGain(drag) => {
                                let edit = drag.drag_to(local.y, state.shift_held).map(|db| {
                                    self.clip_gain_message(drag.clip_id, db)
                                        .in_undo_gesture(drag.undo_gesture)
                                });
                                return (canvas::event::Status::Captured, edit);
                            }
                            ClipDragAction::FadeClip(drag) => {
                                let handle = self
                                    .snap_targets
                                    .fade_handle(
                                        self.x_to_beat(local_x),
                                        self.snap_context(state.alt_held),
                                    )
                                    .beat;
                                let edit = Message::Arrangement(ArrangementMsg::SetAudioClipFade {
                                    track_id,
                                    clip_id: drag.clip_id,
                                    edge: drag.edge,
                                    frames: drag.crossfade_frames(local_x).unwrap_or_else(|| {
                                        drag.frames_at_x(self.beat_to_x(handle))
                                    }),
                                })
                                .in_undo_gesture(drag.undo_gesture);
                                return (canvas::event::Status::Captured, Some(edit));
                            }
                            ClipDragAction::FadeCurve(drag) => {
                                let edit =
                                    Message::Arrangement(ArrangementMsg::SetAudioClipFadeCurve {
                                        track_id,
                                        clip_id: drag.clip_id,
                                        edge: drag.edge,
                                        curve: drag.curve_at_y(local.y),
                                    })
                                    .in_undo_gesture(drag.undo_gesture);
                                return (canvas::event::Status::Captured, Some(edit));
                            }
                            ClipDragAction::CrossfadeCurve(drag) => {
                                let edit = Message::Arrangement(
                                    ArrangementMsg::SetAudioClipCrossfadeCurve {
                                        track_id,
                                        outgoing_id: drag.outgoing_id,
                                        incoming_id: drag.incoming_id,
                                        curve: drag.curve_at_y(local.y),
                                    },
                                )
                                .in_undo_gesture(drag.undo_gesture);
                                return (canvas::event::Status::Captured, Some(edit));
                            }
                            ClipDragAction::PanViewport {
                                start_local_x,
                                start_scroll_beats,
                            } => {
                                let target_scroll = (*start_scroll_beats
                                    - geometry.beats_for_width(local_x - *start_local_x))
                                .max(0.0);
                                let delta = target_scroll - self.scroll_offset_beats;
                                return (
                                    canvas::event::Status::Captured,
                                    (delta.abs() > f64::EPSILON).then_some(Message::View(
                                        ViewMsg::ScrollArrangement(delta),
                                    )),
                                );
                            }
                        }
                    }
                }
            }

            canvas::Event::Mouse(iced::mouse::Event::ButtonReleased(
                iced::mouse::Button::Middle,
            )) => {
                if matches!(state.drag, Some(ClipDragAction::PanViewport { .. })) {
                    state.drag = None;
                    return (canvas::event::Status::Captured, None);
                }
            }

            canvas::Event::Mouse(iced::mouse::Event::ButtonReleased(
                iced::mouse::Button::Right,
            )) => {
                if let Some(
                    drag @ ClipDragAction::MoveClip {
                        button: iced::mouse::Button::Right,
                        ..
                    },
                ) = &state.drag
                {
                    let msg = right_copy_release(drag);
                    state.drag = None;
                    return (canvas::event::Status::Captured, msg);
                }
            }

            // -- Release: end drag or drop sample --
            canvas::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => {
                // Drag-and-drop from the sample browser wins over a local
                // drag: if a sample is being dragged and the cursor is
                // inside this lane on release, emit a drop message.
                if self.sample_drop_active {
                    if let Some(pos) = cursor.position_in(bounds) {
                        if let Some(refusal) = &self.sample_drop_refusal {
                            state.drag = None;
                            return (
                                canvas::event::Status::Captured,
                                Some(Message::Browser(BrowserMsg::CancelDrag(refusal.clone()))),
                            );
                        }
                        // Snap the drop position to the nearest beat so it
                        // matches the indicator drawn in `draw`.
                        let beat = self.snapped_beat(self.x_to_beat(pos.x).max(0.0));
                        let spb = self.spb();
                        let position_samples = if spb > 0.0 { (beat * spb) as u64 } else { 0 };
                        state.drag = None;
                        return (
                            canvas::event::Status::Captured,
                            Some(Message::DropSampleOnArrangement {
                                track_id,
                                position_samples,
                            }),
                        );
                    }
                }

                if let Some(ref drag) = state.drag {
                    // A drag begun with the right button ends with it.
                    if matches!(
                        drag,
                        ClipDragAction::MoveClip {
                            button: iced::mouse::Button::Right,
                            ..
                        }
                    ) {
                        return (canvas::event::Status::Ignored, None);
                    }
                    let msg = match drag {
                        ClipDragAction::StretchClip(drag) => self.stretch_message(drag),
                        ClipDragAction::MoveClip {
                            duplicate_on_click: true,
                            phase: DragPhase::Pending,
                            ..
                        } => Some(Message::Arrangement(ArrangementMsg::DuplicateSelectedClip)),
                        ClipDragAction::PendingSeek { beat, .. } => {
                            // Short click → seek + clear selection
                            let beat = self
                                .snap_targets
                                .click(*beat, self.snap_context(state.alt_held))
                                .beat;
                            Some(Message::Transport(TransportMsg::SeekToBeat(beat)))
                        }
                        ClipDragAction::RegionSelect { .. } => {
                            // Drops the box; the clip selection it produced
                            // and the time range it set both stay.
                            Some(Message::Arrangement(ArrangementMsg::EndMarqueeSelect))
                        }
                        ClipDragAction::MoveClip {
                            collapse_to: Some(selection),
                            phase: DragPhase::Pending,
                            ..
                        } => Some(Message::Arrangement(
                            ArrangementMsg::SelectArrangementClip {
                                selection: *selection,
                                shift_held: false,
                            },
                        )),
                        ClipDragAction::MoveClip {
                            undo_gesture,
                            clip_id,
                            phase: DragPhase::Dragging,
                            ..
                        }
                        | ClipDragAction::ResizeClip {
                            undo_gesture,
                            anchor:
                                ArrangementSelection::AudioClip { clip_id, .. }
                                | ArrangementSelection::NoteClip { clip_id, .. },
                            phase: DragPhase::Dragging,
                            ..
                        } => Some(
                            Message::Arrangement(ArrangementMsg::DropClips { anchor: *clip_id })
                                .in_undo_gesture(*undo_gesture),
                        ),
                        _ => None,
                    };
                    state.drag = None;
                    return (canvas::event::Status::Captured, msg);
                }
            }

            // -- Wheel: tracks scroll / Shift: pan or zoom / bound: zoom --
            canvas::Event::Mouse(iced::mouse::Event::WheelScrolled { delta }) => {
                if cursor.is_over(bounds) {
                    let (dx, dy) = crate::timeline_geometry::wheel_delta_pixels(delta);
                    // Horizontal scroll for panning
                    if dx.abs() > dy.abs() {
                        return (
                            canvas::event::Status::Captured,
                            Some(Message::View(ViewMsg::ScrollArrangement(
                                -self.geometry().beats_for_width(dx),
                            ))),
                        );
                    }
                    // The bound wheel combo zooms
                    let zoom_bound = self.wheel_zoom.matches(dy > 0.0, cfg!(target_os = "macos"));
                    if dy.abs() > 0.0 && zoom_bound {
                        let anchor_x = cursor
                            .position_in(bounds)
                            .map(|position| position.x)
                            .unwrap_or(bounds.width / 2.0);
                        return (
                            canvas::event::Status::Captured,
                            Some(Message::View(ViewMsg::ZoomAround {
                                factor: crate::timeline_geometry::zoom_factor_from_pixels(dy),
                                anchor_x,
                            })),
                        );
                    }
                    // Shift pans along the timeline; the plain wheel is the
                    // track list's
                    if dy.abs() > 0.0 && state.shift_held {
                        return (
                            canvas::event::Status::Captured,
                            Some(Message::View(ViewMsg::ScrollArrangement(
                                -self.geometry().beats_for_width(dy),
                            ))),
                        );
                    }
                }
            }

            // Clip edit keys (Delete, Command+D/E/J/T) belong to the global
            // keyboard handler. This canvas exists once per lane, so a key
            // handled here would run its edit once per lane, and a Delete
            // bound here raced the piano roll's and deleted the clip while a
            // note was selected.

            // Escape cancels the drag this lane holds, and the lane captures
            // it so it does nothing else (docs/PATTERNS.md, Undo).
            canvas::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                ..
            }) => {
                let gesture = match state.drag.take() {
                    Some(
                        ClipDragAction::MoveClip { undo_gesture, .. }
                        | ClipDragAction::ResizeClip { undo_gesture, .. },
                    ) => undo_gesture,
                    Some(ClipDragAction::ClipGain(drag)) => drag.undo_gesture,
                    Some(ClipDragAction::FadeClip(drag)) => drag.undo_gesture,
                    Some(ClipDragAction::FadeCurve(drag)) => drag.undo_gesture,
                    Some(ClipDragAction::CrossfadeCurve(drag)) => drag.undo_gesture,
                    // Nothing was sent yet: letting go of it is enough.
                    Some(ClipDragAction::StretchClip(_)) => {
                        return (canvas::event::Status::Captured, None);
                    }
                    other => {
                        state.drag = other;
                        return (canvas::event::Status::Ignored, None);
                    }
                };
                return (
                    canvas::event::Status::Captured,
                    Some(Message::CancelUndoGesture(gesture)),
                );
            }

            // -- Track shift key state for multi-select --
            canvas::Event::Keyboard(iced::keyboard::Event::ModifiersChanged(modifiers)) => {
                state.alt_held = modifiers.alt();
                state.shift_held = modifiers.shift();
                state.modifiers = modifiers;
            }

            _ => {}
        }

        (canvas::event::Status::Ignored, None)
    }
}

// ── Arrangement Minimap ──
