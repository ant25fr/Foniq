//! Galleries of the gain, EQ, dynamics, filter and drive effect cards.

use super::*;
use iced::widget::column;

/// Native Gain at each width tier and section height it adapts to, with
/// meter readings and a level history standing in for live audio.
struct GainGallery {
    track: TrackId,
    effect: UiEffect,
    closed: crate::domains::gain::GainPanelState,
    open: crate::domains::gain::GainPanelState,
}

fn gain_panel(advanced: bool, clip: bool) -> crate::domains::gain::GainPanelState {
    use crate::domains::gain::{GainHistoryPoint, GainPanelState};
    use foniq_engine::metering::MeterValues;
    let now = std::time::Instant::now();
    let levels = |offset: f32| MeterValues {
        peak_l: foniq_core::level::db_to_amplitude(-6.2 + offset),
        peak_r: foniq_core::level::db_to_amplitude(-6.8 + offset),
        rms_l: foniq_core::level::db_to_amplitude(-11.0 + offset),
        rms_r: foniq_core::level::db_to_amplitude(-11.6 + offset),
    };
    let history = (0..200)
        .map(|step| {
            let seconds = step as f32 * 0.05;
            let swell = (seconds * 1.7).sin() * 1.5 + (seconds * 5.3).sin() * 0.8;
            (
                now - std::time::Duration::from_secs_f32(10.0 - seconds),
                GainHistoryPoint {
                    peak: foniq_core::level::db_to_amplitude(-7.0 + swell),
                    rms: foniq_core::level::db_to_amplitude(-12.5 + swell * 0.6),
                },
            )
        })
        .collect();
    GainPanelState {
        advanced,
        input: levels(0.0),
        output: levels(0.1),
        clip_latched: clip,
        history,
        last_meter_at: Some(now),
    }
}

impl GainGallery {
    fn new() -> Self {
        let mut effect = effect(EffectType::Gain, None, false, false, None, 0);
        effect.params = vec![1.0, 0.0, 0.0, 0.0, 0.0];
        Self {
            track: TrackId::new(),
            effect,
            closed: gain_panel(false, false),
            open: gain_panel(true, true),
        }
    }

    fn scene<'a>(
        &'a self,
        label: &'static str,
        card_width: f32,
        section: (f32, f32),
        advanced: bool,
    ) -> Element<'a, Message> {
        let accent = th::track_color(0);
        let panel = if advanced { &self.open } else { &self.closed };
        let effect = &self.effect;
        let track = self.track;
        let body = iced::widget::responsive(move |size| {
            crate::widgets::gain_device::view(track, effect, accent, panel, None, size)
        });
        let advanced = crate::widgets::gain_device::advanced(effect, panel.advanced, accent);
        gallery_section(
            label,
            section,
            effect_card(card_width, track, effect, accent, body.into(), advanced),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        use crate::widgets::gain_device::{COMPACT_W, MAX_W, MEDIUM_W};
        container(
            column![
                row![
                    self.scene(
                        "Expanded, tall, Advanced open",
                        MAX_W,
                        (MAX_W + 16.0, 340.0),
                        true
                    ),
                    self.scene(
                        "Compact, normal",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 250.0),
                        false
                    ),
                ]
                .spacing(24),
                row![
                    self.scene("Medium, normal", MEDIUM_W, (MEDIUM_W + 16.0, 250.0), false),
                    self.scene(
                        "Medium, normal, Advanced open",
                        MEDIUM_W,
                        (MEDIUM_W + 16.0, 250.0),
                        true
                    ),
                ]
                .spacing(24),
                row![
                    self.scene(
                        "Medium, minimum height",
                        MEDIUM_W,
                        (MEDIUM_W + 16.0, 150.0),
                        false
                    ),
                    self.scene(
                        "Medium, minimum height, Advanced open",
                        MEDIUM_W,
                        (MEDIUM_W + 16.0, 150.0),
                        true
                    ),
                ]
                .spacing(24),
            ]
            .spacing(16),
        )
        .padding(16)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_theme: &Theme| container::Style {
            background: Some(th::bg_surface().into()),
            ..Default::default()
        })
        .into()
    }
}

pub fn run_gain() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Gain device gallery",
        |_: &mut GainGallery, _: Message| {},
        GainGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1400.0, 1000.0))
    .run_with(|| (GainGallery::new(), iced::Task::none()))
}

/// Native EQ at each width tier and section height it adapts to, with a
/// fixed spectrum standing in for live audio.
struct EqGallery {
    track: TrackId,
    effect: UiEffect,
    spectrum: crate::spectrum::SpectrumState,
    closed: crate::domains::eq::EqPanelState,
    open: crate::domains::eq::EqPanelState,
}

impl EqGallery {
    fn new() -> Self {
        use foniq_dsp::eq::param;
        let mut effect = effect(EffectType::Eq, None, false, false, None, 0);
        effect.params = effect.descriptors.iter().map(|d| d.default).collect();
        for (index, value) in [
            (param::GAIN[1], -1.5),
            (param::FREQUENCY[1], 350.0),
            (param::GAIN[2], 2.5),
            (param::FREQUENCY[2], 3200.0),
            (param::SHAPE[2], 0.8),
            (param::GAIN[3], -1.0),
            (param::FREQUENCY[3], 12_000.0),
        ] {
            effect.params[index] = value;
        }
        let mut spectrum = crate::spectrum::SpectrumState::default();
        let bins = spectrum.bins.len() as f32;
        for (bin, level) in spectrum.bins.iter_mut().enumerate() {
            let position = bin as f32 / bins;
            *level = -18.0 - position * 30.0 + (position * 41.0).sin() * 4.0;
        }
        spectrum.active = true;
        let level = |db: f32| foniq_engine::metering::MeterValues {
            peak_l: foniq_core::level::db_to_amplitude(db),
            peak_r: foniq_core::level::db_to_amplitude(db - 0.6),
            rms_l: foniq_core::level::db_to_amplitude(db - 5.0),
            rms_r: foniq_core::level::db_to_amplitude(db - 5.6),
        };
        let closed = crate::domains::eq::EqPanelState {
            band: 2,
            input: level(-6.2),
            output: level(-6.1),
            ..Default::default()
        };
        Self {
            track: TrackId::new(),
            effect,
            spectrum,
            open: crate::domains::eq::EqPanelState {
                advanced: true,
                ..closed.clone()
            },
            closed,
        }
    }

    fn scene<'a>(
        &'a self,
        label: &'static str,
        card_width: f32,
        section: (f32, f32),
        panel: &'a crate::domains::eq::EqPanelState,
    ) -> Element<'a, Message> {
        let accent = th::track_color(0);
        let effect = &self.effect;
        let track = self.track;
        let spectrum = &self.spectrum;
        let view = move || crate::widgets::eq_device::EqView {
            track_id: track,
            effect,
            accent,
            panel,
            entry: None,
            spectrum: Some(spectrum),
            sample_rate: 48_000.0,
        };
        let advanced = view().advanced_switch();
        let body = iced::widget::responsive(move |size| view().view(size));
        gallery_section(
            label,
            section,
            effect_card(card_width, track, effect, accent, body.into(), advanced),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        use crate::widgets::eq_device::{COMPACT_W, FULL_W, MEDIUM_W};
        let (closed, open) = (&self.closed, &self.open);
        container(
            column![
                row![self.scene("Full, tall", FULL_W, (FULL_W + 16.0, 330.0), closed)],
                row![
                    self.scene("Medium, normal", MEDIUM_W, (MEDIUM_W + 16.0, 250.0), closed),
                    self.scene(
                        "Full, minimum height",
                        FULL_W,
                        (FULL_W + 16.0, 150.0),
                        closed
                    ),
                ]
                .spacing(24),
                row![
                    self.scene(
                        "Compact, tall",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 300.0),
                        closed
                    ),
                    self.scene(
                        "Compact, minimum height",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 150.0),
                        closed
                    ),
                    self.scene("Full, Advanced open", FULL_W, (FULL_W + 16.0, 300.0), open),
                ]
                .spacing(24),
                row![
                    self.scene("Full, shortest", FULL_W, (FULL_W + 16.0, 130.0), closed),
                    self.scene(
                        "Compact, shortest, Advanced open",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 130.0),
                        open
                    ),
                ]
                .spacing(24),
            ]
            .spacing(16),
        )
        .padding(16)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_theme: &Theme| container::Style {
            background: Some(th::bg_surface().into()),
            ..Default::default()
        })
        .into()
    }
}

pub fn run_eq() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "EQ device gallery",
        |_: &mut EqGallery, _: Message| {},
        EqGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1900.0, 1260.0))
    .run_with(|| (EqGallery::new(), iced::Task::none()))
}

/// Native Compressor at each width tier and section height it adapts to,
/// with levels and a reduction history standing in for live audio.
struct CompressorGallery {
    track: TrackId,
    effect: UiEffect,
    closed: crate::domains::compressor::CompressorPanelState,
    open: crate::domains::compressor::CompressorPanelState,
}

impl CompressorGallery {
    fn new() -> Self {
        use crate::domains::compressor::CompressorPanelState;
        let mut effect = effect(EffectType::Compressor, None, false, false, None, 0);
        effect.params = effect.descriptors.iter().map(|d| d.default).collect();
        let now = std::time::Instant::now();
        let level = |db: f32| foniq_engine::metering::MeterValues {
            peak_l: foniq_core::level::db_to_amplitude(db),
            peak_r: foniq_core::level::db_to_amplitude(db - 0.5),
            rms_l: foniq_core::level::db_to_amplitude(db - 6.0),
            rms_r: foniq_core::level::db_to_amplitude(db - 6.5),
        };
        let history = (0..200)
            .map(|step| {
                let seconds = step as f32 * 0.025;
                let swell =
                    3.0 + (seconds * 4.1).sin() * 1.2 + (seconds * 11.0).sin().max(0.0) * 2.5;
                (
                    now - std::time::Duration::from_secs_f32(5.0 - seconds),
                    swell.max(0.0),
                )
            })
            .collect();
        let closed = CompressorPanelState {
            input: level(-9.0),
            output: level(-10.0),
            reduction_db: 3.2,
            history,
            last_meter_at: Some(now),
            ..Default::default()
        };
        Self {
            track: TrackId::new(),
            effect,
            open: CompressorPanelState {
                advanced: true,
                ..closed.clone()
            },
            closed,
        }
    }

    fn scene<'a>(
        &'a self,
        label: &'static str,
        card_width: f32,
        section: (f32, f32),
        panel: &'a crate::domains::compressor::CompressorPanelState,
    ) -> Element<'a, Message> {
        let accent = th::track_color(0);
        let effect = &self.effect;
        let track = self.track;
        let view = move || crate::widgets::compressor_device::CompressorView {
            track_id: track,
            effect,
            accent,
            panel,
            entry: None,
        };
        let advanced = view().advanced_switch();
        let body = iced::widget::responsive(move |size| view().view(size));
        gallery_section(
            label,
            section,
            effect_card(card_width, track, effect, accent, body.into(), advanced),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        use crate::widgets::compressor_device::{COMPACT_W, FULL_W, MEDIUM_W};
        let (closed, open) = (&self.closed, &self.open);
        container(
            column![
                row![
                    self.scene("Full, tall", FULL_W, (FULL_W + 16.0, 330.0), closed),
                    self.scene(
                        "Compact, tall",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 330.0),
                        closed
                    ),
                ]
                .spacing(24),
                row![
                    self.scene("Full, Advanced open", FULL_W, (FULL_W + 16.0, 400.0), open),
                    self.scene("Medium, normal", MEDIUM_W, (MEDIUM_W + 16.0, 250.0), closed),
                ]
                .spacing(24),
                row![
                    self.scene(
                        "Full, minimum height",
                        FULL_W,
                        (FULL_W + 16.0, 150.0),
                        closed
                    ),
                    self.scene(
                        "Compact, Advanced open",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 250.0),
                        open
                    ),
                    self.scene("Full, shortest", FULL_W, (FULL_W + 16.0, 110.0), closed),
                ]
                .spacing(24),
            ]
            .spacing(16),
        )
        .padding(16)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_theme: &Theme| container::Style {
            background: Some(th::bg_surface().into()),
            ..Default::default()
        })
        .into()
    }
}

pub fn run_compressor() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Compressor device gallery",
        |_: &mut CompressorGallery, _: Message| {},
        CompressorGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1900.0, 1260.0))
    .run_with(|| (CompressorGallery::new(), iced::Task::none()))
}

/// Native Filter at each width tier and section height it adapts to, on
/// the Gentle Sweep preset as in the concept, with an output level standing
/// in for live audio.
struct FilterGallery {
    track: TrackId,
    effect: UiEffect,
    closed: crate::domains::filter::FilterPanelState,
    open: crate::domains::filter::FilterPanelState,
    modulation: crate::domains::filter::FilterPanelState,
}

impl FilterGallery {
    fn new() -> Self {
        use crate::domains::filter::{FilterPanelState, Page};
        use foniq_dsp::filter::param;
        let mut effect = effect(EffectType::Filter, None, false, false, None, 0);
        effect.params = effect.descriptors.iter().map(|d| d.default).collect();
        effect.params[param::CUTOFF] = 1_200.0;
        effect.params[param::SLOPE] = 1.0;
        effect.params[param::MOD_SOURCE] = 1.0;
        effect.params[param::SYNC] = 3.0;
        effect.params[param::DEPTH] = 1.1;
        let level = |db: f32| foniq_engine::metering::MeterValues {
            peak_l: foniq_core::level::db_to_amplitude(db),
            peak_r: foniq_core::level::db_to_amplitude(db - 0.5),
            rms_l: foniq_core::level::db_to_amplitude(db - 6.0),
            rms_r: foniq_core::level::db_to_amplitude(db - 6.5),
        };
        let closed = FilterPanelState {
            output: level(-14.0),
            last_meter_at: Some(std::time::Instant::now()),
            ..Default::default()
        };
        Self {
            track: TrackId::new(),
            effect,
            open: FilterPanelState {
                advanced: true,
                ..closed.clone()
            },
            modulation: FilterPanelState {
                page: Page::Modulation,
                ..closed.clone()
            },
            closed,
        }
    }

    fn scene<'a>(
        &'a self,
        label: &'static str,
        card_width: f32,
        section: (f32, f32),
        panel: &'a crate::domains::filter::FilterPanelState,
    ) -> Element<'a, Message> {
        let accent = th::track_color(0);
        let effect = &self.effect;
        let track = self.track;
        let view = move || crate::widgets::filter_device::FilterView {
            track_id: track,
            effect,
            accent,
            panel,
            entry: None,
            sample_rate: 48_000.0,
        };
        let advanced = view().advanced_switch();
        let body = iced::widget::responsive(move |size| view().view(size));
        gallery_section(
            label,
            section,
            effect_card(card_width, track, effect, accent, body.into(), advanced),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        use crate::widgets::filter_device::{COMPACT_W, FULL_W, MEDIUM_W};
        let (closed, open, modulation) = (&self.closed, &self.open, &self.modulation);
        container(
            column![
                row![
                    self.scene("Full, tall", FULL_W, (FULL_W + 16.0, 330.0), closed),
                    self.scene(
                        "Compact, tall",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 330.0),
                        closed
                    ),
                    self.scene("Medium, normal", MEDIUM_W, (MEDIUM_W + 16.0, 330.0), closed),
                ]
                .spacing(24),
                row![
                    self.scene("Full, Advanced open", FULL_W, (FULL_W + 16.0, 400.0), open),
                    self.scene(
                        "Compact, Modulation",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 250.0),
                        modulation
                    ),
                    self.scene(
                        "Medium, Advanced open",
                        MEDIUM_W,
                        (MEDIUM_W + 16.0, 250.0),
                        open
                    ),
                ]
                .spacing(24),
                row![
                    self.scene("Full, shortest", FULL_W, (FULL_W + 16.0, 110.0), closed),
                    self.scene(
                        "Compact, short",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 150.0),
                        closed
                    ),
                    self.scene(
                        "Compact, shortest",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 110.0),
                        modulation
                    ),
                ]
                .spacing(24),
            ]
            .spacing(16),
        )
        .padding(16)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_theme: &Theme| container::Style {
            background: Some(th::bg_surface().into()),
            ..Default::default()
        })
        .into()
    }
}

pub fn run_filter() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Filter device gallery",
        |_: &mut FilterGallery, _: Message| {},
        FilterGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1900.0, 1260.0))
    .run_with(|| (FilterGallery::new(), iced::Task::none()))
}

/// Native Gate at each width tier and section height it adapts to, on the
/// Tight Drums preset as in the concept, with a kick-like detector history
/// and levels standing in for live audio.
struct GateGallery {
    track: TrackId,
    effect: UiEffect,
    closed: crate::domains::gate::GatePanelState,
    open: crate::domains::gate::GatePanelState,
}

impl GateGallery {
    fn new() -> Self {
        use crate::domains::gate::{GatePanelState, GateReading, HISTORY};
        use foniq_dsp::gate::param;
        let mut effect = effect(EffectType::Gate, None, false, false, None, 0);
        effect.params = effect.descriptors.iter().map(|d| d.default).collect();
        effect.params[param::THRESHOLD] = -32.0;
        effect.params[param::HOLD] = 60.0;
        effect.params[param::RELEASE] = 120.0;
        effect.params[param::HYSTERESIS] = 6.0;
        effect.params[param::RANGE_ENABLED] = 1.0;
        let now = std::time::Instant::now();
        let level = |db: f32| foniq_engine::metering::MeterValues {
            peak_l: foniq_core::level::db_to_amplitude(db),
            peak_r: foniq_core::level::db_to_amplitude(db - 0.5),
            rms_l: foniq_core::level::db_to_amplitude(db - 6.0),
            rms_r: foniq_core::level::db_to_amplitude(db - 6.5),
        };
        let span = HISTORY.as_secs_f32();
        let history = (0..240)
            .map(|step| {
                let seconds = step as f32 * span / 240.0;
                let beat = (seconds * 2.0).fract();
                let hiss = (seconds * 97.0).sin() * 3.0 + (seconds * 41.0).sin() * 2.0;
                let level_db = (-6.0 - beat * 90.0).max(-44.0 + hiss);
                let open = beat < 0.25;
                (
                    now - std::time::Duration::from_secs_f32(span - seconds),
                    GateReading {
                        level_db,
                        open,
                        reduction_db: if open { 0.0 } else { 60.0 },
                    },
                )
            })
            .collect();
        let closed = GatePanelState {
            input: level(-12.0),
            output: level(-13.0),
            phase: foniq_core::effect::GatePhase::Open,
            history,
            last_meter_at: Some(now),
            ..Default::default()
        };
        Self {
            track: TrackId::new(),
            effect,
            open: GatePanelState {
                advanced: true,
                ..closed.clone()
            },
            closed,
        }
    }

    fn scene<'a>(
        &'a self,
        label: &'static str,
        card_width: f32,
        section: (f32, f32),
        panel: &'a crate::domains::gate::GatePanelState,
    ) -> Element<'a, Message> {
        let accent = th::track_color(0);
        let effect = &self.effect;
        let track = self.track;
        let view = move || crate::widgets::gate_device::GateView {
            track_id: track,
            effect,
            accent,
            panel,
            entry: None,
        };
        let advanced = view().advanced_switch();
        let body = iced::widget::responsive(move |size| view().view(size));
        gallery_section(
            label,
            section,
            effect_card(card_width, track, effect, accent, body.into(), advanced),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        use crate::widgets::gate_device::{COMPACT_W, FULL_W};
        let wide = 900.0;
        let (closed, open) = (&self.closed, &self.open);
        container(
            column![
                row![
                    self.scene("Wide, tall", wide, (wide + 16.0, 330.0), closed),
                    self.scene(
                        "Compact, tall",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 330.0),
                        closed
                    ),
                ]
                .spacing(24),
                row![
                    self.scene("Wide, Advanced open", wide, (wide + 16.0, 400.0), open),
                    self.scene(
                        "Compact, Advanced open",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 400.0),
                        open
                    ),
                ]
                .spacing(24),
                row![
                    self.scene("Full, shortest", FULL_W, (FULL_W + 16.0, 110.0), closed),
                    self.scene("Compact, short", COMPACT_W, (COMPACT_W + 16.0, 150.0), open),
                ]
                .spacing(24),
            ]
            .spacing(16),
        )
        .padding(16)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_theme: &Theme| container::Style {
            background: Some(th::bg_surface().into()),
            ..Default::default()
        })
        .into()
    }
}

pub fn run_gate() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Gate device gallery",
        |_: &mut GateGallery, _: Message| {},
        GateGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1900.0, 1260.0))
    .run_with(|| (GateGallery::new(), iced::Task::none()))
}

/// Native Drive at each width tier and section height it adapts to, on the
/// Warm Edge preset as in the concept, with levels standing in for live
/// audio.
struct DriveGallery {
    track: TrackId,
    effect: UiEffect,
    closed: crate::domains::device_card::CardPanelState,
    open: crate::domains::device_card::CardPanelState,
}

impl DriveGallery {
    fn new() -> Self {
        use crate::domains::device_card::CardPanelState;
        use foniq_dsp::drive::{character, param};
        let mut effect = effect(EffectType::Drive, None, false, false, None, 0);
        effect.params = effect.descriptors.iter().map(|d| d.default).collect();
        effect.params[param::AMOUNT] =
            foniq_dsp::drive::amount_for_gain(foniq_core::level::db_to_amplitude(6.0));
        effect.params[param::TONE] = 0.55;
        effect.params[param::OUTPUT] = foniq_core::level::db_to_amplitude(-3.0);
        effect.params[param::MIX] = 0.8;
        effect.params[param::CHARACTER] = character::SOFT as f32;
        let level = |db: f32| foniq_engine::metering::MeterValues {
            peak_l: foniq_core::level::db_to_amplitude(db),
            peak_r: foniq_core::level::db_to_amplitude(db - 0.5),
            rms_l: foniq_core::level::db_to_amplitude(db - 6.0),
            rms_r: foniq_core::level::db_to_amplitude(db - 6.5),
        };
        let closed = CardPanelState {
            input: level(-9.0),
            output: level(-7.0),
            last_meter_at: Some(std::time::Instant::now()),
            ..Default::default()
        };
        Self {
            track: TrackId::new(),
            effect,
            open: CardPanelState {
                advanced: true,
                ..closed.clone()
            },
            closed,
        }
    }

    fn scene<'a>(
        &'a self,
        label: &'static str,
        card_width: f32,
        section: (f32, f32),
        panel: &'a crate::domains::device_card::CardPanelState,
    ) -> Element<'a, Message> {
        let accent = th::track_color(0);
        let effect = &self.effect;
        let track = self.track;
        let view = move || crate::widgets::drive_device::DriveView {
            track_id: track,
            effect,
            accent,
            panel,
            entry: None,
        };
        let advanced = view().advanced_switch();
        let body = iced::widget::responsive(move |size| view().view(size));
        gallery_section(
            label,
            section,
            effect_card(card_width, track, effect, accent, body.into(), advanced),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        use crate::widgets::drive_device::{COMPACT_W, WAVEFORM_W};
        let wide = 900.0;
        let (closed, open) = (&self.closed, &self.open);
        container(
            column![
                row![
                    self.scene("Wide, tall", wide, (wide + 16.0, 330.0), closed),
                    self.scene(
                        "Compact, tall",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 330.0),
                        closed
                    ),
                ]
                .spacing(24),
                row![
                    self.scene("Wide, Advanced open", wide, (wide + 16.0, 400.0), open),
                    self.scene(
                        "Medium, Advanced open",
                        WAVEFORM_W,
                        (WAVEFORM_W + 16.0, 400.0),
                        open
                    ),
                ]
                .spacing(24),
                row![
                    self.scene("Wide, shortest", wide, (wide + 16.0, 110.0), closed),
                    self.scene("Compact, short", COMPACT_W, (COMPACT_W + 16.0, 150.0), open),
                ]
                .spacing(24),
            ]
            .spacing(16),
        )
        .padding(16)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_theme: &Theme| container::Style {
            background: Some(th::bg_surface().into()),
            ..Default::default()
        })
        .into()
    }
}

pub fn run_drive() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Drive device gallery",
        |_: &mut DriveGallery, _: Message| {},
        DriveGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1900.0, 1260.0))
    .run_with(|| (DriveGallery::new(), iced::Task::none()))
}

/// Native Bitcrush at each width tier and section height it adapts to, set
/// like the concept's Crunchy 12 with levels standing in for live audio.
struct BitcrushGallery {
    track: TrackId,
    effect: UiEffect,
    closed: crate::domains::device_card::CardPanelState,
    open: crate::domains::device_card::CardPanelState,
}

impl BitcrushGallery {
    fn new() -> Self {
        use crate::domains::device_card::CardPanelState;
        use foniq_dsp::bitcrush::param;
        let mut effect = effect(EffectType::Bitcrush, None, false, false, None, 0);
        effect.params = effect.descriptors.iter().map(|d| d.default).collect();
        effect.params[param::BITS] = 12.0;
        effect.params[param::SR_REDUCE] = 4.0;
        effect.params[param::DRIVE_DB] = 2.0;
        effect.params[param::MIX] = 0.65;
        let level = |db: f32| foniq_engine::metering::MeterValues {
            peak_l: foniq_core::level::db_to_amplitude(db),
            peak_r: foniq_core::level::db_to_amplitude(db - 0.5),
            rms_l: foniq_core::level::db_to_amplitude(db - 6.0),
            rms_r: foniq_core::level::db_to_amplitude(db - 6.5),
        };
        let closed = CardPanelState {
            input: level(-2.0),
            output: level(-3.0),
            last_meter_at: Some(std::time::Instant::now()),
            ..Default::default()
        };
        Self {
            track: TrackId::new(),
            effect,
            open: CardPanelState {
                advanced: true,
                ..closed.clone()
            },
            closed,
        }
    }

    fn scene<'a>(
        &'a self,
        label: &'static str,
        card_width: f32,
        section: (f32, f32),
        panel: &'a crate::domains::device_card::CardPanelState,
    ) -> Element<'a, Message> {
        let accent = th::track_color(0);
        let effect = &self.effect;
        let track = self.track;
        let view = move || crate::widgets::bitcrush_device::BitcrushView {
            track_id: track,
            effect,
            accent,
            panel,
            entry: None,
            host_rate: 44_100,
        };
        let advanced = view().advanced_switch();
        let body = iced::widget::responsive(move |size| view().view(size));
        gallery_section(
            label,
            section,
            effect_card(card_width, track, effect, accent, body.into(), advanced),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        use crate::widgets::bitcrush_device::COMPACT_W;
        let wide = 900.0;
        let (closed, open) = (&self.closed, &self.open);
        container(
            column![
                row![
                    self.scene("Wide, tall", wide, (wide + 16.0, 330.0), closed),
                    self.scene(
                        "Compact, tall",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 330.0),
                        closed
                    ),
                ]
                .spacing(24),
                row![
                    self.scene("Wide, Advanced open", wide, (wide + 16.0, 400.0), open),
                    self.scene(
                        "Compact, Advanced open",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 400.0),
                        open
                    ),
                ]
                .spacing(24),
                row![
                    self.scene("Wide, shortest", wide, (wide + 16.0, 110.0), closed),
                    self.scene("Compact, short", COMPACT_W, (COMPACT_W + 16.0, 150.0), open),
                ]
                .spacing(24),
            ]
            .spacing(16),
        )
        .padding(16)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_theme: &Theme| container::Style {
            background: Some(th::bg_surface().into()),
            ..Default::default()
        })
        .into()
    }
}

pub fn run_bitcrush() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Bitcrush device gallery",
        |_: &mut BitcrushGallery, _: Message| {},
        BitcrushGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1900.0, 1260.0))
    .run_with(|| (BitcrushGallery::new(), iced::Task::none()))
}
