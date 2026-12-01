//! Automation Clips on a lane: a bar along the top of each. Shift-drag along
//! the top of the lane makes one, dragging a bar moves it (with Ctrl, or Cmd
//! on macOS, a copy), dragging its right end repeats it, and a right-click
//! on it deletes it.

use iced::widget::canvas;
use iced::{mouse, Color, Point, Size};

use super::*;

/// Height of a Clip's bar.
pub(super) const BAR_H: f32 = 9.0;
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
                Some((captured, None))
            }
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                let (index, _) = self.clip_bar_at(pos)?;
                Some((
                    captured,
                    Some(self.clip_message(ClipEdit::Delete { index })),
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

    /// Each Clip's bar and passes, and where the one in hand would go.
    pub(super) fn draw_clips(&self, frame: &mut canvas::Frame, drag: Option<ClipDrag>, size: Size) {
        let mut span = |start: f64, length: f64, cycle: f64, alpha: f32| {
            let left = self.beat_to_x(start);
            let right = self.beat_to_x(start + length);
            if right < 0.0 || left > size.width {
                return;
            }
            let tint = |a: f32| Color {
                a: a * alpha,
                ..self.color
            };
            frame.fill_rectangle(
                Point::new(left, 0.0),
                Size::new(right - left, size.height),
                tint(0.08),
            );
            frame.fill_rectangle(
                Point::new(left, 0.0),
                Size::new(right - left, BAR_H),
                tint(0.75),
            );
            frame.fill_rectangle(
                Point::new(right - 2.0, 0.0),
                Size::new(2.0, BAR_H),
                th::text(),
            );
            // A line where each repeat starts.
            let mut at = start + cycle;
            while cycle > 0.0 && at < start + length - 1e-6 {
                frame.fill_rectangle(
                    Point::new(self.beat_to_x(at), 0.0),
                    Size::new(1.0, size.height),
                    tint(0.6),
                );
                at += cycle;
            }
        };
        for clip in &self.clips {
            span(clip.start_beat, clip.length_beats, clip.cycle_beats, 1.0);
        }
        match drag {
            Some(ClipDrag::Make { from, to }) => {
                let length = (to - from).abs();
                span(from.min(to), length, length, 0.6);
            }
            Some(ClipDrag::Move { index, to, .. }) => {
                if let Some(clip) = self.clips.get(index) {
                    span(to, clip.length_beats, clip.cycle_beats, 0.5);
                }
            }
            Some(ClipDrag::Resize { index, length }) => {
                if let Some(clip) = self.clips.get(index) {
                    span(clip.start_beat, length, clip.cycle_beats, 0.5);
                }
            }
            None => {}
        }
    }
}

#[cfg(test)]
#[path = "automation_lane_clips_tests.rs"]
mod tests;
