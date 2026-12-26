//! The zones of a multisample on their keys and velocities. Dragging a side
//! moves that end of the zone's range; dragging its middle moves the whole
//! zone, its root with it.

use foniq_core::id::TrackId;
use foniq_instruments::sampler_zones::SampleZoneSpec;
use iced::widget::canvas;
use iced::{mouse, Color, Point, Rectangle, Renderer, Size, Theme};

use crate::message::Message;
use crate::state::{UiSampleZone, UndoGestureId};
use crate::theme as th;

/// How near a side grabs it.
const EDGE_PX: f32 = 5.0;
const KEYS: f32 = 128.0;
const VELOCITIES: f32 = 127.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grip {
    KeyLow,
    KeyHigh,
    VelocityLow,
    VelocityHigh,
    Body,
}

/// Where a zone sits in a map of `size`: keys across, velocity upwards.
fn rect(spec: SampleZoneSpec, size: Size) -> Rectangle {
    let (key, velocity) = (size.width / KEYS, size.height / VELOCITIES);
    let left = f32::from(spec.key_low) * key;
    let right = (f32::from(spec.key_high) + 1.0) * key;
    let top = (VELOCITIES - f32::from(spec.velocity_high)) * velocity;
    let bottom = (VELOCITIES - f32::from(spec.velocity_low) + 1.0) * velocity;
    Rectangle::new(Point::new(left, top), Size::new(right - left, bottom - top))
}

/// The topmost zone under `at`, and what a press there takes hold of.
fn grab(zones: &[SampleZoneSpec], at: Point, size: Size) -> Option<(usize, Grip)> {
    zones.iter().enumerate().rev().find_map(|(index, spec)| {
        let r = rect(*spec, size);
        if !r.contains(at) {
            return None;
        }
        // A side only takes what leaves a middle to drag.
        let across = EDGE_PX.min(r.width / 3.0);
        let down = EDGE_PX.min(r.height / 3.0);
        let grip = if at.x - r.x <= across {
            Grip::KeyLow
        } else if r.x + r.width - at.x <= across {
            Grip::KeyHigh
        } else if at.y - r.y <= down {
            Grip::VelocityHigh
        } else if r.y + r.height - at.y <= down {
            Grip::VelocityLow
        } else {
            Grip::Body
        };
        Some((index, grip))
    })
}

/// `from` dragged by `keys` and `velocities`. Ends never pass each other,
/// and a moved zone keeps its size.
fn dragged(from: SampleZoneSpec, grip: Grip, keys: i32, velocities: i32) -> SampleZoneSpec {
    let shift = |value: u8, by: i32, low: u8, high: u8| {
        (i32::from(value) + by).clamp(i32::from(low), i32::from(high)) as u8
    };
    let mut spec = from;
    match grip {
        Grip::KeyLow => spec.key_low = shift(from.key_low, keys, 0, from.key_high),
        Grip::KeyHigh => spec.key_high = shift(from.key_high, keys, from.key_low, 127),
        Grip::VelocityLow => {
            spec.velocity_low = shift(from.velocity_low, velocities, 1, from.velocity_high);
        }
        Grip::VelocityHigh => {
            spec.velocity_high = shift(from.velocity_high, velocities, from.velocity_low, 127);
        }
        Grip::Body => {
            let keys = keys.clamp(-i32::from(from.key_low), 127 - i32::from(from.key_high));
            let velocities = velocities.clamp(
                1 - i32::from(from.velocity_low),
                127 - i32::from(from.velocity_high),
            );
            spec.key_low = shift(from.key_low, keys, 0, 127);
            spec.key_high = shift(from.key_high, keys, 0, 127);
            spec.root = shift(from.root, keys, 0, 127);
            spec.velocity_low = shift(from.velocity_low, velocities, 1, 127);
            spec.velocity_high = shift(from.velocity_high, velocities, 1, 127);
        }
    }
    spec
}

pub struct ZoneMap<'a> {
    pub track_id: TrackId,
    pub zones: &'a [UiSampleZone],
    pub accent: Color,
}

#[derive(Default)]
pub struct MapState {
    held: Option<Held>,
}

struct Held {
    index: usize,
    grip: Grip,
    from: SampleZoneSpec,
    at: Point,
    sent: SampleZoneSpec,
    gesture: UndoGestureId,
}

impl ZoneMap<'_> {
    fn specs(&self) -> Vec<SampleZoneSpec> {
        self.zones.iter().map(|zone| zone.spec).collect()
    }
}

impl canvas::Program<Message> for ZoneMap<'_> {
    type State = MapState;

    fn update(
        &self,
        state: &mut MapState,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        use canvas::event::Status;
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(at) = cursor.position_in(bounds) else {
                    return (Status::Ignored, None);
                };
                if let Some((index, grip)) = grab(&self.specs(), at, bounds.size()) {
                    let from = self.zones[index].spec;
                    state.held = Some(Held {
                        index,
                        grip,
                        from,
                        at,
                        sent: from,
                        gesture: UndoGestureId::new(),
                    });
                    return (Status::Captured, None);
                }
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let (Some(held), Some(at)) = (state.held.as_mut(), cursor.position()) {
                    let x = at.x - bounds.x - held.at.x;
                    let y = at.y - bounds.y - held.at.y;
                    let keys = (x / bounds.width.max(1.0) * KEYS).round() as i32;
                    let velocities = (-y / bounds.height.max(1.0) * VELOCITIES).round() as i32;
                    let spec = dragged(held.from, held.grip, keys, velocities);
                    if spec == held.sent {
                        return (Status::Captured, None);
                    }
                    held.sent = spec;
                    let message = Message::SetSamplerZone {
                        track_id: self.track_id,
                        index: held.index,
                        spec,
                    };
                    return (
                        Status::Captured,
                        Some(message.in_undo_gesture(held.gesture)),
                    );
                }
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.held.take().is_some() =>
            {
                return (Status::Captured, None);
            }
            _ => {}
        }
        (Status::Ignored, None)
    }

    fn mouse_interaction(
        &self,
        state: &MapState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        let grip = state.held.as_ref().map(|held| held.grip).or_else(|| {
            let at = cursor.position_in(bounds)?;
            grab(&self.specs(), at, bounds.size()).map(|(_, grip)| grip)
        });
        match grip {
            Some(Grip::KeyLow | Grip::KeyHigh) => mouse::Interaction::ResizingHorizontally,
            Some(Grip::VelocityLow | Grip::VelocityHigh) => mouse::Interaction::ResizingVertically,
            Some(Grip::Body) => mouse::Interaction::Grab,
            None => mouse::Interaction::default(),
        }
    }

    fn draw(
        &self,
        state: &MapState,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let size = bounds.size();
        let mut frame = canvas::Frame::new(renderer, size);
        frame.fill_rectangle(Point::ORIGIN, size, th::bg_dark());
        // A line at each C.
        for octave in 0..11 {
            let x = size.width * (octave * 12) as f32 / KEYS;
            frame.fill_rectangle(
                Point::new(x, 0.0),
                Size::new(1.0, size.height),
                th::border(),
            );
        }
        let held = state.held.as_ref().map(|held| held.index);
        for (index, zone) in self.zones.iter().enumerate() {
            let r = rect(zone.spec, size);
            let lit = held == Some(index);
            frame.fill_rectangle(
                r.position(),
                r.size(),
                th::with_alpha(self.accent, if lit { 0.45 } else { 0.22 }),
            );
            frame.stroke(
                &canvas::Path::rectangle(r.position(), r.size()),
                canvas::Stroke::default()
                    .with_color(if lit { th::text() } else { self.accent })
                    .with_width(1.0),
            );
            let root = (f32::from(zone.spec.root) + 0.5) * size.width / KEYS;
            frame.fill_rectangle(
                Point::new(root - 1.0, r.y + r.height - 6.0),
                Size::new(2.0, 6.0),
                th::text(),
            );
            if r.width >= 56.0 && r.height >= 14.0 {
                let room = (r.width / 6.0) as usize;
                frame.fill_text(canvas::Text {
                    content: zone.name.chars().take(room).collect(),
                    position: Point::new(r.x + 3.0, r.y + 2.0),
                    color: th::text(),
                    size: 9.0.into(),
                    ..canvas::Text::default()
                });
            }
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: SampleZoneSpec = SampleZoneSpec {
        root: 60,
        key_low: 48,
        key_high: 71,
        velocity_low: 20,
        velocity_high: 100,
    };
    const SIZE: Size = Size::new(1_280.0, 127.0);

    #[test]
    fn each_side_and_the_middle_are_grabbed_where_they_are() {
        let r = rect(SPEC, SIZE);
        let middle = Point::new(r.center_x(), r.center_y());
        for (at, grip) in [
            (middle, Grip::Body),
            (Point::new(r.x + 1.0, middle.y), Grip::KeyLow),
            (Point::new(r.x + r.width - 1.0, middle.y), Grip::KeyHigh),
            (Point::new(middle.x, r.y + 1.0), Grip::VelocityHigh),
            (
                Point::new(middle.x, r.y + r.height - 1.0),
                Grip::VelocityLow,
            ),
        ] {
            assert_eq!(grab(&[SPEC], at, SIZE), Some((0, grip)));
        }
        assert_eq!(grab(&[SPEC], Point::new(1.0, 1.0), SIZE), None);
        assert_eq!(grab(&[SPEC, SPEC], middle, SIZE), Some((1, Grip::Body)));
    }

    #[test]
    fn a_drag_never_crosses_ends_or_leaves_midi_range() {
        for grip in [
            Grip::KeyLow,
            Grip::KeyHigh,
            Grip::VelocityLow,
            Grip::VelocityHigh,
            Grip::Body,
        ] {
            for by in [-1_000_000, -30, 0, 30, 1_000_000] {
                let spec = dragged(SPEC, grip, by, by);
                assert_eq!(spec.clamped(), spec, "{grip:?} {by}");
            }
        }
        let moved = dragged(SPEC, Grip::Body, 1_000, 0);
        assert_eq!((moved.key_low, moved.key_high, moved.root), (104, 127, 116));
    }
}
