//! An instrument's ADSR envelope, drawn from its knobs and edited by its
//! points: the peak sets Attack, the end of the fall Decay and Sustain, the
//! start of the release Sustain, the end Release. A drag is one undo step.
//!
//! An envelope in AD or AR mode ([`Shape`]) is drawn as it plays: AD falls
//! to silence with no sustain nor release, AR holds full level then
//! releases. Only the points that act are shown.
//!
//! The time axis holds still while a point is dragged, so the point stays
//! under the pointer instead of the axis rescaling beneath it.

use foniq_core::effect::ParamDescriptor;
use foniq_core::id::TrackId;
use iced::mouse;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

use crate::domains::device_params::{DeviceParams, DeviceSlot};
use crate::message::Message;
use crate::state::UndoGestureId;
use crate::theme as th;

/// How close the pointer must come to a point to take it.
const REACH: f32 = 9.0;
const DOT: f32 = 3.5;

/// Where the envelope's four controls live in the instrument's parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Adsr {
    pub attack: usize,
    pub decay: usize,
    pub sustain: usize,
    pub release: usize,
}

/// How the envelope runs, as the Hybrid Synth's amplitude envelope modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shape {
    #[default]
    Adsr,
    /// Attack, then a decay to silence whatever the key does.
    Ad,
    /// Attack, full level while held, release.
    Ar,
}

impl Shape {
    /// The Hybrid Synth's `envelope_mode` value.
    pub fn from_mode(mode: f32) -> Self {
        use foniq_instruments::hybrid::envelope_mode;
        match mode.round() as usize {
            envelope_mode::AD => Self::Ad,
            envelope_mode::AR => Self::Ar,
            _ => Self::Adsr,
        }
    }

    /// The points a drag can take in this shape.
    fn shows(self, handle: Handle) -> bool {
        match self {
            Self::Adsr => true,
            Self::Ad => matches!(handle, Handle::Peak | Handle::Fall),
            Self::Ar => matches!(handle, Handle::Peak | Handle::End),
        }
    }
}

pub struct EnvelopeEditor<'a> {
    pub track_id: TrackId,
    /// Which device of the track the envelope belongs to: the instrument,
    /// or a Drum Rack pad's Sampler.
    pub slot: DeviceSlot,
    pub params: &'a [f32],
    pub descriptors: &'static [ParamDescriptor],
    pub adsr: Adsr,
    pub accent: Color,
    pub shape: Shape,
    /// The control of the time held at the peak, where the envelope has one.
    /// It is drawn, and set by its knob rather than by a point.
    pub peak_param: Option<usize>,
    /// The decay played is this many times the control's value.
    pub decay_times: f32,
}

/// The envelope's stages in seconds, and the sustain level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stages {
    pub attack: f32,
    /// Time held at the peak before the decay.
    pub peak: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    /// AD has no sustain to hold.
    pub holds: bool,
}

impl Stages {
    /// How long the plot holds the sustain before the release.
    fn hold(&self) -> f32 {
        if self.holds {
            self.decay.max(0.2)
        } else {
            0.0
        }
    }

    fn total(&self) -> f32 {
        (self.attack + self.peak + self.decay + self.hold() + self.release).max(0.05)
    }
}

/// The point a drag holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    Peak,
    Fall,
    Hold,
    End,
}

#[derive(Debug, Default)]
pub struct EditorState {
    /// The point held, its gesture, and the stages and time span the drag
    /// started from.
    drag: Option<(Handle, UndoGestureId, Stages, f32)>,
}

fn plot_rect(size: Size) -> Rectangle {
    Rectangle::new(
        Point::new(6.0, 4.0),
        Size::new((size.width - 12.0).max(1.0), (size.height - 10.0).max(1.0)),
    )
}

impl<'a> EnvelopeEditor<'a> {
    /// The envelope of `device` whose four controls are `adsr`.
    pub fn of(track_id: TrackId, device: DeviceParams<'a>, adsr: Adsr, accent: Color) -> Self {
        Self {
            track_id,
            slot: device.slot,
            params: device.params,
            descriptors: device.descriptors,
            adsr,
            accent,
            shape: Shape::Adsr,
            peak_param: None,
            decay_times: 1.0,
        }
    }

    /// The same envelope, its decay lasting `times` the control's value.
    pub fn scaled_decay(self, times: f32) -> Self {
        Self {
            decay_times: times,
            ..self
        }
    }

    /// The same envelope with a hold at its peak, in the control `index`.
    pub fn holding(self, index: usize) -> Self {
        Self {
            peak_param: Some(index),
            ..self
        }
    }

    /// The same envelope, drawn and edited as `shape` plays.
    pub fn shaped(self, shape: Shape) -> Self {
        Self { shape, ..self }
    }

    /// Four controls in a row: Attack, Decay, Sustain, Release.
    pub fn from_first(
        track_id: TrackId,
        device: DeviceParams<'a>,
        first: usize,
        accent: Color,
    ) -> Self {
        Self::of(
            track_id,
            device,
            Adsr {
                attack: first,
                decay: first + 1,
                sustain: first + 2,
                release: first + 3,
            },
            accent,
        )
    }

    fn value(&self, index: usize) -> f32 {
        self.params
            .get(index)
            .copied()
            .filter(|value| value.is_finite())
            .or_else(|| self.descriptors.get(index).map(|d| d.default))
            .unwrap_or(0.0)
    }

    pub fn stages(&self) -> Stages {
        let attack = self.value(self.adsr.attack);
        let decay = self.value(self.adsr.decay) * self.decay_times;
        let sustain = self.value(self.adsr.sustain);
        let release = self.value(self.adsr.release);
        let peak = self.peak_param.map_or(0.0, |index| self.value(index));
        match self.shape {
            Shape::Adsr => Stages {
                attack,
                peak,
                decay,
                sustain,
                release,
                holds: true,
            },
            Shape::Ad => Stages {
                attack,
                peak,
                decay,
                sustain: 0.0,
                release: 0.0,
                holds: false,
            },
            Shape::Ar => Stages {
                attack,
                peak,
                decay: 0.0,
                sustain: 1.0,
                release,
                holds: true,
            },
        }
    }

    /// The points shown, where they sit on a `total` long axis.
    fn shown_points(&self, stages: &Stages, total: f32, plot: Rectangle) -> Vec<(Handle, Point)> {
        Self::points(stages, total, plot)
            .into_iter()
            .filter(|(handle, _)| self.shape.shows(*handle))
            .collect()
    }

    /// The four points at these stages, on a time axis `total` long.
    fn points(stages: &Stages, total: f32, plot: Rectangle) -> [(Handle, Point); 4] {
        let x = |t: f32| plot.x + (t / total).min(1.0) * plot.width;
        let y = |level: f32| plot.y + (1.0 - level.clamp(0.0, 1.0)) * plot.height;
        let fall = stages.attack + stages.peak + stages.decay;
        let hold = fall + stages.hold();
        [
            (Handle::Peak, Point::new(x(stages.attack), y(1.0))),
            (Handle::Fall, Point::new(x(fall), y(stages.sustain))),
            (Handle::Hold, Point::new(x(hold), y(stages.sustain))),
            (Handle::End, Point::new(x(hold + stages.release), y(0.0))),
        ]
    }

    fn handle_at(&self, at: Point, size: Size) -> Option<Handle> {
        let stages = self.stages();
        self.shown_points(&stages, stages.total(), plot_rect(size))
            .into_iter()
            .map(|(handle, point)| (handle, point.distance(at)))
            .filter(|(_, distance)| *distance <= REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(handle, _)| handle)
    }

    fn clamp(&self, index: usize, value: f32) -> f32 {
        self.descriptors
            .get(index)
            .map_or(value, |d| value.clamp(d.min, d.max))
    }

    /// The values a drag of `handle` to `at` gives, from the stages the drag
    /// started with on its `total` long axis.
    pub fn dragged(
        &self,
        handle: Handle,
        from: Stages,
        total: f32,
        at: Point,
        size: Size,
    ) -> Vec<(usize, f32)> {
        let plot = plot_rect(size);
        let time = ((at.x - plot.x) / plot.width).clamp(0.0, 1.0) * total;
        let level = 1.0 - ((at.y - plot.y) / plot.height).clamp(0.0, 1.0);
        let adsr = self.adsr;
        match handle {
            Handle::Peak => vec![(adsr.attack, self.clamp(adsr.attack, time))],
            // AD falls to silence: its fall point only times the decay.
            Handle::Fall if self.shape == Shape::Ad => {
                let decay = time - from.attack - from.peak;
                vec![(adsr.decay, self.clamp(adsr.decay, decay / self.decay_times))]
            }
            Handle::Fall => vec![
                (
                    adsr.decay,
                    self.clamp(
                        adsr.decay,
                        (time - from.attack - from.peak) / self.decay_times,
                    ),
                ),
                (adsr.sustain, self.clamp(adsr.sustain, level)),
            ],
            Handle::Hold => vec![(adsr.sustain, self.clamp(adsr.sustain, level))],
            Handle::End => {
                let start = from.attack + from.peak + from.decay + from.hold();
                vec![(adsr.release, self.clamp(adsr.release, time - start))]
            }
        }
    }
}

impl canvas::Program<Message> for EnvelopeEditor<'_> {
    type State = EditorState;

    fn update(
        &self,
        state: &mut Self::State,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(handle) = cursor
                    .position_in(bounds)
                    .and_then(|at| self.handle_at(at, bounds.size()))
                else {
                    return (canvas::event::Status::Ignored, None);
                };
                let stages = self.stages();
                state.drag = Some((handle, UndoGestureId::new(), stages, stages.total()));
                (canvas::event::Status::Captured, None)
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (Some((handle, gesture, from, total)), Some(at)) =
                    (state.drag, cursor.position())
                else {
                    return (canvas::event::Status::Ignored, None);
                };
                let local = Point::new(at.x - bounds.x, at.y - bounds.y);
                let updates = self.dragged(handle, from, total, local, bounds.size());
                (
                    canvas::event::Status::Captured,
                    Some(
                        Message::Devices(self.slot.set_all(self.track_id, updates))
                            .in_undo_gesture(gesture),
                    ),
                )
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.drag.take().is_some() =>
            {
                (canvas::event::Status::Captured, None)
            }
            _ => (canvas::event::Status::Ignored, None),
        }
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let size = bounds.size();
        frame.fill_rectangle(Point::ORIGIN, size, th::bg_dark());
        let plot = plot_rect(size);
        for level in [0.25, 0.5, 0.75] {
            let y = plot.y + level * plot.height;
            frame.stroke(
                &canvas::Path::line(Point::new(plot.x, y), Point::new(plot.x + plot.width, y)),
                canvas::Stroke::default()
                    .with_color(th::with_alpha(th::border(), 0.4))
                    .with_width(1.0),
            );
        }
        let stages = self.stages();
        // While dragging, the axis the drag started on.
        let total = state.drag.map_or(stages.total(), |(.., total)| total);
        let x = |t: f32| plot.x + (t / total).min(1.0) * plot.width;
        let y = |level: f32| plot.y + (1.0 - level.clamp(0.0, 1.0)) * plot.height;
        let Stages {
            attack,
            peak,
            decay,
            sustain,
            release,
            ..
        } = stages;
        // Where the decay starts.
        let fall_from = attack + peak;
        let hold = stages.hold();
        frame.stroke(
            &canvas::Path::line(
                Point::new(plot.x, y(sustain)),
                Point::new(plot.x + plot.width, y(sustain)),
            ),
            canvas::Stroke::default()
                .with_color(th::with_alpha(th::text_muted(), 0.35))
                .with_width(1.0),
        );
        let steps = 24;
        let mut points = Vec::with_capacity(2 * steps + 5);
        points.push(Point::new(x(0.0), y(0.0)));
        points.push(Point::new(x(attack), y(1.0)));
        points.push(Point::new(x(fall_from), y(1.0)));
        for i in 1..=steps {
            let t = decay * i as f32 / steps as f32;
            let level = sustain + (1.0 - sustain) * (-3.0 * t / decay.max(1e-3)).exp();
            points.push(Point::new(x(fall_from + t), y(level)));
        }
        points.push(Point::new(x(fall_from + decay + hold), y(sustain)));
        for i in 1..=steps {
            let t = release * i as f32 / steps as f32;
            let level = sustain * (-4.0 * t / release.max(1e-3)).exp();
            points.push(Point::new(x(fall_from + decay + hold + t), y(level)));
        }
        let line = |close: bool| {
            canvas::Path::new(|builder| {
                builder.move_to(points[0]);
                for p in &points[1..] {
                    builder.line_to(*p);
                }
                if close {
                    let last = points[points.len() - 1];
                    builder.line_to(Point::new(last.x, plot.y + plot.height));
                    builder.line_to(Point::new(points[0].x, plot.y + plot.height));
                    builder.close();
                }
            })
        };
        frame.fill(&line(true), th::with_alpha(self.accent, 0.16));
        frame.stroke(
            &line(false),
            canvas::Stroke::default()
                .with_color(self.accent)
                .with_width(2.0)
                .with_line_join(canvas::LineJoin::Round),
        );
        let held = state.drag.map(|(handle, ..)| handle);
        let hovered = cursor
            .position_in(bounds)
            .and_then(|at| self.handle_at(at, size));
        for (handle, point) in self.shown_points(&stages, total, plot) {
            let lit = held == Some(handle) || (held.is_none() && hovered == Some(handle));
            let dot = canvas::Path::circle(point, if lit { DOT + 1.0 } else { DOT });
            frame.fill(&dot, if lit { self.accent } else { th::bg_dark() });
            frame.stroke(
                &dot,
                canvas::Stroke::default()
                    .with_color(self.accent)
                    .with_width(1.5),
            );
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.drag.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor
            .position_in(bounds)
            .and_then(|at| self.handle_at(at, bounds.size()))
            .is_some()
        {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use foniq_instruments::plucked::{param, PLUCKED_PARAMS};

    fn editor(params: &[f32]) -> EnvelopeEditor<'_> {
        EnvelopeEditor {
            track_id: TrackId::new(),
            slot: DeviceSlot::Instrument,
            params,
            descriptors: PLUCKED_PARAMS,
            adsr: Adsr {
                attack: param::ATTACK,
                decay: param::DECAY,
                sustain: param::SUSTAIN,
                release: param::RELEASE,
            },
            accent: Color::WHITE,
            shape: Shape::Adsr,
            peak_param: None,
            decay_times: 1.0,
        }
    }

    #[test]
    fn each_point_sits_where_its_values_put_it_and_drags_to_them() {
        let params: Vec<f32> = PLUCKED_PARAMS.iter().map(|d| d.default).collect();
        let editor = editor(&params);
        let size = Size::new(212.0, 110.0);
        let stages = editor.stages();
        let total = stages.total();
        for (handle, point) in EnvelopeEditor::points(&stages, total, plot_rect(size)) {
            assert_eq!(editor.handle_at(point, size), Some(handle));
        }
        // The fall point dragged to the middle of the plot, half way up.
        let plot = plot_rect(size);
        let at = Point::new(plot.x + plot.width / 2.0, plot.y + plot.height / 2.0);
        let updates = editor.dragged(Handle::Fall, stages, total, at, size);
        assert_eq!(updates[0].0, param::DECAY);
        assert!((updates[0].1 - (total / 2.0 - stages.attack)).abs() < 1e-3);
        assert_eq!(updates[1], (param::SUSTAIN, 0.5));
        // A drag past either end stays in the parameter's range.
        let far = editor.dragged(Handle::Peak, stages, total, Point::new(1e6, 0.0), size);
        assert_eq!(
            far,
            vec![(param::ATTACK, PLUCKED_PARAMS[param::ATTACK].max)]
        );
        let before = editor.dragged(Handle::End, stages, total, Point::new(-50.0, 0.0), size);
        assert_eq!(before[0].1, PLUCKED_PARAMS[param::RELEASE].min);
    }

    #[test]
    fn a_drum_pad_envelope_edits_that_pad_and_not_the_track_instrument() {
        let params = foniq_instruments::sampler_params::SAMPLER_PARAMS
            .iter()
            .map(|d| d.default)
            .collect::<Vec<_>>();
        let track_id = TrackId::new();
        let device = DeviceParams {
            slot: DeviceSlot::DrumPad(3),
            kind: foniq_core::device_preset::DevicePresetKind::Instrument(
                foniq_core::midi::InstrumentKind::Sampler,
            ),
            params: &params,
            descriptors: foniq_instruments::sampler_params::SAMPLER_PARAMS,
            bypass: false,
            plugin: false,
        };
        let editor = EnvelopeEditor::from_first(track_id, device, 0, Color::WHITE);
        assert_eq!(editor.adsr.release, 3);
        let size = Size::new(200.0, 80.0);
        let stages = editor.stages();
        let updates = editor.dragged(
            Handle::Hold,
            stages,
            stages.total(),
            Point::new(100.0, 40.0),
            size,
        );
        let message = Message::Devices(editor.slot.set_all(track_id, updates));
        assert!(matches!(
            message,
            Message::Devices(crate::domains::devices::DevicesMsg::SetDrumPadParams(id, 3, _)) if id == track_id
        ));
    }

    #[test]
    fn a_hold_delays_the_fall_and_the_points_still_drag_to_their_values() {
        use foniq_instruments::sampler::{param, SAMPLER_PARAMS};
        let mut params: Vec<f32> = SAMPLER_PARAMS.iter().map(|d| d.default).collect();
        params[param::ATTACK] = 0.1;
        params[param::HOLD] = 0.5;
        params[param::DECAY] = 0.2;
        params[param::SUSTAIN] = 0.5;
        let editor = EnvelopeEditor {
            track_id: TrackId::new(),
            slot: DeviceSlot::Instrument,
            params: &params,
            descriptors: SAMPLER_PARAMS,
            adsr: Adsr {
                attack: param::ATTACK,
                decay: param::DECAY,
                sustain: param::SUSTAIN,
                release: param::RELEASE,
            },
            accent: Color::WHITE,
            shape: Shape::Adsr,
            peak_param: None,
            decay_times: 1.0,
        }
        .holding(param::HOLD);
        let size = Size::new(212.0, 110.0);
        let stages = editor.stages();
        assert_eq!(stages.peak, 0.5);
        let total = stages.total();
        for (handle, point) in EnvelopeEditor::points(&stages, total, plot_rect(size)) {
            assert_eq!(editor.handle_at(point, size), Some(handle));
        }
        // Each point dragged to where it already is keeps its value.
        for (handle, point) in EnvelopeEditor::points(&stages, total, plot_rect(size)) {
            for (index, value) in editor.dragged(handle, stages, total, point, size) {
                assert!((value - params[index]).abs() < 1e-3, "{index}: {value}");
            }
        }
    }

    fn hybrid_editor(params: &[f32], shape: Shape) -> EnvelopeEditor<'_> {
        use foniq_instruments::hybrid::{param, HYBRID_PARAMS};
        EnvelopeEditor {
            track_id: TrackId::new(),
            slot: DeviceSlot::Instrument,
            params,
            descriptors: HYBRID_PARAMS,
            adsr: Adsr {
                attack: param::ATTACK,
                decay: param::DECAY,
                sustain: param::SUSTAIN,
                release: param::RELEASE,
            },
            accent: Color::WHITE,
            shape,
            peak_param: None,
            decay_times: 1.0,
        }
    }

    #[test]
    fn an_ad_envelope_falls_to_silence_and_its_fall_only_times_the_decay() {
        use foniq_instruments::hybrid::{param, HYBRID_PARAMS};
        let params: Vec<f32> = HYBRID_PARAMS.iter().map(|d| d.default).collect();
        let editor = hybrid_editor(&params, Shape::Ad);
        let size = Size::new(212.0, 110.0);
        let stages = editor.stages();
        assert_eq!(
            (stages.sustain, stages.release, stages.hold()),
            (0.0, 0.0, 0.0)
        );
        let plot = plot_rect(size);
        let shown = editor.shown_points(&stages, stages.total(), plot);
        let handles: Vec<Handle> = shown.iter().map(|(handle, _)| *handle).collect();
        assert_eq!(handles, vec![Handle::Peak, Handle::Fall]);
        // The fall point sits on the floor, and dragging it up keeps it there.
        assert!((shown[1].1.y - (plot.y + plot.height)).abs() < 1e-3);
        let at = Point::new(plot.x + plot.width / 2.0, plot.y);
        let updates = editor.dragged(Handle::Fall, stages, stages.total(), at, size);
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].0, param::DECAY);
    }

    #[test]
    fn an_ar_envelope_holds_full_level_then_releases() {
        use foniq_instruments::hybrid::HYBRID_PARAMS;
        let params: Vec<f32> = HYBRID_PARAMS.iter().map(|d| d.default).collect();
        let editor = hybrid_editor(&params, Shape::Ar);
        let stages = editor.stages();
        assert_eq!((stages.decay, stages.sustain), (0.0, 1.0));
        assert!(stages.hold() > 0.0);
        let plot = plot_rect(Size::new(212.0, 110.0));
        let handles: Vec<Handle> = editor
            .shown_points(&stages, stages.total(), plot)
            .iter()
            .map(|(handle, _)| *handle)
            .collect();
        assert_eq!(handles, vec![Handle::Peak, Handle::End]);
    }

    #[test]
    fn the_hybrid_modes_pick_their_shape() {
        use foniq_instruments::hybrid::envelope_mode;
        assert_eq!(Shape::from_mode(envelope_mode::ADSR as f32), Shape::Adsr);
        assert_eq!(Shape::from_mode(envelope_mode::AD as f32), Shape::Ad);
        assert_eq!(Shape::from_mode(envelope_mode::AR as f32), Shape::Ar);
        assert_eq!(Shape::from_mode(f32::NAN), Shape::Adsr);
    }
}
