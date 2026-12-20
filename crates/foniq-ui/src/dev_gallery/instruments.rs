//! Galleries of the built-in instrument cards.

use super::*;

/// Native Subtractive Synth at each width tier, tab and height it adapts
/// to, on the Soft Analog sound from the concept.
struct SynthGallery {
    track: ProjectTrack,
}

impl SynthGallery {
    fn new() -> Self {
        use crate::domains::device_params::DeviceParams;
        use foniq_core::device_preset::DevicePresetKind;
        use foniq_core::midi::InstrumentKind;
        let mut track = ProjectTrack::new(TrackId::new(), "Keys".into(), 0);
        track.kind = foniq_core::midi::TrackKind::Midi;
        track.has_instrument = true;
        track.instrument_kind = Some(InstrumentKind::SubtractiveSynth);
        track.instrument_params = foniq_instruments::synth::SYNTH_PARAMS
            .iter()
            .map(|d| d.default)
            .collect();
        let soft_analog = crate::domains::device_presets::presets_for(
            DevicePresetKind::Instrument(InstrumentKind::SubtractiveSynth),
        )
        .into_iter()
        .find(|preset| preset.name() == "Soft Analog");
        let updates = soft_analog.and_then(|preset| {
            crate::domains::device_presets::prepare_updates(
                DeviceParams::instrument(&track)?,
                &preset,
            )
            .ok()
        });
        for (index, value) in updates.unwrap_or_default() {
            track.instrument_params[index] = value;
        }
        Self { track }
    }

    fn scene<'a>(
        &'a self,
        label: &'static str,
        card_width: f32,
        section: (f32, f32),
        panel: crate::domains::instrument_card::InstrumentPanel,
    ) -> Element<'a, Message> {
        let accent = th::track_color(0);
        let track_id = self.track.id;
        let Some(device) = crate::domains::device_params::DeviceParams::instrument(&self.track)
        else {
            return text("no synth").into();
        };
        let body = iced::widget::responsive(move |size| {
            crate::widgets::synth_device::SynthView {
                track_id,
                device,
                accent,
                panel: panel.clone(),
                entry: None,
            }
            .view(size)
        });
        gallery_section(
            label,
            section,
            instrument_card(
                "Subtractive Synth",
                track_id,
                device,
                accent,
                card_width,
                body.into(),
            ),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        use crate::domains::instrument_card::InstrumentPanel;
        use crate::domains::synth::SynthPage;
        use crate::widgets::synth_device::{COMPACT_W, FULL_W};
        let full = FULL_W + 40.0;
        let medium = 760.0;
        let page = |page: SynthPage| InstrumentPanel {
            page: page.index(),
            ..Default::default()
        };
        container(
            column![
                self.scene(
                    "Full, tall",
                    full,
                    (full + 16.0, 330.0),
                    page(SynthPage::Oscillator)
                ),
                row![
                    self.scene(
                        "Medium, Filter tab",
                        medium,
                        (medium + 16.0, 330.0),
                        page(SynthPage::Filter)
                    ),
                    self.scene(
                        "Compact, Oscillator tab",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 330.0),
                        page(SynthPage::Oscillator)
                    ),
                ]
                .spacing(24),
                row![
                    self.scene(
                        "Medium, Modulation tab, short",
                        medium,
                        (medium + 16.0, 210.0),
                        page(SynthPage::Modulation)
                    ),
                    self.scene(
                        "Compact, Envelope tab, filter",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 330.0),
                        InstrumentPanel {
                            page: SynthPage::Envelope.index(),
                            second_envelope: true,
                            ..Default::default()
                        }
                    ),
                ]
                .spacing(24),
                self.scene(
                    "Full, shortest",
                    full,
                    (full + 16.0, 110.0),
                    page(SynthPage::Oscillator)
                ),
            ]
            .spacing(14),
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

pub fn run_synth() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Subtractive Synth device gallery",
        |_: &mut SynthGallery, _: Message| {},
        SynthGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1900.0, 1400.0))
    .run_with(|| (SynthGallery::new(), iced::Task::none()))
}

/// A tabbed instrument card titled `name` in a section `section` big,
/// under `label`: `body` builds the card's body from the track's controls
/// and the body's size.
fn tabbed_scene<'a>(
    label: &'static str,
    name: &'static str,
    track: &'a ProjectTrack,
    card_width: f32,
    section: (f32, f32),
    body: impl Fn(crate::domains::device_params::DeviceParams<'a>, iced::Size) -> Element<'a, Message>
        + 'a,
) -> Element<'a, Message> {
    let accent = th::track_color(0);
    let track_id = track.id;
    let Some(device) = crate::domains::device_params::DeviceParams::instrument(track) else {
        return text("no instrument").into();
    };
    let body = iced::widget::responsive(move |size| body(device, size));
    gallery_section(
        label,
        section,
        instrument_card(name, track_id, device, accent, card_width, body.into()),
    )
}

/// Native Wavetable Synth at each width tier, tab and height it adapts to,
/// on the concept's Glass Motion, with scenes at the bodies the default and
/// minimum detail panels give an instrument card.
struct WavetableGallery {
    track: ProjectTrack,
}

impl WavetableGallery {
    fn new() -> Self {
        use crate::domains::device_params::DeviceParams;
        use foniq_core::device_preset::DevicePresetKind;
        use foniq_core::midi::InstrumentKind;
        let mut track = ProjectTrack::new(TrackId::new(), "Pads".into(), 0);
        track.kind = foniq_core::midi::TrackKind::Midi;
        track.has_instrument = true;
        track.instrument_kind = Some(InstrumentKind::WavetableSynth);
        track.instrument_params = foniq_instruments::wavetable::WAVETABLE_PARAMS
            .iter()
            .map(|d| d.default)
            .collect();
        let glass_motion = crate::domains::device_presets::presets_for(
            DevicePresetKind::Instrument(InstrumentKind::WavetableSynth),
        )
        .into_iter()
        .find(|preset| preset.name() == "Glass Motion");
        let updates = glass_motion.and_then(|preset| {
            crate::domains::device_presets::prepare_updates(
                DeviceParams::instrument(&track)?,
                &preset,
            )
            .ok()
        });
        for (index, value) in updates.unwrap_or_default() {
            track.instrument_params[index] = value;
        }
        Self { track }
    }

    fn scene<'a>(
        &'a self,
        label: &'static str,
        card_width: f32,
        section: (f32, f32),
        panel: crate::domains::instrument_card::InstrumentPanel,
    ) -> Element<'a, Message> {
        let accent = th::track_color(0);
        let track_id = self.track.id;
        tabbed_scene(
            label,
            "Wavetable Synth",
            &self.track,
            card_width,
            section,
            move |device, size| {
                crate::widgets::wavetable_device::WavetableView {
                    track_id,
                    device,
                    accent,
                    panel: panel.clone(),
                    entry: None,
                }
                .view(size)
            },
        )
    }

    fn view(&self) -> Element<'_, Message> {
        use crate::domains::instrument_card::InstrumentPanel;
        use crate::domains::wavetable::WavetablePage;
        use crate::widgets::wavetable_device::{COMPACT_W, FULL_W};
        let full = FULL_W + 40.0;
        let medium = 760.0;
        // Sections that give a card the bodies the default 280 px and
        // minimum 180 px detail panels do.
        let (default, minimum) = (210.0, 110.0);
        let page = |page: WavetablePage| InstrumentPanel {
            page: page.index(),
            ..Default::default()
        };
        container(
            column![
                row![
                    self.scene(
                        "Full, tall (overview)",
                        full,
                        (full + 16.0, 430.0),
                        page(WavetablePage::Oscillators)
                    ),
                    self.scene(
                        "Compact, Filter tab",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 330.0),
                        page(WavetablePage::Filter)
                    ),
                ]
                .spacing(24),
                row![
                    self.scene(
                        "Medium, Oscillators tab",
                        medium,
                        (medium + 16.0, 330.0),
                        page(WavetablePage::Oscillators)
                    ),
                    self.scene(
                        "Medium, Envelopes tab, default panel",
                        medium,
                        (medium + 16.0, default),
                        page(WavetablePage::Envelopes)
                    ),
                ]
                .spacing(24),
                row![
                    self.scene(
                        "Full, Oscillators tab, default panel",
                        full,
                        (full + 16.0, default),
                        page(WavetablePage::Oscillators)
                    ),
                    self.scene(
                        "Compact, Osc B, default panel",
                        COMPACT_W,
                        (COMPACT_W + 16.0, default),
                        InstrumentPanel {
                            oscillator: 1,
                            ..Default::default()
                        }
                    ),
                ]
                .spacing(24),
                row![
                    self.scene(
                        "Compact, Modulation tab, default panel",
                        COMPACT_W,
                        (COMPACT_W + 16.0, default),
                        page(WavetablePage::Modulation)
                    ),
                    self.scene(
                        "Full, minimum panel",
                        full,
                        (full + 16.0, minimum),
                        page(WavetablePage::Oscillators)
                    ),
                ]
                .spacing(24),
                self.scene(
                    "Compact, Envelopes tab, minimum panel",
                    COMPACT_W,
                    (COMPACT_W + 16.0, minimum),
                    page(WavetablePage::Envelopes)
                ),
            ]
            .spacing(14),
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

pub fn run_wavetable() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Wavetable Synth device gallery",
        |_: &mut WavetableGallery, _: Message| {},
        WavetableGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1900.0, 1500.0))
    .run_with(|| (WavetableGallery::new(), iced::Task::none()))
}

/// Native Sampler at each width tier, tab and height it adapts to, looping
/// a generated electric-piano tone.
struct SamplerGallery {
    track: ProjectTrack,
}

impl SamplerGallery {
    fn new() -> Self {
        use foniq_instruments::sampler::{filter_type, param, SAMPLER_PARAMS};
        let rate = 44_100.0f32;
        let tone: Vec<f32> = (0..(rate * 8.4) as usize)
            .map(|i| {
                let t = i as f32 / rate;
                let mut s = 0.0;
                for (k, a) in [(1.0, 1.0), (2.0, 0.5), (3.0, 0.25), (4.0, 0.12)] {
                    s += a
                        * (std::f32::consts::TAU * 261.63 * k * t).sin()
                        * (-t * (0.4 + k * 0.3)).exp();
                }
                s * 0.5 * (1.0 + 0.3 * (t * 37.0).sin() * (t * 3.1).sin())
            })
            .collect();
        let mut track = ProjectTrack::new(TrackId::new(), "Keys".into(), 0);
        track.kind = foniq_core::midi::TrackKind::Midi;
        track.has_instrument = true;
        track.instrument_kind = Some(foniq_core::midi::InstrumentKind::Sampler);
        track.instrument_params = SAMPLER_PARAMS.iter().map(|d| d.default).collect();
        for (index, value) in [
            (param::START, 0.06),
            (param::END, 0.9),
            (param::LOOP, 1.0),
            (param::LOOP_START, 0.4),
            (param::LOOP_END, 0.68),
            (param::CROSSFADE, 12.0),
            (param::VOLUME, 0.7),
            (param::ATTACK, 0.012),
            (param::DECAY, 0.18),
            (param::SUSTAIN, 0.5),
            (param::RELEASE, 1.2),
            (param::FILTER_TYPE, filter_type::LP24 as f32),
            (param::CUTOFF, 3_200.0),
            (param::FILTER_ENV, 1.5),
        ] {
            track.instrument_params[index] = value;
        }
        track.sample_name = Some("Rhodes_C3.wav".into());
        track.sample_audio = Some(std::sync::Arc::new(
            foniq_core::audio_buffer::DecodedAudio {
                channels: vec![tone.clone(), tone],
                sample_rate: rate as u32,
            },
        ));
        Self { track }
    }

    fn scene<'a>(
        &'a self,
        label: &'static str,
        card_width: f32,
        section: (f32, f32),
        panel: crate::domains::instrument_card::InstrumentPanel,
    ) -> Element<'a, Message> {
        let accent = th::track_color(0);
        let track_id = self.track.id;
        let track = &self.track;
        let Some(device) = crate::domains::device_params::DeviceParams::instrument(track) else {
            return text("no sampler").into();
        };
        let body = iced::widget::responsive(move |size| {
            crate::widgets::sampler_device::SamplerView {
                track_id,
                device,
                load: Message::LoadSamplerSample(track_id),
                multisample: None,
                audio: track.sample_audio.as_ref(),
                sample_name: track.sample_name.clone(),
                accent,
                panel: panel.clone(),
                entry: None,
            }
            .view(size)
        });
        gallery_section(
            label,
            section,
            instrument_card("Sampler", track_id, device, accent, card_width, body.into()),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        use crate::domains::instrument_card::InstrumentPanel;
        use crate::domains::sampler::SamplerPage;
        use crate::widgets::sampler_device::COMPACT_W;
        let full = 1_100.0;
        let medium = 760.0;
        let page = |page: SamplerPage, second_envelope: bool| InstrumentPanel {
            page: page.index(),
            second_envelope,
            ..Default::default()
        };
        container(
            column![
                self.scene(
                    "Full, tall",
                    full,
                    (full + 16.0, 360.0),
                    page(SamplerPage::Sample, false)
                ),
                row![
                    self.scene(
                        "Medium, Filter tab",
                        medium,
                        (medium + 16.0, 360.0),
                        page(SamplerPage::Filter, false)
                    ),
                    self.scene(
                        "Compact, Sample tab",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 360.0),
                        page(SamplerPage::Sample, false)
                    ),
                ]
                .spacing(24),
                row![
                    self.scene(
                        "Medium, Zones tab, short",
                        medium,
                        (medium + 16.0, 250.0),
                        page(SamplerPage::Zones, false)
                    ),
                    self.scene(
                        "Compact, Filter tab, envelope",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 300.0),
                        page(SamplerPage::Filter, true)
                    ),
                ]
                .spacing(24),
                self.scene(
                    "Full, shortest",
                    full,
                    (full + 16.0, 120.0),
                    page(SamplerPage::Sample, false)
                ),
            ]
            .spacing(14),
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

pub fn run_sampler() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Sampler device gallery",
        |_: &mut SamplerGallery, _: Message| {},
        SamplerGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1900.0, 1500.0))
    .run_with(|| (SamplerGallery::new(), iced::Task::none()))
}

/// Native Drum Rack at each width and height it adapts to, with a kit of
/// generated hits in its first bank.
struct DrumRackGallery {
    track: ProjectTrack,
}

impl DrumRackGallery {
    fn new() -> Self {
        use crate::state::UiDrumPad;
        use foniq_instruments::sampler::param;
        let rate = 44_100.0f32;
        let mut seed = 0x9e37_79b9_u32;
        let mut noise = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32 * 2.0 - 1.0
        };
        let mut hit = |seconds: f32, tone: f32, sweep: f32, grit: f32, decay: f32| {
            let samples: Vec<f32> = (0..(rate * seconds) as usize)
                .map(|i| {
                    let t = i as f32 / rate;
                    let pitch = tone * (1.0 + sweep * (-t * 30.0).exp());
                    let body = (std::f32::consts::TAU * pitch * t).sin() * (1.0 - grit);
                    (body + noise() * grit) * (-t * decay).exp() * 0.9
                })
                .collect();
            std::sync::Arc::new(foniq_core::audio_buffer::DecodedAudio {
                channels: vec![samples.clone(), samples],
                sample_rate: rate as u32,
            })
        };
        let kit = [
            ("Kick", hit(0.6, 50.0, 3.0, 0.05, 7.0)),
            ("Snare", hit(0.35, 190.0, 0.5, 0.6, 14.0)),
            ("Closed Hat", hit(0.12, 0.0, 0.0, 1.0, 40.0)),
            ("Open Hat Long Tail 03", hit(0.8, 0.0, 0.0, 1.0, 5.0)),
            ("Clap", hit(0.3, 0.0, 0.0, 0.9, 16.0)),
            ("Rim", hit(0.08, 800.0, 0.2, 0.3, 50.0)),
            ("Tom Low", hit(0.5, 90.0, 0.8, 0.1, 8.0)),
            ("Tom High", hit(0.4, 150.0, 0.8, 0.1, 9.0)),
            ("Shaker", hit(0.2, 0.0, 0.0, 1.0, 22.0)),
            ("Ride", hit(1.2, 520.0, 0.0, 0.7, 3.0)),
            ("Crash", hit(1.6, 0.0, 0.0, 1.0, 2.0)),
        ];
        let mut track = ProjectTrack::new(TrackId::new(), "Drums".into(), 0);
        track.kind = foniq_core::midi::TrackKind::Midi;
        track.has_instrument = true;
        track.instrument_kind = Some(foniq_core::midi::InstrumentKind::DrumRack);
        track.drum_rack_pads = crate::state::default_drum_rack_pads();
        for (pad, (name, audio)) in kit.into_iter().enumerate() {
            let index = if pad < 11 { pad } else { pad + 1 };
            track.drum_rack_pads[index] = UiDrumPad {
                name: Some(name.into()),
                source: Some(foniq_core::track::MediaSourceRef::LocalFile {
                    path: format!("/kits/dusty/{}.wav", name.to_lowercase().replace(' ', "_"))
                        .into(),
                }),
                audio: Some(audio),
                choke_group: matches!(pad, 2 | 3).then_some(1),
                ..UiDrumPad::default()
            };
        }
        let snare = track.drum_rack_pads[1].sampler_params_mut();
        snare[param::START] = 0.02;
        snare[param::END] = 0.85;
        snare[param::TUNE] = -2.0;
        snare[param::PAN] = -0.2;
        track.drum_rack_pads[17] = UiDrumPad {
            name: Some("Perc".into()),
            audio: track.drum_rack_pads[5].audio.clone(),
            ..UiDrumPad::default()
        };
        track.selected_drum_pad = 1;
        Self { track }
    }

    fn scene<'a>(
        &'a self,
        label: &'static str,
        card_width: f32,
        section: (f32, f32),
        panel: crate::domains::instrument_card::InstrumentPanel,
    ) -> Element<'a, Message> {
        use crate::domains::device_params::{DeviceParams, DeviceSlot};
        let accent = th::track_color(2);
        let track_id = self.track.id;
        let track = &self.track;
        let selected = track.selected_drum_pad;
        let Some(device) = DeviceParams::find(track, DeviceSlot::DrumPad(selected)) else {
            return text("no pad").into();
        };
        let body = iced::widget::responsive(move |size| {
            let mut firing = [false; foniq_core::track::DRUM_RACK_BANK_SIZE];
            firing[0] = true;
            crate::widgets::drum_rack_device::DrumRackView {
                track_id,
                pads: &track.drum_rack_pads,
                selected,
                device,
                firing,
                banks_firing: [true, false, false, false],
                drop_zone: Some((
                    14,
                    crate::domains::drop_zone::DropZone {
                        action: crate::domains::drop_zone::DropAction::Load,
                        label: None,
                    },
                )),
                accent,
                panel: panel.clone(),
                entry: None,
            }
            .view(size)
        });
        gallery_section(
            label,
            section,
            instrument_card(
                "Drum Rack",
                track_id,
                device,
                accent,
                card_width,
                body.into(),
            ),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        use crate::domains::instrument_card::InstrumentPanel;
        use crate::domains::sampler::SamplerPage;
        use crate::widgets::drum_rack_device::{COMPACT_W, SIDE_BY_SIDE_W};
        let full = 1_200.0;
        let page = |page: SamplerPage, pad_sampler: bool| InstrumentPanel {
            page: page.index(),
            pad_sampler,
            ..Default::default()
        };
        container(
            column![
                self.scene(
                    "Full, tall",
                    full,
                    (full + 16.0, 380.0),
                    page(SamplerPage::Sample, false)
                ),
                row![
                    self.scene(
                        "Side by side at its narrowest, Pitch tab",
                        SIDE_BY_SIDE_W,
                        (SIDE_BY_SIDE_W + 16.0, 330.0),
                        page(SamplerPage::Pitch, false)
                    ),
                    self.scene(
                        "Compact, Pads",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 330.0),
                        page(SamplerPage::Sample, false)
                    ),
                    self.scene(
                        "Compact, Sampler",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 330.0),
                        page(SamplerPage::Filter, true)
                    ),
                ]
                .spacing(24),
                row![
                    self.scene(
                        "Full, short",
                        full,
                        (full + 16.0, 220.0),
                        page(SamplerPage::Sample, false)
                    ),
                    self.scene(
                        "Compact, Pads, short",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 220.0),
                        page(SamplerPage::Sample, false)
                    ),
                ]
                .spacing(24),
                // The section the 180 px minimum detail panel gives a card.
                row![
                    self.scene(
                        "Full, minimum panel",
                        full,
                        (full + 16.0, 110.0),
                        page(SamplerPage::Sample, false)
                    ),
                    self.scene(
                        "Compact, minimum panel, Sampler",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 110.0),
                        page(SamplerPage::Sample, true)
                    ),
                ]
                .spacing(24),
            ]
            .spacing(14),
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

pub fn run_drum_rack() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "Drum Rack device gallery",
        |_: &mut DrumRackGallery, _: Message| {},
        DrumRackGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1900.0, 1500.0))
    .subscription(|_| {
        iced::time::every(std::time::Duration::from_millis(16)).map(|_| Message::Tick)
    })
    .run_with(|| (DrumRackGallery::new(), iced::Task::none()))
}

/// Native FM Synth at each width tier, tab and height it adapts to, on the
/// concept's Bell Keys with Operator B shown, with scenes at the bodies the
/// default and minimum detail panels give an instrument card.
struct FmGallery {
    track: ProjectTrack,
}

impl FmGallery {
    fn new() -> Self {
        use crate::domains::device_params::DeviceParams;
        use foniq_core::device_preset::DevicePresetKind;
        use foniq_core::midi::InstrumentKind;
        let mut track = ProjectTrack::new(TrackId::new(), "Keys".into(), 0);
        track.kind = foniq_core::midi::TrackKind::Midi;
        track.has_instrument = true;
        track.instrument_kind = Some(InstrumentKind::FmSynth);
        track.instrument_params = foniq_instruments::fm::FM_PARAMS
            .iter()
            .map(|d| d.default)
            .collect();
        let bell_keys = crate::domains::device_presets::presets_for(DevicePresetKind::Instrument(
            InstrumentKind::FmSynth,
        ))
        .into_iter()
        .find(|preset| preset.name() == "Bell Keys");
        let updates = bell_keys.and_then(|preset| {
            crate::domains::device_presets::prepare_updates(
                DeviceParams::instrument(&track)?,
                &preset,
            )
            .ok()
        });
        for (index, value) in updates.unwrap_or_default() {
            track.instrument_params[index] = value;
        }
        Self { track }
    }

    fn scene<'a>(
        &'a self,
        label: &'static str,
        card_width: f32,
        section: (f32, f32),
        page: crate::domains::fm::FmPage,
    ) -> Element<'a, Message> {
        let accent = th::track_color(0);
        let track_id = self.track.id;
        let panel = crate::domains::instrument_card::InstrumentPanel {
            page: page.index(),
            oscillator: 1,
            ..Default::default()
        };
        tabbed_scene(
            label,
            "FM Synth",
            &self.track,
            card_width,
            section,
            move |device, size| {
                crate::widgets::fm_device::FmView {
                    track_id,
                    device,
                    accent,
                    panel: panel.clone(),
                    entry: None,
                }
                .view(size)
            },
        )
    }

    fn view(&self) -> Element<'_, Message> {
        use crate::domains::fm::FmPage;
        use crate::widgets::fm_device::{COMPACT_W, FULL_W};
        let full = FULL_W + 40.0;
        let medium = 760.0;
        // Sections that give a card the bodies the default 280 px and
        // minimum 180 px detail panels do.
        let (default, minimum) = (210.0, 110.0);
        container(
            column![
                row![
                    self.scene(
                        "Full, tall (overview)",
                        full,
                        (full + 16.0, 430.0),
                        FmPage::Overview
                    ),
                    self.scene(
                        "Compact, Operators tab",
                        COMPACT_W,
                        (COMPACT_W + 16.0, 330.0),
                        FmPage::Operators
                    ),
                ]
                .spacing(24),
                row![
                    self.scene(
                        "Full, Overview tab, default panel",
                        full,
                        (full + 16.0, default),
                        FmPage::Overview
                    ),
                    self.scene(
                        "Compact, Overview tab, default panel",
                        COMPACT_W,
                        (COMPACT_W + 16.0, default),
                        FmPage::Overview
                    ),
                ]
                .spacing(24),
                row![
                    self.scene(
                        "Medium, Operators tab, default panel",
                        medium,
                        (medium + 16.0, default),
                        FmPage::Operators
                    ),
                    self.scene(
                        "Medium, Envelopes tab, default panel",
                        medium,
                        (medium + 16.0, default),
                        FmPage::Envelopes
                    ),
                ]
                .spacing(24),
                row![
                    self.scene(
                        "Compact, Modulation tab, default panel",
                        COMPACT_W,
                        (COMPACT_W + 16.0, default),
                        FmPage::Modulation
                    ),
                    self.scene(
                        "Full, minimum panel",
                        full,
                        (full + 16.0, minimum),
                        FmPage::Overview
                    ),
                ]
                .spacing(24),
                self.scene(
                    "Compact, Envelopes tab, minimum panel",
                    COMPACT_W,
                    (COMPACT_W + 16.0, minimum),
                    FmPage::Envelopes
                ),
            ]
            .spacing(14),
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

pub fn run_fm() -> iced::Result {
    crate::typography::load_bundled_fonts();
    iced::application(
        "FM Synth device gallery",
        |_: &mut FmGallery, _: Message| {},
        FmGallery::view,
    )
    .theme(|_| th::foniq_theme())
    .antialiasing(true)
    .window_size((1900.0, 1500.0))
    .run_with(|| (FmGallery::new(), iced::Task::none()))
}
