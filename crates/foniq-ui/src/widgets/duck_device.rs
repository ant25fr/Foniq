//! Native Duck body: the gain over a cycle or a hit above what triggers it,
//! its curve and depth; Advanced holds the attack, the hold and the band it
//! ducks. The shortest cards put the controls on a line.

use foniq_core::id::TrackId;
use foniq_dsp::duck::{band, param, trigger, CURVE_NAMES, DUCK_PARAMS, RATE_NAMES};
use iced::widget::{column, container, row};
use iced::{Alignment, Color, Element, Length, Size};

use crate::domains::device_card::{CardMsg, CardPanelState};
use crate::domains::duck::{BAND_NAMES, TRIGGER_NAMES};
use crate::domains::param_entry::ValueEntry;
use crate::message::Message;
use crate::state::UiEffect;
use crate::theme as th;
use crate::widgets::device_controls::{heading, plot_band, rule, vertical_rule, Param};
use crate::widgets::device_layout::{stack, Stack, KNOB_ROW_H};
use crate::widgets::duck_display::DuckPlot;

const PAD: f32 = 10.0;
const KNOB: f32 = crate::widgets::device_layout::ROW_KNOB;
const PLOT_MIN_H: f32 = 72.0;
const CHOICE_W: f32 = 92.0;
/// One labelled value and knob on a single-line row.
const LINE_ITEM_W: f32 = 124.0;
const LINE_GAP: f32 = 12.0;

pub const COMPACT_W: f32 = 460.0;
pub const MAX_W: f32 = 900.0;

pub const WIDTHS: crate::widgets::device_chrome::CardWidths =
    crate::widgets::device_chrome::CardWidths {
        compact: COMPACT_W,
        medium: COMPACT_W,
        expanded: COMPACT_W + 120.0,
        max: MAX_W,
    };

pub fn arrange(size: Size, advanced: bool) -> Stack {
    let below = size.height.max(0.0);
    stack(below, advanced.then_some(KNOB_ROW_H), PLOT_MIN_H)
}

pub struct DuckView<'a> {
    pub track_id: TrackId,
    pub effect: &'a UiEffect,
    pub accent: Color,
    pub panel: &'a CardPanelState,
    pub entry: Option<&'a ValueEntry>,
    pub bpm: f64,
}

/// A control of the card: what it is and the room it takes on one line.
#[derive(Clone, Copy)]
enum Control {
    Choice(&'static str, usize, &'static [&'static str]),
    Knob(usize),
}

impl<'a> DuckView<'a> {
    fn accent(&self) -> Color {
        if self.effect.bypass {
            th::text_muted()
        } else {
            self.accent
        }
    }

    fn param(&self, index: usize) -> Param<'a> {
        Param::new(self.track_id, self.effect, index, self.accent(), self.entry)
    }

    fn value(&self, index: usize) -> usize {
        self.effect
            .params
            .get(index)
            .copied()
            .unwrap_or(DUCK_PARAMS[index].default)
            .round() as usize
    }

    /// The main row: the trigger and what it needs, then the curve and depth.
    fn main_controls(&self) -> Vec<Control> {
        let mut controls = vec![Control::Choice("Trigger", param::TRIGGER, &TRIGGER_NAMES)];
        if self.value(param::TRIGGER) == trigger::SYNC {
            controls.extend([
                Control::Choice("Rate", param::RATE, &RATE_NAMES),
                Control::Choice("Curve", param::CURVE, &CURVE_NAMES),
                Control::Knob(param::AMOUNT),
                Control::Knob(param::LENGTH),
            ]);
        } else {
            controls.extend([
                Control::Knob(param::THRESHOLD),
                Control::Choice("Curve", param::CURVE, &CURVE_NAMES),
                Control::Knob(param::AMOUNT),
                Control::Knob(param::RELEASE),
            ]);
        }
        controls
    }

    fn advanced_controls(&self) -> Vec<Control> {
        let mut controls = vec![Control::Knob(param::ATTACK)];
        if self.value(param::TRIGGER) == trigger::SIDECHAIN {
            controls.push(Control::Knob(param::HOLD));
        }
        controls.push(Control::Choice("Band", param::BAND, &BAND_NAMES));
        if self.value(param::BAND) == band::LOW {
            controls.push(Control::Knob(param::CROSSOVER));
        }
        controls
    }

    /// The card header's Advanced switch.
    pub fn advanced_switch(&self) -> crate::widgets::device_chrome::Action {
        crate::widgets::device_chrome::advanced(
            self.panel.advanced,
            Message::Card(CardMsg::ToggleAdvanced(self.effect.id)),
            self.accent(),
        )
    }

    /// The plot of the gain alone, for the scope sent over the arrangement:
    /// its points are dragged as on the card.
    pub fn scope(self) -> Element<'a, Message> {
        let title = if self.value(param::TRIGGER) == trigger::SYNC {
            "Gain over one cycle (%)"
        } else {
            "Gain after a hit (%)"
        };
        column![
            heading(title),
            iced::widget::canvas(DuckPlot {
                edit: Some((self.track_id, self.effect.id)),
                params: &self.effect.params,
                bpm: self.bpm,
                accent: self.accent(),
                scope: self.panel.scope,
            })
            .width(Length::Fill)
            .height(Length::Fill),
        ]
        .spacing(2)
        .into()
    }

    pub fn view(self, size: Size) -> Element<'a, Message> {
        let stack = arrange(size, self.panel.advanced);
        let mut body = column![];
        if stack.advanced_only {
            let height = stack.advanced.unwrap_or(0.0);
            body = body.push(self.controls(self.advanced_controls(), height, size.width));
            return body.width(Length::Fill).height(Length::Fill).into();
        }
        if stack.plots > 0.0 {
            let title = if self.value(param::TRIGGER) == trigger::SYNC {
                "Gain over one cycle (%)"
            } else {
                "Gain after a hit (%)"
            };
            body = body
                .push(plot_band(
                    column![
                        heading(title),
                        iced::widget::canvas(DuckPlot {
                            edit: Some((self.track_id, self.effect.id)),
                            params: &self.effect.params,
                            bpm: self.bpm,
                            accent: self.accent(),
                            scope: self.panel.scope,
                        })
                        .width(Length::Fill)
                        .height(Length::Fill),
                    ]
                    .spacing(2),
                    stack.plots,
                    PAD,
                ))
                .push(rule());
        }
        body = body.push(self.controls(self.main_controls(), stack.knob_row, size.width));
        if let Some(height) = stack.advanced {
            body =
                body.push(rule())
                    .push(self.controls(self.advanced_controls(), height, size.width));
        }
        body.width(Length::Fill).height(Length::Fill).into()
    }

    /// Controls in a row of columns, or on one line when the row is short,
    /// where they leave from the end as room runs out.
    fn controls(&self, controls: Vec<Control>, height: f32, width: f32) -> Element<'a, Message> {
        let short = height < KNOB_ROW_H;
        let mut line = row![].align_y(Alignment::Center);
        if short {
            let mut room = width - PAD * 2.0;
            for control in controls {
                let (element, taken): (Element<'a, Message>, f32) = match control {
                    Control::Choice(_, index, names) => (
                        container(self.param(index).choices(names, 0))
                            .width(CHOICE_W)
                            .into(),
                        CHOICE_W,
                    ),
                    Control::Knob(index) => (self.param(index).line_item(), LINE_ITEM_W),
                };
                if taken > room {
                    break;
                }
                room -= taken + LINE_GAP;
                line = line.push(element);
            }
            return container(line.spacing(LINE_GAP))
                .padding([0.0, PAD])
                .height(height)
                .center_y(height)
                .into();
        }
        for (position, control) in controls.into_iter().enumerate() {
            let element: Element<'a, Message> = match control {
                Control::Choice(name, index, names) => column![
                    heading(name),
                    container(self.param(index).choices(names, 0)).width(CHOICE_W - 12.0)
                ]
                .spacing(4)
                .into(),
                Control::Knob(index) => self.param(index).column(KNOB),
            };
            // The trigger stands apart from what it drives.
            if position == 1 {
                line = line.push(vertical_rule());
            }
            line = line.push(
                container(element)
                    .width(Length::Fill)
                    .max_width(LINE_ITEM_W)
                    .align_x(Alignment::Center),
            );
        }
        container(line)
            .padding([4.0, PAD])
            .height(height)
            .center_y(height)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::device_layout::LINE_H;

    #[test]
    fn every_supported_size_fits_without_scrolling() {
        for width in [COMPACT_W, MAX_W] {
            for height in (56..=420).step_by(2).map(|height| height as f32) {
                for advanced in [false, true] {
                    let stack = arrange(Size::new(width, height), advanced);
                    let context = format!("{width}x{height} {advanced}: {stack:?}");
                    let mut used = 0.0;
                    if stack.advanced_only {
                        used += stack.advanced.unwrap();
                        assert!(stack.advanced.unwrap() >= LINE_H - 0.01, "{context}");
                    } else {
                        if stack.plots > 0.0 {
                            used += stack.plots + 1.0;
                            assert!(stack.plots >= PLOT_MIN_H, "{context}");
                        }
                        used += stack.knob_row + stack.advanced.map_or(0.0, |h| h + 1.0);
                        assert!(stack.knob_row >= LINE_H, "{context}");
                    }
                    assert!(used <= height + 0.01, "{context}");
                }
            }
        }
    }
}
