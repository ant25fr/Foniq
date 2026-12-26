//! Controls every built-in device body is built from: parameter knobs with
//! a readable value you can click to type into, segmented choices, and
//! headings. Sizes are in logical pixels, which Interface Scale multiplies.

use std::cell::RefCell;
use std::collections::HashMap;

use foniq_core::effect::ParamDescriptor;
use foniq_core::id::TrackId;
use iced::widget::{button, canvas, column, container, pick_list, row, text, text_input, Space};
use iced::{Alignment, Color, Element, Length, Theme};

use crate::domains::device_params::{DeviceParams, DeviceSlot};
use crate::domains::param_entry::{param_format, EntryMsg, ValueEntry};
use crate::message::Message;
use crate::theme as th;
use crate::widgets::control_style;
use crate::widgets::effect_knob::{EffectKnobWidget, KnobTarget};
use crate::widgets::on_blur::on_blur;

pub const HEADING_SIZE: f32 = 10.0;
pub const LABEL_SIZE: f32 = 10.0;
pub const VALUE_SIZE: f32 = 11.0;
/// Height of a knob's label and value lines together, for layouts that
/// size the knob from the space left.
pub const KNOB_TEXT_H: f32 = 38.0;
pub const KNOB_MIN: f32 = 36.0;
pub const KNOB_MAX: f32 = 76.0;
/// The knob beside a value on a single-line row.
pub const SMALL_KNOB: f32 = 18.0;
/// A level meter with its scale, under a heading.
pub const METER_W: f32 = 58.0;

/// Only one value is typed into at a time, so every entry shares this id.
pub fn entry_id() -> text_input::Id {
    text_input::Id::new("device-value-entry")
}

/// A track's live automation, as (slot, param index) -> normalized value.
type LiveAutomation = (TrackId, HashMap<(DeviceSlot, usize), f32>);

thread_local! {
    /// The automation values at the playhead for the device panel being
    /// built, as (track, (slot, param index) -> normalized value). Set for
    /// the duration of one panel build so every knob in it can follow its
    /// lane's curve; cleared by the guard when the build ends.
    static AUTOMATION_LIVE: RefCell<Option<LiveAutomation>> = const { RefCell::new(None) };
}

/// Publish the live automation values for the device panel about to be built.
pub fn set_automation_live(track_id: TrackId, values: HashMap<(DeviceSlot, usize), f32>) {
    AUTOMATION_LIVE.with(|cell| *cell.borrow_mut() = Some((track_id, values)));
}

/// Clear the values published by [`set_automation_live`].
pub fn clear_automation_live() {
    AUTOMATION_LIVE.with(|cell| *cell.borrow_mut() = None);
    MODULATION_RANGES.with(|cell| *cell.borrow_mut() = None);
}

type ModulationRanges = (TrackId, HashMap<(DeviceSlot, usize), (f32, f32)>);

thread_local! {
    /// How far the modulators of the track being built move each control,
    /// below and above its value, as shares of its range. Set and cleared
    /// with the automation values.
    static MODULATION_RANGES: RefCell<Option<ModulationRanges>> = const { RefCell::new(None) };
}

/// Publish the modulation ranges for the device panel about to be built.
pub fn set_modulation_ranges(track_id: TrackId, ranges: HashMap<(DeviceSlot, usize), (f32, f32)>) {
    MODULATION_RANGES.with(|cell| *cell.borrow_mut() = Some((track_id, ranges)));
}

/// How far modulators move one control, when any does.
pub fn modulation_range(track_id: TrackId, slot: DeviceSlot, index: usize) -> Option<(f32, f32)> {
    MODULATION_RANGES.with(|cell| {
        cell.borrow()
            .as_ref()
            .filter(|(tid, _)| *tid == track_id)
            .and_then(|(_, map)| map.get(&(slot, index)).copied())
    })
}

/// The reach of `modulators` on each control they move: an envelope moves
/// one way, from zero to its amount; an LFO or a random source both ways.
/// Disabled modulators move nothing.
pub fn modulation_ranges_of(
    modulators: &[foniq_core::modulation::Modulator],
) -> HashMap<(DeviceSlot, usize), (f32, f32)> {
    use foniq_core::automation::AutomationTarget;
    use foniq_core::modulation::ModulatorKind;
    let mut ranges: HashMap<(DeviceSlot, usize), (f32, f32)> = HashMap::new();
    for modulator in modulators.iter().filter(|m| m.settings.enabled) {
        for link in &modulator.links {
            let key = match link.target {
                AutomationTarget::EffectParam {
                    effect_id,
                    param_index,
                } => (DeviceSlot::Effect(effect_id), param_index),
                AutomationTarget::InstrumentParam { param_index } => {
                    (DeviceSlot::Instrument, param_index)
                }
                _ => continue,
            };
            let amount = if link.amount.is_finite() {
                link.amount.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            let (below, above) = match modulator.settings.kind {
                ModulatorKind::Envelope => (amount.min(0.0), amount.max(0.0)),
                _ => (-amount.abs(), amount.abs()),
            };
            let range = ranges.entry(key).or_default();
            range.0 += below;
            range.1 += above;
        }
    }
    ranges
}

/// The normalized live value of one control at the playhead, when a lane
/// drives it (and is not overridden by a manual touch).
pub fn automation_live_value(track_id: TrackId, slot: DeviceSlot, index: usize) -> Option<f32> {
    AUTOMATION_LIVE.with(|cell| {
        cell.borrow()
            .as_ref()
            .filter(|(tid, _)| *tid == track_id)
            .and_then(|(_, map)| map.get(&(slot, index)).copied())
    })
}

/// The value a control should display: the lane's value at the playhead
/// denormalized into the descriptor's range, else the manual value.
pub fn automation_display_value(
    track_id: TrackId,
    slot: DeviceSlot,
    index: usize,
    descriptor: &ParamDescriptor,
    manual: f32,
) -> f32 {
    match automation_live_value(track_id, slot, index) {
        Some(norm) => descriptor.min + norm.clamp(0.0, 1.0) * (descriptor.max - descriptor.min),
        None => manual,
    }
}

/// Knob diameter for a control column `height` tall.
pub fn knob_size(height: f32) -> f32 {
    (height - KNOB_TEXT_H).clamp(KNOB_MIN, KNOB_MAX)
}

/// How wide `content` sets in `font` at `size`.
pub fn text_width(content: &str, size: f32, font: iced::Font) -> f32 {
    use iced::advanced::text::Paragraph as _;
    <iced::Renderer as iced::advanced::text::Renderer>::Paragraph::with_text(iced::advanced::Text {
        content,
        bounds: iced::Size::INFINITY,
        size: size.into(),
        line_height: Default::default(),
        font,
        horizontal_alignment: iced::alignment::Horizontal::Left,
        vertical_alignment: iced::alignment::Vertical::Top,
        shaping: iced::widget::text::Shaping::Advanced,
        wrapping: iced::widget::text::Wrapping::None,
    })
    .min_width()
}

/// A group heading inside a device body, such as "Input" or "Output (dB)".
pub fn heading<'a>(label: impl text::IntoFragment<'a>) -> text::Text<'a, Theme> {
    text(label).size(HEADING_SIZE).color(th::text_dim())
}

/// One built-in effect parameter, as the device body shows it.
#[derive(Clone, Copy)]
pub struct Param<'a> {
    pub track_id: TrackId,
    pub device: DeviceParams<'a>,
    pub index: usize,
    pub accent: Color,
    pub entry: Option<&'a ValueEntry>,
    target: Option<KnobTarget>,
    label: Option<&'a str>,
    host_rate: Option<u32>,
    drag: bool,
    whole: bool,
}

impl<'a> Param<'a> {
    pub fn new(
        track_id: TrackId,
        device: impl Into<DeviceParams<'a>>,
        index: usize,
        accent: Color,
        entry: Option<&'a ValueEntry>,
    ) -> Self {
        Self {
            track_id,
            device: device.into(),
            index,
            accent,
            entry,
            target: None,
            label: None,
            host_rate: None,
            drag: false,
            whole: false,
        }
    }

    /// Lets the value itself be dragged up and down, besides being typed.
    pub fn draggable(mut self) -> Self {
        self.drag = true;
        self
    }

    /// `draggable`, in steps of one.
    pub fn draggable_whole(mut self) -> Self {
        self.whole = true;
        self.draggable()
    }

    /// The sample rate the device runs at, for values that read as a
    /// share of it.
    pub fn host_rate(mut self, rate: u32) -> Self {
        self.host_rate = Some(rate);
        self
    }

    /// Replaces the knob's linear travel, as Gain does for its dB curve.
    pub fn knob_target(mut self, target: KnobTarget) -> Self {
        self.target = Some(target);
        self
    }

    /// Replaces the descriptor's name where the device says it shorter.
    pub fn label(mut self, label: &'a str) -> Self {
        self.label = Some(label);
        self
    }

    fn value(&self) -> f32 {
        // While a lane drives this parameter, the control shows the curve's
        // value at the playhead instead of the static one.
        match self.descriptor() {
            Some(d) => automation_display_value(
                self.track_id,
                self.device.slot,
                self.index,
                d,
                self.device.value(self.index),
            ),
            None => self.device.value(self.index),
        }
    }

    fn descriptor(&self) -> Option<&'static foniq_core::effect::ParamDescriptor> {
        self.device.descriptors.get(self.index)
    }

    pub fn knob(&self) -> EffectKnobWidget {
        let (min, max, default) = self
            .descriptor()
            .map_or((0.0, 1.0, 0.0), |d| (d.min, d.max, d.default));
        let mut knob = match self.device.slot {
            DeviceSlot::Effect(effect_id) => EffectKnobWidget::new(
                self.track_id,
                effect_id,
                self.index,
                self.value(),
                min,
                max,
                default,
                self.accent,
            ),
            DeviceSlot::Instrument => EffectKnobWidget::for_instrument(
                self.track_id,
                self.index,
                self.value(),
                min,
                max,
                default,
                self.accent,
            ),
            DeviceSlot::DrumPad(_) => {
                let mut knob = EffectKnobWidget::for_instrument(
                    self.track_id,
                    self.index,
                    self.value(),
                    min,
                    max,
                    default,
                    self.accent,
                );
                knob.target = KnobTarget::Device(self.device.slot);
                knob
            }
        };
        if let Some(target) = self.target {
            knob.target = target;
        }
        knob.modulation = modulation_range(self.track_id, self.device.slot, self.index);
        // A gain knob has its own curve, which the wheel follows by position.
        let own_curve = matches!(knob.target, KnobTarget::GainDb(_));
        knob.format = self.descriptor().filter(|_| !own_curve).map(|d| {
            crate::domains::param_entry::wheel_format(
                self.device.kind,
                self.index,
                d,
                self.host_rate,
            )
        });
        knob
    }

    pub fn name(&self) -> &'a str {
        self.label
            .or_else(|| self.descriptor().map(|d| d.name))
            .unwrap_or("")
    }

    /// The value with its unit. Clicking it starts typing a new one.
    pub fn value_entry(&self) -> Element<'a, Message> {
        let Some(descriptor) = self.descriptor() else {
            return text("").into();
        };
        let format = param_format(self.device.kind, self.index, descriptor, self.host_rate);
        let accent = self.accent;
        if let Some(entry) = self
            .entry
            .filter(|entry| entry.is_for(self.device.slot, self.index))
        {
            let invalid = entry.invalid;
            let field = text_input("", &entry.text)
                .id(entry_id())
                .on_input(|text| Message::ParamEntry(EntryMsg::Edit(text)))
                .on_submit(Message::ParamEntry(EntryMsg::Submit))
                .size(VALUE_SIZE)
                .font(crate::typography::PERFORM_TECH)
                .padding([0, 3])
                .width(Length::Fixed(64.0))
                .align_x(Alignment::Center)
                .style(move |_theme: &Theme, _status| text_input::Style {
                    background: th::bg_dark().into(),
                    border: iced::Border {
                        color: if invalid { th::danger() } else { accent },
                        width: 1.0,
                        radius: 2.0.into(),
                    },
                    icon: th::text_dim(),
                    placeholder: th::text_muted(),
                    value: th::text(),
                    selection: th::with_alpha(accent, 0.35),
                });
            return on_blur(field, true, Message::ParamEntry(EntryMsg::Submit)).into();
        }
        let begin = Message::ParamEntry(EntryMsg::Begin {
            track_id: self.track_id,
            slot: self.device.slot,
            index: self.index,
            text: format.edit_text(self.value()),
        });
        if self.drag {
            let value = crate::widgets::drag_value::DragValue {
                track_id: self.track_id,
                slot: self.device.slot,
                index: self.index,
                value: self.value(),
                min: descriptor.min,
                max: descriptor.max,
                whole: self.whole,
                label: format.format(self.value()),
                size: VALUE_SIZE,
                accent,
                click: begin,
            };
            return canvas(value)
                .width(self.value_width().max(36.0))
                .height(VALUE_SIZE + 6.0)
                .into();
        }
        button(
            text(format.format(self.value()))
                .size(VALUE_SIZE)
                .font(crate::typography::PERFORM_TECH)
                .wrapping(text::Wrapping::None),
        )
        .on_press(begin)
        .padding([0, 2])
        .style(move |_theme: &Theme, status| button::Style {
            background: None,
            text_color: if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                accent
            } else {
                th::text()
            },
            ..Default::default()
        })
        .into()
    }

    /// The value with a small knob beside it.
    /// `control`, saying how this parameter's knob is used.
    fn helped(&self, control: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
        crate::widgets::help::help(control, crate::widgets::help::knob_help(self.name()))
    }

    pub fn value_knob(&self) -> Element<'a, Message> {
        self.helped(self.value_and_knob())
    }

    fn value_and_knob(&self) -> iced::widget::Row<'a, Message> {
        row![
            self.value_entry(),
            canvas(self.knob()).width(SMALL_KNOB).height(SMALL_KNOB),
        ]
        .spacing(2)
        .align_y(Alignment::Center)
    }

    /// Name, value and small knob on one line, for the shortest cards.
    pub fn line_item(&self) -> Element<'a, Message> {
        let control = row![
            text(self.name())
                .size(LABEL_SIZE)
                .color(th::text_dim())
                .wrapping(text::Wrapping::None),
            self.value_and_knob(),
        ]
        .spacing(4)
        .align_y(Alignment::Center);
        self.helped(control)
    }

    /// The value with its unit, as [`Self::value_entry`] shows it.
    pub fn value_text(&self) -> String {
        self.descriptor().map_or(String::new(), |descriptor| {
            param_format(self.device.kind, self.index, descriptor, self.host_rate)
                .format(self.value())
        })
    }

    /// How wide the value sets, its button's padding included.
    pub fn value_width(&self) -> f32 {
        text_width(
            &self.value_text(),
            VALUE_SIZE,
            crate::typography::PERFORM_TECH,
        ) + 4.0
    }

    /// How wide [`Self::line_item`] sets with the value it shows now.
    pub fn line_width(&self) -> f32 {
        text_width(self.name(), LABEL_SIZE, iced::Font::DEFAULT)
            + 4.0
            + self.value_width()
            + 2.0
            + SMALL_KNOB
    }

    /// A switch named `label`, lit while this parameter is on.
    pub fn switch(&self, label: &'a str) -> Element<'a, Message> {
        let on = self.value() >= 0.5;
        toggle(
            text(label)
                .size(LABEL_SIZE)
                .wrapping(text::Wrapping::None)
                .into(),
            on,
            self.device
                .slot
                .set(self.track_id, self.index, if on { 0.0 } else { 1.0 }),
            self.accent,
        )
    }

    /// A dropdown of this parameter's choices, `names[first..]`, each set as
    /// its index.
    pub fn choices(&self, names: &'static [&'static str], first: usize) -> Element<'a, Message> {
        let (track_id, slot, index) = (self.track_id, self.device.slot, self.index);
        let options: Vec<Named> = (first..names.len()).map(|n| Named(n, names[n])).collect();
        let selected = chosen(self.value(), first, names.len());
        dropdown(options, Named(selected, names[selected]), move |named| {
            slot.set(track_id, index, named.0 as f32)
        })
    }

    /// Knob, name and value stacked, as most device controls read.
    pub fn column(&self, knob_size: f32) -> Element<'a, Message> {
        let control = column![
            canvas(self.knob()).width(knob_size).height(knob_size),
            text(self.name())
                .size(LABEL_SIZE)
                .color(th::text_dim())
                .wrapping(text::Wrapping::None),
            self.value_entry(),
        ]
        .spacing(2)
        .align_x(Alignment::Center);
        self.helped(control)
    }

    /// Name on the left, value and knob on the right, for narrow panels
    /// that list one parameter per line.
    pub fn row(&self, knob_size: f32) -> Element<'a, Message> {
        let control = row![
            text(self.name())
                .size(LABEL_SIZE)
                .color(th::text_dim())
                .wrapping(text::Wrapping::None),
            Space::with_width(Length::Fill),
            self.value_entry(),
            canvas(self.knob()).width(knob_size).height(knob_size),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        self.helped(control)
    }
}

/// A level meter under its heading.
/// A choice and its name, for a dropdown.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Named(usize, &'static str);

impl std::fmt::Display for Named {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}

/// The choice a stored value names: the nearest, within `first..count`.
fn chosen(value: f32, first: usize, count: usize) -> usize {
    (value.round().max(0.0) as usize).clamp(first, count - 1)
}

pub fn level_column<'a>(
    name: &'a str,
    levels: foniq_engine::metering::MeterValues,
) -> Element<'a, Message> {
    column![
        heading(name),
        canvas(crate::widgets::level_meter::LevelMeter { levels })
            .width(crate::widgets::level_meter::WIDTH)
            .height(Length::Fill),
    ]
    .spacing(2)
    .width(METER_W)
    .into()
}

/// How wide a [`toggle`] around `label` sets.
pub fn switch_width(label: &str) -> f32 {
    text_width(label, LABEL_SIZE, iced::Font::DEFAULT) + 14.0
}

/// A small button that is lit with the track accent while `on`.
pub fn toggle<'a>(
    label: Element<'a, Message>,
    on: bool,
    message: Message,
    accent: Color,
) -> Element<'a, Message> {
    button(label)
        .on_press(message)
        .padding([2, 6])
        .style(control_style::style(on.then_some(accent)))
        .into()
}

/// A row of mutually exclusive choices, the chosen one filled with the
/// track accent.
pub fn segmented<'a, T: Copy + PartialEq + 'a>(
    options: &[(T, &'a str)],
    selected: T,
    on_select: impl Fn(T) -> Message,
    accent: Color,
) -> Element<'a, Message> {
    let count = options.len();
    let mut choices = row![].spacing(0);
    for (position, (value, label)) in options.iter().copied().enumerate() {
        let chosen = value == selected;
        let radius = iced::border::Radius {
            top_left: if position == 0 { 3.0 } else { 0.0 },
            bottom_left: if position == 0 { 3.0 } else { 0.0 },
            top_right: if position + 1 == count { 3.0 } else { 0.0 },
            bottom_right: if position + 1 == count { 3.0 } else { 0.0 },
        };
        choices = choices.push(
            button(text(label).size(LABEL_SIZE).wrapping(text::Wrapping::None))
                .on_press(on_select(value))
                .padding([3, 10])
                .style(move |_theme: &Theme, status| button::Style {
                    border: iced::Border {
                        radius,
                        ..Default::default()
                    },
                    ..control_style::styled(chosen.then_some(accent), status)
                }),
        );
    }
    choices.into()
}

/// Text tabs across a card, the chosen one underlined in the track accent,
/// for cards that show one of their sections at a time.
pub fn tabs<'a, T: Copy + PartialEq + 'a>(
    options: &[(T, &'a str)],
    selected: T,
    on_select: impl Fn(T) -> Message,
    accent: Color,
) -> Element<'a, Message> {
    let mut strip = row![].spacing(14);
    for (value, label) in options.iter().copied() {
        let chosen = value == selected;
        let name = text(label)
            .size(LABEL_SIZE + 1.0)
            .wrapping(text::Wrapping::None)
            .color(if chosen { th::text() } else { th::text_dim() });
        let underline = container(Space::new(Length::Fill, 2.0)).style(move |_theme: &Theme| {
            container::Style {
                background: chosen.then(|| accent.into()),
                ..Default::default()
            }
        });
        strip = strip.push(
            button(column![name, underline].spacing(3).width(Length::Shrink))
                .on_press(on_select(value))
                .padding([2, 0])
                .style(|_theme: &Theme, _status| button::Style::default()),
        );
    }
    strip.into()
}

/// A compact choice from a list, for options too many for [`segmented`].
pub fn dropdown<'a, T: Clone + ToString + PartialEq + 'a>(
    options: Vec<T>,
    selected: T,
    on_select: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message> {
    pick_list(options, Some(selected), on_select)
        .width(Length::Fill)
        .padding([3, 5])
        .text_size(9)
        .style(control_style::list(th::accent()))
        .menu_style(|_theme: &Theme| iced::widget::overlay::menu::Style {
            background: th::bg_surface().into(),
            border: iced::Border {
                color: th::border(),
                width: 1.0,
                radius: 3.0.into(),
            },
            text_color: th::text(),
            selected_text_color: th::accent(),
            selected_background: th::bg_hover().into(),
        })
        .into()
}

/// A divider between the sections of a device body.
pub fn rule<'a>() -> Element<'a, Message> {
    container(Space::new(Length::Fill, 1.0))
        .style(|_| container::Style {
            background: Some(th::divider().into()),
            ..Default::default()
        })
        .into()
}

/// The dark band a device's plots and meters sit on, full width and
/// `height` tall, with `pad` either side.
pub fn plot_band<'a>(
    content: impl Into<Element<'a, Message>>,
    height: f32,
    pad: f32,
) -> Element<'a, Message> {
    container(content)
        .padding([6.0, pad])
        .height(height)
        .width(Length::Fill)
        .style(|_| container::Style {
            background: Some(th::bg_dark().into()),
            ..Default::default()
        })
        .into()
}

pub fn vertical_rule<'a>() -> Element<'a, Message> {
    container(Space::new(1.0, Length::Fill))
        .style(|_| container::Style {
            background: Some(th::divider().into()),
            ..Default::default()
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stored_value_names_its_nearest_choice() {
        assert_eq!(chosen(2.0, 0, 5), 2);
        assert_eq!(chosen(0.4, 0, 5), 0);
        assert_eq!(chosen(0.6, 0, 5), 1);
        assert_eq!(chosen(9.0, 0, 5), 4);
        assert_eq!(chosen(0.0, 1, 5), 1);
    }

    #[test]
    fn knobs_grow_with_the_column_and_stay_aimable() {
        assert_eq!(knob_size(0.0), KNOB_MIN);
        assert_eq!(knob_size(KNOB_TEXT_H + 40.0), 40.0);
        assert_eq!(knob_size(400.0), KNOB_MAX);
    }

    #[test]
    fn live_automation_values_denormalize_and_fall_back_to_manual() {
        let track = TrackId::new();
        let other = TrackId::new();
        let slot = DeviceSlot::Instrument;
        let fx = DeviceSlot::Effect(foniq_core::id::EffectId::new());
        let descriptor = foniq_core::effect::ParamDescriptor {
            name: "cutoff",
            min: 0.0,
            max: 200.0,
            default: 100.0,
            unit: "Hz",
        };

        clear_automation_live();
        assert_eq!(automation_live_value(track, slot, 0), None);
        assert_eq!(
            automation_display_value(track, slot, 0, &descriptor, 42.0),
            42.0
        );

        let mut values = HashMap::new();
        values.insert((slot, 0), 0.5f32);
        values.insert((fx, 3), 1.0f32);
        set_automation_live(track, values);

        assert_eq!(automation_live_value(track, slot, 0), Some(0.5));
        // Other track / other param / cleared stash -> manual value.
        assert_eq!(automation_live_value(other, slot, 0), None);
        assert_eq!(automation_live_value(track, slot, 1), None);
        assert_eq!(
            automation_display_value(other, slot, 0, &descriptor, 42.0),
            42.0
        );
        // Denormalized into the descriptor range, clamped.
        assert_eq!(
            automation_display_value(track, slot, 0, &descriptor, 42.0),
            100.0
        );
        assert_eq!(
            automation_display_value(track, fx, 3, &descriptor, 42.0),
            200.0
        );

        clear_automation_live();
        assert_eq!(automation_live_value(track, slot, 0), None);
        assert_eq!(
            automation_display_value(track, slot, 0, &descriptor, 42.0),
            42.0
        );
    }

    #[test]
    fn modulators_set_the_reach_a_knob_shows_and_an_envelope_moves_one_way() {
        use foniq_core::automation::AutomationTarget;
        use foniq_core::id::EffectId;
        use foniq_core::modulation::{ModulationLink, Modulator, ModulatorKind};
        let effect = EffectId::new();
        let link = |amount| ModulationLink {
            target: AutomationTarget::EffectParam {
                effect_id: effect,
                param_index: 2,
            },
            amount,
        };
        let mut lfo = Modulator::default();
        lfo.settings.kind = ModulatorKind::Lfo;
        lfo.settings.enabled = true;
        lfo.links.push(link(-0.25));
        let mut envelope = Modulator::default();
        envelope.settings.kind = ModulatorKind::Envelope;
        envelope.settings.enabled = true;
        envelope.links.push(link(0.5));
        let mut off = lfo.clone();
        off.settings.enabled = false;

        let ranges = modulation_ranges_of(&[lfo, envelope, off]);
        assert_eq!(
            ranges.get(&(DeviceSlot::Effect(effect), 2)),
            Some(&(-0.25, 0.75))
        );

        let track = TrackId::new();
        set_modulation_ranges(track, ranges);
        let mut knob = EffectKnobWidget::new(track, effect, 2, 0.5, 0.0, 1.0, 0.0, Color::WHITE);
        assert_eq!(knob.modulation, Some((-0.25, 0.75)));
        let (from, to) = knob.modulation_arc().expect("a ring");
        assert!(from < to);
        clear_automation_live();
        assert_eq!(modulation_range(track, DeviceSlot::Effect(effect), 2), None);
        knob.modulation = Some((f32::NAN, 0.5));
        assert_eq!(knob.modulation_arc(), None, "not a number draws nothing");
    }
}
