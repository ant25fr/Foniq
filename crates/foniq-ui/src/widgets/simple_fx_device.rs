//! Body of the simple built-in effects (Chorus, Flanger, Pitch Shifter,
//! Ring Modulator, Frequency Shifter, Tape, Exciter, Microshift, Tremolo,
//! DeEsser, Transient Shaper, Imager, Key Finder): the plots of what the effect does
//! above one row of knobs, like the Phaser and Auto-Pan. Short cards drop
//! the plots, then put the controls on a line.

use foniq_core::id::TrackId;
use iced::widget::{canvas, column, container, row};
use iced::{Alignment, Color, Element, Length, Size};

use crate::domains::device_params::DeviceParams;
use crate::domains::param_entry::ValueEntry;
use crate::message::Message;
use crate::theme as th;
use crate::widgets::color_fx_display::{DriftPlot, HarmonicsPlot, TapeCurvePlot, VoicesPlot};
use crate::widgets::device_chrome::CardWidths;
use crate::widgets::device_controls::{heading, plot_band, rule, vertical_rule, Param};
use crate::widgets::device_layout::{stack, Stack, KNOB_ROW_H};
use crate::widgets::simple_fx_display::{
    CombPlot, DelaySweepPlot, Delayed, PitchPlot, Shifting, SidebandPlot,
};

pub const PAD: f32 = 10.0;
const KNOB: f32 = crate::widgets::device_layout::ROW_KNOB;
const KNOB_COL_W: f32 = 68.0;
const PLOT_MIN_H: f32 = 72.0;
const LINE_ITEM_W: f32 = 124.0;
const LINE_GAP: f32 = 12.0;

/// Which simple effect a card shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SimpleKind {
    Chorus,
    Flanger,
    PitchShifter,
    RingModulator,
    FrequencyShifter,
    Tape,
    Exciter,
    Microshift,
    Tremolo,
    DeEsser,
    TransientShaper,
    Imager,
    KeyFinder,
    KeyMatch,
    Distortion,
}

impl SimpleKind {
    /// The widths the card lays itself out for: the knobs in one row, wide
    /// enough that the plots have room.
    pub const fn widths(count: usize) -> CardWidths {
        let full = PAD * 2.0 + count as f32 * KNOB_COL_W;
        let compact = if full > 380.0 { full } else { 380.0 };
        CardWidths {
            compact,
            medium: compact,
            expanded: compact + 100.0,
            max: compact + 460.0,
        }
    }
}

pub fn arrange(size: Size) -> Stack {
    stack(size.height.max(0.0), None, PLOT_MIN_H)
}

pub struct SimpleFxView<'a> {
    pub kind: SimpleKind,
    pub track_id: TrackId,
    pub device: DeviceParams<'a>,
    pub accent: Color,
    pub entry: Option<&'a ValueEntry>,
    /// The spectrum of each band an imager's scopes show.
    pub band_spectra: Option<&'a foniq_core::effect::BandSpectraMeter>,
    /// What a key finder has heard.
    pub key: Option<foniq_core::effect::KeyMeter>,
    /// The song's tempo, for the effects that lock to it.
    pub bpm: f64,
    /// What a de-esser takes off now, in dB.
    pub reduction_db: f32,
}

impl<'a> SimpleFxView<'a> {
    fn accent(&self) -> Color {
        if self.device.bypass {
            th::text_muted()
        } else {
            self.accent
        }
    }

    fn param(&self, index: usize) -> Param<'a> {
        Param::new(self.track_id, self.device, index, self.accent(), self.entry)
    }

    pub fn view(self, size: Size) -> Element<'a, Message> {
        let stack = arrange(size);
        let mut body = column![];
        if stack.plots > 0.0 {
            body = body.push(self.plots(stack.plots)).push(rule());
        }
        body = body.push(self.knob_row(stack.knob_row, size.width));
        body.width(Length::Fill).height(Length::Fill).into()
    }

    fn scope<P>(&self, title: &'static str, program: P) -> iced::widget::Column<'a, Message>
    where
        P: canvas::Program<Message> + 'a,
    {
        column![
            heading(title),
            canvas(program).width(Length::Fill).height(Length::Fill),
        ]
        .spacing(2)
        .width(Length::Fill)
    }

    fn plots(&self, height: f32) -> Element<'a, Message> {
        let (accent, params) = (self.accent(), self.device.params);
        // Points on the plots edit an effect; a pad's or an instrument's
        // copy has no effect to set.
        let edit = match self.device.slot {
            crate::domains::device_params::DeviceSlot::Effect(effect_id) => {
                Some((self.track_id, effect_id))
            }
            _ => None,
        };
        let content: Element<'a, Message> = match self.kind {
            SimpleKind::Chorus | SimpleKind::Flanger => {
                let kind = if self.kind == SimpleKind::Chorus {
                    Delayed::Chorus
                } else {
                    Delayed::Flanger
                };
                row![
                    self.scope(
                        "Delay (ms)",
                        DelaySweepPlot {
                            edit,
                            kind,
                            params,
                            accent
                        }
                    ),
                    vertical_rule(),
                    self.scope(
                        "Gain (dB)",
                        CombPlot {
                            kind,
                            params,
                            accent
                        }
                    ),
                ]
                .spacing(8)
                .into()
            }
            SimpleKind::PitchShifter => self
                .scope(
                    "Transposition (st)",
                    PitchPlot {
                        edit,
                        params,
                        accent,
                    },
                )
                .into(),
            SimpleKind::RingModulator | SimpleKind::FrequencyShifter => {
                let kind = if self.kind == SimpleKind::RingModulator {
                    Shifting::Ring
                } else {
                    Shifting::Frequency
                };
                self.scope(
                    "Output of a 1 kHz tone",
                    SidebandPlot {
                        edit,
                        kind,
                        params,
                        accent,
                    },
                )
                .into()
            }
            SimpleKind::Tape => row![
                self.scope(
                    "Saturation",
                    TapeCurvePlot {
                        edit,
                        params,
                        accent,
                    }
                ),
                vertical_rule(),
                self.scope(
                    "Pitch drift (ct)",
                    DriftPlot {
                        edit,
                        params,
                        accent,
                    }
                ),
            ]
            .spacing(8)
            .into(),
            SimpleKind::Exciter => self
                .scope(
                    "Harmonics added to a tone above the split",
                    HarmonicsPlot {
                        edit,
                        params,
                        accent,
                    },
                )
                .into(),
            SimpleKind::Tremolo => self
                .scope(
                    "Level over one second (%)",
                    crate::widgets::shaping_display::TremoloPlot {
                        edit,
                        params,
                        accent,
                        bpm: self.bpm,
                    },
                )
                .into(),
            SimpleKind::DeEsser => self
                .scope(
                    "Most taken off the sibilants (dB)",
                    crate::widgets::shaping_display::DeEsserPlot {
                        edit,
                        params,
                        accent,
                        reduction_db: self.reduction_db,
                    },
                )
                .into(),
            SimpleKind::TransientShaper => self
                .scope(
                    "A hit and the gain it is given (dB)",
                    crate::widgets::shaping_display::TransientPlot {
                        edit,
                        params,
                        accent,
                    },
                )
                .into(),
            SimpleKind::Imager => self
                .scope(
                    "Width of each band, and its spectrum after the effect",
                    crate::widgets::imager_display::ImagerPlot {
                        edit,
                        params,
                        accent,
                        spectra: self.band_spectra,
                    },
                )
                .into(),
            SimpleKind::KeyFinder => self
                .scope(
                    "Key heard: pitch classes and the fit of each key",
                    crate::widgets::key_finder_display::KeyDial {
                        accent,
                        key: self.key,
                    },
                )
                .into(),
            SimpleKind::KeyMatch => {
                use foniq_dsp::key_match::param;
                let value = |index: usize| {
                    params.get(index).copied().unwrap_or(0.0).round().max(0.0) as usize
                };
                self.scope(
                    "Notes of the key tuned to",
                    crate::widgets::key_match_display::KeyNotes {
                        edit,
                        tonic: value(param::KEY) % 12,
                        scale: value(param::SCALE),
                        transposes: value(param::MODE) == 1,
                        reading: self.key,
                        accent,
                    },
                )
                .into()
            }
            SimpleKind::Distortion => {
                use foniq_dsp::distortion::{param, DISTORTION_PARAMS};
                let value = |index: usize| {
                    params
                        .get(index)
                        .copied()
                        .unwrap_or(DISTORTION_PARAMS[index].default)
                };
                self.scope(
                    "Curve and filters",
                    crate::widgets::distortion_display::DistortionPicture {
                        edit,
                        kind: value(param::TYPE).round().max(0.0) as usize,
                        drive: value(param::DRIVE),
                        tone: value(param::TONE),
                        tight: value(param::TIGHT),
                        bias: value(param::BIAS),
                    },
                )
                .into()
            }
            SimpleKind::Microshift => self
                .scope(
                    "Voices: delay and tuning",
                    VoicesPlot {
                        edit,
                        params,
                        accent,
                    },
                )
                .into(),
        };
        plot_band(content, height, PAD)
    }

    /// The control of parameter `index` in a full knob row: a knob, but for
    /// the choices the plot cannot show.
    fn control(&self, index: usize) -> Element<'a, Message> {
        let param = self.param(index);
        match (self.kind, index) {
            (SimpleKind::Tremolo, foniq_dsp::tremolo::param::SYNC) => column![
                heading("Sync"),
                param.choices(&crate::domains::auto_pan::SYNC_NAMES, 0)
            ]
            .spacing(4)
            .into(),
            (SimpleKind::KeyFinder, foniq_dsp::key_finder::param::PROFILE) => column![
                heading("Profile"),
                param.choices(&foniq_dsp::key_finder::PROFILE_NAMES, 0)
            ]
            .spacing(4)
            .into(),
            (SimpleKind::KeyFinder, foniq_dsp::key_finder::param::AUTO_TUNE) => {
                param.switch("Auto Tune")
            }
            (SimpleKind::Distortion, foniq_dsp::distortion::param::TYPE) => column![
                heading("Type"),
                param.choices(&foniq_dsp::distortion::TYPE_NAMES, 0)
            ]
            .spacing(4)
            .into(),
            (SimpleKind::KeyMatch, foniq_dsp::key_match::param::MODE) => column![
                heading("Mode"),
                param.choices(&foniq_dsp::key_match::MODE_NAMES, 0)
            ]
            .spacing(4)
            .into(),
            (SimpleKind::KeyMatch, foniq_dsp::key_match::param::SCALE) => column![
                heading("Scale"),
                param.choices(&foniq_dsp::key_match::SCALE_NAMES, 0)
            ]
            .spacing(4)
            .into(),
            (SimpleKind::DeEsser, foniq_dsp::de_esser::param::LISTEN) => param.switch("Listen"),
            (SimpleKind::Imager, foniq_dsp::imager::param::SOLO) => column![
                heading("Solo"),
                param.choices(&foniq_dsp::imager::SOLO_NAMES, 0)
            ]
            .spacing(4)
            .into(),
            _ => param.column(KNOB),
        }
    }

    fn knob_row(&self, height: f32, width: f32) -> Element<'a, Message> {
        let count = self.device.descriptors.len();
        if height < KNOB_ROW_H {
            // Controls leave from the end when the line runs out of room.
            let mut room = width - PAD * 2.0;
            let mut line = row![].spacing(LINE_GAP).align_y(Alignment::Center);
            for index in 0..count {
                if LINE_ITEM_W > room {
                    break;
                }
                room -= LINE_ITEM_W + LINE_GAP;
                line = line.push(self.param(index).line_item());
            }
            return container(line)
                .padding([0.0, PAD])
                .height(height)
                .center_y(height)
                .into();
        }
        let mut knobs = row![].spacing(0).align_y(Alignment::Center);
        for index in 0..count {
            knobs = knobs.push(
                container(self.control(index))
                    .width(Length::Fill)
                    .max_width(KNOB_COL_W * 1.6)
                    .align_x(Alignment::Center),
            );
        }
        container(knobs)
            .padding([4.0, PAD])
            .width(Length::Fill)
            .height(height)
            .center_x(Length::Fill)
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
        let widths = SimpleKind::widths(5);
        for width in [widths.compact, widths.max] {
            for height in (56..=420).step_by(2).map(|height| height as f32) {
                let stack = arrange(Size::new(width, height));
                let context = format!("{width}x{height}: {stack:?}");
                let mut used = stack.knob_row;
                if stack.plots > 0.0 {
                    used += stack.plots + 1.0;
                    assert!(stack.plots >= PLOT_MIN_H, "{context}");
                }
                assert!(stack.knob_row >= LINE_H, "{context}");
                assert!(used <= height + 0.01, "{context}");
            }
        }
    }
}
