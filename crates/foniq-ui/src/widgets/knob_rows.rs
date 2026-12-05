//! An instrument card's knobs: two rows of columns when it is tall enough,
//! otherwise labelled values on as many lines as its width asks for.

use foniq_core::id::TrackId;
use iced::widget::{column, container, row};
use iced::{Alignment, Color, Element, Length};

use crate::domains::device_params::DeviceParams;
use crate::domains::param_entry::ValueEntry;
use crate::message::Message;
use crate::widgets::device_controls::Param;
use crate::widgets::device_layout::{pack, LINE_H};

pub const PAD: f32 = 10.0;
/// The knobs stay small so the plots above them stay readable.
const KNOB: f32 = 30.0;
pub const COL_W: f32 = 58.0;
pub const GAP: f32 = 6.0;
/// One row of knob columns with their names and values.
pub const ROW_H: f32 = 76.0;
const LINE_ITEM_W: f32 = 124.0;
const LINE_GAP: f32 = 12.0;

pub struct KnobRows<'a> {
    pub track_id: TrackId,
    pub device: DeviceParams<'a>,
    pub accent: Color,
    pub entry: Option<&'a ValueEntry>,
}

impl<'a> KnobRows<'a> {
    fn param(&self, index: usize) -> Param<'a> {
        Param::new(self.track_id, self.device, index, self.accent, self.entry)
    }

    fn columns(&self, indices: &[usize]) -> Element<'a, Message> {
        let mut knobs = row![].spacing(GAP).align_y(Alignment::Center);
        for &index in indices {
            knobs = knobs.push(container(self.param(index).column(KNOB)).width(COL_W));
        }
        container(knobs)
            .width(Length::Fill)
            .height(ROW_H)
            .center_x(Length::Fill)
            .center_y(ROW_H)
            .into()
    }

    /// Named groups of knobs, each row's groups side by side with a rule
    /// between them; returns the element and its height.
    pub fn grouped(&self, rows: &[&[(&'static str, &[usize])]]) -> (Element<'a, Message>, f32) {
        let mut lines = column![];
        for groups in rows {
            let mut line = row![].spacing(14).align_y(Alignment::Center);
            for (index, (name, indices)) in groups.iter().enumerate() {
                if index > 0 {
                    line = line.push(crate::widgets::device_controls::vertical_rule());
                }
                let mut knobs = row![].spacing(GAP).align_y(Alignment::Center);
                for &knob in *indices {
                    knobs = knobs.push(container(self.param(knob).column(KNOB)).width(COL_W));
                }
                line = line.push(
                    column![crate::widgets::device_controls::heading(*name), knobs]
                        .spacing(1)
                        .align_x(Alignment::Center),
                );
            }
            lines = lines.push(
                container(line)
                    .width(Length::Fill)
                    .height(ROW_H + 12.0)
                    .center_x(Length::Fill)
                    .center_y(ROW_H + 12.0),
            );
        }
        (lines.into(), rows.len() as f32 * (ROW_H + 12.0))
    }

    fn every(&self) -> Vec<usize> {
        (0..self.device.descriptors.len()).collect()
    }

    /// Every knob on two rows; returns the element and its height.
    pub fn tall(&self) -> (Element<'a, Message>, f32) {
        self.tall_in(&self.every())
    }

    /// The knobs `order` names on two rows, in that order.
    pub fn tall_in(&self, order: &[usize]) -> (Element<'a, Message>, f32) {
        let (first, second) = order.split_at(order.len().div_ceil(2));
        let rows = column![self.columns(first), self.columns(second)].into();
        (rows, 2.0 * ROW_H)
    }

    /// The knobs on lines of labelled values, for cards too short for
    /// columns; returns the element and its height.
    pub fn lines(&self, width: f32) -> (Element<'a, Message>, f32) {
        self.lines_in(width, &self.every())
    }

    /// The knobs `order` names on lines of labelled values, in that order.
    pub fn lines_in(&self, width: f32, order: &[usize]) -> (Element<'a, Message>, f32) {
        let widths = vec![LINE_ITEM_W; order.len()];
        let lines = pack(&widths, (width - PAD * 2.0).max(LINE_ITEM_W), LINE_GAP);
        let height = lines.len() as f32 * LINE_H + lines.len().saturating_sub(1) as f32 * 4.0 + 8.0;
        let mut body = column![].spacing(4).align_x(Alignment::Center);
        for range in lines {
            let mut line = row![].spacing(LINE_GAP).align_y(Alignment::Center);
            for place in range {
                line = line.push(self.param(order[place]).line_item());
            }
            body = body.push(line);
        }
        let element = container(body)
            .padding([4.0, PAD])
            .width(Length::Fill)
            .height(height)
            .center_x(Length::Fill)
            .into();
        (element, height)
    }
}
