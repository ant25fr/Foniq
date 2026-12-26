//! Galleries of the delay, saturation and modulation effect cards.

use super::*;
use iced::widget::column;

/// Native Delay at each width tier and section height it adapts to, on the
/// Dotted Bounce preset as in the concept, with an output level standing in
/// for live audio.
struct DelayGallery {
    track: TrackId,
    effect: UiEffect,
    closed: crate::domains::device_card::CardPanelState,
    open: crate::domains::device_card::CardPanelState,
}

impl DelayGallery {
    fn new() -> Self {
        use crate::domains::device_card::CardPanelState;
        use foniq_dsp::delay::param;
        let mut effect = effect(EffectType::Delay, None, false, false, None, 0);
        effect.params = effect.descriptors.iter().map(|d| d.default).collect();
        effect.params[param::SYNC] = 1.0;
        effect.params[param::LEFT_DIVISION] = 3.0;
        effect.params[param::LEFT_MODIFIER] = 1.0;
        effect.params[param::RIGHT_DIVISION] = 3.0;
        effect.params[param::RIGHT_MODIFIER] = 1.0;
        effect.params[param::FEEDBACK] = 0.35;
        effect.params[param::MIX] = 0.22;
        effect.params[param::FEEDBACK_HP_ENABLED] = 1.0;
        effect.params[param::FEEDBACK_LP_ENABLED] = 1.0;
        effect.params[param::DUCK] = 0.2;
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
        let view = move || crate::widgets::delay_device::DelayView {
            track_id: track,
            effect,
            accent,
            panel,
            entry: None,
            bpm: 120.0,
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
        use crate::widgets::delay_device::{COMPACT_W, FULL_W};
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

pub fn run_delay() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Delay device gallery",
        |_: &mut DelayGallery, _: Message| {},
        DelayGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1900.0, 1260.0))
    .run_with(|| (DelayGallery::new(), iced::Task::none()))
}

/// Native Echo at each width tier and section height it adapts to, on its
/// defaults (the concept's Worn Tape), with an output level standing in for
/// live audio.
struct EchoGallery {
    track: TrackId,
    effect: UiEffect,
    closed: crate::domains::device_card::CardPanelState,
    open: crate::domains::device_card::CardPanelState,
}

impl EchoGallery {
    fn new() -> Self {
        use crate::domains::device_card::CardPanelState;
        let mut effect = effect(EffectType::Echo, None, false, false, None, 0);
        effect.params = effect.descriptors.iter().map(|d| d.default).collect();
        let level = |db: f32| foniq_engine::metering::MeterValues {
            peak_l: foniq_core::level::db_to_amplitude(db),
            peak_r: foniq_core::level::db_to_amplitude(db - 0.5),
            rms_l: foniq_core::level::db_to_amplitude(db - 6.0),
            rms_r: foniq_core::level::db_to_amplitude(db - 6.5),
        };
        let closed = CardPanelState {
            input: level(-4.0),
            output: level(-6.0),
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
        let view = move || crate::widgets::echo_device::EchoView {
            track_id: track,
            effect,
            accent,
            panel,
            entry: None,
            bpm: 120.0,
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
        use crate::widgets::echo_device::{COMPACT_W, FULL_W, MEDIUM_W};
        let wide = 1_100.0;
        let (closed, open) = (&self.closed, &self.open);
        container(
            column![
                self.scene("Expanded, Advanced open", wide, (wide + 16.0, 400.0), open),
                row![
                    self.scene("Medium", MEDIUM_W + 60.0, (MEDIUM_W + 76.0, 330.0), closed),
                    self.scene(
                        "Compact, Advanced open",
                        COMPACT_W + 40.0,
                        (COMPACT_W + 56.0, 400.0),
                        open
                    ),
                ]
                .spacing(24),
                row![
                    self.scene("Full, shortest", FULL_W, (FULL_W + 16.0, 110.0), closed),
                    self.scene("Compact, short", COMPACT_W, (COMPACT_W + 16.0, 170.0), open),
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

pub fn run_echo() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Echo device gallery",
        |_: &mut EchoGallery, _: Message| {},
        EchoGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1900.0, 1260.0))
    .run_with(|| (EchoGallery::new(), iced::Task::none()))
}

/// Native Saturator at each width tier and section height it adapts to, on
/// its defaults, with an input level standing in for live audio, and at the
/// height the default detail panel gives it.
struct SaturatorGallery {
    track: TrackId,
    effect: UiEffect,
    closed: crate::domains::device_card::CardPanelState,
    open: crate::domains::device_card::CardPanelState,
    spectrum: crate::domains::device_card::CardPanelState,
}

impl SaturatorGallery {
    fn new() -> Self {
        use crate::domains::device_card::CardPanelState;
        let mut effect = effect(EffectType::Saturator, None, false, false, None, 0);
        effect.params = effect.descriptors.iter().map(|d| d.default).collect();
        let level = |db: f32| foniq_engine::metering::MeterValues {
            peak_l: foniq_core::level::db_to_amplitude(db),
            peak_r: foniq_core::level::db_to_amplitude(db - 0.5),
            rms_l: foniq_core::level::db_to_amplitude(db - 6.0),
            rms_r: foniq_core::level::db_to_amplitude(db - 6.5),
        };
        let closed = CardPanelState {
            input: level(-4.0),
            output: level(-6.0),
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
            spectrum: CardPanelState {
                plot: crate::domains::saturator::SPECTRUM_PLOT,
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
        let view = move || crate::widgets::saturator_device::SaturatorView {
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
        use crate::widgets::saturator_device::{COMPACT_W, FULL_W, MEDIUM_W};
        // Sections the default 280 px and minimum 180 px detail panels
        // give a card, measured against the app.
        let (default, minimum) = (240.0, 140.0);
        let (closed, open, spectrum) = (&self.closed, &self.open, &self.spectrum);
        let wide = 1_150.0;
        container(
            column![
                row![
                    self.scene("Expanded, Advanced open", wide, (wide + 16.0, 400.0), open),
                    self.scene(
                        "Compact, tall",
                        COMPACT_W + 40.0,
                        (COMPACT_W + 56.0, 400.0),
                        closed
                    ),
                ]
                .spacing(24),
                row![
                    self.scene(
                        "Medium, tall",
                        MEDIUM_W + 60.0,
                        (MEDIUM_W + 76.0, 330.0),
                        closed
                    ),
                    self.scene(
                        "Full, default panel",
                        FULL_W,
                        (FULL_W + 16.0, default),
                        closed
                    ),
                ]
                .spacing(24),
                row![
                    self.scene(
                        "Medium, default panel, Advanced",
                        MEDIUM_W,
                        (MEDIUM_W + 16.0, default),
                        open
                    ),
                    self.scene(
                        "Compact, default panel, Spectrum",
                        460.0,
                        (476.0, default),
                        spectrum
                    ),
                    self.scene(
                        "Compact, default panel, Advanced",
                        COMPACT_W,
                        (COMPACT_W + 16.0, default),
                        open
                    ),
                ]
                .spacing(24),
                row![
                    self.scene(
                        "Full, minimum panel",
                        FULL_W,
                        (FULL_W + 16.0, minimum),
                        closed
                    ),
                    self.scene(
                        "Compact, minimum panel",
                        COMPACT_W,
                        (COMPACT_W + 16.0, minimum),
                        closed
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

pub fn run_saturator() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Saturator device gallery",
        |_: &mut SaturatorGallery, _: Message| {},
        SaturatorGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1900.0, 1500.0))
    .run_with(|| (SaturatorGallery::new(), iced::Task::none()))
}

/// Native Limiter at each width tier and section height it adapts to, on
/// Transparent Ceiling, with twelve seconds of drum hits pushed into the
/// ceiling standing in for live audio.
struct LimiterGallery {
    track: TrackId,
    effect: UiEffect,
    closed: crate::domains::device_card::CardPanelState,
    open: crate::domains::device_card::CardPanelState,
    spectrum: crate::domains::device_card::CardPanelState,
}

impl LimiterGallery {
    fn new() -> Self {
        use crate::domains::device_card::CardPanelState;
        let mut effect = effect(EffectType::Limiter, None, false, false, None, 0);
        effect.params = effect.descriptors.iter().map(|d| d.default).collect();
        let level = |db: f32| foniq_engine::metering::MeterValues {
            peak_l: foniq_core::level::db_to_amplitude(db),
            peak_r: foniq_core::level::db_to_amplitude(db - 0.5),
            rms_l: foniq_core::level::db_to_amplitude(db - 6.0),
            rms_r: foniq_core::level::db_to_amplitude(db - 6.5),
        };
        effect.params[foniq_dsp::limiter::param::INPUT_DB] = 3.0;
        let now = std::time::Instant::now();
        let mut dynamics = crate::domains::device_levels::ReadingHistory::default();
        for step in (0..600).rev() {
            let at = now - std::time::Duration::from_millis(step * 20);
            let beat = (step % 25) as f32;
            let hit = (-beat / 3.0).exp();
            let wobble = ((step * 37 % 11) as f32 - 5.0) * 0.8;
            dynamics.push(
                at,
                crate::domains::device_card::DynamicsReading {
                    input_db: -14.0 + 14.0 * hit + wobble,
                    reduction_db: (3.5 * hit - 0.4).max(0.0),
                },
                crate::domains::device_card::DYNAMICS_HISTORY,
            );
        }
        let closed = CardPanelState {
            input: level(-2.0),
            output: level(-1.2),
            reduction_db: 2.6,
            dynamics,
            last_meter_at: Some(now),
            ..Default::default()
        };
        Self {
            track: TrackId::new(),
            effect,
            open: CardPanelState {
                advanced: true,
                ..closed.clone()
            },
            spectrum: closed.clone(),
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
        let view = move || crate::widgets::limiter_device::LimiterView {
            track_id: track,
            effect,
            accent,
            panel,
            entry: None,
            now: panel.last_meter_at.unwrap_or_else(std::time::Instant::now),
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
        use crate::widgets::limiter_device::{COMPACT_W, FULL_W, MEDIUM_W};
        // Sections the default 280 px and minimum 180 px detail panels
        // give a card, measured against the app.
        let (default, minimum) = (240.0, 140.0);
        let (closed, open, spectrum) = (&self.closed, &self.open, &self.spectrum);
        let wide = 1_150.0;
        container(
            column![
                row![
                    self.scene("Expanded, Advanced open", wide, (wide + 16.0, 400.0), open),
                    self.scene(
                        "Compact, tall",
                        COMPACT_W + 40.0,
                        (COMPACT_W + 56.0, 400.0),
                        closed
                    ),
                ]
                .spacing(24),
                row![
                    self.scene(
                        "Medium, tall",
                        MEDIUM_W + 60.0,
                        (MEDIUM_W + 76.0, 330.0),
                        closed
                    ),
                    self.scene(
                        "Full, default panel",
                        FULL_W,
                        (FULL_W + 16.0, default),
                        closed
                    ),
                ]
                .spacing(24),
                row![
                    self.scene(
                        "Medium, default panel, Advanced",
                        MEDIUM_W,
                        (MEDIUM_W + 16.0, default),
                        open
                    ),
                    self.scene("Compact, default panel", 460.0, (476.0, default), spectrum),
                    self.scene(
                        "Compact, default panel, Advanced",
                        COMPACT_W,
                        (COMPACT_W + 16.0, default),
                        open
                    ),
                ]
                .spacing(24),
                row![
                    self.scene(
                        "Compact, minimum panel",
                        COMPACT_W,
                        (COMPACT_W + 16.0, minimum),
                        closed
                    ),
                    self.scene(
                        "Compact, minimum panel, Advanced",
                        COMPACT_W,
                        (COMPACT_W + 16.0, minimum),
                        open
                    ),
                    self.scene(
                        "Medium, minimum panel, Advanced",
                        MEDIUM_W,
                        (MEDIUM_W + 16.0, minimum),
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

pub fn run_limiter() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Limiter device gallery",
        |_: &mut LimiterGallery, _: Message| {},
        LimiterGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1900.0, 1500.0))
    .run_with(|| (LimiterGallery::new(), iced::Task::none()))
}

/// Native Reverb at each width tier and section height it adapts to, on the
/// Warm Hall preset as in the concept, with an output level standing in for
/// live audio.
struct ReverbGallery {
    track: TrackId,
    effect: UiEffect,
    closed: crate::domains::device_card::CardPanelState,
    open: crate::domains::device_card::CardPanelState,
}

impl ReverbGallery {
    fn new() -> Self {
        use crate::domains::device_card::CardPanelState;
        use foniq_dsp::reverb::param;
        let mut effect = effect(EffectType::Reverb, None, false, false, None, 0);
        effect.params = effect.descriptors.iter().map(|d| d.default).collect();
        effect.params[param::ROOM_SIZE] = foniq_dsp::reverb::room_for_decay(2.4);
        effect.params[param::DAMPING] = 0.6;
        effect.params[param::MIX] = 0.22;
        effect.params[param::PREDELAY_MS] = 24.0;
        effect.params[param::DIFFUSION] = 0.8;
        effect.params[param::LOW_CUT_HZ] = 120.0;
        effect.params[param::HIGH_CUT_HZ] = 10_000.0;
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
        let view = move || crate::widgets::reverb_device::ReverbView {
            track_id: track,
            effect,
            accent,
            panel,
            entry: None,
            bpm: 120.0,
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
        use crate::widgets::reverb_device::COMPACT_W;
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

pub fn run_reverb() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Reverb device gallery",
        |_: &mut ReverbGallery, _: Message| {},
        ReverbGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1900.0, 1260.0))
    .run_with(|| (ReverbGallery::new(), iced::Task::none()))
}

/// Native Auto-Pan at each width tier and section height it adapts to, on
/// the Wide Eighths preset as in the concept, with an output a little to
/// the right standing in for live audio.
struct AutoPanGallery {
    track: TrackId,
    effect: UiEffect,
    closed: crate::domains::device_card::CardPanelState,
    open: crate::domains::device_card::CardPanelState,
}

impl AutoPanGallery {
    fn new() -> Self {
        use crate::domains::device_card::CardPanelState;
        use foniq_dsp::auto_pan::param;
        let mut effect = effect(EffectType::AutoPan, None, false, false, None, 0);
        effect.params = effect.descriptors.iter().map(|d| d.default).collect();
        effect.params[param::SYNC] = 5.0;
        effect.params[param::DEPTH] = 0.75;
        effect.params[param::SMOOTHING] = 0.05;
        let level = |db: f32| foniq_engine::metering::MeterValues {
            peak_l: foniq_core::level::db_to_amplitude(db),
            peak_r: foniq_core::level::db_to_amplitude(db - 0.5),
            rms_l: foniq_core::level::db_to_amplitude(db - 6.0),
            rms_r: foniq_core::level::db_to_amplitude(db - 6.5),
        };
        let closed = CardPanelState {
            input: level(-3.0),
            output: foniq_engine::metering::MeterValues {
                rms_l: foniq_core::level::db_to_amplitude(-12.0),
                ..level(-3.0)
            },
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
        let view = move || crate::widgets::auto_pan_device::AutoPanView {
            track_id: track,
            effect,
            accent,
            panel,
            entry: None,
            bpm: 120.0,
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
        use crate::widgets::auto_pan_device::COMPACT_W;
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

pub fn run_auto_pan() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Auto-Pan device gallery",
        |_: &mut AutoPanGallery, _: Message| {},
        AutoPanGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1900.0, 1260.0))
    .run_with(|| (AutoPanGallery::new(), iced::Task::none()))
}

/// Native Phaser at each width tier and section height it adapts to, on the
/// Slow Sweep preset as in the concept.
struct PhaserGallery {
    track: TrackId,
    effect: UiEffect,
    closed: crate::domains::device_card::CardPanelState,
    open: crate::domains::device_card::CardPanelState,
}

impl PhaserGallery {
    fn new() -> Self {
        use crate::domains::device_card::CardPanelState;
        use foniq_dsp::phaser::param;
        let mut effect = effect(EffectType::Phaser, None, false, false, None, 0);
        effect.params = effect.descriptors.iter().map(|d| d.default).collect();
        effect.params[param::RATE] = 0.5;
        effect.params[param::DEPTH] = 0.6;
        effect.params[param::FEEDBACK] = 0.3;
        effect.params[param::MIX] = 0.5;
        effect.params[param::STEREO_PHASE] = 90.0;
        let closed = CardPanelState::default();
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
        let view = move || crate::widgets::phaser_device::PhaserView {
            track_id: track,
            effect,
            accent,
            panel,
            entry: None,
            bpm: 120.0,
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
        use crate::widgets::phaser_device::COMPACT_W;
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

pub fn run_phaser() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Phaser device gallery",
        |_: &mut PhaserGallery, _: Message| {},
        PhaserGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1900.0, 1260.0))
    .run_with(|| (PhaserGallery::new(), iced::Task::none()))
}
