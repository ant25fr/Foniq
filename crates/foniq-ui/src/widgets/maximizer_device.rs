//! Native Maximizer body: the input and reduction over the last seconds and
//! how much is taken off now, over Threshold, Ceiling, Release, Density and
//! Character; Advanced holds Stereo Link, True Peak and Gain Match. The
//! shortest cards put the controls on a line.

use std::time::{Duration, Instant};

use foniq_core::id::TrackId;
use foniq_dsp::maximizer::{param, MAXIMIZER_PARAMS};
use iced::widget::{canvas, column, container, row, text, Space};
use iced::{Alignment, Color, Element, Length, Size};

use crate::domains::device_card::{CardMsg, CardPanelState};
use crate::domains::limiter::STYLE_NAMES;
use crate::domains::maximizer::SWITCH_NAMES;
use crate::domains::param_entry::ValueEntry;
use crate::message::Message;
use crate::state::UiEffect;
use crate::theme as th;
use crate::widgets::device_controls::{heading, plot_band, rule, vertical_rule, Param, LABEL_SIZE};
use crate::widgets::device_layout::{stack, Stack, KNOB_ROW_H};
use crate::widgets::limiter_display::{HistoryPlot, ReductionMeter};

const PAD: f32 = 10.0;
const KNOB: f32 = crate::widgets::device_layout::ROW_KNOB;
const HEADING_H: f32 = 14.0;
const PLOT_MIN_H: f32 = 72.0;
const CHOICE_W: f32 = 104.0;
const REDUCTION_W: f32 = 64.0;
/// One labelled value and knob on a single-line row.
const LINE_ITEM_W: f32 = 124.0;
const LINE_GAP: f32 = 12.0;
/// How far back the history reaches.
const SPAN: Duration = Duration::from_secs(4);

pub const COMPACT_W: f32 = 500.0;
pub const MAX_W: f32 = 960.0;

pub const WIDTHS: crate::widgets::device_chrome::CardWidths =
    crate::widgets::device_chrome::CardWidths {
        compact: COMPACT_W,
        medium: COMPACT_W,
        expanded: COMPACT_W + 140.0,
        max: MAX_W,
    };

pub fn arrange(size: Size, advanced: bool) -> Stack {
    let below = size.height.max(0.0);
    stack(below, advanced.then_some(KNOB_ROW_H), PLOT_MIN_H)
}

pub struct MaximizerView<'a> {
    pub track_id: TrackId,
    pub effect: &'a UiEffect,
    pub accent: Color,
    pub panel: &'a CardPanelState,
    pub entry: Option<&'a ValueEntry>,
    pub now: Instant,
}

/// A control of the card: what it is and the room it takes on one line.
#[derive(Clone, Copy)]
enum Control {
    Choice(&'static str, usize, &'static [&'static str]),
    Knob(usize),
}

const MAIN: [Control; 5] = [
    Control::Knob(param::THRESHOLD_DB),
    Control::Knob(param::CEILING_DB),
    Control::Knob(param::RELEASE_MS),
    Control::Knob(param::DENSITY),
    Control::Choice("Character", param::CHARACTER, &STYLE_NAMES),
];

const ADVANCED: [Control; 3] = [
    Control::Knob(param::STEREO_LINK),
    Control::Choice("True Peak", param::TRUE_PEAK, &SWITCH_NAMES),
    Control::Choice("Gain Match", param::GAIN_MATCH, &SWITCH_NAMES),
];

impl<'a> MaximizerView<'a> {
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

    fn value(&self, index: usize) -> f32 {
        self.effect
            .params
            .get(index)
            .copied()
            .unwrap_or(MAXIMIZER_PARAMS[index].default)
    }

    /// The card header's Advanced switch.
    pub fn advanced_switch(&self) -> crate::widgets::device_chrome::Action {
        crate::widgets::device_chrome::advanced(
            self.panel.advanced,
            Message::Card(CardMsg::ToggleAdvanced(self.effect.id)),
            self.accent(),
        )
    }

    pub fn view(self, size: Size) -> Element<'a, Message> {
        let stack = arrange(size, self.panel.advanced);
        let mut body = column![];
        if stack.advanced_only {
            let height = stack.advanced.unwrap_or(0.0);
            body = body.push(self.controls(&ADVANCED, height, size.width));
            return body.width(Length::Fill).height(Length::Fill).into();
        }
        if stack.plots > 0.0 {
            body = body.push(self.plots(stack.plots)).push(rule());
        }
        body = body.push(self.controls(&MAIN, stack.knob_row, size.width));
        if let Some(height) = stack.advanced {
            body = body
                .push(rule())
                .push(self.controls(&ADVANCED, height, size.width));
        }
        body.width(Length::Fill).height(Length::Fill).into()
    }

    fn plots(&self, height: f32) -> Element<'a, Message> {
        let ceiling_db = self.value(param::CEILING_DB);
        let unit = if self.value(param::TRUE_PEAK) >= 0.5 {
            "dBTP"
        } else {
            "dB"
        };
        let history = column![
            row![
                heading("Input / Gain Reduction"),
                Space::with_width(Length::Fill),
                text(format!("Ceiling {ceiling_db:.1} {unit}"))
                    .size(LABEL_SIZE)
                    .color(self.accent()),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .height(HEADING_H),
            canvas(HistoryPlot {
                // Its ceiling is set in its own unit, on its knob.
                edit: None,
                ceiling_param: (0, -24.0, 0.0),
                history: &self.panel.dynamics,
                now: self.now,
                span: SPAN,
                ceiling_db,
                accent: self.accent(),
            })
            .width(Length::Fill)
            .height(Length::Fill),
        ]
        .spacing(4)
        .width(Length::Fill);
        let reduction = column![
            row![
                heading("GR"),
                Space::with_width(Length::Fill),
                text(format!("{:.1} dB", self.panel.reduction_db))
                    .size(LABEL_SIZE)
                    .color(th::text()),
            ]
            .height(HEADING_H)
            .align_y(Alignment::Center),
            canvas(ReductionMeter {
                reduction_db: self.panel.reduction_db,
                accent: self.accent(),
            })
            .width(Length::Fill)
            .height(Length::Fill),
        ]
        .spacing(4)
        .width(REDUCTION_W);
        plot_band(
            row![history, vertical_rule(), reduction].spacing(8),
            height,
            PAD,
        )
    }

    /// Controls in a row of columns, or on one line when the row is short,
    /// where they leave from the end as room runs out.
    fn controls(&self, controls: &[Control], height: f32, width: f32) -> Element<'a, Message> {
        let short = height < KNOB_ROW_H;
        let mut line = row![].align_y(Alignment::Center);
        let mut room = width - PAD * 2.0;
        for &control in controls {
            let element: Element<'a, Message> = match control {
                Control::Choice(_, index, names) if short => {
                    container(self.param(index).choices(names, 0))
                        .width(CHOICE_W)
                        .into()
                }
                Control::Choice(name, index, names) => column![
                    heading(name),
                    container(self.param(index).choices(names, 0)).width(CHOICE_W - 12.0)
                ]
                .spacing(4)
                .into(),
                Control::Knob(index) if short => self.param(index).line_item(),
                Control::Knob(index) => self.param(index).column(KNOB),
            };
            if short {
                let taken = match control {
                    Control::Choice(..) => CHOICE_W,
                    Control::Knob(_) => LINE_ITEM_W,
                };
                if taken > room {
                    break;
                }
                room -= taken + LINE_GAP;
                line = line.push(element);
            } else {
                line = line.push(
                    container(element)
                        .width(Length::Fill)
                        .max_width(LINE_ITEM_W)
                        .align_x(Alignment::Center),
                );
            }
        }
        if short {
            line = line.spacing(LINE_GAP);
        }
        container(line)
            .padding([if short { 0.0 } else { 4.0 }, PAD])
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
