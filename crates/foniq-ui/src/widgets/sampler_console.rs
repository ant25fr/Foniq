//! The Sampler on a card wide and tall enough to show everything at once:
//! how it plays down the left, the sample across the middle with its pitch,
//! filter and envelope beneath, and what leaves the sampler on the right.
//! Smaller cards keep the tabbed body of the parent module.

use foniq_instruments::sampler::param;
use iced::widget::{button, column, container, row, text, Space};
use iced::{Alignment, Element, Length, Size};

use super::*;

/// The narrowest body that holds the three blocks side by side.
pub const CONSOLE_W: f32 = 960.0;
/// The shortest body that holds the sample above a row of knobs.
pub const CONSOLE_H: f32 = 200.0;
/// From this height the filter and envelope also draw their curves.
const PLOTS_H: f32 = 300.0;
const PLOT_H: f32 = 70.0;
const MODE_W: f32 = 104.0;
const OUT_W: f32 = 120.0;
const BUTTON_H: f32 = 20.0;
/// A block's header over its knobs.
const BLOCK_H: f32 = HEADER_H + KNOB_ROW_H;
const SMALL: f32 = 26.0;
const LARGE: f32 = 40.0;

pub fn fits(size: Size) -> bool {
    size.width >= CONSOLE_W && size.height >= CONSOLE_H
}

/// The height of the knob blocks, and of the curves above them.
fn blocks(height: f32) -> (f32, f32) {
    let plot = if height >= PLOTS_H { PLOT_H } else { 0.0 };
    (BLOCK_H + plot, plot)
}

/// What is left for the waveform above the blocks.
fn wave_height(height: f32) -> f32 {
    (height - blocks(height).0 - 1.0 - BAND_PAD * 2.0 - SAMPLE_HEADER_H).max(0.0)
}

/// The page whose controls fill the first block. The filter and envelope have
/// blocks of their own, so their tabs show the pitch there.
fn first_block(page: usize, pad: bool) -> SamplerPage {
    match SamplerPage::at(page) {
        SamplerPage::Zones if !pad => SamplerPage::Zones,
        SamplerPage::Modulation => SamplerPage::Modulation,
        SamplerPage::Stretch => SamplerPage::Stretch,
        _ => SamplerPage::Pitch,
    }
}

/// The zone's knobs; how much velocity counts sits with the output.
const ZONE_KNOBS: [usize; 4] = [
    param::KEY_LOW,
    param::KEY_HIGH,
    param::VELOCITY_LOW,
    param::VELOCITY_HIGH,
];

impl<'a> SamplerView<'a> {
    pub(super) fn console(&self, size: Size) -> Element<'a, Message> {
        let (block_h, plot_h) = blocks(size.height);
        let lower = row![
            container(self.first_console_block()).width(Length::FillPortion(4)),
            vertical_rule(),
            container(self.filter_block(plot_h)).width(Length::FillPortion(3)),
            vertical_rule(),
            container(self.envelope_block(plot_h)).width(Length::FillPortion(4)),
        ]
        .height(block_h);

        let mut header = row![container(self.sample_name_text())
            .width(Length::Fill)
            .clip(true)]
        .spacing(10)
        .align_y(Alignment::Center);
        header = header.push(
            row![titled("Slice", hue::SLICE), self.slice_choice()]
                .spacing(4)
                .align_y(Alignment::Center),
        );
        if let Some(reset) = self.placed_cuts_reset() {
            header = header.push(reset);
        } else if let Some(index) = slice_control(self.whole(param::SLICE_MODE)) {
            let control = self.param(index);
            header = header.push(
                row![heading(control.name()), control.value_entry()]
                    .spacing(4)
                    .align_y(Alignment::Center),
            );
        }
        let gain = self.param(param::GAIN);
        header = header.push(
            row![heading(gain.name()), gain.value_entry()]
                .spacing(4)
                .align_y(Alignment::Center),
        );
        for item in self.sample_actions(false) {
            header = header.push(item);
        }
        let mut sample = column![container(header)
            .height(SAMPLE_HEADER_H)
            .align_y(Alignment::Center)];
        let wave = wave_height(size.height);
        if wave > 0.0 {
            sample = sample.push(self.waveform(wave));
        }
        let middle = column![
            container(sample)
                .padding([BAND_PAD, PAD])
                .height(Length::Fill),
            rule(),
            lower,
        ]
        .width(Length::Fill);

        row![
            self.mode_column(),
            vertical_rule(),
            middle,
            vertical_rule(),
            self.output_column(),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    /// One-shot, gate or loop, what goes with them, and the first block's page.
    fn mode_column(&self) -> Element<'a, Message> {
        let (track_id, slot, accent) = (self.track_id, self.device.slot, self.accent);
        let choice = |label: &'static str, on: bool, press: Message| {
            button(text(label).size(LABEL_SIZE))
                .on_press(press)
                .width(Length::Fill)
                .height(BUTTON_H)
                .padding([2, 8])
                .style(control_style::style(on.then_some(accent)))
        };
        let current = Mode::of(self.device.params);
        let mut list = column![].spacing(2);
        for (mode, label) in Mode::ALL {
            list = list.push(choice(
                label,
                mode == current,
                Message::Devices(slot.set_all(track_id, mode.updates())),
            ));
        }
        list = list
            .push(self.param(param::REVERSE).switch("Reverse"))
            .push(self.param(param::CROSSFADE).line_item())
            .push(Space::with_height(Length::Fill));
        let shown = first_block(self.panel.page, self.on_pad());
        for &page in pages(self.on_pad()) {
            if matches!(
                page,
                SamplerPage::Pitch
                    | SamplerPage::Zones
                    | SamplerPage::Modulation
                    | SamplerPage::Stretch
            ) {
                list = list.push(choice(
                    page.name(),
                    page == shown,
                    Message::InstrumentCard(InstrumentCardMsg::ShowPage(track_id, page.index())),
                ));
            }
        }
        container(list)
            .width(MODE_W)
            .height(Length::Fill)
            .padding(6)
            .into()
    }

    fn block(
        &self,
        header: Element<'a, Message>,
        plot: Option<Element<'a, Message>>,
        knobs: &[usize],
    ) -> Element<'a, Message> {
        let mut knob_row = row![].spacing(4).align_y(Alignment::Center);
        for &index in knobs {
            knob_row = knob_row.push(
                container(self.param(index).column(KNOB))
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            );
        }
        let mut block = column![container(header)
            .height(HEADER_H)
            .align_y(Alignment::Center)];
        if let Some(plot) = plot {
            block = block.push(container(plot).height(PLOT_H).width(Length::Fill));
        }
        block
            .push(container(knob_row).height(KNOB_ROW_H).center_y(KNOB_ROW_H))
            .padding([0.0, PAD])
            .into()
    }

    fn first_console_block(&self) -> Element<'a, Message> {
        match first_block(self.panel.page, self.on_pad()) {
            SamplerPage::Zones => {
                self.block(heading("Key and Velocity Zone").into(), None, &ZONE_KNOBS)
            }
            SamplerPage::Stretch => self.block(self.stretch_header(), None, &STRETCH_KNOBS),
            SamplerPage::Modulation => {
                let header = row![
                    titled("LFO", hue::LFO),
                    Space::with_width(Length::Fill),
                    container(self.param(param::LFO_SHAPE).choices(&LFO_SHAPE_NAMES, 0))
                        .width(CHOICE_W),
                    heading("to"),
                    container(self.param(param::LFO_TARGET).choices(&LFO_TARGET_NAMES, 0))
                        .width(CHOICE_W),
                ]
                .spacing(6)
                .align_y(Alignment::Center);
                self.block(header.into(), None, &[param::LFO_RATE, param::LFO_AMOUNT])
            }
            _ => self.block(self.pitch_header(), None, pitch_controls(self.on_pad())),
        }
    }

    fn filter_block(&self, plot_h: f32) -> Element<'a, Message> {
        let header = row![
            titled("Filter", hue::FILTER),
            Space::with_width(Length::Fill),
            container(self.param(param::FILTER_TYPE).choices(&FILTER_NAMES, 0)).width(CHOICE_W)
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        let plot = (plot_h > 0.0).then(|| self.filter_plot());
        self.block(
            header.into(),
            plot,
            &[param::CUTOFF, param::RESONANCE, param::FILTER_ENV],
        )
    }

    fn envelope_block(&self, plot_h: f32) -> Element<'a, Message> {
        let filter = self.panel.second_envelope;
        let track_id = self.track_id;
        let header = row![
            titled("Envelope", if filter { hue::FILTER } else { hue::ENVELOPE }),
            Space::with_width(Length::Fill),
            segmented(
                &[(false, "Amp"), (true, "Filter")],
                filter,
                move |second| Message::InstrumentCard(InstrumentCardMsg::ShowSecondEnvelope(
                    track_id, second
                )),
                th::track_color(if filter { hue::FILTER } else { hue::ENVELOPE }),
            )
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        let plot = (plot_h > 0.0).then(|| self.envelope_plot(filter));
        self.block(header.into(), plot, &envelope_stages(filter))
    }

    /// Pan and velocity over the sampler's volume.
    fn output_column(&self) -> Element<'a, Message> {
        let mut small = row![self.param(param::PAN).column(SMALL)]
            .spacing(4)
            .align_y(Alignment::Center);
        // A pad already shows its velocity with its pitch.
        if !self.on_pad() {
            small = small.push(self.param(param::VELOCITY_AMOUNT).column(SMALL));
        }
        container(
            column![
                heading("Output"),
                small,
                self.param(param::VOLUME).column(LARGE),
            ]
            .spacing(6)
            .align_x(Alignment::Center),
        )
        .width(OUT_W)
        .height(Length::Fill)
        .center_x(OUT_W)
        .padding([6, 4])
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_wide_and_tall_card_is_a_console() {
        assert!(fits(Size::new(CONSOLE_W, CONSOLE_H)));
        assert!(!fits(Size::new(CONSOLE_W - 1.0, 400.0)));
        assert!(!fits(Size::new(MAX_W, CONSOLE_H - 1.0)));
    }

    #[test]
    fn the_console_keeps_a_waveform_at_every_height_it_takes() {
        for height in (CONSOLE_H as u32..=600).map(|height| height as f32) {
            let wave = wave_height(height);
            assert!(wave >= WAVE_MIN_H, "{height}: {wave}");
            let used = blocks(height).0 + 1.0 + BAND_PAD * 2.0 + SAMPLE_HEADER_H + wave;
            assert!(used <= height + 0.01, "{height}: {used}");
        }
    }

    #[test]
    fn the_first_block_follows_the_pages_it_has() {
        for page in SamplerPage::ALL {
            let shown = first_block(page.index(), false);
            assert!(matches!(
                shown,
                SamplerPage::Pitch
                    | SamplerPage::Zones
                    | SamplerPage::Modulation
                    | SamplerPage::Stretch
            ));
            assert_ne!(first_block(page.index(), true), SamplerPage::Zones);
        }
    }
}
