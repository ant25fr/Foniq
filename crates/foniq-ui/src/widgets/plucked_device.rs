//! The native Plucked String card: the envelope and loop-filter scopes and
//! the pluckable strings on top, the (small) knobs in two rows below.

use foniq_core::id::TrackId;
use iced::widget::{canvas, column, row};
use iced::{Color, Element, Length, Size};

use crate::domains::device_params::DeviceParams;
use crate::domains::param_entry::ValueEntry;
use crate::message::Message;
use crate::theme as th;
use crate::widgets::device_chrome::CardWidths;
use crate::widgets::device_controls::{heading, plot_band, rule, vertical_rule};
use crate::widgets::envelope_editor::{Adsr, EnvelopeEditor};
use crate::widgets::knob_rows::{KnobRows, COL_W, GAP, PAD, ROW_H};
use crate::widgets::plucked_display::{LoopFilterPlot, PluckedStrings};

const SCOPE_H: f32 = 76.0;
const STRINGS_H: f32 = 64.0;
/// Share of the card's spare height given to the scopes; the strings, the
/// card's picture, take the rest.
const SCOPE_SHARE: f32 = 0.45;
/// The knobs by what they shape: the note's envelope, then the string and
/// the output.
const GROUPS: &[&[(&str, &[usize])]] = {
    use foniq_instruments::plucked::param::*;
    &[
        &[
            ("Envelope", &[ATTACK, DECAY, SUSTAIN, RELEASE]),
            ("Pick", &[POSITION, BRIGHTNESS]),
        ],
        &[
            ("String", &[DAMPING, STRETCH, FINE]),
            ("Output", &[VELOCITY, VOICES, VOLUME_DB]),
        ],
    ]
};
/// The rule between two groups of knobs and the spacing either side of it.
const GROUP_GAP: f32 = 14.0 * 2.0 + 1.0;
/// Six knobs in two groups per row: the card's one-line width.
pub const COMPACT_W: f32 = PAD * 2.0 + 6.0 * COL_W + 4.0 * GAP + GROUP_GAP;
pub const MAX_W: f32 = COMPACT_W + 200.0;

pub const WIDTHS: CardWidths = CardWidths {
    compact: COMPACT_W,
    medium: COMPACT_W,
    expanded: COMPACT_W,
    max: MAX_W,
};

pub struct PluckedView<'a> {
    pub track_id: TrackId,
    pub device: DeviceParams<'a>,
    pub accent: Color,
    pub entry: Option<&'a ValueEntry>,
    pub sample_rate: u32,
}

impl<'a> PluckedView<'a> {
    pub fn view(self, size: Size) -> Element<'a, Message> {
        let accent = if self.device.bypass {
            th::text_muted()
        } else {
            self.accent
        };
        // Knob columns when the card is tall enough to keep the strings
        // beside them, otherwise labelled values on lines.
        let knobs = KnobRows {
            track_id: self.track_id,
            device: self.device,
            accent,
            entry: self.entry,
        };
        let (knobs, knobs_h) = if size.height >= 2.0 * (ROW_H + 12.0) + 1.0 + STRINGS_H {
            knobs.grouped(GROUPS)
        } else {
            knobs.lines(size.width)
        };
        let rest = size.height - knobs_h - 1.0;
        let show_scopes = rest >= SCOPE_H + 1.0 + STRINGS_H;
        // The scopes take the larger share of whatever the card has beyond
        // its minimum, so they grow with the card instead of staying thin.
        let spare = (rest - SCOPE_H - STRINGS_H - 2.0).max(0.0);
        let scope_h = SCOPE_H + spare * SCOPE_SHARE;
        let strings_h = if show_scopes {
            rest - scope_h - 1.0
        } else {
            rest
        };
        let show_strings = strings_h >= STRINGS_H;
        let mut body = column![];
        if show_scopes {
            body = body
                .push(plot_band(
                    row![
                        column![
                            heading("Envelope"),
                            canvas(EnvelopeEditor {
                                track_id: self.track_id,
                                slot: crate::domains::device_params::DeviceSlot::Instrument,
                                params: self.device.params,
                                descriptors: foniq_instruments::plucked::PLUCKED_PARAMS,
                                adsr: Adsr {
                                    attack: foniq_instruments::plucked::param::ATTACK,
                                    decay: foniq_instruments::plucked::param::DECAY,
                                    sustain: foniq_instruments::plucked::param::SUSTAIN,
                                    release: foniq_instruments::plucked::param::RELEASE,
                                },
                                accent,
                                shape: Default::default(),
                            })
                            .width(Length::Fill)
                            .height(Length::Fill),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        vertical_rule(),
                        column![
                            heading("Loop Filter"),
                            canvas(LoopFilterPlot {
                                track_id: self.track_id,
                                params: self.device.params,
                                sample_rate: self.sample_rate as f32,
                                accent,
                            })
                            .width(Length::Fill)
                            .height(Length::Fill),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                    ]
                    .spacing(8),
                    scope_h,
                    PAD,
                ))
                .push(rule());
        }
        if show_strings {
            body = body
                .push(plot_band(
                    column![
                        heading("Strings: click or drag to play"),
                        canvas(PluckedStrings {
                            track_id: self.track_id,
                            accent,
                        })
                        .width(Length::Fill)
                        .height(Length::Fill),
                    ]
                    .spacing(2),
                    strings_h,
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
