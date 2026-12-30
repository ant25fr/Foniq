//! The step sequencer's grid: a row per pitch, a cell per step, and under
//! them one value of the selected row's steps. A press on a cell switches it,
//! a drag paints the same way, the right button erases, and a drag in the
//! lane draws its value step by step.

use std::ops::Range;

use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::MidiNote;

use crate::domains::piano_roll::steps::{
    notes_in_step, step_count, StepLane, StepMsg, MOST_OFFSET, PAGE_STEPS,
};
use crate::domains::piano_roll::PianoRollMsg;
use crate::message::Message;
use crate::state::{NoteLane, UndoGestureId};
use crate::theme;

/// The room left of the grid for the rows' names.
const LABEL_WIDTH: f32 = 84.0;
const LANE_MOST_HEIGHT: f32 = 96.0;
const LANE_GAP: f32 = 6.0;
/// The thinnest a row is drawn: past what fits, the wheel scrolls them.
const MIN_ROW_HEIGHT: f32 = 16.0;
/// Letters of a row's name that fit left of the grid.
const LABEL_LETTERS: usize = 13;
/// The longest the Length lane draws, in steps.
const LANE_STEPS_LONG: f64 = 8.0;

pub struct StepGrid {
    pub track_id: TrackId,
    pub clip_id: ClipId,
    /// The rows from the top: a pitch and its name.
    pub rows: Vec<(u8, String)>,
    pub notes: Vec<MidiNote>,
    /// The clip content the steps cover.
    pub span: Range<f64>,
    pub step: f64,
    /// Quarter-note beats in a bar, for the bar lines.
    pub bar_beats: f64,
    pub page: usize,
    pub lane: StepLane,
    pub row: Option<u8>,
    /// The content beat playing; negative when none does.
    pub playhead: f64,
    pub color: Color,
    /// Rows the wheel has scrolled off under the grid.
    pub rows_below: usize,
}

#[derive(Debug, Clone, Copy)]
enum Drag {
    /// Switching cells the way the pressed one went.
    Paint {
        on: bool,
        gesture: UndoGestureId,
    },
    Lane {
        gesture: UndoGestureId,
    },
}

#[derive(Debug, Default)]
pub struct StepGridState {
    drag: Option<Drag>,
}

/// Where the parts of the grid sit in a canvas of `size`.
#[derive(Debug, Clone, Copy)]
struct Layout {
    cell: f32,
    row: f32,
    /// The rows in sight, and how many are under them out of how many can be.
    first_row: usize,
    shown_rows: usize,
    below: usize,
    most_below: usize,
    grid_height: f32,
    lane_top: f32,
    lane_height: f32,
}

/// What a step's left edge starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Bar,
    Beat,
    Step,
}

/// `name` cut to the column: canvas text is not clipped, and a sample's name
/// would run over the steps.
fn shortened(name: &str) -> String {
    if name.chars().count() <= LABEL_LETTERS {
        return name.to_string();
    }
    let kept: String = name.chars().take(LABEL_LETTERS - 1).collect();
    format!("{}…", kept.trim_end())
}

impl StepGrid {
    fn total_steps(&self) -> usize {
        step_count(&self.span, self.step)
    }

    /// The steps the page shows.
    fn page_steps(&self) -> Range<usize> {
        let total = self.total_steps();
        let first = (self.page * PAGE_STEPS).min(total.saturating_sub(1) / PAGE_STEPS * PAGE_STEPS);
        first..total.min(first + PAGE_STEPS)
    }

    fn layout(&self, size: Size) -> Layout {
        let columns = self.total_steps().clamp(1, PAGE_STEPS);
        let lane_height = (size.height * 0.3).min(LANE_MOST_HEIGHT);
        let grid_height = (size.height - lane_height - LANE_GAP).max(0.0);
        let shown_rows = self
            .rows
            .len()
            .min((grid_height / MIN_ROW_HEIGHT) as usize)
            .max(1);
        // The lowest rows until the wheel moves up.
        let most_below = self.rows.len().saturating_sub(shown_rows);
        let below = self.rows_below.min(most_below);
        Layout {
            cell: ((size.width - LABEL_WIDTH) / columns as f32).max(0.0),
            row: grid_height / shown_rows as f32,
            first_row: most_below - below,
            shown_rows,
            below,
            most_below,
            grid_height,
            lane_top: grid_height + LANE_GAP,
            lane_height,
        }
    }

    /// What the left edge of `step` starts.
    fn mark(&self, step: usize) -> Mark {
        let at = self.step_start(step);
        let on = |length: f64| {
            let turns = at / length;
            length > 0.0 && (turns - turns.round()).abs() < 1e-6
        };
        if on(self.bar_beats) {
            Mark::Bar
        } else if on(1.0) {
            Mark::Beat
        } else {
            Mark::Step
        }
    }

    fn step_start(&self, step: usize) -> f64 {
        self.span.start + step as f64 * self.step
    }

    fn step_at(&self, layout: Layout, x: f32) -> Option<usize> {
        if x < LABEL_WIDTH || layout.cell <= 0.0 {
            return None;
        }
        let steps = self.page_steps();
        let step = steps.start + ((x - LABEL_WIDTH) / layout.cell) as usize;
        steps.contains(&step).then_some(step)
    }

    fn row_at(&self, layout: Layout, y: f32) -> Option<u8> {
        if y < 0.0 || y >= layout.grid_height || layout.row <= 0.0 {
            return None;
        }
        self.rows
            .get(layout.first_row + (y / layout.row) as usize)
            .map(|(pitch, _)| *pitch)
    }

    fn note_at(&self, pitch: u8, step: usize) -> Option<usize> {
        notes_in_step(&self.notes, pitch, self.step_start(step), self.step)
            .first()
            .copied()
    }

    fn set_step(
        &self,
        pitch: u8,
        step: usize,
        on: bool,
        gesture: UndoGestureId,
    ) -> Option<Message> {
        if self.note_at(pitch, step).is_some() == on {
            return None;
        }
        Some(
            Message::PianoRoll(PianoRollMsg::SetStep {
                track_id: self.track_id,
                clip_id: self.clip_id,
                pitch,
                start_beat: self.step_start(step),
                step_beats: self.step,
                on,
            })
            .in_undo_gesture(gesture),
        )
    }

    /// The lane's bar for `note` in `step`, from 0 to 1.
    fn lane_value(&self, note: &MidiNote, step: usize) -> f64 {
        match self.lane {
            StepLane::Velocity => f64::from(note.velocity) / 127.0,
            StepLane::Offset => {
                (note.start_beat - self.step_start(step)) / self.step / (2.0 * MOST_OFFSET) + 0.5
            }
            StepLane::Length => note.duration_beats / self.step / LANE_STEPS_LONG,
            StepLane::Repeat => f64::from(NoteLane::Repeats.value(note)) / 8.0,
            StepLane::Chance => f64::from(NoteLane::Chance.value(note)) / 100.0,
        }
        .clamp(0.0, 1.0)
    }

    /// The edit drawing the lane at `value` (0 to 1) over `step`.
    fn lane_edit(&self, step: usize, value: f64, gesture: UndoGestureId) -> Option<Message> {
        // Every note the step holds takes the edit, not only the first.
        let held = notes_in_step(&self.notes, self.row?, self.step_start(step), self.step);
        let index = *held.first()?;
        let note = *self.notes.get(index)?;
        let (track_id, clip_id) = (self.track_id, self.clip_id);
        let edit = match self.lane {
            StepLane::Velocity => {
                let velocity = (value * 127.0).round().clamp(1.0, 127.0) as u8;
                let velocities: Vec<_> = held
                    .iter()
                    .filter(|&&index| self.notes[index].velocity != velocity)
                    .map(|&index| (index, velocity))
                    .collect();
                (!velocities.is_empty()).then_some(PianoRollMsg::SetNoteVelocities {
                    track_id,
                    clip_id,
                    velocities,
                })?
            }
            StepLane::Offset => {
                let offset = (value - 0.5) * 2.0 * MOST_OFFSET;
                // To a hundredth of a step, and never before the clip.
                let offset = (offset * 100.0).round() / 100.0;
                let origin = self.step_start(step);
                let drawn = (origin + offset * self.step).max(0.0);
                // The notes move together, keeping their spacing, and none
                // leaves the step for a neighbouring one.
                let earliest = (origin - MOST_OFFSET * self.step).max(0.0);
                let latest = origin + MOST_OFFSET * self.step;
                let (mut back, mut forward) = (f64::NEG_INFINITY, f64::INFINITY);
                for &held in &held {
                    back = back.max(earliest - self.notes[held].start_beat);
                    forward = forward.min(latest - self.notes[held].start_beat);
                }
                let shift = (drawn - note.start_beat).clamp(back.min(0.0), forward.max(0.0));
                let moves: Vec<_> = held
                    .iter()
                    .map(|&index| (index, self.notes[index]))
                    .map(|(index, note)| (index, note.start_beat + shift, note.pitch))
                    .collect();
                (shift != 0.0).then_some(PianoRollMsg::MoveNotesAbsolute {
                    track_id,
                    clip_id,
                    moves,
                })?
            }
            StepLane::Length => {
                // Quarter steps, stopping where the row's next note begins.
                let steps = (value * LANE_STEPS_LONG * 4.0).round().max(1.0) / 4.0;
                let durations: Vec<_> = held
                    .iter()
                    .filter_map(|&index| {
                        let note = self.notes[index];
                        let next = self
                            .notes
                            .iter()
                            .filter(|other| {
                                other.pitch == note.pitch
                                    && other.start_beat > note.start_beat + 1e-9
                            })
                            .map(|other| other.start_beat - note.start_beat)
                            .fold(f64::INFINITY, f64::min);
                        let duration = (steps * self.step).min(next);
                        (duration != note.duration_beats).then_some((index, duration))
                    })
                    .collect();
                (!durations.is_empty()).then_some(PianoRollMsg::SetNoteDurations {
                    track_id,
                    clip_id,
                    durations,
                })?
            }
            StepLane::Repeat | StepLane::Chance => {
                let lane = if self.lane == StepLane::Repeat {
                    NoteLane::Repeats
                } else {
                    NoteLane::Chance
                };
                let (low, high) = lane.range();
                let drawn = (value * f64::from(high)).round() as u8;
                let drawn = drawn.clamp(low, high);
                let values: Vec<_> = held
                    .iter()
                    .filter(|&&index| lane.value(&self.notes[index]) != drawn)
                    .map(|&index| (index, drawn))
                    .collect();
                (!values.is_empty()).then_some(PianoRollMsg::SetNoteLaneValues {
                    track_id,
                    clip_id,
                    lane,
                    values,
                })?
            }
        };
        Some(Message::PianoRoll(edit).in_undo_gesture(gesture))
    }

    fn lane_value_at(layout: Layout, y: f32) -> f64 {
        if layout.lane_height <= 0.0 {
            return 0.0;
        }
        f64::from(1.0 - (y - layout.lane_top) / layout.lane_height).clamp(0.0, 1.0)
    }

    fn label(frame: &mut canvas::Frame, content: &str, at: Point, color: Color) {
        frame.fill_text(canvas::Text {
            content: content.to_string(),
            position: at,
            color,
            size: iced::Pixels(10.0),
            vertical_alignment: iced::alignment::Vertical::Center,
            shaping: crate::typography::USER_TEXT_SHAPING,
            ..Default::default()
        });
    }
}

impl canvas::Program<Message> for StepGrid {
    type State = StepGridState;

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let layout = self.layout(bounds.size());
        let steps = self.page_steps();
        let playing = (self.playhead >= self.span.start && self.playhead < self.span.end)
            .then_some(((self.playhead - self.span.start) / self.step) as usize);
        // Every other beat is shaded, so the steps count at a glance.
        let ground = |step: usize| {
            if (self.step_start(step) + 1e-6).floor().rem_euclid(2.0) < 1.0 {
                theme::bg_elevated()
            } else {
                theme::bg_surface()
            }
        };
        let x_of = |step: usize| LABEL_WIDTH + (step - steps.start) as f32 * layout.cell;
        let gap = 1.0_f32.min(layout.cell / 4.0);

        let in_sight = self.rows.iter().skip(layout.first_row);
        for (index, (pitch, name)) in in_sight.take(layout.shown_rows).enumerate() {
            let y = index as f32 * layout.row;
            let selected = self.row == Some(*pitch);
            if selected {
                frame.fill_rectangle(
                    Point::new(0.0, y),
                    Size::new(LABEL_WIDTH - 4.0, (layout.row - 1.0).max(0.0)),
                    theme::bg_hover(),
                );
            }
            Self::label(
                &mut frame,
                &shortened(name),
                Point::new(4.0, y + layout.row / 2.0),
                if selected {
                    theme::text()
                } else {
                    theme::text_dim()
                },
            );
            for step in steps.clone() {
                let at = Point::new(x_of(step), y);
                let size = Size::new((layout.cell - gap).max(0.0), (layout.row - 1.0).max(0.0));
                frame.fill_rectangle(at, size, ground(step));
                if let Some(note) = self.note_at(*pitch, step).map(|index| self.notes[index]) {
                    // The colour tells how hard the note is struck.
                    frame.fill_rectangle(at, size, theme::velocity_color(note.velocity));
                }
            }
        }

        frame.fill_rectangle(
            Point::new(LABEL_WIDTH, layout.lane_top),
            Size::new((bounds.width - LABEL_WIDTH).max(0.0), layout.lane_height),
            theme::bg_dark(),
        );
        Self::label(
            &mut frame,
            self.lane.label(),
            Point::new(4.0, layout.lane_top + layout.lane_height / 2.0),
            theme::text_muted(),
        );
        if let Some(pitch) = self.row {
            for step in steps.clone() {
                let Some(note) = self.note_at(pitch, step).map(|index| self.notes[index]) else {
                    continue;
                };
                let height = (self.lane_value(&note, step) as f32 * layout.lane_height).max(2.0);
                frame.fill_rectangle(
                    Point::new(x_of(step), layout.lane_top + layout.lane_height - height),
                    Size::new((layout.cell - gap).max(0.0), height),
                    if self.lane == StepLane::Velocity {
                        theme::velocity_color(note.velocity)
                    } else {
                        self.color
                    },
                );
            }
        }

        // Lines over the cells: rows, then beats, then bars, each stronger.
        let ink = |alpha: f32| Color {
            a: alpha,
            ..theme::text()
        };
        for row in 0..=layout.shown_rows {
            frame.fill_rectangle(
                Point::new(0.0, (row as f32 * layout.row - 1.0).max(0.0)),
                Size::new(x_of(steps.end).min(bounds.width), 1.0),
                ink(0.14),
            );
        }
        let lane_end = layout.lane_top + layout.lane_height;
        for step in steps.start..=steps.end {
            let (width, alpha) = match self.mark(step) {
                Mark::Bar => (2.0, 0.65),
                Mark::Beat => (1.0, 0.35),
                Mark::Step => continue,
            };
            let x = (x_of(step) - width).max(LABEL_WIDTH - width);
            frame.fill_rectangle(Point::new(x, 0.0), Size::new(width, lane_end), ink(alpha));
            // The bar's number, at the top of the lane under the grid.
            if self.mark(step) == Mark::Bar && step < steps.end {
                let bar = (self.step_start(step) / self.bar_beats).round() as i64 + 1;
                Self::label(
                    &mut frame,
                    &bar.to_string(),
                    Point::new(x_of(step) + 3.0, layout.lane_top + 7.0),
                    theme::text_dim(),
                );
            }
        }

        if let Some(step) = playing.filter(|step| steps.contains(step)) {
            frame.fill_rectangle(
                Point::new(x_of(step), 0.0),
                Size::new(layout.cell.max(1.0), layout.grid_height),
                Color {
                    a: 0.16,
                    ..theme::text()
                },
            );
        }
        vec![frame.into_geometry()]
    }

    fn update(
        &self,
        state: &mut Self::State,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        use canvas::event::Status;

        let layout = self.layout(bounds.size());
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(
                button @ (mouse::Button::Left | mouse::Button::Right),
            )) => {
                let Some(at) = cursor.position_in(bounds) else {
                    return (Status::Ignored, None);
                };
                let erase = button == mouse::Button::Right;
                let gesture = UndoGestureId::new();
                if at.y >= layout.lane_top {
                    let message = (!erase).then_some(()).and_then(|()| {
                        state.drag = Some(Drag::Lane { gesture });
                        let step = self.step_at(layout, at.x)?;
                        self.lane_edit(step, Self::lane_value_at(layout, at.y), gesture)
                    });
                    return (Status::Captured, message);
                }
                let Some(pitch) = self.row_at(layout, at.y) else {
                    return (Status::Ignored, None);
                };
                let Some(step) = self.step_at(layout, at.x) else {
                    let select = (at.x < LABEL_WIDTH).then_some(Message::PianoRoll(
                        PianoRollMsg::Steps(StepMsg::SelectRow(pitch)),
                    ));
                    return (Status::Captured, select);
                };
                let on = !erase && self.note_at(pitch, step).is_none();
                state.drag = Some(Drag::Paint { on, gesture });
                (Status::Captured, self.set_step(pitch, step, on, gesture))
            }
            canvas::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let (below, most) = (layout.below, layout.most_below);
                if most == 0 || cursor.position_in(bounds).is_none() {
                    return (Status::Ignored, None);
                }
                let up = match delta {
                    mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. } => y,
                };
                let next = if up > 0.0 {
                    (below + 1).min(most)
                } else if up < 0.0 {
                    below.saturating_sub(1)
                } else {
                    below
                };
                let message = (next != below).then_some(Message::PianoRoll(PianoRollMsg::Steps(
                    StepMsg::ScrollRows(next),
                )));
                (Status::Captured, message)
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (Some(drag), Some(position)) = (state.drag, cursor.position()) else {
                    return (Status::Ignored, None);
                };
                let at = Point::new(position.x - bounds.x, position.y - bounds.y);
                let message = match drag {
                    Drag::Paint { on, gesture } => self
                        .row_at(layout, at.y)
                        .zip(self.step_at(layout, at.x))
                        .and_then(|(pitch, step)| self.set_step(pitch, step, on, gesture)),
                    Drag::Lane { gesture } => self.step_at(layout, at.x).and_then(|step| {
                        self.lane_edit(step, Self::lane_value_at(layout, at.y), gesture)
                    }),
                };
                (Status::Captured, message)
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(
                mouse::Button::Left | mouse::Button::Right,
            )) if state.drag.is_some() => {
                state.drag = None;
                (Status::Captured, None)
            }
            _ => (Status::Ignored, None),
        }
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.position_in(bounds).is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(notes: Vec<MidiNote>) -> StepGrid {
        StepGrid {
            track_id: TrackId::new(),
            clip_id: ClipId::new(),
            rows: vec![(38, "Snare".into()), (36, "Kick".into())],
            notes,
            span: 0.0..32.0,
            step: 0.25,
            bar_beats: 4.0,
            page: 9,
            lane: StepLane::Velocity,
            row: Some(36),
            playhead: -1.0,
            color: Color::WHITE,
            rows_below: 0,
        }
    }

    #[test]
    fn the_wheel_scrolls_rows_only_when_some_are_hidden() {
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(800.0, 300.0));
        let over = mouse::Cursor::Available(Point::new(200.0, 50.0));
        let wheel = || {
            canvas::Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
            })
        };
        let turn = |grid: StepGrid| {
            canvas::Program::update(&grid, &mut StepGridState::default(), wheel(), bounds, over).1
        };
        assert!(turn(grid(Vec::new())).is_none());
        let mut tall = grid(Vec::new());
        tall.rows = (0..40).rev().map(|pitch| (pitch, "Pad".into())).collect();
        assert!(matches!(
            turn(tall),
            Some(Message::PianoRoll(PianoRollMsg::Steps(
                StepMsg::ScrollRows(1)
            )))
        ));
    }

    #[test]
    fn rows_keep_a_readable_height_and_names_stay_in_their_column() {
        let mut tall = grid(Vec::new());
        tall.rows = (0..64).rev().map(|pitch| (pitch, "Pad".into())).collect();
        let layout = tall.layout(Size::new(800.0, 260.0));
        assert!(layout.row >= MIN_ROW_HEIGHT);
        // The lowest pad is the bottom row.
        assert_eq!(tall.row_at(layout, layout.grid_height - 1.0), Some(0));
        assert_eq!(shortened("Snare"), "Snare");
        assert_eq!(
            shortened("Vintage Kick Long 02").chars().count(),
            LABEL_LETTERS
        );
    }

    #[test]
    fn the_lane_sets_every_note_a_step_holds() {
        let note = |start_beat| MidiNote {
            pitch: 36,
            velocity: 100,
            start_beat,
            duration_beats: 0.1,
            play: Default::default(),
        };
        let edited = grid(vec![note(0.0), note(0.1)]).lane_edit(0, 0.5, UndoGestureId::new());
        let Some(Message::UndoGesture { edit, .. }) = edited else {
            panic!("{edited:?}");
        };
        let Message::PianoRoll(PianoRollMsg::SetNoteVelocities { velocities, .. }) = *edit else {
            panic!("{edit:?}");
        };
        assert_eq!(velocities, [(0, 64), (1, 64)]);
    }

    #[test]
    fn the_timing_lanes_move_and_stretch_every_note_of_a_step() {
        let note = |start_beat| MidiNote {
            pitch: 36,
            velocity: 100,
            start_beat,
            duration_beats: 0.01,
            play: Default::default(),
        };
        let message = |lane, value| {
            let mut grid = grid(vec![note(1.0), note(1.05)]);
            grid.lane = lane;
            let edited = grid.lane_edit(4, value, UndoGestureId::new());
            let Some(Message::UndoGesture { edit, .. }) = edited else {
                panic!("{edited:?}");
            };
            let Message::PianoRoll(edit) = *edit else {
                panic!("{edit:?}");
            };
            edit
        };

        // Drawn all the way up, both move by what the later one still can.
        let PianoRollMsg::MoveNotesAbsolute { moves, .. } = message(StepLane::Offset, 1.0) else {
            panic!("the offset lane moves notes");
        };
        let shift = MOST_OFFSET * 0.25 - 0.05;
        assert_eq!(moves.len(), 2);
        assert!((moves[0].1 - (1.0 + shift)).abs() < 1e-9, "{moves:?}");
        assert!((moves[1].1 - (1.05 + shift)).abs() < 1e-9, "{moves:?}");

        // One step long: the first stops where the second starts.
        let PianoRollMsg::SetNoteDurations { durations, .. } =
            message(StepLane::Length, 1.0 / LANE_STEPS_LONG)
        else {
            panic!("the length lane stretches notes");
        };
        assert_eq!(durations.len(), 2);
        assert!((durations[0].1 - 0.05).abs() < 1e-9, "{durations:?}");
        assert!((durations[1].1 - 0.25).abs() < 1e-9, "{durations:?}");
    }

    #[test]
    fn a_page_past_the_end_shows_the_last_one() {
        assert_eq!(grid(Vec::new()).page_steps(), 64..128);
    }

    #[test]
    fn a_cell_already_as_asked_sends_nothing() {
        let grid = grid(Vec::new());
        assert!(grid.set_step(36, 0, false, UndoGestureId::new()).is_none());
        assert!(grid.set_step(36, 0, true, UndoGestureId::new()).is_some());
    }

    #[test]
    fn bar_and_beat_lines_fall_where_the_bars_and_beats_start() {
        let mut grid = grid(Vec::new());
        grid.span = 0.0..8.0;
        grid.step = 0.25;

        assert_eq!(grid.mark(0), Mark::Bar);
        assert_eq!(grid.mark(1), Mark::Step);
        assert_eq!(grid.mark(4), Mark::Beat);
        assert_eq!(grid.mark(16), Mark::Bar);
    }
}
