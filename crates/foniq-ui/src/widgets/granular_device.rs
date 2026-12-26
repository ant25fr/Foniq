//! The native Granular Synth card: the source with the place the grains are
//! cut from, the grain's window, the filter and the envelopes side by side,
//! each with its name and menu, its display and its knobs, above the voice
//! controls. Every display is edited by its point, as the knobs beneath it
//! are. Narrower cards put the modules behind tabs, as the Hybrid Synth does,
//! and share its height rules (`synth_device::arrange`).

use foniq_core::id::TrackId;
use foniq_instruments::granular::{filter_type, param, source};
use foniq_instruments::sampler_slices::Playheads;
use iced::widget::{canvas, column, container, row, Space};
use iced::{Alignment, Color, Element, Length, Size};

use crate::domains::device_params::DeviceParams;
use crate::domains::instrument_card::{InstrumentCardMsg, InstrumentPanel};
use crate::domains::param_entry::ValueEntry;
use crate::message::Message;
use crate::theme as th;
use crate::widgets::device_controls::{plot_band, rule, segmented, tabs, vertical_rule, Param};
use crate::widgets::device_layout::KNOB_ROW_H;
use crate::widgets::envelope_editor::{Adsr, EnvelopeEditor};
use crate::widgets::granular_display::{Pad, PadPlot};
use crate::widgets::section_hue::{self as hue, titled};
use crate::widgets::synth_device::{arrange, Layout, Tier};

const PAD: f32 = 10.0;
const TABS_H: f32 = 24.0;
/// A module's name and its menu, above its display.
const HEADER_H: f32 = 26.0;
const KNOB: f32 = 30.0;
const CHOICE_W: f32 = 96.0;
const LINE_ITEM_W: f32 = 120.0;
const LINE_GAP: f32 = 12.0;

pub use crate::widgets::synth_device::WIDTHS;

fn section_hue(index: usize) -> Option<u8> {
    Some(match index {
        param::SOURCE | param::POSITION | param::SPRAY | param::SCAN | param::REVERSE => {
            hue::SOURCE
        }
        param::SIZE
        | param::DENSITY
        | param::SKEW
        | param::WINDOW
        | param::JITTER
        | param::SPREAD => hue::SECOND,
        param::FILTER_TYPE | param::CUTOFF | param::RESONANCE | param::FILTER_ENV => hue::FILTER,
        param::F_ATTACK | param::F_DECAY | param::F_SUSTAIN | param::F_RELEASE => hue::FILTER_ENV,
        param::ATTACK | param::DECAY | param::SUSTAIN | param::RELEASE => hue::AMP,
        _ => return None,
    })
}

/// The voice controls beneath the modules, at every width.
const SHARED: [usize; 5] = [
    param::OCTAVE,
    param::TUNE,
    param::VOICES,
    param::VELOCITY,
    param::VOLUME_DB,
];
const SOURCE_KNOBS: [usize; 4] = [param::POSITION, param::SPRAY, param::SCAN, param::REVERSE];
const GRAIN_KNOBS: [usize; 6] = [
    param::SIZE,
    param::DENSITY,
    param::SKEW,
    param::WINDOW,
    param::JITTER,
    param::SPREAD,
];
const FILTER_KNOBS: [usize; 3] = [param::CUTOFF, param::RESONANCE, param::FILTER_ENV];
const AMP: Adsr = Adsr {
    attack: param::ATTACK,
    decay: param::DECAY,
    sustain: param::SUSTAIN,
    release: param::RELEASE,
};
const FILTER_ADSR: Adsr = Adsr {
    attack: param::F_ATTACK,
    decay: param::F_DECAY,
    sustain: param::F_SUSTAIN,
    release: param::F_RELEASE,
};

/// The modules a narrow card shows one at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Source,
    Grain,
    Filter,
    Envelopes,
}

impl Page {
    pub const ALL: [Page; 4] = [Page::Source, Page::Grain, Page::Filter, Page::Envelopes];

    fn name(self) -> &'static str {
        match self {
            Page::Source => "Source",
            Page::Grain => "Grain",
            Page::Filter => "Filter",
            Page::Envelopes => "Envelopes",
        }
    }

    fn at(index: usize) -> Self {
        Self::ALL[index.min(Self::ALL.len() - 1)]
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|page| *page == self).unwrap_or(0)
    }
}

pub struct GranularView<'a> {
    pub track_id: TrackId,
    pub device: DeviceParams<'a>,
    pub accent: Color,
    pub panel: InstrumentPanel,
    pub entry: Option<&'a ValueEntry>,
    pub heads: Playheads,
}

impl<'a> GranularView<'a> {
    fn param(&self, index: usize) -> Param<'a> {
        let param = Param::new(
            self.track_id,
            self.device,
            index,
            self.color(section_hue(index)),
            self.entry,
        );
        match index {
            param::F_ATTACK => param.label("Attack"),
            param::F_DECAY => param.label("Decay"),
            param::F_SUSTAIN => param.label("Sustain"),
            param::F_RELEASE => param.label("Release"),
            param::FILTER_ENV => param.label("Env"),
            param::RESONANCE => param.label("Reso"),
            param::REVERSE => param.label("Reverse"),
            _ => param,
        }
    }

    /// A section's colour; voice controls keep the track's, and a bypassed
    /// card stays grey.
    fn color(&self, hue: Option<u8>) -> Color {
        hue.filter(|_| !self.device.bypass)
            .map_or(self.accent, th::track_color)
    }

    fn choice(&self, index: usize, names: &'static [&'static str]) -> Element<'a, Message> {
        container(self.param(index).choices(names, 0))
            .width(CHOICE_W)
            .into()
    }

    pub fn view(self, size: Size) -> Element<'a, Message> {
        let layout = arrange(size);
        let mut body = column![];
        if layout.tabs {
            let track_id = self.track_id;
            let pages: Vec<(Page, &str)> =
                Page::ALL.iter().map(|page| (*page, page.name())).collect();
            body = body
                .push(
                    container(tabs(
                        &pages,
                        Page::at(self.panel.page),
                        move |page| {
                            Message::InstrumentCard(InstrumentCardMsg::ShowPage(
                                track_id,
                                page.index(),
                            ))
                        },
                        self.accent,
                    ))
                    .padding([0.0, PAD])
                    .height(TABS_H)
                    .align_y(Alignment::Center),
                )
                .push(rule());
        }
        if layout.sections > 0.0 {
            body = body.push(self.modules(layout)).push(rule());
        }
        body = body.push(self.shared(layout, size.width));
        body.width(Length::Fill).height(Length::Fill).into()
    }

    fn modules(&self, layout: Layout) -> Element<'a, Message> {
        let page = Page::at(self.panel.page);
        // Each module's share of the width follows the knobs it carries.
        let portion = |module: Element<'a, Message>, share: u16| -> Element<'a, Message> {
            container(module).width(Length::FillPortion(share)).into()
        };
        let content: Element<'a, Message> = match (layout.tier, page) {
            (Tier::Full, _) => row![
                portion(self.source(layout), 4),
                vertical_rule(),
                portion(self.grain(layout), 6),
                vertical_rule(),
                portion(self.filter(layout), 3),
                vertical_rule(),
                portion(self.envelope(layout, self.panel.second_envelope, true), 4),
            ]
            .spacing(10)
            .into(),
            (Tier::Medium, Page::Envelopes) => row![
                self.envelope(layout, false, false),
                vertical_rule(),
                self.envelope(layout, true, false),
            ]
            .spacing(10)
            .into(),
            (Tier::Medium, page) => row![
                self.page(layout, page),
                vertical_rule(),
                self.envelope(layout, self.panel.second_envelope, true),
            ]
            .spacing(10)
            .into(),
            (Tier::Compact, page) => self.page(layout, page),
        };
        plot_band(content, layout.sections, PAD)
    }

    fn page(&self, layout: Layout, page: Page) -> Element<'a, Message> {
        match page {
            Page::Source => self.source(layout),
            Page::Grain => self.grain(layout),
            Page::Filter => self.filter(layout),
            Page::Envelopes => self.envelope(layout, self.panel.second_envelope, true),
        }
    }

    /// A module: its name and menu, its display when there is room, and
    /// its knobs.
    fn module(
        &self,
        layout: Layout,
        header: Element<'a, Message>,
        display: Element<'a, Message>,
        knobs: &[usize],
    ) -> Element<'a, Message> {
        let mut module = column![container(header)
            .height(HEADER_H)
            .align_y(Alignment::Center)];
        if layout.plot > 0.0 {
            module = module.push(container(display).height(layout.plot).width(Length::Fill));
        }
        module
            .push(self.knobs(layout, knobs))
            .width(Length::Fill)
            .into()
    }

    fn knobs(&self, layout: Layout, indices: &[usize]) -> Element<'a, Message> {
        let mut knobs = row![].spacing(6).align_y(Alignment::Center);
        for &index in indices {
            knobs = knobs.push(if layout.knobs < KNOB_ROW_H {
                self.param(index).line_item()
            } else {
                container(self.param(index).column(KNOB))
                    .width(Length::Fill)
                    .align_x(Alignment::Center)
                    .into()
            });
        }
        container(knobs)
            .height(layout.knobs)
            .center_y(layout.knobs)
            .into()
    }

    fn header(
        &self,
        name: &'a str,
        hue: u8,
        menu: Option<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let mut header = row![titled(name, hue), Space::with_width(Length::Fill)]
            .spacing(6)
            .align_y(Alignment::Center);
        if let Some(menu) = menu {
            header = header.push(menu);
        }
        header.into()
    }

    fn display(&self, pad: Pad) -> Element<'a, Message> {
        canvas(PadPlot {
            track_id: self.track_id,
            params: self.device.params,
            accent: self.color(Some(match pad {
                Pad::Source => hue::SOURCE,
                Pad::Window => hue::SECOND,
                Pad::Filter => hue::FILTER,
            })),
            pad,
            heads: self.heads,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn source(&self, layout: Layout) -> Element<'a, Message> {
        let header = self.header(
            "Source",
            hue::SOURCE,
            Some(self.choice(param::SOURCE, &source::NAMES)),
        );
        self.module(layout, header, self.display(Pad::Source), &SOURCE_KNOBS)
    }

    fn grain(&self, layout: Layout) -> Element<'a, Message> {
        let header = self.header("Grain", hue::SECOND, None);
        self.module(layout, header, self.display(Pad::Window), &GRAIN_KNOBS)
    }

    fn filter(&self, layout: Layout) -> Element<'a, Message> {
        let header = self.header(
            "Filter",
            hue::FILTER,
            Some(self.choice(param::FILTER_TYPE, &filter_type::NAMES)),
        );
        self.module(layout, header, self.display(Pad::Filter), &FILTER_KNOBS)
    }

    /// The amplitude envelope or the filter's, with a switch between them
    /// when `switchable`.
    fn envelope(&self, layout: Layout, filter: bool, switchable: bool) -> Element<'a, Message> {
        let adsr = if filter { FILTER_ADSR } else { AMP };
        let hue = if filter { hue::FILTER_ENV } else { hue::AMP };
        let color = self.color(Some(hue));
        let header: Element<'a, Message> = if switchable {
            let track_id = self.track_id;
            row![
                titled("Envelope", hue),
                Space::with_width(Length::Fill),
                segmented(
                    &[(false, "Amp"), (true, "Filter")],
                    filter,
                    move |filter| Message::InstrumentCard(InstrumentCardMsg::ShowSecondEnvelope(
                        track_id, filter
                    )),
                    color,
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into()
        } else {
            self.header(if filter { "Filter Env" } else { "Amp Env" }, hue, None)
        };
        let display = canvas(EnvelopeEditor::of(self.track_id, self.device, adsr, color))
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
        self.module(
            layout,
            header,
            display,
            &[adsr.attack, adsr.decay, adsr.sustain, adsr.release],
        )
    }

    /// The voice controls every width keeps in reach, beneath the modules.
    fn shared(&self, layout: Layout, width: f32) -> Element<'a, Message> {
        if layout.shared < KNOB_ROW_H {
            let mut room = width - PAD * 2.0;
            let mut line = row![].spacing(LINE_GAP).align_y(Alignment::Center);
            let items = [param::VOLUME_DB]
                .into_iter()
                .chain(
                    SHARED
                        .into_iter()
                        .filter(|index| *index != param::VOLUME_DB),
                )
                .map(|index| (self.param(index).line_item(), LINE_ITEM_W));
            for (control, width) in items {
                if width > room {
                    break;
                }
                room -= width + LINE_GAP;
                line = line.push(control);
            }
            return container(line)
                .padding([0.0, PAD])
                .height(layout.shared)
                .center_y(layout.shared)
                .into();
        }
        let column = |control: Element<'a, Message>| -> Element<'a, Message> {
            container(control)
                .width(Length::Fill)
                .max_width(110.0)
                .align_x(Alignment::Center)
                .into()
        };
        let mut shared = row![].align_y(Alignment::Center);
        for index in SHARED {
            if matches!(index, param::OCTAVE | param::VOICES | param::VOLUME_DB) {
                shared = shared.push(vertical_rule());
            }
            shared = shared.push(column(self.param(index).column(KNOB)));
        }
        container(shared)
            .padding([4.0, PAD])
            .height(layout.shared)
            .center_y(layout.shared)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_parameter_has_a_place_on_the_card() {
        let mut placed: Vec<usize> = SHARED
            .iter()
            .chain(&SOURCE_KNOBS)
            .chain(&GRAIN_KNOBS)
            .chain(&FILTER_KNOBS)
            .copied()
            .chain(
                [AMP, FILTER_ADSR]
                    .iter()
                    .flat_map(|adsr| [adsr.attack, adsr.decay, adsr.sustain, adsr.release]),
            )
            .chain([param::SOURCE, param::FILTER_TYPE])
            .collect();
        placed.sort_unstable();
        assert_eq!(placed, (0..param::COUNT).collect::<Vec<_>>());
    }

    #[test]
    fn a_panel_shows_the_displays_at_every_width() {
        // A 360 px detail panel leaves a card about 250 px of body.
        for width in [WIDTHS.compact, WIDTHS.medium, WIDTHS.expanded] {
            let layout = arrange(Size::new(width, 250.0));
            assert!(
                layout.plot > 0.0 && layout.knobs == KNOB_ROW_H,
                "{width}: {layout:?}"
            );
        }
        assert_eq!(Page::at(7), Page::Envelopes);
        assert_eq!(Page::Filter.index(), 2);
    }

    /// Draws the card at the usual widths into PNG files in the folder
    /// `FONIQ_CARD_SHOTS` names, to look at:
    /// `FONIQ_CARD_SHOTS=dir cargo test -p foniq-ui granular_card_pictures -- --ignored`.
    #[test]
    #[ignore]
    fn granular_card_pictures() {
        let Some(folder) = std::env::var_os("FONIQ_CARD_SHOTS") else {
            return;
        };
        let defaults: Vec<f32> = foniq_instruments::granular::GRANULAR_PARAMS
            .iter()
            .map(|d| d.default)
            .collect();
        let mut busy = defaults.clone();
        busy[param::SOURCE] = 1.0;
        busy[param::POSITION] = 0.82;
        busy[param::SPRAY] = 0.5;
        busy[param::SCAN] = 0.6;
        busy[param::SKEW] = 0.3;
        busy[param::WINDOW] = 0.5;
        busy[param::CUTOFF] = 900.0;
        busy[param::RESONANCE] = 0.7;
        for (width, height, page, params, name) in [
            (1_100u32, 250u32, 0usize, &defaults, ""),
            (1_100, 250, 0, &busy, "-busy"),
            (760, 250, 1, &busy, ""),
            (760, 250, 3, &defaults, ""),
            (440, 250, 2, &busy, ""),
            (1_100, 160, 0, &defaults, ""),
        ] {
            picture(&folder, params, width, height, page, name);
        }
    }

    fn picture(
        folder: &std::ffi::OsStr,
        params: &[f32],
        width: u32,
        height: u32,
        page: usize,
        name: &str,
    ) {
        use iced_runtime::user_interface::{Cache, UserInterface};
        let device = DeviceParams {
            slot: crate::domains::device_params::DeviceSlot::Instrument,
            kind: foniq_core::device_preset::DevicePresetKind::Instrument(
                foniq_core::midi::InstrumentKind::GranularSynth,
            ),
            params,
            descriptors: foniq_instruments::granular::GRANULAR_PARAMS,
            bypass: false,
            plugin: false,
        };
        let panel = InstrumentPanel {
            page,
            ..InstrumentPanel::default()
        };
        let size = Size::new(width as f32, height as f32);
        let view: Element<'_, Message> = container(
            GranularView {
                track_id: TrackId::MASTER,
                device,
                accent: Color::from_rgb8(0x4f, 0xb3, 0xff),
                panel,
                entry: None,
                heads: Playheads::default(),
            }
            .view(size),
        )
        .style(|_| container::Style {
            background: Some(crate::theme::bg_surface().into()),
            ..Default::default()
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
        let mut renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(
            iced::Font::DEFAULT,
            iced::Pixels(16.0),
        ));
        let mut interface = UserInterface::build(view, size, Cache::default(), &mut renderer);
        interface.draw(
            &mut renderer,
            &iced::Theme::Dark,
            &iced::advanced::renderer::Style {
                text_color: crate::theme::text(),
            },
            iced::mouse::Cursor::Unavailable,
        );
        let iced::Renderer::Secondary(software) = &mut renderer else {
            panic!("the software renderer");
        };
        let mut pixmap = tiny_skia::Pixmap::new(width, height).unwrap();
        software.draw::<&str>(
            &mut pixmap.as_mut(),
            &mut tiny_skia::Mask::new(width, height).unwrap(),
            &iced_tiny_skia::graphics::Viewport::with_physical_size(Size::new(width, height), 1.0),
            &[iced::Rectangle::with_size(size)],
            Color::BLACK,
            &[],
        );
        let path = std::path::Path::new(&folder)
            .join(format!("granular-{width}x{height}-page{page}{name}.png"));
        pixmap.save_png(path).unwrap();
    }
}
