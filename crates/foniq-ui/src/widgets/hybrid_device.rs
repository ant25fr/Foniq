//! The native Hybrid Synth card, laid out as Polymer lays out its modules:
//! the oscillator, the filter and the two envelopes side by side, each with
//! its name and module menu, its display and its knobs, above the voice
//! controls. Narrower cards put the modules behind tabs, as the Subtractive
//! Synth does, and share its height rules (`synth_device::arrange`).

use foniq_core::id::TrackId;
use foniq_core::wavetables::TABLE_NAMES;
use foniq_instruments::hybrid::{
    envelope_mode, filter, oscillator, param, voice_mode, IMPORTED_TABLE,
};
use iced::widget::{button, canvas, column, container, row, stack, text, Space};
use iced::{Alignment, Color, Element, Length, Size};

use crate::app::wavetable_library::WavetableMsg;
use crate::domains::device_params::DeviceParams;
use crate::domains::instrument_card::{InstrumentCardMsg, InstrumentPanel};
use crate::domains::param_entry::ValueEntry;
use crate::message::Message;
use crate::theme as th;
use crate::widgets::control_style;
use crate::widgets::device_controls::{
    heading, plot_band, rule, segmented, tabs, vertical_rule, Param, LABEL_SIZE,
};
use crate::widgets::device_layout::KNOB_ROW_H;
use crate::widgets::envelope_editor::{Adsr, EnvelopeEditor, Shape};
use crate::widgets::hybrid_display::{Pad, PadPlot};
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

/// The voice controls beneath the modules, at every width.
const SHARED: [usize; 7] = [
    param::OCTAVE,
    param::TUNE,
    param::GLIDE,
    param::VOICES,
    param::KEY_TRACK,
    param::VELOCITY,
    param::VOLUME_DB,
];
const OSCILLATOR_KNOBS: [usize; 4] = [param::SHAPE, param::TIMBRE, param::SUB, param::NOISE];
const FILTER_KNOBS: [usize; 4] = [
    param::CUTOFF,
    param::RESONANCE,
    param::CHARACTER,
    param::FILTER_ENV,
];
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
/// The track palette's swatches that tell the sections apart.
mod hue {
    pub const OSCILLATOR: u8 = 4;
    pub const FILTER: u8 = 2;
    pub const FILTER_ENV: u8 = 5;
    pub const AMP: u8 = 3;
}

fn section_hue(index: usize) -> Option<u8> {
    match index {
        param::OSCILLATOR | param::SHAPE | param::TIMBRE | param::SUB | param::NOISE => {
            Some(hue::OSCILLATOR)
        }
        param::FILTER | param::CUTOFF | param::RESONANCE | param::CHARACTER | param::FILTER_ENV => {
            Some(hue::FILTER)
        }
        param::F_ATTACK | param::F_DECAY | param::F_SUSTAIN | param::F_RELEASE => {
            Some(hue::FILTER_ENV)
        }
        param::ENV_MODE | param::ATTACK | param::DECAY | param::SUSTAIN | param::RELEASE => {
            Some(hue::AMP)
        }
        _ => None,
    }
}

fn titled<'a>(name: &'a str, hue: u8) -> Element<'a, Message> {
    text(name)
        .size(LABEL_SIZE)
        .color(th::track_color(hue))
        .into()
}

/// A module of the card, one page of a narrow one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Oscillator,
    Filter,
    Envelopes,
}

impl Page {
    pub const ALL: [Page; 3] = [Page::Oscillator, Page::Filter, Page::Envelopes];

    fn name(self) -> &'static str {
        match self {
            Page::Oscillator => "Oscillator",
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

pub struct HybridView<'a> {
    pub track_id: TrackId,
    pub device: DeviceParams<'a>,
    pub accent: Color,
    pub panel: InstrumentPanel,
    pub entry: Option<&'a ValueEntry>,
    /// The samples and name of the imported wavetable.
    pub imported: Option<&'a [f32]>,
    pub table_name: Option<&'a str>,
}

impl<'a> HybridView<'a> {
    fn param(&self, index: usize) -> Param<'a> {
        let param = Param::new(
            self.track_id,
            self.device,
            index,
            self.color(index),
            self.entry,
        );
        match index {
            param::F_ATTACK => param.label("Attack"),
            param::F_DECAY => param.label("Decay"),
            param::F_SUSTAIN => param.label("Sustain"),
            param::F_RELEASE => param.label("Release"),
            param::FILTER_ENV => param.label("Env"),
            param::RESONANCE => param.label("Reso"),
            param::KEY_TRACK => param.label("Key"),
            _ => param,
        }
    }

    /// The color of the section a control belongs to; the voice controls
    /// keep the track's.
    fn color(&self, index: usize) -> Color {
        section_hue(index).map_or(self.accent, th::track_color)
    }

    fn choice(&self, index: usize, names: &'static [&'static str]) -> Element<'a, Message> {
        container(self.param(index).choices(names, 0))
            .width(CHOICE_W)
            .into()
    }

    /// What the oscillator's wavetable is called.
    fn library_label(&self) -> String {
        let value = |index: usize| self.device.params.get(index).copied().unwrap_or_default();
        let choice = value(param::TABLE).round() as usize;
        let name = match choice.checked_sub(1) {
            _ if value(param::OSCILLATOR).round() as usize != oscillator::WAVETABLE => None,
            _ if choice == IMPORTED_TABLE => self.table_name,
            Some(index) => TABLE_NAMES.get(index).copied(),
            None => None,
        };
        name.map_or_else(|| "Library".into(), |name| format!("{name} · Library"))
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
        let content: Element<'a, Message> = match (layout.tier, page) {
            (Tier::Full, _) => row![
                self.oscillator(layout),
                vertical_rule(),
                self.filter(layout),
                vertical_rule(),
                self.envelope(layout, true, false),
                vertical_rule(),
                self.envelope(layout, false, false),
            ]
            .spacing(10)
            .into(),
            (Tier::Medium, Page::Envelopes) => row![
                self.envelope(layout, true, false),
                vertical_rule(),
                self.envelope(layout, false, false),
            ]
            .spacing(10)
            .into(),
            (Tier::Medium, page) => row![
                self.page(layout, page),
                vertical_rule(),
                self.envelope(layout, false, false),
            ]
            .spacing(10)
            .into(),
            (Tier::Compact, page) => self.page(layout, page),
        };
        plot_band(content, layout.sections, PAD)
    }

    fn page(&self, layout: Layout, page: Page) -> Element<'a, Message> {
        match page {
            Page::Oscillator => self.oscillator(layout),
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
        let hue = match pad {
            Pad::Oscillator => hue::OSCILLATOR,
            Pad::Filter => hue::FILTER,
        };
        let plot = canvas(PadPlot {
            track_id: self.track_id,
            params: self.device.params,
            accent: th::track_color(hue),
            pad,
            imported: self.imported,
        })
        .width(Length::Fill)
        .height(Length::Fill);
        if pad != Pad::Oscillator {
            return plot.into();
        }
        // The library's button sits on the scope, named after the table.
        let library = button(text(self.library_label()).size(10))
            .padding([1, 6])
            .on_press(Message::Wavetables(WavetableMsg::Open(self.track_id)))
            .style(control_style::style(None));
        stack![
            plot,
            container(library)
                .width(Length::Fill)
                .align_x(Alignment::End)
                .padding(3)
        ]
        .into()
    }

    fn oscillator(&self, layout: Layout) -> Element<'a, Message> {
        let header = self.header(
            "Oscillator",
            hue::OSCILLATOR,
            Some(self.choice(param::OSCILLATOR, &oscillator::NAMES)),
        );
        self.module(
            layout,
            header,
            self.display(Pad::Oscillator),
            &OSCILLATOR_KNOBS,
        )
    }

    fn filter(&self, layout: Layout) -> Element<'a, Message> {
        let menu = self.choice(param::FILTER, &filter::NAMES);
        let header = self.header("Filter", hue::FILTER, Some(menu));
        self.module(layout, header, self.display(Pad::Filter), &FILTER_KNOBS)
    }

    /// The amplitude envelope or the filter's, with a switch between them
    /// when `switchable`.
    fn envelope(&self, layout: Layout, filter: bool, switchable: bool) -> Element<'a, Message> {
        let adsr = if filter { FILTER_ADSR } else { AMP };
        let hue = if filter { hue::FILTER_ENV } else { hue::AMP };
        let color = th::track_color(hue);
        let mode = (!filter).then(|| self.choice(param::ENV_MODE, &envelope_mode::NAMES));
        let header: Element<'a, Message> = if switchable {
            let track_id = self.track_id;
            let mut header = row![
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
            .align_y(Alignment::Center);
            if let Some(mode) = mode {
                header = header.push(mode);
            }
            header.into()
        } else {
            self.header(if filter { "Filter Env" } else { "Amp Env" }, hue, mode)
        };
        // The amplitude envelope is drawn as its mode plays it.
        let shape = if filter {
            Shape::Adsr
        } else {
            Shape::from_mode(
                self.device
                    .params
                    .get(param::ENV_MODE)
                    .copied()
                    .unwrap_or_default(),
            )
        };
        let display =
            canvas(EnvelopeEditor::of(self.track_id, self.device, adsr, color).shaped(shape))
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
            let mode = self.choice(param::VOICE_MODE, &voice_mode::NAMES);
            let items = std::iter::once((mode, CHOICE_W)).chain(
                [param::VOLUME_DB]
                    .into_iter()
                    .chain(
                        SHARED
                            .into_iter()
                            .filter(|index| *index != param::VOLUME_DB),
                    )
                    .map(|index| (self.param(index).line_item(), LINE_ITEM_W)),
            );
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
        let mut shared = row![column(
            column![
                heading("Mode"),
                self.choice(param::VOICE_MODE, &voice_mode::NAMES)
            ]
            .spacing(4)
            .into()
        )]
        .align_y(Alignment::Center);
        for index in SHARED {
            if matches!(index, param::OCTAVE | param::KEY_TRACK | param::VOLUME_DB) {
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
            .chain(&OSCILLATOR_KNOBS)
            .chain(&FILTER_KNOBS)
            .copied()
            .chain(
                [AMP, FILTER_ADSR]
                    .iter()
                    .flat_map(|adsr| [adsr.attack, adsr.decay, adsr.sustain, adsr.release]),
            )
            .chain([
                param::OSCILLATOR,
                param::FILTER,
                param::ENV_MODE,
                param::VOICE_MODE,
                // Chosen in the library the scope opens.
                param::TABLE,
            ])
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
        assert_eq!(Page::Filter.index(), 1);
    }

    /// Draws the card at the three widths into PNG files in the folder
    /// `FONIQ_CARD_SHOTS` names, to look at:
    /// `FONIQ_CARD_SHOTS=dir cargo test -p foniq-ui hybrid_card_pictures -- --ignored`.
    #[test]
    #[ignore]
    fn hybrid_card_pictures() {
        let Some(folder) = std::env::var_os("FONIQ_CARD_SHOTS") else {
            return;
        };
        let defaults: Vec<f32> = foniq_instruments::hybrid::HYBRID_PARAMS
            .iter()
            .map(|d| d.default)
            .collect();
        // Every other module pairing, at full width.
        for (oscillator, filter) in [(1usize, 1usize), (2, 2), (3, 3), (4, 4)] {
            let mut params = defaults.clone();
            params[param::OSCILLATOR] = oscillator as f32;
            params[param::FILTER] = filter as f32;
            params[param::RESONANCE] = 0.6;
            params[param::SHAPE] = 0.5;
            params[param::TIMBRE] = 0.5;
            params[param::CUTOFF] = 800.0;
            picture(
                &folder,
                &params,
                1_100,
                250,
                0,
                &format!("osc{oscillator}-filter{filter}"),
            );
        }
        for (width, height, page) in [
            (1_100u32, 250u32, 0usize),
            (760, 250, 0),
            (760, 250, 2),
            (440, 250, 1),
            (1_100, 160, 0),
        ] {
            picture(&folder, &defaults, width, height, page, "");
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
                foniq_core::midi::InstrumentKind::HybridSynth,
            ),
            params,
            descriptors: foniq_instruments::hybrid::HYBRID_PARAMS,
            bypass: false,
            plugin: false,
        };
        let panel = InstrumentPanel {
            page,
            ..InstrumentPanel::default()
        };
        let size = Size::new(width as f32, height as f32);
        let view: Element<'_, Message> = container(
            HybridView {
                track_id: TrackId::MASTER,
                device,
                accent: Color::from_rgb8(0x4f, 0xb3, 0xff),
                panel,
                entry: None,
                imported: None,
                table_name: None,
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
            .join(format!("hybrid-{width}x{height}-page{page}{name}.png"));
        pixmap.save_png(path).unwrap();
    }
}
