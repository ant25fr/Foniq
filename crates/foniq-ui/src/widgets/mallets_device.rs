//! The native Mallets card: the modes and their decay on top, the body
//! struck in the middle (press to play, drag to move the mallet), the knobs
//! by what they shape below.

use foniq_core::id::TrackId;
use foniq_instruments::mallets::{param, BODY_NAMES};
use iced::widget::{canvas, column, row};
use iced::{Alignment, Color, Element, Length, Size};

use crate::domains::device_params::DeviceParams;
use crate::domains::param_entry::ValueEntry;
use crate::message::Message;
use crate::theme as th;
use crate::widgets::device_chrome::CardWidths;
use crate::widgets::device_controls::{heading, plot_band, rule, vertical_rule, Param};
use crate::widgets::knob_rows::{KnobRows, COL_W, GAP, PAD, ROW_H};
use crate::widgets::mallets_display::{DecayCurves, ModesPlot, StrikePicture};

const SCOPE_H: f32 = 76.0;
const STRIKE_H: f32 = 56.0;
/// Share of the spare height the scopes take; the struck body the rest.
const SCOPE_SHARE: f32 = 0.55;
/// The knobs by what they shape. Type is chosen above the struck body.
const GROUPS: &[&[(&str, &[usize])]] = {
    use foniq_instruments::mallets::param::*;
    &[
        &[
            ("Mallet", &[HARDNESS, NOISE, POSITION]),
            ("Body", &[DECAY, MATERIAL, INHARMONIC, RELEASE]),
        ],
        &[
            ("Pedal and motor", &[PEDAL, TREMOLO, TREMOLO_RATE]),
            ("Output", &[TUNE, VELOCITY, VOICES, WIDTH, VOLUME_DB]),
        ],
    ]
};
/// The rule between two groups of knobs and the spacing either side of it.
const GROUP_GAP: f32 = 14.0 * 2.0 + 1.0;
/// Eight knobs in two groups: the card's narrowest width.
pub const COMPACT_W: f32 = PAD * 2.0 + 8.0 * COL_W + 6.0 * GAP + GROUP_GAP;
pub const MAX_W: f32 = COMPACT_W + 260.0;

pub const WIDTHS: CardWidths = CardWidths {
    compact: COMPACT_W,
    medium: COMPACT_W,
    expanded: COMPACT_W,
    max: MAX_W,
};

/// The heights of the scopes and of the struck body in the space the knobs
/// leave; a part without room is left out.
fn arrange(rest: f32) -> (Option<f32>, Option<f32>) {
    if rest >= SCOPE_H + 1.0 + STRIKE_H + 1.0 {
        let spare = rest - SCOPE_H - STRIKE_H - 2.0;
        let scopes = SCOPE_H + spare * SCOPE_SHARE;
        (Some(scopes), Some(rest - scopes - 2.0))
    } else if rest >= STRIKE_H + 1.0 {
        (None, Some(rest - 1.0))
    } else {
        (None, None)
    }
}

pub struct MalletsView<'a> {
    pub track_id: TrackId,
    pub device: DeviceParams<'a>,
    pub accent: Color,
    pub entry: Option<&'a ValueEntry>,
}

impl<'a> MalletsView<'a> {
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
        let (knobs, knobs_h) = if size.height >= 2.0 * (ROW_H + 12.0) + 1.0 + STRIKE_H {
            knobs.grouped(GROUPS)
        } else {
            knobs.lines(size.width)
        };
        let (scopes, strike) = arrange(size.height - knobs_h - 1.0);
        let params = self.device.params;
        let mut body = column![];
        if let Some(height) = scopes {
            body = body
                .push(plot_band(
                    row![
                        column![
                            heading("Modes"),
                            canvas(ModesPlot {
                                track_id: self.track_id,
                                params,
                                accent,
                            })
                            .width(Length::Fill)
                            .height(Length::Fill),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        vertical_rule(),
                        column![
                            heading("Decay"),
                            canvas(DecayCurves {
                                track_id: self.track_id,
                                params,
                                accent,
                            })
                            .width(Length::Fill)
                            .height(Length::Fill),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                    ]
                    .spacing(8),
                    height,
                    PAD,
                ))
                .push(rule());
        }
        if let Some(height) = strike {
            let body_type = Param::new(self.track_id, self.device, param::TYPE, accent, self.entry)
                .choices(&BODY_NAMES, 0);
            body = body
                .push(plot_band(
                    column![
                        row![
                            heading("Strike: press to play, drag to move the mallet"),
                            iced::widget::horizontal_space(),
                            body_type,
                        ]
                        .align_y(Alignment::Center),
                        canvas(StrikePicture {
                            track_id: self.track_id,
                            params,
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
        body.push(knobs)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_fit_the_space_left_by_the_knobs() {
        for rest in (0..=500).map(|rest| rest as f32) {
            let (scopes, strike) = arrange(rest);
            let used = scopes.map_or(0.0, |h| h + 1.0) + strike.map_or(0.0, |h| h + 1.0);
            assert!(used <= rest + 0.01, "{rest}: {scopes:?} {strike:?}");
            assert!(scopes.is_none_or(|h| h >= SCOPE_H - 0.01), "{rest}");
            assert!(strike.is_none_or(|h| h >= STRIKE_H - 0.01), "{rest}");
        }
    }
}
