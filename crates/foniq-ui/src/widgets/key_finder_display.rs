//! The Key Finder's dial: the circle of fifths as two rings, the twelve
//! major keys outside and their relative minors inside, each cell lit by how
//! well its key fits what was heard, the key found ringed in the accent and
//! named at the centre. Beside it, the weight of each pitch class.

use std::f32::consts::{PI, TAU};

use foniq_core::effect::KeyMeter;
use foniq_dsp::key_finder::NOTE_NAMES;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::canvas;
use iced::{mouse, Color, Point, Rectangle, Renderer, Size, Theme};

use crate::message::Message;
use crate::theme as th;

/// The room the chroma bars need beside the dial.
const BARS_MIN_W: f32 = 150.0;
/// Share of the dial's radius the inner ring starts at, and the centre
/// disc ends at.
const MINOR_INNER: f32 = 0.34;
const RING_SPLIT: f32 = 0.66;
const CELL_GAP: f32 = 0.02;
/// Points along each arc of a cell.
const ARC_STEPS: usize = 8;

pub struct KeyDial {
    pub accent: Color,
    pub key: Option<KeyMeter>,
}

/// The pitch class at position `slot` of the circle of fifths, C at the top.
pub fn fifths_pitch(slot: usize) -> usize {
    (slot * 7) % 12
}

/// The cell of the dial a key sits in: its slot of the circle, and whether
/// it is on the minor ring. A major key sits at its own place, a minor under
/// its relative major.
pub fn cell_of(tonic: usize, minor: bool) -> usize {
    let major = if minor { (tonic + 3) % 12 } else { tonic };
    // 7 * 7 = 49 = 1 mod 12: seven is its own inverse.
    (major * 7) % 12
}

/// The score index of the key in `slot` of a ring.
pub fn score_index(slot: usize, minor: bool) -> usize {
    let major = fifths_pitch(slot);
    if minor {
        12 + (major + 9) % 12
    } else {
        major
    }
}

/// The corners of the ring cell of `slot`, between radii `inner` and `outer`
/// around `centre`.
fn cell_corners(centre: Point, inner: f32, outer: f32, slot: usize) -> Vec<Point> {
    let width = TAU / 12.0;
    // Slot 0 straddles the top.
    let start = -PI / 2.0 + width * (slot as f32 - 0.5) + width * CELL_GAP;
    let end = start + width * (1.0 - 2.0 * CELL_GAP);
    let at = |radius: f32, angle: f32| {
        Point::new(
            centre.x + radius * angle.cos(),
            centre.y + radius * angle.sin(),
        )
    };
    let mut corners = Vec::with_capacity(2 * (ARC_STEPS + 1));
    for step in 0..=ARC_STEPS {
        let angle = start + (end - start) * step as f32 / ARC_STEPS as f32;
        corners.push(at(outer, angle));
    }
    for step in (0..=ARC_STEPS).rev() {
        let angle = start + (end - start) * step as f32 / ARC_STEPS as f32;
        corners.push(at(inner, angle));
    }
    corners
}

fn polygon(corners: &[Point]) -> canvas::Path {
    canvas::Path::new(|builder| {
        let mut points = corners.iter();
        if let Some(first) = points.next() {
            builder.move_to(*first);
            for point in points {
                builder.line_to(*point);
            }
            builder.close();
        }
    })
}

fn label(
    frame: &mut canvas::Frame,
    content: String,
    at: Point,
    color: Color,
    size: f32,
    horizontal: Horizontal,
) {
    frame.fill_text(canvas::Text {
        content,
        position: at,
        color,
        size: size.into(),
        horizontal_alignment: horizontal,
        vertical_alignment: Vertical::Center,
        ..canvas::Text::default()
    });
}

/// The tuning the key was read under, as "A 440 Hz (+12 ct)"; nothing at
/// exactly A = 440, which needs no mention.
pub fn tuning_text(cents: i8) -> Option<String> {
    if cents == 0 {
        return None;
    }
    let hertz = 440.0 * 2.0_f32.powf(f32::from(cents) / 1_200.0);
    Some(format!("A {hertz:.1} Hz ({cents:+} ct)"))
}

/// The name of a key: "C", "A minor".
pub fn key_name(tonic: usize, minor: bool) -> String {
    let note = NOTE_NAMES[tonic % 12];
    if minor {
        format!("{note} minor")
    } else {
        format!("{note} major")
    }
}

impl KeyDial {
    fn draw_dial(&self, frame: &mut canvas::Frame, area: Rectangle) {
        let radius = (area.width.min(area.height) / 2.0 - 2.0).max(8.0);
        let centre = Point::new(area.x + area.width / 2.0, area.y + area.height / 2.0);
        let found = self.key.and_then(KeyMeter::tonic_and_mode);
        let found_cell = found.map(|(tonic, minor)| (cell_of(tonic, minor), minor));
        let scores = self.key.map_or([0; 24], |meter| meter.scores);
        let text_size = (radius * 0.14).clamp(8.0, 13.0);

        for minor in [false, true] {
            let (inner, outer) = if minor {
                (radius * MINOR_INNER, radius * RING_SPLIT)
            } else {
                (radius * RING_SPLIT, radius)
            };
            for slot in 0..12 {
                let fit = f32::from(scores[score_index(slot, minor)]) / 255.0;
                let is_found = found_cell == Some((slot, minor));
                let corners = cell_corners(centre, inner, outer, slot);
                let path = polygon(&corners);
                // A fit only reads above the noise: squared, so the best
                // keys stand out of a crowd of middling ones.
                frame.fill(&path, th::with_alpha(self.accent, 0.07 + 0.78 * fit * fit));
                if is_found {
                    frame.stroke(
                        &path,
                        canvas::Stroke::default()
                            .with_color(th::text())
                            .with_width(1.5),
                    );
                }
                let middle = (inner + outer) / 2.0;
                let angle = -PI / 2.0 + TAU / 12.0 * slot as f32;
                let note = NOTE_NAMES[if minor {
                    (fifths_pitch(slot) + 9) % 12
                } else {
                    fifths_pitch(slot)
                }];
                let content = if minor {
                    format!("{}m", note)
                } else {
                    note.to_string()
                };
                label(
                    frame,
                    content,
                    Point::new(
                        centre.x + middle * angle.cos(),
                        centre.y + middle * angle.sin(),
                    ),
                    if is_found || fit > 0.55 {
                        th::bg_dark()
                    } else {
                        th::text_dim()
                    },
                    text_size,
                    Horizontal::Center,
                );
            }
        }

        // The centre names the key found, or says nothing is heard yet.
        let (title, detail) = match (found, self.key) {
            (Some((tonic, minor)), Some(meter)) => (
                NOTE_NAMES[tonic].to_string() + if minor { " m" } else { "" },
                format!("{}%", u32::from(meter.confidence) * 100 / 255),
            ),
            _ => ("--".to_string(), String::new()),
        };
        label(
            frame,
            title,
            Point::new(centre.x, centre.y - radius * 0.07),
            th::text(),
            (radius * 0.26).clamp(11.0, 24.0),
            Horizontal::Center,
        );
        if !detail.is_empty() {
            label(
                frame,
                detail,
                Point::new(centre.x, centre.y + radius * 0.14),
                th::text_dim(),
                (radius * 0.12).clamp(8.0, 11.0),
                Horizontal::Center,
            );
        }
    }

    fn draw_bars(&self, frame: &mut canvas::Frame, area: Rectangle) {
        let chroma = self.key.map_or([0; 12], |meter| meter.chroma);
        let found = self.key.and_then(KeyMeter::tonic_and_mode);
        if let Some((tonic, minor)) = found {
            label(
                frame,
                key_name(tonic, minor),
                Point::new(area.x, area.y + 7.0),
                th::text(),
                12.0,
                Horizontal::Left,
            );
            if let Some(tuning) = self.key.and_then(|meter| tuning_text(meter.tuning_cents)) {
                label(
                    frame,
                    tuning,
                    Point::new(area.x + area.width, area.y + 7.0),
                    th::text_dim(),
                    9.0,
                    Horizontal::Right,
                );
            }
        }
        let top = area.y + 20.0;
        let height = (area.height - 20.0 - 12.0).max(10.0);
        let slot_w = area.width / 12.0;
        for (class, &level) in chroma.iter().enumerate() {
            let x = area.x + slot_w * class as f32;
            let bar_h = height * f32::from(level) / 255.0;
            let in_key = found.is_some_and(|(tonic, minor)| {
                let degree = (class + 12 - tonic) % 12;
                if minor {
                    [0, 2, 3, 5, 7, 8, 10].contains(&degree)
                } else {
                    [0, 2, 4, 5, 7, 9, 11].contains(&degree)
                }
            });
            frame.fill_rectangle(
                Point::new(x + 1.5, top + height - bar_h),
                Size::new((slot_w - 3.0).max(1.0), bar_h),
                th::with_alpha(self.accent, if in_key { 0.9 } else { 0.35 }),
            );
            label(
                frame,
                NOTE_NAMES[class].to_string(),
                Point::new(x + slot_w / 2.0, top + height + 7.0),
                th::text_dim(),
                8.0,
                Horizontal::Center,
            );
        }
    }
}

impl canvas::Program<Message> for KeyDial {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), th::bg_dark());
        let inner = Rectangle::new(
            Point::new(8.0, 4.0),
            Size::new(
                (bounds.width - 16.0).max(1.0),
                (bounds.height - 8.0).max(1.0),
            ),
        );
        let dial_side = inner.height.min(inner.width);
        if inner.width >= dial_side + BARS_MIN_W + 12.0 {
            let dial = Rectangle::new(
                Point::new(inner.x, inner.y),
                Size::new(dial_side, inner.height),
            );
            self.draw_dial(&mut frame, dial);
            let bars_x = inner.x + dial_side + 12.0;
            self.draw_bars(
                &mut frame,
                Rectangle::new(
                    Point::new(bars_x, inner.y),
                    Size::new(inner.x + inner.width - bars_x, inner.height),
                ),
            );
        } else {
            self.draw_dial(&mut frame, inner);
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_circle_of_fifths_runs_c_g_d_and_back() {
        let order: Vec<_> = (0..12).map(fifths_pitch).collect();
        assert_eq!(order[..4], [0, 7, 2, 9]);
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..12).collect::<Vec<_>>());
    }

    #[test]
    fn a_key_lands_in_its_cell_and_the_cell_gives_the_key_back() {
        for tonic in 0..12 {
            for minor in [false, true] {
                let slot = cell_of(tonic, minor);
                let index = score_index(slot, minor);
                assert_eq!(index, if minor { 12 + tonic } else { tonic });
            }
        }
        // A minor sits under C major.
        assert_eq!(cell_of(9, true), cell_of(0, false));
    }

    #[test]
    fn a_cell_has_its_arcs_and_stays_inside_its_rings() {
        let centre = Point::new(50.0, 50.0);
        for slot in 0..12 {
            let corners = cell_corners(centre, 20.0, 40.0, slot);
            assert_eq!(corners.len(), 2 * (ARC_STEPS + 1));
            for corner in corners {
                let distance = ((corner.x - 50.0).powi(2) + (corner.y - 50.0).powi(2)).sqrt();
                assert!((19.99..=40.01).contains(&distance), "{distance}");
            }
        }
    }

    #[test]
    fn the_key_is_named_with_its_mode() {
        assert_eq!(key_name(0, false), "C major");
        assert_eq!(key_name(9, true), "A minor");
        assert_eq!(key_name(13, false), "C# major");
    }

    #[test]
    fn the_tuning_is_written_only_when_it_is_not_440() {
        assert_eq!(tuning_text(0), None);
        assert_eq!(tuning_text(100).as_deref(), Some("A 466.2 Hz (+100 ct)"));
        assert_eq!(tuning_text(-32).as_deref(), Some("A 431.9 Hz (-32 ct)"));
    }
}
