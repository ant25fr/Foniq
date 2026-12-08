//! The audio editor's Pitch view, in the way of Melodyne: over the waveform,
//! each note sung in the audio is a bar at its pitch for as long as it lasts,
//! and a thin line follows how its pitch moves. A bar is taken and dragged up
//! or down to move the note; a double click brings it to the nearest
//! semitone, and Shift with a click takes the drift out of it.

use iced::widget::canvas;
use iced::{Point, Rectangle, Size};

use foniq_core::pitch_correction::PitchNote;

use super::audio_clip_detail::{AudioClipDetailWidget, AUDIO_RULER_HEIGHT};
use crate::message::Message;
use crate::state::{PitchEdit, PitchShown};
use crate::theme;

/// Fewest pixels a bar is dragged before it counts as a move.
const MOVE_THRESHOLD: f32 = 4.0;

/// A bar taken by the pointer.
#[derive(Debug, Clone, Copy)]
pub(super) struct PitchDrag {
    index: usize,
    pressed_y: f32,
    /// Where the bar was taken, in MIDI notes.
    from: f32,
    /// Where it is now, in MIDI notes, on a semitone.
    to: f32,
    /// Pixels in a semitone.
    row: f32,
    moved: bool,
}

/// What a press on a bar starts.
pub(super) enum PitchGrab {
    /// The bar is held, to move it.
    Hold(PitchDrag),
    /// Shift: the drift goes out of the note at once.
    Straighten(usize),
    /// Two presses: the note goes to the nearest semitone.
    Snap(usize),
}

/// How the lane maps pitches to rows.
#[derive(Debug, Clone, Copy)]
struct Lane {
    low: f32,
    bottom: f32,
    row: f32,
}

impl Lane {
    fn new(notes: &[PitchNote], height: f32) -> Option<Self> {
        let top = AUDIO_RULER_HEIGHT + MARGIN;
        let bottom = height - MARGIN - super::audio_clip_scrollbar::SCROLLBAR_HEIGHT;
        if bottom - top < 20.0 {
            return None;
        }
        let (low, high) = pitch_span(notes);
        Some(Self {
            low,
            bottom,
            row: (bottom - top) / (high - low),
        })
    }

    fn y_of(&self, pitch: f32) -> f32 {
        self.bottom - (pitch - self.low) * self.row
    }

    fn bar_height(&self) -> f32 {
        (self.row * 0.85).clamp(4.0, MAX_BAR)
    }
}

/// Room kept above and below the notes, in pixels.
const MARGIN: f32 = 8.0;
/// The bar of a note is at most this high, in pixels.
const MAX_BAR: f32 = 16.0;
/// Fewest semitones the lane spans, so a single note does not fill it.
const MIN_SPAN: f32 = 12.0;
/// Shortest bar drawn, in pixels, so a short note stays visible.
const MIN_WIDTH: f32 = 3.0;

const NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// The name of MIDI note `note`: middle C (60) is C4.
fn note_name(note: f32) -> String {
    let note = note.round().clamp(0.0, 127.0) as i32;
    format!("{}{}", NAMES[(note % 12) as usize], note / 12 - 1)
}

/// The pitches the lane spans: the notes and their curves, with a little
/// room, and at least [`MIN_SPAN`] semitones.
fn pitch_span(notes: &[PitchNote]) -> (f32, f32) {
    let mut low = f32::MAX;
    let mut high = f32::MIN;
    for note in notes {
        low = low.min(note.center);
        high = high.max(note.center);
        for pitch in note.curve.iter().flatten() {
            low = low.min(*pitch);
            high = high.max(*pitch);
        }
    }
    if !(low.is_finite() && high.is_finite() && low <= high) {
        return (60.0 - MIN_SPAN / 2.0, 60.0 + MIN_SPAN / 2.0);
    }
    let (low, high) = (low.floor() - 1.0, high.ceil() + 1.0);
    if high - low >= MIN_SPAN {
        (low, high)
    } else {
        let middle = (low + high) / 2.0;
        (middle - MIN_SPAN / 2.0, middle + MIN_SPAN / 2.0)
    }
}

impl AudioClipDetailWidget {
    /// Draws what the Pitch switch shows, between the ruler and the bottom.
    /// `held` is the bar being dragged, if one is.
    pub(super) fn draw_pitch_notes(
        &self,
        frame: &mut canvas::Frame,
        bounds: &Rectangle,
        held: Option<PitchDrag>,
    ) {
        let message = match &self.pitch {
            PitchShown::Off => return,
            PitchShown::Reading => "Reading the pitch\u{2026}".to_string(),
            PitchShown::Nothing(why) => why.clone(),
            PitchShown::Notes(notes) => {
                self.draw_notes(frame, bounds, notes, held);
                return;
            }
        };
        frame.fill_text(canvas::Text {
            content: message,
            position: Point::new(8.0, AUDIO_RULER_HEIGHT + 8.0),
            color: theme::text_dim(),
            size: iced::Pixels(10.0),
            ..Default::default()
        });
    }

    fn draw_notes(
        &self,
        frame: &mut canvas::Frame,
        bounds: &Rectangle,
        notes: &[PitchNote],
        held: Option<PitchDrag>,
    ) {
        let width = bounds.width;
        let Some(lane) = Lane::new(notes, bounds.height) else {
            return;
        };
        let (low, row) = (lane.low, lane.row);
        let high = low + (lane.bottom - AUDIO_RULER_HEIGHT - MARGIN) / row;
        let y_of = |pitch: f32| lane.y_of(pitch);

        // One faint line per semitone, a stronger one on each C, named.
        let mut semitone = low.ceil();
        while semitone <= high {
            let is_c = (semitone as i32).rem_euclid(12) == 0;
            if row >= 5.0 || is_c {
                let y = y_of(semitone) + 0.5;
                let line = canvas::Path::line(Point::new(0.0, y), Point::new(width, y));
                frame.stroke(
                    &line,
                    canvas::Stroke::default()
                        .with_color(theme::with_alpha(
                            theme::text_dim(),
                            if is_c { 0.22 } else { 0.07 },
                        ))
                        .with_width(1.0),
                );
            }
            if is_c {
                frame.fill_text(canvas::Text {
                    content: note_name(semitone),
                    position: Point::new(3.0, y_of(semitone) - 10.0),
                    color: theme::text_dim(),
                    size: iced::Pixels(8.0),
                    ..Default::default()
                });
            }
            semitone += 1.0;
        }

        let bar_height = lane.bar_height();
        for (index, note) in notes.iter().enumerate() {
            // The bar being dragged is drawn where it would land.
            let shift = held
                .filter(|held| held.index == index && held.moved)
                .map_or(0.0, |held| held.to - held.from);
            let y_of = |pitch: f32| lane.y_of(pitch + shift);
            let (a, b) = (
                self.source_to_x(note.start as u64, bounds),
                self.source_to_x(note.end as u64, bounds),
            );
            let (x0, x1) = (a.min(b), a.max(b));
            if x1 < 0.0 || x0 > width {
                continue;
            }
            let bar_width = (x1 - x0).max(MIN_WIDTH);
            let y = y_of(note.center) - bar_height / 2.0;
            let bar = canvas::Path::rounded_rectangle(
                Point::new(x0, y),
                Size::new(bar_width, bar_height),
                (bar_height / 4.0).into(),
            );
            frame.fill(
                &bar,
                theme::with_alpha(theme::accent(), if shift != 0.0 { 0.55 } else { 0.85 }),
            );
            frame.stroke(
                &bar,
                canvas::Stroke::default()
                    .with_color(theme::accent())
                    .with_width(1.0),
            );
            if bar_width >= 26.0 && bar_height >= 9.0 {
                frame.fill_text(canvas::Text {
                    content: note_name(note.center + shift),
                    position: Point::new(x0 + 4.0, y + (bar_height - 8.0) / 2.0 - 1.0),
                    color: theme::bg_dark(),
                    size: iced::Pixels(8.0),
                    ..Default::default()
                });
            }

            // How the pitch moves: a line through the readings, broken where
            // the note has no clear pitch.
            let curve = canvas::Path::new(|path| {
                let mut drawing = false;
                for (index, pitch) in note.curve.iter().enumerate() {
                    let Some(pitch) = pitch else {
                        drawing = false;
                        continue;
                    };
                    let at = Point::new(
                        self.source_to_x((note.start + index * note.hop) as u64, bounds),
                        y_of(*pitch),
                    );
                    if drawing {
                        path.line_to(at);
                    } else {
                        path.move_to(at);
                        drawing = true;
                    }
                }
            });
            frame.stroke(
                &curve,
                canvas::Stroke::default()
                    .with_color(theme::with_alpha(theme::text(), 0.85))
                    .with_width(1.3),
            );
        }
    }
}

impl AudioClipDetailWidget {
    /// Whether the Pitch view shows notes to take.
    pub(super) fn pitch_shows_notes(&self) -> bool {
        matches!(self.pitch, PitchShown::Notes(_))
    }

    /// The bar under `position`, if the Pitch view shows notes there.
    fn pitch_note_at(&self, position: Point, bounds: &Rectangle) -> Option<(usize, Lane)> {
        let PitchShown::Notes(notes) = &self.pitch else {
            return None;
        };
        let lane = Lane::new(notes, bounds.height)?;
        let half = lane.bar_height().max(10.0) / 2.0;
        notes
            .iter()
            .position(|note| {
                let (a, b) = (
                    self.source_to_x(note.start as u64, bounds),
                    self.source_to_x(note.end as u64, bounds),
                );
                let (x0, x1) = (a.min(b), a.max(b).max(a.min(b) + MIN_WIDTH));
                (x0..=x1).contains(&position.x)
                    && (position.y - lane.y_of(note.center)).abs() <= half
            })
            .map(|index| (index, lane))
    }

    /// A press at `position`: the bar it takes, and what it does to it.
    /// `double` is whether it is the second press of a double click.
    pub(super) fn grab_pitch_note(
        &self,
        position: Point,
        bounds: &Rectangle,
        shift: bool,
        double: bool,
    ) -> Option<PitchGrab> {
        let (index, lane) = self.pitch_note_at(position, bounds)?;
        if shift {
            return Some(PitchGrab::Straighten(index));
        }
        if double {
            return Some(PitchGrab::Snap(index));
        }
        let PitchShown::Notes(notes) = &self.pitch else {
            return None;
        };
        let from = notes[index].center;
        Some(PitchGrab::Hold(PitchDrag {
            index,
            pressed_y: position.y,
            from,
            to: from.round(),
            row: lane.row,
            moved: false,
        }))
    }

    /// The pointer is at `y` while a bar is held.
    pub(super) fn drag_pitch_note(&self, drag: PitchDrag, y: f32) -> PitchDrag {
        let moved = (drag.pressed_y - y).abs() >= MOVE_THRESHOLD || drag.moved;
        let semitones = (drag.pressed_y - y) / drag.row.max(1e-3);
        PitchDrag {
            to: (drag.from + semitones).round().clamp(0.0, 127.0),
            moved,
            ..drag
        }
    }

    /// The bar is let go: the edit it asks for, if it was moved.
    pub(super) fn drop_pitch_note(&self, drag: PitchDrag) -> Option<Message> {
        (drag.moved && drag.to != drag.from)
            .then(|| self.pitch_edit(drag.index, PitchEdit::MoveTo(drag.to)))
    }

    pub(super) fn pitch_edit(&self, note: usize, edit: PitchEdit) -> Message {
        Message::EditPitchNote {
            location: self.location,
            track_id: self.track_id,
            clip_id: self.clip_id,
            note,
            edit,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(center: f32, curve: &[Option<f32>]) -> PitchNote {
        PitchNote {
            start: 0,
            end: 100,
            hop: 10,
            curve: curve.to_vec(),
            center,
        }
    }

    #[test]
    fn notes_are_named_with_middle_c_as_c4() {
        assert_eq!(note_name(60.0), "C4");
        assert_eq!(note_name(69.4), "A4");
        assert_eq!(note_name(70.0), "A#4");
        assert_eq!(note_name(-5.0), "C-1");
        assert_eq!(note_name(500.0), "G9");
    }

    #[test]
    fn the_lane_holds_the_notes_and_their_curves_with_room() {
        let (low, high) = pitch_span(&[note(60.0, &[Some(59.4), Some(60.7)]), note(66.0, &[])]);
        assert!(low <= 58.0 && high >= 68.0, "{low} {high}");
    }

    #[test]
    fn a_single_note_does_not_fill_the_lane() {
        let (low, high) = pitch_span(&[note(60.0, &[Some(60.0)])]);
        assert!(high - low >= MIN_SPAN);
        assert!(low < 60.0 && high > 60.0);
    }

    #[test]
    fn no_notes_or_bad_pitches_still_give_a_lane() {
        let (low, high) = pitch_span(&[]);
        assert!(low < high);
        let (low, high) = pitch_span(&[note(f32::NAN, &[Some(f32::NAN)])]);
        assert!(low.is_finite() && high.is_finite() && low < high);
    }
}

#[cfg(test)]
#[path = "pitch_notes_render_tests.rs"]
mod render_tests;
