//! Native rotary controls with parameter-specific scaling and undo gestures.

use std::time::{Duration, Instant};

use iced::keyboard;
use iced::mouse;
use iced::widget::{canvas, column, text};
use iced::{Color, Element, Length, Rectangle, Renderer, Theme};

use crate::message::Message;
use crate::state::{AudioClipInspectorField, AudioClipRotaryField, UndoGestureId};
use crate::theme;
use crate::widgets::double_click::DoubleClick;
use crate::widgets::drag::ValueDrag;
use foniq_core::id::{ClipId, EffectId, TrackId};

/// 270-degree arc sweep matching DAW standards.
const ARC_START: f32 = std::f32::consts::FRAC_PI_4 * 3.0; // 135 degrees
const ARC_END: f32 = ARC_START + std::f32::consts::FRAC_PI_2 * 3.0; // 405 degrees

/// Sensitivity: full 0-1 range over ~150px of vertical drag.
const BASE_SENSITIVITY: f32 = 1.0 / 150.0;
/// Shift modifier makes it 5x finer.
const FINE_DIVISOR: f32 = 5.0;
/// Scroll step per line tick.
const SCROLL_STEP: f32 = 0.02;
/// Double-click window in milliseconds.
const DOUBLE_CLICK_MS: u64 = 300;

/// What a parameter knob controls: an effect slot or the track's
/// native instrument. Determines which message value changes emit.
#[derive(Clone, Copy)]
pub enum KnobTarget {
    Effect(EffectId),
    GainDb(EffectId),
    Instrument,
    /// A parameter of a device inside an Effect Rack.
    Rack {
        effect_id: EffectId,
        chain: usize,
        device: usize,
    },
    /// One end of the range a rack macro moves a device parameter through.
    RackRange {
        effect_id: EffectId,
        chain: usize,
        device: usize,
        high: bool,
    },
    /// A control of a modulator card.
    Modulator {
        modulator: usize,
        field: crate::domains::modulation::ModField,
    },
    /// A Velocity or Humanize knob of the MIDI effects card.
    MidiEffect(crate::domains::arrangement::MidiEffectField),
    /// Any device a `DeviceSlot` names.
    Device(crate::domains::device_params::DeviceSlot),
    /// Post-fader send amount into a bus.
    Send {
        bus_id: TrackId,
    },
    AudioClip {
        clip_id: ClipId,
        field: AudioClipRotaryField,
    },
}

/// Generalized rotary knob widget for device parameters with
/// arbitrary min/max (effects and native instruments).
pub struct EffectKnobWidget {
    pub track_id: TrackId,
    pub target: KnobTarget,
    pub param_index: usize,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub arc_color: Color,
    /// Tints the unlit part of the ring, so a knob at zero still shows
    /// what it belongs to.
    pub ring_tint: Option<Color>,
    /// Lights the ring from its top centre, for values that cut and boost.
    pub bipolar: bool,
    /// Paints the body like a console knob's coloured cap.
    pub cap: Option<KnobCap>,
    /// How far modulators move the value, below and above it, as shares
    /// of the range (-1..1); drawn as a thin ring outside the value arc.
    pub modulation: Option<(f32, f32)>,
    /// How the value reads. When known, the wheel moves it by what the
    /// reading shows (a decibel, a whole step) instead of a share of the range.
    pub format: Option<crate::domains::param_entry::ParamFormat>,
}

/// A knob body's own colour and the pointer drawn on it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KnobCap {
    pub body: Color,
    pub pointer: Color,
}

impl EffectKnobWidget {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        track_id: TrackId,
        effect_id: EffectId,
        param_index: usize,
        value: f32,
        min: f32,
        max: f32,
        default: f32,
        arc_color: Color,
    ) -> Self {
        Self {
            track_id,
            target: KnobTarget::Effect(effect_id),
            param_index,
            value,
            min,
            max,
            default,
            arc_color,
            ring_tint: None,
            bipolar: false,
            cap: None,
            modulation: crate::widgets::device_controls::modulation_range(
                track_id,
                crate::domains::device_params::DeviceSlot::Effect(effect_id),
                param_index,
            ),
            format: None,
        }
    }

    /// Knob bound to the track's native instrument parameter.
    #[allow(clippy::too_many_arguments)]
    pub fn for_instrument(
        track_id: TrackId,
        param_index: usize,
        value: f32,
        min: f32,
        max: f32,
        default: f32,
        arc_color: Color,
    ) -> Self {
        Self {
            track_id,
            target: KnobTarget::Instrument,
            param_index,
            value,
            min,
            max,
            default,
            arc_color,
            ring_tint: None,
            bipolar: false,
            cap: None,
            modulation: None,
            format: None,
        }
    }

    /// Knob bound to a track's send amount into a bus (0..1, off by
    /// default).
    pub fn for_send(track_id: TrackId, bus_id: TrackId, value: f32, arc_color: Color) -> Self {
        Self {
            track_id,
            target: KnobTarget::Send { bus_id },
            param_index: 0,
            value,
            min: 0.0,
            max: 1.0,
            default: 0.0,
            arc_color,
            ring_tint: Some(arc_color),
            bipolar: false,
            cap: None,
            modulation: None,
            // A send is a level: the wheel moves it by decibels.
            format: Some(crate::domains::param_entry::ParamFormat::Amplitude {
                floor_db: crate::domains::gain::MIN_GAIN_DB,
            }),
        }
    }

    /// Knob bound to a numeric Audio Clip Inspector parameter.
    #[allow(clippy::too_many_arguments)]
    pub fn for_audio_clip(
        track_id: TrackId,
        clip_id: ClipId,
        field: AudioClipRotaryField,
        value: f32,
        min: f32,
        max: f32,
        default: f32,
        arc_color: Color,
    ) -> Self {
        Self {
            track_id,
            target: KnobTarget::AudioClip { clip_id, field },
            param_index: 0,
            value,
            min,
            max,
            default,
            arc_color,
            ring_tint: None,
            bipolar: false,
            cap: None,
            modulation: None,
            format: Some(match field {
                AudioClipRotaryField::Gain => crate::domains::param_entry::ParamFormat::Decibels,
                AudioClipRotaryField::Transpose => {
                    crate::domains::param_entry::ParamFormat::Stepped(1.0)
                }
                // A fade's knob position, 0..1.
                AudioClipRotaryField::FadeIn | AudioClipRotaryField::FadeOut => {
                    crate::domains::param_entry::ParamFormat::Percent
                }
            }),
        }
    }

    fn immediate_value_message(&self, value: f32) -> Message {
        match self.target {
            KnobTarget::Effect(effect_id) | KnobTarget::GainDb(effect_id) => {
                Message::set_effect_param(self.track_id, effect_id, self.param_index, value)
            }
            KnobTarget::Instrument => {
                Message::set_instrument_param(self.track_id, self.param_index, value)
            }
            KnobTarget::Rack {
                effect_id,
                chain,
                device,
            } => Message::Rack(crate::domains::rack::RackMsg {
                track_id: self.track_id,
                effect_id,
                edit: crate::domains::rack::RackEdit::SetDeviceParam {
                    chain,
                    device,
                    param: self.param_index,
                    value,
                },
            }),
            KnobTarget::RackRange {
                effect_id,
                chain,
                device,
                high,
            } => Message::Rack(crate::domains::rack::RackMsg {
                track_id: self.track_id,
                effect_id,
                edit: crate::domains::rack::RackEdit::SetMapRange {
                    chain,
                    device,
                    param: self.param_index,
                    high,
                    value,
                },
            }),
            KnobTarget::Modulator { modulator, field } => {
                Message::Modulation(crate::domains::modulation::ModulationMsg::SetField(
                    self.track_id,
                    modulator,
                    field,
                    value,
                ))
            }
            KnobTarget::MidiEffect(field) => Message::Arrangement(
                crate::domains::arrangement::ArrangementMsg::SetMidiEffectField(
                    self.track_id,
                    field,
                    value,
                ),
            ),
            KnobTarget::Device(slot) => slot.set(self.track_id, self.param_index, value),
            KnobTarget::Send { bus_id } => Message::set_send(self.track_id, bus_id, value),
            KnobTarget::AudioClip { clip_id, field } => Message::Arrangement(
                crate::domains::arrangement::ArrangementMsg::SetAudioClipRotaryValue {
                    track_id: self.track_id,
                    clip_id,
                    field,
                    value,
                },
            ),
        }
    }

    fn drag_value_message(&self, value: f32) -> Message {
        match self.target {
            KnobTarget::AudioClip {
                clip_id,
                field: AudioClipRotaryField::Transpose,
            } => Message::Arrangement(
                crate::domains::arrangement::ArrangementMsg::AudioClipInspectorInputChanged {
                    clip_id,
                    field: AudioClipInspectorField::Transpose,
                    text: format!("{:.0}", value.round()),
                },
            ),
            _ => self.immediate_value_message(value),
        }
    }

    fn release_message(&self) -> Option<Message> {
        match self.target {
            KnobTarget::AudioClip {
                clip_id,
                field: AudioClipRotaryField::Transpose,
            } => Some(Message::Arrangement(
                crate::domains::arrangement::ArrangementMsg::SubmitAudioClipInspectorField {
                    track_id: self.track_id,
                    clip_id,
                    field: AudioClipInspectorField::Transpose,
                },
            )),
            _ => None,
        }
    }

    fn wheel_value_message(&self, value: f32) -> Message {
        match self.target {
            KnobTarget::AudioClip {
                clip_id,
                field: AudioClipRotaryField::Transpose,
            } => Message::Arrangement(
                crate::domains::arrangement::ArrangementMsg::PreviewAudioClipRotaryValue {
                    track_id: self.track_id,
                    clip_id,
                    field: AudioClipRotaryField::Transpose,
                    value,
                },
            ),
            _ => self.immediate_value_message(value),
        }
    }

    /// Normalize value to 0.0..1.0 range.
    fn normalized(&self) -> f32 {
        if matches!(self.target, KnobTarget::GainDb(_)) {
            return crate::domains::gain::knob_position(self.value);
        }
        let range = self.max - self.min;
        if range <= 0.0 {
            0.0
        } else {
            ((self.value - self.min) / range).clamp(0.0, 1.0)
        }
    }

    /// This knob lit from its centre.
    pub fn bipolar(mut self) -> Self {
        self.bipolar = true;
        self
    }

    /// This knob moving by `format` under the wheel.
    pub fn with_format(mut self, format: crate::domains::param_entry::ParamFormat) -> Self {
        self.format = Some(format);
        self
    }

    /// This knob wearing `cap`.
    pub fn with_cap(mut self, cap: KnobCap) -> Self {
        self.cap = Some(cap);
        self
    }

    /// The span of the ring lit by the value, as start and end angles, or
    /// none when the value lights no visible part of it.
    fn lit_arc(&self) -> Option<(f32, f32)> {
        let norm = self.normalized();
        let value = ARC_START + norm * (ARC_END - ARC_START);
        if self.bipolar {
            let centre = (ARC_START + ARC_END) / 2.0;
            ((norm - 0.5).abs() > 0.005).then_some((centre.min(value), centre.max(value)))
        } else {
            (norm > 0.005).then_some((ARC_START, value))
        }
    }

    /// Knob position of a value in the parameter's own units.
    fn position_of(&self, value: f32) -> f32 {
        if matches!(self.target, KnobTarget::GainDb(_)) {
            return crate::domains::gain::knob_position(value);
        }
        let range = self.max - self.min;
        if range <= 0.0 {
            0.0
        } else {
            ((value - self.min) / range).clamp(0.0, 1.0)
        }
    }

    /// The angles the modulation ring spans: where the modulators can take
    /// the value, kept within the range as the engine keeps it.
    pub(crate) fn modulation_arc(&self) -> Option<(f32, f32)> {
        let (below, above) = self.modulation?;
        let range = self.max - self.min;
        if !(below.is_finite() && above.is_finite()) || range <= 0.0 {
            return None;
        }
        let low = self.position_of((self.value + below * range).clamp(self.min, self.max));
        let high = self.position_of((self.value + above * range).clamp(self.min, self.max));
        let angle = |position: f32| ARC_START + position * (ARC_END - ARC_START);
        ((high - low) > 0.002).then(|| (angle(low), angle(high)))
    }

    /// Denormalize from 0.0..1.0 to actual value range.
    fn denormalize(&self, n: f32) -> f32 {
        if matches!(self.target, KnobTarget::GainDb(_)) {
            return crate::domains::gain::knob_amplitude(n).clamp(self.min, self.max);
        }
        self.min + n.clamp(0.0, 1.0) * (self.max - self.min)
    }
}

/// Standard width of a knob+label+value column in device cards.
pub const PARAM_COLUMN_WIDTH: f32 = 56.0;
/// Standard knob canvas size in device cards.
pub const KNOB_SIZE: f32 = 36.0;

/// The one true knob column: knob, name, value. Every device card
/// (effects and instruments) uses this so density, typography, and
/// spacing stay consistent across the whole device chain.
pub fn param_column<'a>(
    knob: EffectKnobWidget,
    label: String,
    value_text: String,
) -> Element<'a, Message> {
    let knob_canvas: Element<'a, Message> = canvas(knob)
        .width(Length::Fixed(KNOB_SIZE))
        .height(Length::Fixed(KNOB_SIZE))
        .into();
    column![
        knob_canvas,
        text(label).size(9).color(theme::text_dim()),
        text(value_text).size(9).color(theme::text()),
    ]
    .spacing(2)
    .width(Length::Fixed(PARAM_COLUMN_WIDTH))
    .align_x(iced::Alignment::Center)
    .into()
}

/// Musical value formatting shared by every device card: note names
/// for pitch params, kHz above 1000 Hz, ms below one second.
pub fn format_value(value: f32, unit: &str) -> String {
    match unit {
        "note" => crate::widgets::piano_roll::pitch_name(value.round().clamp(0.0, 127.0) as u8),
        "Hz" if value >= 1000.0 => format!("{:.1} kHz", value / 1000.0),
        "Hz" => format!("{value:.0} Hz"),
        "s" if value < 1.0 => format!("{:.0} ms", value * 1000.0),
        "s" => format!("{value:.2} s"),
        "" => format!("{value:.2}"),
        other => format!("{value:.1} {other}"),
    }
}

/// State for mouse interaction.
#[derive(Debug, Default)]
pub struct EffectKnobState {
    drag: ValueDrag,
    undo_gesture: Option<UndoGestureId>,
    /// The wheel keeps one undo gesture while the scrolling lasts; a pause
    /// or a click ends the adjustment, like Live's single undo step per
    /// parameter change.
    wheel_gesture: Option<(UndoGestureId, Instant)>,
    /// Where the wheel has taken the knob in this gesture. The view lags the
    /// notches, so several turns within one frame would all start from the
    /// old value and the knob would lose the extra ones.
    wheel_norm: Option<f32>,
    /// The same, for a knob that moves by its reading, and the part of a
    /// notch not yet taken (a touchpad sends many small ones).
    wheel_value: Option<f32>,
    wheel_carry: f32,
    /// The value the knob showed at the last notch. Once it shows another,
    /// the view has caught up, or an undo or a preset moved it: the next
    /// notch starts from there.
    wheel_shown: Option<f32>,
    shift_held: bool,
    double_click: DoubleClick,
}

/// Without a scroll for this long, the next notch opens a new undo step.
const WHEEL_GESTURE_TIMEOUT: Duration = Duration::from_secs(1);

impl canvas::Program<Message> for EffectKnobWidget {
    type State = EffectKnobState;

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let center = iced::Point::new(w / 2.0, h / 2.0);
        let radius = (w.min(h) / 2.0 - 3.0).max(6.0);
        let engaged = state.drag.is_active() || cursor.is_over(bounds);

        // Geometry: the value arc rides outside the body with clear
        // air between every element; overlapping strokes at nearly
        // identical radii were the source of the shimmer artifacts.
        let arc_radius = radius - 1.25;
        let body_radius = radius - 4.5;
        let norm = self.normalized();
        let value_angle = ARC_START + norm * (ARC_END - ARC_START);

        if let Some((from, to)) = self.modulation_arc() {
            let ring = build_arc(center, arc_radius + 2.5, from, to);
            frame.stroke(
                &ring,
                canvas::Stroke::default()
                    .with_color(theme::with_alpha(theme::text(), 0.75))
                    .with_width(1.25),
            );
        }

        // Track arc first, then the knob body on top. Round caps keep
        // the arc ends crisp.
        let round = canvas::Stroke {
            line_cap: canvas::LineCap::Round,
            ..canvas::Stroke::default()
        };
        let bg_arc = build_arc(center, arc_radius, ARC_START, ARC_END);
        let ring = self.ring_tint.map_or(theme::knob_track(), |tint| {
            theme::blend(theme::knob_track(), tint, 0.35)
        });
        frame.stroke(&bg_arc, round.with_color(ring).with_width(2.5));

        if let Some((from, to)) = self.lit_arc() {
            let value_arc = build_arc(center, arc_radius, from, to);
            let arc_color = if engaged {
                Color {
                    r: (self.arc_color.r * 1.2).min(1.0),
                    g: (self.arc_color.g * 1.2).min(1.0),
                    b: (self.arc_color.b * 1.2).min(1.0),
                    a: 1.0,
                }
            } else {
                self.arc_color
            };
            frame.stroke(&value_arc, round.with_color(arc_color).with_width(2.5));
        }

        // Knob body: filled disc, subtly lighter while engaged.
        let body = canvas::Path::circle(center, body_radius);
        let body_colour = match (self.cap, engaged) {
            (Some(cap), false) => cap.body,
            (Some(cap), true) => theme::blend(cap.body, theme::text(), 0.12),
            (None, false) => theme::knob_body(),
            (None, true) => theme::knob_body_engaged(),
        };
        frame.fill(&body, body_colour);

        // Pointer: from inside the body to its edge, rounded, never
        // touching the arc.
        let pointer_inner = body_radius * 0.35;
        let pointer_outer = body_radius - 1.0;
        let pointer = canvas::Path::line(
            iced::Point::new(
                center.x + pointer_inner * value_angle.cos(),
                center.y + pointer_inner * value_angle.sin(),
            ),
            iced::Point::new(
                center.x + pointer_outer * value_angle.cos(),
                center.y + pointer_outer * value_angle.sin(),
            ),
        );
        let pointer_colour = match (self.cap, engaged) {
            (Some(cap), _) => cap.pointer,
            (None, true) => theme::text(),
            (None, false) => theme::text_dim(),
        };
        frame.stroke(&pointer, round.with_color(pointer_colour).with_width(2.0));

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.drag.is_active() {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }

    fn update(
        &self,
        state: &mut Self::State,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        match event {
            // Track modifier keys
            canvas::Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                state.shift_held = modifiers.shift();
                return (canvas::event::Status::Ignored, None);
            }

            // Click: start drag or double-click to reset
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if cursor.is_over(bounds) {
                    // Double-click detection: reset to default
                    if let Some(pos) = cursor.position() {
                        if state.double_click.press(
                            Instant::now(),
                            pos,
                            Duration::from_millis(DOUBLE_CLICK_MS),
                            None,
                        ) {
                            state.double_click.clear();
                            return (
                                canvas::event::Status::Captured,
                                Some(self.immediate_value_message(self.default)),
                            );
                        }
                    }

                    if state.drag.grab(cursor, bounds, self.normalized()) {
                        state.undo_gesture = Some(UndoGestureId::new());
                        state.wheel_gesture = None;
                        state.wheel_norm = None;
                        state.wheel_value = None;
                        state.wheel_carry = 0.0;
                    }
                    return (canvas::event::Status::Captured, None);
                }
            }

            // Right-click on an automatable device control: "Automate" menu.
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                if cursor.is_over(bounds) {
                    let slot = match self.target {
                        KnobTarget::Effect(effect_id) | KnobTarget::GainDb(effect_id) => {
                            Some(crate::domains::device_params::DeviceSlot::Effect(effect_id))
                        }
                        KnobTarget::Instrument => {
                            Some(crate::domains::device_params::DeviceSlot::Instrument)
                        }
                        KnobTarget::Device(slot) => Some(slot),
                        KnobTarget::Send { .. }
                        | KnobTarget::AudioClip { .. }
                        | KnobTarget::Rack { .. }
                        | KnobTarget::RackRange { .. }
                        | KnobTarget::Modulator { .. }
                        | KnobTarget::MidiEffect(_) => None,
                    };
                    if let Some(slot) = slot {
                        return (
                            canvas::event::Status::Captured,
                            Some(Message::DeviceParamRightPressed {
                                track_id: self.track_id,
                                slot,
                                param_index: self.param_index,
                            }),
                        );
                    }
                }
            }

            // Release
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.drag.release() {
                    state.undo_gesture = None;
                    return (canvas::event::Status::Captured, self.release_message());
                }
            }

            // Drag: vertical movement adjusts value (up = positive).
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let sensitivity = if state.shift_held {
                    BASE_SENSITIVITY / FINE_DIVISOR
                } else {
                    BASE_SENSITIVITY
                };
                if let Some(norm) = state.drag.drag_to(cursor, 0.0, -sensitivity, 0.0..=1.0) {
                    return (
                        canvas::event::Status::Captured,
                        Some(
                            self.drag_value_message(self.denormalize(norm))
                                .in_undo_gesture(
                                    *state.undo_gesture.get_or_insert_with(UndoGestureId::new),
                                ),
                        ),
                    );
                }
            }

            // Scroll wheel
            canvas::Event::Mouse(mouse::Event::WheelScrolled { delta })
                if cursor.is_over(bounds) =>
            {
                let scroll_y = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / 20.0,
                };

                let gesture = match state.wheel_gesture {
                    Some((gesture, at)) if at.elapsed() < WHEEL_GESTURE_TIMEOUT => Some(gesture),
                    _ => None,
                };
                if gesture.is_none() {
                    state.wheel_norm = None;
                    state.wheel_value = None;
                    state.wheel_carry = 0.0;
                }
                if state.wheel_shown != Some(self.value) {
                    state.wheel_norm = None;
                    state.wheel_value = None;
                    state.wheel_shown = Some(self.value);
                }

                let new_value = if let KnobTarget::Modulator { field, .. } = self.target {
                    let base = state.wheel_value.unwrap_or(self.value);
                    let value = field.wheel(base, scroll_y, state.shift_held);
                    state.wheel_value = Some(value);
                    value
                } else if let Some(format) = self.format {
                    // Carry on from the last notch, not from the value the
                    // view has caught up with so far.
                    let base = state.wheel_value.unwrap_or(self.value);
                    let notches = if format.is_stepped() {
                        let total = state.wheel_carry + scroll_y;
                        state.wheel_carry = total.fract();
                        total.trunc()
                    } else {
                        scroll_y
                    };
                    let value = format.wheel(base, self.min, self.max, notches, state.shift_held);
                    state.wheel_value = Some(value);
                    value
                } else {
                    let step = if state.shift_held {
                        SCROLL_STEP / FINE_DIVISOR
                    } else {
                        SCROLL_STEP
                    };
                    let shown = self.normalized();
                    let norm = state.wheel_norm.unwrap_or(shown);
                    let new_norm = (norm + scroll_y * step).clamp(0.0, 1.0);
                    state.wheel_norm = Some(new_norm);
                    self.denormalize(new_norm)
                };

                let gesture = gesture.unwrap_or_else(UndoGestureId::new);
                state.wheel_gesture = Some((gesture, Instant::now()));

                return (
                    canvas::event::Status::Captured,
                    Some(self.wheel_value_message(new_value).in_undo_gesture(gesture)),
                );
            }

            _ => {}
        }

        (canvas::event::Status::Ignored, None)
    }
}

fn build_arc(center: iced::Point, radius: f32, start: f32, end: f32) -> canvas::Path {
    // Native arc geometry: true curves stay antialiased at any size,
    // unlike the segment polylines that caused visible stair-step
    // artifacting on small knobs.
    canvas::Path::new(|builder| {
        builder.arc(canvas::path::Arc {
            center,
            radius,
            start_angle: iced::Radians(start),
            end_angle: iced::Radians(end),
        });
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domains::arrangement::ArrangementMsg;
    use iced::widget::canvas::Program;

    #[test]
    fn gain_decibel_knob_keeps_unity_centered_and_emits_native_amplitude() {
        let track_id = TrackId::new();
        let effect_id = EffectId::new();
        let mut knob =
            EffectKnobWidget::new(track_id, effect_id, 0, 1.0, 0.0, 2.0, 1.0, Color::WHITE);
        knob.target = KnobTarget::GainDb(effect_id);
        assert_eq!(knob.normalized(), 0.5);
        assert!((knob.denormalize(0.25) - 0.031_622_775).abs() < 1e-6);
        assert!((knob.denormalize(0.75) - 2.0_f32.sqrt()).abs() < 1e-6);
        assert_eq!(knob.denormalize(0.0), 0.0);
        assert_eq!(knob.denormalize(0.5), 1.0);
        assert!((knob.denormalize(1.0) - 2.0).abs() < 1e-6);
        knob.value = 0.031_622_775;
        assert!((knob.normalized() - 0.25).abs() < 1e-6);
        assert!(matches!(
            knob.drag_value_message(knob.denormalize(0.25)),
            Message::Devices(crate::domains::devices::DevicesMsg::SetEffectParam(
                actual_track, actual_effect, 0, value,
            )) if actual_track == track_id && actual_effect == effect_id
                && (value - 0.031_622_775).abs() < 1e-6
        ));
    }

    #[test]
    fn a_bipolar_knob_lights_from_its_centre_toward_its_value() {
        let knob = |value: f32| {
            EffectKnobWidget::new(
                TrackId::new(),
                EffectId::new(),
                0,
                value,
                -12.0,
                12.0,
                0.0,
                Color::WHITE,
            )
        };
        let centre = (ARC_START + ARC_END) / 2.0;
        let quarter = (ARC_END - ARC_START) / 4.0;

        let (from, to) = knob(6.0).bipolar().lit_arc().unwrap();
        assert!((from - centre).abs() < 1e-5 && (to - (centre + quarter)).abs() < 1e-5);
        let (from, to) = knob(-6.0).bipolar().lit_arc().unwrap();
        assert!((from - (centre - quarter)).abs() < 1e-5 && (to - centre).abs() < 1e-5);
        assert_eq!(knob(0.0).bipolar().lit_arc(), None, "flat lights nothing");
        assert_eq!(knob(6.0).lit_arc().unwrap().0, ARC_START);
    }

    fn clip_knob(field: AudioClipRotaryField) -> EffectKnobWidget {
        EffectKnobWidget::for_audio_clip(
            TrackId::new(),
            ClipId::new(),
            field,
            0.0,
            -48.0,
            48.0,
            0.0,
            Color::WHITE,
        )
    }

    #[test]
    fn gain_knob_drag_commits_realtime_clip_values() {
        let knob = clip_knob(AudioClipRotaryField::Gain);
        assert!(matches!(
            knob.drag_value_message(-6.0),
            Message::Arrangement(ArrangementMsg::SetAudioClipRotaryValue {
                field: AudioClipRotaryField::Gain,
                value,
                ..
            }) if value == -6.0
        ));
        assert!(knob.release_message().is_none());
    }

    #[test]
    fn transpose_knob_previews_during_drag_and_renders_once_on_release() {
        let knob = clip_knob(AudioClipRotaryField::Transpose);
        assert!(matches!(
            knob.drag_value_message(7.6),
            Message::Arrangement(ArrangementMsg::AudioClipInspectorInputChanged {
                field: AudioClipInspectorField::Transpose,
                ref text,
                ..
            }) if text == "8"
        ));
        assert!(matches!(
            knob.release_message(),
            Some(Message::Arrangement(
                ArrangementMsg::SubmitAudioClipInspectorField {
                    field: AudioClipInspectorField::Transpose,
                    ..
                }
            ))
        ));
        assert!(matches!(
            knob.immediate_value_message(-12.0),
            Message::Arrangement(ArrangementMsg::SetAudioClipRotaryValue {
                field: AudioClipRotaryField::Transpose,
                value,
                ..
            }) if value == -12.0
        ));
        assert!(matches!(
            knob.wheel_value_message(5.0),
            Message::Arrangement(ArrangementMsg::PreviewAudioClipRotaryValue {
                field: AudioClipRotaryField::Transpose,
                value,
                ..
            }) if value == 5.0
        ));
    }

    #[test]
    fn wheel_notches_share_one_undo_gesture_until_a_click_ends_it() {
        let knob = EffectKnobWidget::new(
            TrackId::new(),
            EffectId::new(),
            0,
            0.5,
            0.0,
            1.0,
            0.5,
            Color::WHITE,
        );
        let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(40.0, 40.0));
        let cursor = mouse::Cursor::Available(iced::Point::new(20.0, 20.0));
        let scroll = || {
            canvas::Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
            })
        };
        let gesture_of = |message: Option<Message>| match message {
            Some(Message::UndoGesture { id, .. }) => id,
            other => panic!("a wheel notch must carry an undo gesture, got {other:?}"),
        };

        let mut state = EffectKnobState::default();
        let first = gesture_of(knob.update(&mut state, scroll(), bounds, cursor).1);
        let second = gesture_of(knob.update(&mut state, scroll(), bounds, cursor).1);
        assert_eq!(
            first, second,
            "successive wheel notches merge into one undo step"
        );

        let pressed = knob.update(
            &mut state,
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            bounds,
            cursor,
        );
        assert_eq!(pressed.0, canvas::event::Status::Captured);

        let after_click = gesture_of(knob.update(&mut state, scroll(), bounds, cursor).1);
        assert_ne!(first, after_click, "a click ends the wheel adjustment");
    }

    #[test]
    fn the_wheel_starts_from_a_value_changed_between_two_notches() {
        // An undo right after a notch: the next one must not bring back what
        // was undone.
        let (track, effect) = (TrackId::new(), EffectId::new());
        let knob =
            |value| EffectKnobWidget::new(track, effect, 0, value, 0.0, 1.0, 0.5, Color::WHITE);
        let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(40.0, 40.0));
        let cursor = mouse::Cursor::Available(iced::Point::new(20.0, 20.0));
        let mut state = EffectKnobState::default();
        let mut turn = |shown: f32| {
            let message = knob(shown)
                .update(
                    &mut state,
                    canvas::Event::Mouse(mouse::Event::WheelScrolled {
                        delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
                    }),
                    bounds,
                    cursor,
                )
                .1;
            let Some(Message::UndoGesture { edit, .. }) = message else {
                panic!("a notch carries an undo gesture");
            };
            match *edit {
                Message::Devices(crate::domains::devices::DevicesMsg::SetEffectParam(
                    _,
                    _,
                    _,
                    value,
                )) => value,
                other => panic!("unexpected {other:?}"),
            }
        };
        turn(0.5);
        let after = turn(0.2);
        assert!((after - (0.2 + SCROLL_STEP)).abs() < 1e-5, "{after}");
    }

    #[test]
    fn wheel_notches_before_the_view_catches_up_add_up() {
        // The knob is drawn from the value the app last sent back; notches
        // that arrive before the redraw must not start over from it.
        let knob = EffectKnobWidget::new(
            TrackId::new(),
            EffectId::new(),
            0,
            0.5,
            0.0,
            1.0,
            0.5,
            Color::WHITE,
        );
        let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(40.0, 40.0));
        let cursor = mouse::Cursor::Available(iced::Point::new(20.0, 20.0));
        let mut state = EffectKnobState::default();
        let mut last = 0.0;
        for _ in 0..3 {
            let message = knob
                .update(
                    &mut state,
                    canvas::Event::Mouse(mouse::Event::WheelScrolled {
                        delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
                    }),
                    bounds,
                    cursor,
                )
                .1;
            let Some(Message::UndoGesture { edit, .. }) = message else {
                panic!("a notch carries an undo gesture");
            };
            last = match *edit {
                Message::Devices(crate::domains::devices::DevicesMsg::SetEffectParam(
                    _,
                    _,
                    _,
                    value,
                )) => value,
                other => panic!("unexpected {other:?}"),
            };
        }
        assert!(
            (last - (0.5 + 3.0 * SCROLL_STEP)).abs() < 1e-5,
            "three notches reach {last}"
        );
    }
}
