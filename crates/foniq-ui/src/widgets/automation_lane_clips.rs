//! Automation Clips on a lane, drawn as MIDI clips are: a title bar in the
//! track's colour over a see-through body, a tick where each pass repeats.
//! Shift-drag along the top of the lane makes one, dragging a bar moves it (with Ctrl, or Cmd
//! on macOS, a copy), dragging its right end repeats it, and a right-click
//! on it opens its menu (duplicate, copy to a track, delete).

use iced::widget::canvas;
use iced::{mouse, Color, Point, Size};

use super::*;

/// Height of a Clip's title bar, which takes its gestures.
pub(super) const BAR_H: f32 = crate::widgets::timeline::CLIP_TITLE_HEIGHT;
/// Width of the end of a bar that lengthens its Clip.
const END_W: f32 = 7.0;

/// A Clip gesture under way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ClipDrag {
    Make {
        from: f64,
        to: f64,
    },
    Move {
        index: usize,
        /// How far into the Clip it was taken.
        held: f64,
        to: f64,
        copy: bool,
    },
    Resize {
        index: usize,
        length: f64,
    },
}

impl AutomationLaneWidget {
    /// The Clip whose bar is under `pos`, and whether at its end.
    fn clip_bar_at(&self, pos: Point) -> Option<(usize, bool)> {
        if pos.y > BAR_H {
            return None;
        }
        self.clips.iter().enumerate().find_map(|(index, clip)| {
            let (left, right) = (
                self.beat_to_x(clip.start_beat),
                self.beat_to_x(clip.end_beat()),
            );
            (left..=right)
                .contains(&pos.x)
                .then_some((index, pos.x >= right - END_W))
        })
    }

    /// The messages and state changes of the Clip gestures; `None` leaves the
    /// event to the points.
    pub(super) fn clip_event(
        &self,
        state: &mut LaneInteraction,
        event: &canvas::Event,
        pos: Point,
    ) -> Option<(canvas::event::Status, Option<Message>)> {
        let captured = canvas::event::Status::Captured;
        // A point at the top of the lane lies over a bar: it comes first.
        let pressed = matches!(event, canvas::Event::Mouse(mouse::Event::ButtonPressed(_)));
        if pressed && self.hit_point(pos, self.height).is_some() {
            return None;
        }
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let beat = self.x_to_beat(pos.x);
                if let Some((index, at_end)) = self.clip_bar_at(pos) {
                    let clip = self.clips[index];
                    state.clip_drag = Some(if at_end {
                        ClipDrag::Resize {
                            index,
                            length: clip.length_beats,
                        }
                    } else {
                        ClipDrag::Move {
                            index,
                            held: beat - clip.start_beat,
                            to: clip.start_beat,
                            copy: state.command,
                        }
                    });
                } else if state.shift && pos.y <= BAR_H * 2.0 {
                    // Shift makes the Clip here, so it snaps as usual.
                    let from = self.grid.snap_beat(beat, self.pixels_per_beat()).max(0.0);
                    state.clip_drag = Some(ClipDrag::Make { from, to: from });
                } else {
                    return None;
                }
                state.double_click.clear();
                // The Clip taken is the one Command+D duplicates.
                let picked = self.clip_bar_at(pos).map(|(index, _)| {
                    Message::Automation(AutomationMsg::PickClip {
                        track_id: self.track_id,
                        lane_id: self.lane_id,
                        index,
                    })
                });
                Some((captured, picked))
            }
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                let (index, _) = self.clip_bar_at(pos)?;
                // The menu offers what a right-click used to do alone.
                Some((
                    captured,
                    Some(Message::View(
                        crate::domains::view::ViewMsg::ShowContextMenu {
                            x: crate::domains::view::AT_POINTER,
                            y: crate::domains::view::AT_POINTER,
                            target: crate::state::ContextMenuTarget::AutomationClip {
                                track_id: self.track_id,
                                lane_id: self.lane_id,
                                index,
                            },
                        },
                    )),
                ))
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let drag = state.clip_drag?;
                let beat = self.x_to_beat(pos.x);
                let snapped =
                    |beat: f64| self.grid.snap_beat(beat, self.pixels_per_beat()).max(0.0);
                state.clip_drag = Some(match drag {
                    ClipDrag::Make { from, .. } => ClipDrag::Make {
                        from,
                        to: snapped(beat),
                    },
                    ClipDrag::Move {
                        index, held, copy, ..
                    } => ClipDrag::Move {
                        index,
                        held,
                        to: snapped(beat - held),
                        copy,
                    },
                    ClipDrag::Resize { index, length } => ClipDrag::Resize {
                        index,
                        length: self.clips.get(index).map_or(length, |clip| {
                            (snapped(beat) - clip.start_beat).max(clip.cycle_beats)
                        }),
                    },
                });
                Some((captured, None))
            }
            _ => None,
        }
    }

    fn clip_message(&self, edit: ClipEdit) -> Message {
        Message::Automation(AutomationMsg::Clip {
            track_id: self.track_id,
            lane_id: self.lane_id,
            edit,
        })
    }

    /// The edit a released gesture makes, or none when nothing changed.
    pub(super) fn clip_released(&self, drag: ClipDrag) -> Option<Message> {
        let edit = match drag {
            ClipDrag::Make { from, to } => {
                let (start_beat, end_beat) = (from.min(to), from.max(to));
                (end_beat > start_beat).then_some(ClipEdit::Make {
                    start_beat,
                    end_beat,
                })
            }
            ClipDrag::Move {
                index, to, copy, ..
            } => self
                .clips
                .get(index)
                .filter(|clip| (clip.start_beat - to).abs() > 1e-6)
                .map(|_| ClipEdit::Move {
                    index,
                    start_beat: to,
                    copy,
                }),
            ClipDrag::Resize { index, length } => self
                .clips
                .get(index)
                .filter(|clip| (clip.length_beats - length).abs() > 1e-6)
                .map(|_| ClipEdit::Resize {
                    index,
                    length_beats: length,
                }),
        }?;
        Some(self.clip_message(edit))
    }

    /// Each Clip as a MIDI clip is drawn, and where the one in hand would go.
    pub(super) fn draw_clips(&self, frame: &mut canvas::Frame, drag: Option<ClipDrag>, size: Size) {
        use crate::widgets::timeline::clip_colors::clip_colors;
        use crate::widgets::timeline::clip_frame::{
            clip_box, draw_clip_back, draw_clip_front, LoopPasses,
        };
        let held = match drag {
            Some(
                ClipDrag::Move {
                    index, copy: false, ..
                }
                | ClipDrag::Resize { index, .. },
            ) => Some(index),
            _ => None,
        };
        let mut clip = |start: f64, length: f64, cycle: f64, faint: bool| {
            let left = self.beat_to_x(start);
            let right = self.beat_to_x(start + length);
            if right < 0.0 || left > size.width || right <= left {
                return;
            }
            let body = clip_box(left, 1.0, right - left, size.height - 2.0);
            let mut colors = clip_colors(self.color, false);
            if faint {
                colors.title = Color {
                    a: colors.title.a * 0.5,
                    ..colors.title
                };
                colors.body = Color {
                    a: colors.body.a * 0.5,
                    ..colors.body
                };
            }
            let repeats = cycle > 0.0 && length > cycle + 1e-6;
            let passes = repeats.then(|| LoopPasses {
                first_wrap_px: self.beat_to_x(start + cycle) - left,
                pass_px: self.beat_to_x(start + cycle) - left,
            });
            draw_clip_back(frame, body, &colors, passes, size.width);
            draw_clip_front(
                frame,
                body,
                &colors,
                &self.clip_title,
                repeats.then_some(crate::icons::REPEAT),
                size.width,
            );
        };
        for (index, automation) in self.clips.iter().enumerate() {
            // A clip being moved shows faint where it was.
            clip(
                automation.start_beat,
                automation.length_beats,
                automation.cycle_beats,
                held == Some(index),
            );
        }
        match drag {
            Some(ClipDrag::Make { from, to }) => {
                let length = (to - from).abs();
                clip(from.min(to), length, length, true);
            }
            Some(ClipDrag::Move { index, to, .. }) => {
                if let Some(held) = self.clips.get(index) {
                    clip(to, held.length_beats, held.cycle_beats, false);
                }
            }
            Some(ClipDrag::Resize { index, length }) => {
                if let Some(held) = self.clips.get(index) {
                    clip(held.start_beat, length, held.cycle_beats, false);
                }
            }
            None => {}
        }
    }
}

#[cfg(test)]
#[path = "automation_lane_clips_tests.rs"]
mod tests;
