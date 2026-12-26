//! The native Analog Drums card: how long each drum rings (drag a bar to
//! change it) and the pads that play them, above the knobs in two rows.

use foniq_core::id::TrackId;
use foniq_instruments::analog_drums::{param, Drum};
use iced::widget::{canvas, column, container, row};
use iced::{Alignment, Color, Element, Length, Size};

use crate::domains::device_params::DeviceParams;
use crate::domains::instrument_card::{InstrumentCardMsg, InstrumentPanel};
use crate::domains::param_entry::ValueEntry;
use crate::message::Message;
use crate::theme as th;
use crate::widgets::analog_drums_display::{drum_color, section_of, DecayPlot, DrumPads};
use crate::widgets::device_chrome::CardWidths;
use crate::widgets::device_controls::{heading, plot_band, rule, tabs, vertical_rule, Param};
use crate::widgets::envelope_editor::{Adsr, EnvelopeEditor};
use crate::widgets::knob_rows::{KnobRows, COL_W, GAP, PAD, ROW_H};

const DECAY_H: f32 = 90.0;
/// The knob of the other instruments' cards.
const KNOB: f32 = 30.0;
/// The tabs, one per drum and one for the whole kit, with their controls.
const SECTIONS: [(&str, &[usize]); 7] = {
    use foniq_instruments::analog_drums::param::*;
    [
        ("Kick", &[KICK_LEVEL, KICK_PITCH, KICK_SWEEP, KICK_CLICK]),
        ("Snare", &[SNARE_LEVEL, SNARE_TONE, SNARE_SNAP]),
        ("Clap", &[CLAP_LEVEL, CLAP_TONE, CLAP_SPREAD]),
        ("Hats", &[HAT_LEVEL, HAT_TONE, OPEN_HAT]),
        ("Toms", &[TOM_LEVEL, TOM_TUNE, TOM_SWEEP]),
        ("Cymbal", &[CYMBAL_LEVEL, CYMBAL_TONE]),
        ("Kit", &[TUNE, DRIVE, VOLUME_DB]),
    ]
};
/// Each drum tab's envelope: the times its points set, drawn and edited on
/// the display above the knobs.
const ENVELOPES: [Adsr; 6] = {
    use foniq_instruments::analog_drums::param::*;
    [
        Adsr {
            attack: KICK_ATTACK,
            decay: KICK_DECAY,
            sustain: KICK_SUSTAIN,
            release: KICK_RELEASE,
        },
        Adsr {
            attack: SNARE_ATTACK,
            decay: SNARE_DECAY,
            sustain: SNARE_SUSTAIN,
            release: SNARE_RELEASE,
        },
        Adsr {
            attack: CLAP_ATTACK,
            decay: CLAP_DECAY,
            sustain: CLAP_SUSTAIN,
            release: CLAP_RELEASE,
        },
        Adsr {
            attack: HAT_ATTACK,
            decay: HAT_DECAY,
            sustain: HAT_SUSTAIN,
            release: HAT_RELEASE,
        },
        Adsr {
            attack: TOM_ATTACK,
            decay: TOM_DECAY,
            sustain: TOM_SUSTAIN,
            release: TOM_RELEASE,
        },
        Adsr {
            attack: CYMBAL_ATTACK,
            decay: CYMBAL_DECAY,
            sustain: CYMBAL_SUSTAIN,
            release: CYMBAL_RELEASE,
        },
    ]
};
const TABS_H: f32 = 24.0;

/// Every control of the tab at `page`: its knobs and its envelope's times.
fn controls_of(page: usize) -> Vec<usize> {
    let mut order = SECTIONS[page].1.to_vec();
    if let Some(envelope) = ENVELOPES.get(page) {
        order.extend([
            envelope.attack,
            envelope.decay,
            envelope.sustain,
            envelope.release,
        ]);
    }
    order
}
/// The pads stay low: the knobs and the envelope need the height.
const PADS_H: f32 = 30.0;

/// Wide enough for a drum's five controls side by side.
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
        (Some(rest - PADS_H - 2.0), Some(PADS_H))
    } else if rest >= PADS_H + 1.0 {
        (None, Some(PADS_H))
    } else {
        (None, None)
    }
}

/// A control's name on its drum's tab, which already says the drum.
fn short_label(name: &'static str) -> &'static str {
    ["Kick ", "Snare ", "Clap ", "Hat ", "Tom ", "Cym "]
        .iter()
        .find_map(|drum| name.strip_prefix(drum))
        .unwrap_or(name)
}

/// The width `count` knobs take side by side.
fn knobs_width(count: usize) -> f32 {
    count as f32 * (COL_W + GAP) + PAD * 2.0
}

pub struct AnalogDrumsView<'a> {
    pub track_id: TrackId,
    pub device: DeviceParams<'a>,
    pub accent: Color,
    pub panel: InstrumentPanel,
    pub entry: Option<&'a ValueEntry>,
}

impl<'a> AnalogDrumsView<'a> {
    /// The tab's knobs side by side, its envelope's after a rule.
    fn columns(&self, page: usize, order: &[usize], accent: Color) -> Element<'a, Message> {
        let mut knobs = row![].spacing(GAP).align_y(Alignment::Center);
        for (place, &index) in order.iter().enumerate() {
            if place == SECTIONS[page].1.len() {
                knobs = knobs.push(vertical_rule());
            }
            let mut param = Param::new(self.track_id, self.device, index, accent, self.entry);
            if let Some(descriptor) = self.device.descriptors.get(index) {
                param = param.label(short_label(descriptor.name));
            }
            knobs = knobs.push(container(param.column(KNOB)).width(COL_W));
        }
        container(knobs)
            .width(Length::Fill)
            .height(ROW_H)
            .center_x(Length::Fill)
            .center_y(ROW_H)
            .into()
    }

    pub fn view(self, size: Size) -> Element<'a, Message> {
        let muted = self.device.bypass.then(th::text_muted);
        let page = self.panel.page.min(SECTIONS.len() - 1);
        // The drum last played, where this tab holds it.
        let drum = Drum::ALL
            .get(self.panel.drum)
            .copied()
            .filter(|drum| section_of(*drum) == page)
            .or_else(|| Drum::ALL.into_iter().find(|drum| section_of(*drum) == page));
        // The drum's colour for its envelope, knobs and tab; the kit's tab
        // keeps the track's.
        let accent = muted.unwrap_or_else(|| drum.map_or(self.accent, drum_color));
        let knobs = KnobRows {
            track_id: self.track_id,
            device: self.device,
            accent,
            entry: self.entry,
        };
        // The tab's own controls, then its envelope's, so that each value
        // reads and stays in reach when the card is too short to draw it.
        let order = controls_of(page);
        // Full-size knobs wherever they fit, named values otherwise.
        let fits = size.height >= TABS_H + ROW_H + 1.0 && size.width >= knobs_width(order.len());
        let (knobs, knobs_h) = if fits {
            (self.columns(page, &order, accent), ROW_H)
        } else {
            knobs.lines_in(size.width, &order)
        };
        let track_id = self.track_id;
        let pages: Vec<(usize, &str)> = SECTIONS
            .iter()
            .enumerate()
            .map(|(place, (name, _))| (place, *name))
            .collect();
        let pages = container(tabs(
            &pages,
            page,
            move |page| Message::InstrumentCard(InstrumentCardMsg::ShowPage(track_id, page)),
            accent,
        ))
        .padding([0.0, PAD])
        .height(TABS_H)
        .align_y(Alignment::Center);
        let (decay, pads) = arrange(size.height - knobs_h - TABS_H);
        let mut body = column![];
        if let Some(height) = decay {
            let display: Element<'a, Message> = match (drum, ENVELOPES.get(page)) {
                (Some(drum), Some(&adsr)) => {
                    let times = match drum {
                        Drum::OpenHat => self.device.value(param::OPEN_HAT),
                        _ => 1.0,
                    };
                    let editor = EnvelopeEditor::of(self.track_id, self.device, adsr, accent)
                        .scaled_decay(times);
                    column![
                        heading(format!("{} envelope", drum.name())),
                        canvas(editor).width(Length::Fill).height(Length::Fill),
                    ]
                    .spacing(2)
                    .into()
                }
                // The kit's tab compares how long every drum rings.
                _ => column![
                    heading("Decay"),
                    canvas(DecayPlot {
                        track_id: self.track_id,
                        params: self.device.params,
                        muted,
                    })
                    .width(Length::Fill)
                    .height(Length::Fill),
                ]
                .spacing(2)
                .into(),
            };
            body = body.push(plot_band(display, height, PAD)).push(rule());
        }
        if let Some(height) = pads {
            body = body
                .push(plot_band(
                    canvas(DrumPads {
                        track_id: self.track_id,
                        muted,
                    })
                    .width(Length::Fill)
                    .height(Length::Fill),
                    height,
                    PAD,
                ))
                .push(rule());
        }
        body.push(pages)
            .push(knobs)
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
    fn a_short_card_sets_a_drum_on_two_lines() {
        // The line item, gap and padding of the shared knob rows.
        for (page, (name, _)) in SECTIONS.iter().enumerate() {
            let widths = vec![124.0; controls_of(page).len()];
            let lines = pack(&widths, COMPACT_W - PAD * 2.0, 12.0);
            assert!(lines.len() <= 2, "{name}");
        }
    }

    #[test]
    fn the_tabs_name_every_control_once() {
        let points = ENVELOPES
            .iter()
            .flat_map(|e| [e.attack, e.decay, e.sustain, e.release]);
        let mut all: Vec<usize> = SECTIONS
            .iter()
            .flat_map(|(_, order)| order.iter().copied())
            .chain(points)
            .collect();
        all.sort_unstable();
        let count = foniq_instruments::analog_drums::param::COUNT;
        assert_eq!(all, (0..count).collect::<Vec<_>>());
        for drum in foniq_instruments::analog_drums::Drum::ALL {
            let (_, order) = SECTIONS[crate::widgets::analog_drums_display::section_of(drum)];
            assert!(order.contains(&drum.level_param()));
        }
    }

    #[test]
    fn every_tab_fits_full_size_knobs_and_leaves_room_for_the_envelope() {
        for page in 0..SECTIONS.len() {
            assert!(knobs_width(controls_of(page).len()) <= COMPACT_W);
        }
        // The device panel's body.
        let body = crate::shell_layout::DEVICE_PANEL_HEIGHT - 112.0;
        assert!(arrange(body - ROW_H - TABS_H).0.is_some());
    }

    #[test]
    fn the_parts_fit_the_space_left_by_the_knobs() {
        for rest in (0..=500).map(|rest| rest as f32) {
            let (decay, pads) = arrange(rest);
            let used = decay.map_or(0.0, |h| h + 1.0) + pads.map_or(0.0, |h| h + 1.0);
            assert!(used <= rest + 0.01, "{rest}: {decay:?} {pads:?}");
            assert!(decay.is_none_or(|h| h >= DECAY_H - 0.01), "{rest}");
            assert!(pads.is_none_or(|h| h == PADS_H), "{rest}");
        }
    }
}
