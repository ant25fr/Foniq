//! The native Analog Drums card: how long each drum rings (drag a bar to
//! change it) and the pads that play them, above the knobs in two rows.

use foniq_core::id::TrackId;
use iced::widget::{canvas, column};
use iced::{Color, Element, Length, Size};

use crate::domains::device_params::DeviceParams;
use crate::domains::param_entry::ValueEntry;
use crate::message::Message;
use crate::theme as th;
use crate::widgets::analog_drums_display::{DecayPlot, DrumPads};
use crate::widgets::device_chrome::CardWidths;
use crate::widgets::device_controls::{heading, plot_band, rule};
use crate::widgets::knob_rows::{KnobRows, PAD, ROW_H};

const DECAY_H: f32 = 90.0;
/// The knobs drum by drum, the whole kit's last.
const ORDER: [usize; foniq_instruments::analog_drums::param::COUNT] = {
    use foniq_instruments::analog_drums::param::*;
    [
        KICK_PITCH,
        KICK_DECAY,
        KICK_SWEEP,
        KICK_CLICK,
        SNARE_TONE,
        SNARE_DECAY,
        SNARE_SNAP,
        HAT_TONE,
        HAT_DECAY,
        CYMBAL_DECAY,
        TOM_DECAY,
        TUNE,
        DRIVE,
        VOLUME_DB,
    ]
};
const PADS_H: f32 = 56.0;

/// Wide enough for five labelled values on a line, so a short card still
/// shows all fourteen controls on three lines.
pub const COMPACT_W: f32 = 700.0;
pub const MAX_W: f32 = COMPACT_W + 200.0;

pub const WIDTHS: CardWidths = CardWidths {
    compact: COMPACT_W,
    medium: COMPACT_W,
    expanded: COMPACT_W,
    max: MAX_W,
};

/// The heights of the decay plot and of the pads in the space the knobs
/// leave; a part without room is left out.
fn arrange(rest: f32) -> (Option<f32>, Option<f32>) {
    if rest >= DECAY_H + 1.0 + PADS_H + 1.0 {
        let pads = PADS_H + (rest - DECAY_H - PADS_H - 2.0) * 0.4;
        (Some(rest - pads - 2.0), Some(pads))
    } else if rest >= PADS_H + 1.0 {
        (None, Some(rest - 1.0))
    } else {
        (None, None)
    }
}

pub struct AnalogDrumsView<'a> {
    pub track_id: TrackId,
    pub device: DeviceParams<'a>,
    pub accent: Color,
    pub entry: Option<&'a ValueEntry>,
}

impl<'a> AnalogDrumsView<'a> {
    pub fn view(self, size: Size) -> Element<'a, Message> {
        let accent = if self.device.bypass {
            th::text_muted()
        } else {
            self.accent
        };
        let knobs = KnobRows {
            track_id: self.track_id,
            device: self.device,
            accent,
            entry: self.entry,
        };
        let (knobs, knobs_h) = if size.height >= 2.0 * ROW_H + 1.0 + PADS_H {
            knobs.tall_in(&ORDER)
        } else {
            knobs.lines_in(size.width, &ORDER)
        };
        let (decay, pads) = arrange(size.height - knobs_h);
        let mut body = column![];
        if let Some(height) = decay {
            body = body
                .push(plot_band(
                    column![
                        heading("Decay"),
                        canvas(DecayPlot {
                            track_id: self.track_id,
                            params: self.device.params,
                            accent,
                        })
                        .width(Length::Fill)
                        .height(Length::Fill),
                    ]
                    .spacing(2),
                    height,
                    PAD,
                ))
                .push(rule());
        }
        if let Some(height) = pads {
            body = body
                .push(plot_band(
                    canvas(DrumPads {
                        track_id: self.track_id,
                        accent,
                    })
                    .width(Length::Fill)
                    .height(Length::Fill),
                    height,
                    PAD,
                ))
                .push(rule());
        }
        body.push(knobs)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::device_layout::pack;

    #[test]
    fn a_short_card_needs_no_more_than_three_lines() {
        // The line item, gap and padding of the shared knob rows.
        let lines = pack(
            &[124.0; foniq_instruments::analog_drums::param::COUNT],
            COMPACT_W - PAD * 2.0,
            12.0,
        );
        assert!(lines.len() <= 3, "{lines:?}");
    }

    #[test]
    fn the_knob_order_names_every_control_once() {
        let mut sorted = ORDER;
        sorted.sort_unstable();
        assert!(sorted
            .iter()
            .enumerate()
            .all(|(place, index)| place == *index));
    }

    #[test]
    fn the_parts_fit_the_space_left_by_the_knobs() {
        for rest in (0..=500).map(|rest| rest as f32) {
            let (decay, pads) = arrange(rest);
            let used = decay.map_or(0.0, |h| h + 1.0) + pads.map_or(0.0, |h| h + 1.0);
            assert!(used <= rest + 0.01, "{rest}: {decay:?} {pads:?}");
            assert!(decay.is_none_or(|h| h >= DECAY_H - 0.01), "{rest}");
            assert!(pads.is_none_or(|h| h >= PADS_H - 0.01), "{rest}");
        }
    }
}
