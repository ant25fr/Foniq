//! Native Sampler body: the sample with its trim and loop markers above its
//! sections behind tabs. Wide and medium cards keep the mode, reverse and
//! crossfade beside the waveform; compact ones put them on a line beneath.
//! Short cards drop the section plot, then the sections, then the waveform.

use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::id::TrackId;
use foniq_instruments::sampler::{filter_type, param};
use foniq_instruments::sampler_detect::SampleAnalysis;
use foniq_instruments::sampler_slices::{slice_mode, Cuts, ManualCuts, Playheads, SliceMap};
use foniq_instruments::sampler_zero;
use iced::widget::{button, column, container, row, text, Space};
use iced::{Alignment, Color, Element, Length, Size};

use crate::domains::device_params::DeviceParams;
use crate::domains::device_params::DeviceSlot;
use crate::domains::instrument_card::{InstrumentCardMsg, InstrumentPanel};
use crate::domains::param_entry::ValueEntry;
use crate::domains::sampler::{
    header_controls, pages, pitch_controls, slice_control, Mode, SamplerPage, FILTER_NAMES,
    SLICE_NAMES,
};
use crate::domains::synth::{LFO_SHAPE_NAMES, LFO_TARGET_NAMES};
use crate::message::Message;
use crate::state::UiSampleZone;
use crate::theme as th;
use crate::widgets::control_style;
use crate::widgets::device_controls::{
    heading, plot_band, rule, segmented, tabs, vertical_rule, Param, LABEL_SIZE,
};
use crate::widgets::device_layout::{KNOB_ROW_H, LINE_H};
use crate::widgets::envelope_editor::EnvelopeEditor;
use crate::widgets::sampler_display::{Markers, SampleView};
use crate::widgets::synth_display::{CutoffEdit, FilterPlot, LfoPlot};
use crate::widgets::zone_map::ZoneMap;

#[path = "sampler_console.rs"]
mod console;

/// The track palette's swatches that tell the sections apart.
mod hue {
    pub const PITCH: u8 = 1;
    pub const FILTER: u8 = 2;
    pub const ENVELOPE: u8 = 3;
    pub const GRAINS: u8 = 4;
    pub const SLICE: u8 = 5;
    pub const LFO: u8 = 6;
}

/// The colour of the section the control at `index` belongs to; none for the
/// sample's own controls and the output, which keep the track's.
fn section_hue(index: usize) -> Option<u8> {
    match index {
        param::ROOT_NOTE | param::TUNE | param::FINE | param::GLIDE => Some(hue::PITCH),
        param::FILTER_TYPE
        | param::CUTOFF
        | param::RESONANCE
        | param::FILTER_ENV
        | param::FILTER_ATTACK
        | param::FILTER_DECAY
        | param::FILTER_SUSTAIN
        | param::FILTER_RELEASE => Some(hue::FILTER),
        param::ATTACK | param::HOLD | param::DECAY | param::SUSTAIN | param::RELEASE => {
            Some(hue::ENVELOPE)
        }
        param::STRETCH
        | param::SPEED
        | param::GRAIN
        | param::FREEZE
        | param::POSITION
        | param::MOTION
        | param::DENSITY => Some(hue::GRAINS),
        param::SLICE_MODE | param::SLICE_COUNT | param::SLICE_SENSITIVITY => Some(hue::SLICE),
        param::LFO_SHAPE | param::LFO_TARGET | param::LFO_RATE | param::LFO_AMOUNT => {
            Some(hue::LFO)
        }
        _ => None,
    }
}

/// A section's name in its colour.
fn titled<'a>(name: &'a str, hue: u8) -> iced::widget::Text<'a> {
    heading(name).color(th::track_color(hue))
}

const PAD: f32 = 10.0;
const TABS_H: f32 = 24.0;
/// The sample's name, length and pitch values above its waveform.
const SAMPLE_HEADER_H: f32 = 24.0;
/// The compact card's mode, reverse and crossfade line.
const MODE_LINE_H: f32 = 28.0;
const WAVE_MIN_H: f32 = 44.0;
/// What `plot_band` keeps clear above and below the sample.
const BAND_PAD: f32 = 6.0;
const WAVE_ALONE_MIN_H: f32 = 16.0;
/// A section's name and its choice, above its plot.
const HEADER_H: f32 = 26.0;
const KNOB: f32 = 38.0;
const PLOT_MIN_H: f32 = 40.0;
const SIDE_W: f32 = 176.0;
/// A section's plot and knobs share their row in this proportion.
const PLOT_SHARE: u16 = 4;
const KNOBS_SHARE: u16 = 7;
/// The mode's name and choice, beside the waveform.
const SIDE_MODE_H: f32 = 40.0;
const SIDE_GAP: f32 = 6.0;
const CHOICE_W: f32 = 92.0;
/// The knobs that go with the Stretch switch.
const STRETCH_KNOBS: [usize; 5] = [
    param::SPEED,
    param::GRAIN,
    param::DENSITY,
    param::MOTION,
    param::POSITION,
];

pub const COMPACT_W: f32 = 440.0;
/// The mode, reverse and crossfade fit beside the waveform.
pub const MEDIUM_W: f32 = 680.0;
pub const MAX_W: f32 = 1_300.0;

/// The widths this card lays itself out for; it is at its fullest once past compact.
pub const WIDTHS: crate::widgets::device_chrome::CardWidths =
    crate::widgets::device_chrome::CardWidths {
        compact: COMPACT_W,
        medium: MEDIUM_W,
        expanded: console::CONSOLE_W,
        max: MAX_W,
    };

/// How a body's height divides: the sample band, the tabs and the section
/// beneath (its header, plot and knobs).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub compact: bool,
    /// The section's plot sits beside its knobs, as in the concept,
    /// rather than above them.
    pub beside: bool,
    pub sample: f32,
    /// A compact card's playback line sits under the sample; the shortest
    /// leave it out rather than cut it.
    pub mode_line: bool,
    /// Zero when there is no room for the waveform.
    pub wave: f32,
    /// Zero when the sections do not fit.
    pub section: f32,
    pub plot: f32,
    pub knobs: f32,
}

pub fn arrange(size: Size) -> Layout {
    let compact = size.width < MEDIUM_W;
    let below = size.height.max(0.0);
    let header = BAND_PAD * 2.0 + SAMPLE_HEADER_H + if compact { MODE_LINE_H } else { 0.0 };
    let sample_min = header + WAVE_MIN_H;
    let tabs = TABS_H + 1.0;
    let knobs = if below >= sample_min + 1.0 + tabs + HEADER_H + KNOB_ROW_H {
        KNOB_ROW_H
    } else {
        LINE_H
    };
    let rest = below - 1.0 - tabs - HEADER_H - knobs;
    if rest < sample_min {
        // No room for a section, so the sample takes the body.
        let sample = below;
        let mode_line = compact && sample >= header;
        let header = if compact && !mode_line {
            header - MODE_LINE_H
        } else {
            header
        };
        return Layout {
            compact,
            beside: false,
            sample,
            mode_line,
            // Alone, the waveform may be thinner than beside a section:
            // still the sample, still its markers to drag.
            wave: if sample - header >= WAVE_ALONE_MIN_H {
                sample - header
            } else {
                0.0
            },
            section: 0.0,
            plot: 0.0,
            knobs: 0.0,
        };
    }
    if !compact {
        // The plot shares the knobs' row, growing with any spare height
        // while the waveform keeps the larger share.
        let row = knobs.max(((rest + knobs) * 0.35).min(rest + knobs - sample_min));
        let sample = below - 1.0 - tabs - HEADER_H - row;
        return Layout {
            compact,
            beside: true,
            sample,
            mode_line: false,
            wave: sample - header,
            section: HEADER_H + row,
            plot: if row >= PLOT_MIN_H { row } else { 0.0 },
            knobs,
        };
    }
    let plot = if rest >= sample_min + PLOT_MIN_H {
        // The waveform keeps the larger share, as in the concept.
        (rest * 0.3).max(PLOT_MIN_H).min(rest - sample_min)
    } else {
        0.0
    };
    let sample = rest - plot;
    Layout {
        compact,
        beside: false,
        sample,
        mode_line: true,
        wave: sample - header,
        section: HEADER_H + plot + knobs,
        plot,
        knobs,
    }
}

/// Attack, decay, sustain and release of the amp or the filter envelope.
fn envelope_params(filter: bool) -> [usize; 4] {
    if filter {
        [
            param::FILTER_ATTACK,
            param::FILTER_DECAY,
            param::FILTER_SUSTAIN,
            param::FILTER_RELEASE,
        ]
    } else {
        [param::ATTACK, param::DECAY, param::SUSTAIN, param::RELEASE]
    }
}

/// The knobs under an envelope. The amp envelope ends with the sampler's
/// volume, at every width, on the tab a card opens on.
fn envelope_knobs(filter: bool) -> Vec<usize> {
    let mut knobs = envelope_stages(filter);
    if !filter {
        knobs.push(param::VOLUME);
    }
    knobs
}

/// The envelope's knobs on this layout. A compact card too short for knobs
/// lines them up, with no room for the hold.
fn shown_knobs(filter: bool, layout: Layout) -> Vec<usize> {
    let mut knobs = envelope_knobs(filter);
    if layout.compact && layout.knobs < KNOB_ROW_H {
        knobs.retain(|index| *index != param::HOLD);
    }
    knobs
}

/// An envelope's times and level in the order they play; the amp envelope
/// holds at its peak.
fn envelope_stages(filter: bool) -> Vec<usize> {
    let mut stages = envelope_params(filter).to_vec();
    if !filter {
        stages.insert(1, param::HOLD);
    }
    stages
}

/// The values typed beside the sample's name. The volume is left to its
/// knob, and typed here only on a card too short for the sections.
fn header_values(pad: bool, sections_shown: bool) -> impl Iterator<Item = usize> {
    header_controls(pad)
        .iter()
        .copied()
        .filter(move |index| !sections_shown || *index != param::VOLUME)
}

/// A control beside a wide card's sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Mode,
    /// The mode's choice without its name, where the name has no room.
    ModeAlone,
    Reverse,
    Crossfade,
}

/// The controls beside the sample that fit `room`, each joining while the
/// band has room for it; the mode comes first, losing its name before it
/// loses its place.
fn side_rows(mut room: f32) -> Vec<Side> {
    let mode = if room >= SIDE_MODE_H {
        (Side::Mode, SIDE_MODE_H)
    } else {
        (Side::ModeAlone, LINE_H)
    };
    let mut rows = Vec::new();
    for (row, height) in [mode, (Side::Reverse, LINE_H), (Side::Crossfade, LINE_H)] {
        if height > room {
            break;
        }
        room -= height + SIDE_GAP;
        rows.push(row);
    }
    rows
}

pub struct SamplerView<'a> {
    pub track_id: TrackId,
    pub device: DeviceParams<'a>,
    /// What the Load button asks for.
    pub load: Message,
    /// The multisample controls: the folder to read, dropping the zones,
    /// and how many there are. `None` where the sampler has no zones (a
    /// drum pad).
    pub multisample: Option<(Message, Message, usize)>,
    pub audio: Option<&'a Arc<DecodedAudio>>,
    /// The sample's attacks, once analysed; `None` on a drum pad.
    pub slices: Option<&'a SliceMap>,
    /// The note and tempo the sample seems to have, once analysed.
    pub analysis: Option<&'a SampleAnalysis>,
    /// The zones of a multisample.
    pub zones: &'a [UiSampleZone],
    /// Slice cuts placed by hand.
    pub placed_cuts: Option<&'a [f32]>,
    /// Where the engine is reading the sample now.
    pub playheads: Playheads,
    /// The project's tempo, which a sample can be stretched to.
    pub bpm: f64,
    pub sample_name: Option<String>,
    pub accent: Color,
    pub panel: InstrumentPanel,
    pub entry: Option<&'a ValueEntry>,
}

impl<'a> SamplerView<'a> {
    fn param(&self, index: usize) -> Param<'a> {
        let accent = section_hue(index).map_or(self.accent, th::track_color);
        let param = Param::new(self.track_id, self.device, index, accent, self.entry);
        match index {
            param::SLICE_SENSITIVITY | param::GAIN => param.draggable(),
            param::SLICE_COUNT => param.draggable_whole(),
            param::ROOT_NOTE => param.label("Root"),
            param::VOLUME => param.label("Volume"),
            param::CROSSFADE => param.label("Xfade"),
            param::CUTOFF => param.label("Cutoff"),
            param::RESONANCE => param.label("Resonance"),
            param::FILTER_ENV => param.label("Env"),
            param::LFO_RATE => param.label("Rate"),
            param::LFO_AMOUNT => param.label("Amount"),
            param::VELOCITY_LOW => param.label("Vel Low"),
            param::VELOCITY_HIGH => param.label("Vel High"),
            param::ATTACK | param::FILTER_ATTACK => param.label("Attack"),
            param::DECAY | param::FILTER_DECAY => param.label("Decay"),
            param::SUSTAIN | param::FILTER_SUSTAIN => param.label("Sustain"),
            param::RELEASE | param::FILTER_RELEASE => param.label("Release"),
            _ => param,
        }
    }

    fn on_pad(&self) -> bool {
        matches!(self.device.slot, DeviceSlot::DrumPad(_))
    }

    fn whole(&self, index: usize) -> usize {
        self.device.value(index).round().max(0.0) as usize
    }

    /// The waveform alone, or the zones, `height` tall.
    pub fn scope(&self, height: f32) -> Element<'a, Message> {
        self.waveform(height)
    }

    pub fn view(self, size: Size) -> Element<'a, Message> {
        if console::fits(size) {
            return self.console(size);
        }
        let layout = arrange(size);
        let mut body = column![self.sample(layout),];
        if layout.section > 0.0 {
            let track_id = self.track_id;
            let pages: Vec<(SamplerPage, &str)> = pages(self.on_pad())
                .iter()
                .map(|page| (*page, page.name()))
                .collect();
            body = body
                .push(rule())
                .push(
                    container(tabs(
                        &pages,
                        SamplerPage::at(self.panel.page),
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
                .push(rule())
                .push(self.page(layout));
        }
        body.width(Length::Fill).height(Length::Fill).into()
    }

    /// Where the engine cuts for the control at `index`, as a share of the
    /// sample: on a zero crossing when Zero-X is on.
    fn cut_at(&self, index: usize) -> f32 {
        let value = self.device.value(index);
        match self.audio {
            Some(audio) if self.device.value(param::SNAP) >= 0.5 => {
                let frames = audio.num_frames().max(1) as f64;
                (sampler_zero::snap(audio, f64::from(value) * frames) / frames) as f32
            }
            _ => value,
        }
    }

    fn markers(&self) -> Markers {
        let value = |index: usize| self.cut_at(index);
        Markers {
            start: value(param::START),
            end: value(param::END),
            looped: (Mode::of(self.device.params) == Mode::Loop)
                .then(|| (value(param::LOOP_START), value(param::LOOP_END))),
        }
    }

    /// Where the slices fall, as the engine cuts them.
    fn cuts(&self) -> Cuts {
        let Some(audio) = self.audio.filter(|_| !self.on_pad()) else {
            return Cuts::NONE;
        };
        let frames = audio.num_frames() as f64;
        let at = |index: usize| f64::from(self.cut_at(index)) * frames;
        let (start, end) = (at(param::START), at(param::END));
        let cuts = match self.whole(param::SLICE_MODE) {
            slice_mode::TRANSIENT | slice_mode::REGION if self.placed_cuts.is_some() => {
                let placed = ManualCuts::new(self.placed_cuts.unwrap_or_default());
                Cuts::manual(start, end, frames, &placed)
            }
            slice_mode::TRANSIENT => self.slices.map_or(Cuts::NONE, |map| {
                Cuts::at_attacks(start, end, map, self.device.value(param::SLICE_SENSITIVITY))
            }),
            slice_mode::REGION => Cuts::equal(start, end, self.whole(param::SLICE_COUNT)),
            _ => Cuts::NONE,
        };
        if self.device.value(param::SNAP) >= 0.5 {
            cuts.snapped(audio)
        } else {
            cuts
        }
    }

    /// What the waveform lets the pointer do with the cuts: the ones placed
    /// by hand, or the ones found, which the first change takes over.
    fn editable_cuts(&self) -> Option<Vec<f32>> {
        if self.on_pad() || self.whole(param::SLICE_MODE) == slice_mode::OFF {
            return None;
        }
        let frames = self.audio?.num_frames().max(1) as f64;
        if let Some(placed) = self.placed_cuts {
            return Some(placed.to_vec());
        }
        let cuts = self.cuts();
        Some(
            (1..cuts.len())
                .filter_map(|slice| cuts.get(slice))
                .map(|(from, _)| (from / frames) as f32)
                .collect(),
        )
    }

    /// The control that places the cuts, or once they are placed by hand, the
    /// button that gives them back to it.
    fn placed_cuts_reset(&self) -> Option<Element<'a, Message>> {
        let placed = self.placed_cuts?;
        if self.on_pad() || self.whole(param::SLICE_MODE) == slice_mode::OFF {
            return None;
        }
        let count = ManualCuts::new(placed).points().len() + 1;
        Some(
            button(text(format!("Manual {count} ×")).size(LABEL_SIZE))
                .on_press(Message::SetSamplerCuts {
                    track_id: self.track_id,
                    cuts: None,
                })
                .padding([2, 6])
                .style(control_style::style(None))
                .into(),
        )
    }

    /// A small button that puts what was detected into the controls.
    fn detected(&self, label: String, updates: Vec<(usize, f32)>) -> Element<'a, Message> {
        let (track_id, slot) = (self.track_id, self.device.slot);
        button(text(label).size(LABEL_SIZE))
            .on_press(Message::Devices(slot.set_all(track_id, updates)))
            .padding([2, 6])
            .style(control_style::style(None))
            .into()
    }

    /// The Pitch section's name, and the note heard in the sample: pressing
    /// it makes that note the root, in tune.
    fn pitch_header(&self) -> Element<'a, Message> {
        let mut header = row![titled("Pitch", hue::PITCH), Space::with_width(Length::Fill)]
            .spacing(6)
            .align_y(Alignment::Center);
        if let Some((root, cents)) = self.analysis.and_then(SampleAnalysis::tuning) {
            // A pad plays at its root whatever the key: only the tuning counts.
            let mut updates = vec![(param::FINE, cents)];
            if !self.on_pad() {
                updates.push((param::ROOT_NOTE, root));
            }
            let name = foniq_core::midi::pitch_name(root as u8);
            header = header.push(self.detected(format!("Tune to {name} {cents:+.0} ct"), updates));
        }
        header.into()
    }

    /// The grain section's name and switches.
    fn stretch_header(&self) -> Element<'a, Message> {
        let header = row![
            titled("Grains", hue::GRAINS),
            Space::with_width(Length::Fill),
            self.param(param::STRETCH).switch("Stretch"),
            self.param(param::FREEZE).switch("Freeze"),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        let header = match self.analysis.and_then(|analysis| analysis.bpm) {
            // Stretched so the sample's beats fall on the project's.
            Some(bpm) if self.bpm > 0.0 => header.push(self.detected(
                format!("Fit {bpm:.0} → {:.0} BPM", self.bpm),
                vec![
                    (param::STRETCH, 1.0),
                    (param::SPEED, (self.bpm / bpm).clamp(0.25, 4.0) as f32),
                ],
            )),
            _ => header,
        };
        header.into()
    }

    fn slice_choice(&self) -> Element<'a, Message> {
        container(self.param(param::SLICE_MODE).choices(&SLICE_NAMES, 0))
            .width(CHOICE_W)
            .into()
    }

    fn sample_name_text(&self) -> Element<'a, Message> {
        text(
            self.sample_name
                .clone()
                .unwrap_or_else(|| "No sample".into()),
        )
        .size(LABEL_SIZE + 1.0)
        .wrapping(text::Wrapping::None)
        .color(if self.sample_name.is_some() {
            th::text()
        } else {
            th::text_muted()
        })
        .into()
    }

    fn sample_length(&self) -> Option<Element<'a, Message>> {
        self.audio.map(|audio| {
            let seconds = audio.num_frames() as f32 / audio.sample_rate.max(1) as f32;
            heading(format!("{seconds:.3} s")).into()
        })
    }

    /// The multisample's buttons, where there are zones, and Load. A compact
    /// card has no room to say how many zones there are.
    fn sample_buttons(&self, compact: bool) -> Vec<Element<'a, Message>> {
        let small = |label: String, side: u16, press: Message| -> Element<'a, Message> {
            button(text(label).size(LABEL_SIZE))
                .on_press(press)
                .padding([2, side])
                .style(control_style::style(None))
                .into()
        };
        let mut buttons = Vec::new();
        if let Some((pick, clear, count)) = &self.multisample {
            if *count > 0 && !compact {
                buttons.push(small(format!("{count} zones ×"), 6, clear.clone()));
            }
            buttons.push(small("Multi".into(), 10, pick.clone()));
        }
        buttons.push(small("Load".into(), 10, self.load.clone()));
        buttons.push(self.param(param::SNAP).switch("Zero-X"));
        buttons
    }

    /// The sample's length, then its buttons.
    fn sample_actions(&self, compact: bool) -> Vec<Element<'a, Message>> {
        let mut actions: Vec<_> = self.sample_length().into_iter().collect();
        actions.extend(self.sample_buttons(compact));
        actions
    }

    /// Whether the zones take the waveform's place.
    fn showing_zones(&self) -> bool {
        !self.on_pad()
            && !self.zones.is_empty()
            && SamplerPage::at(self.panel.page) == SamplerPage::Zones
    }

    fn waveform(&self, height: f32) -> Element<'a, Message> {
        if self.showing_zones() {
            return iced::widget::canvas(ZoneMap {
                track_id: self.track_id,
                zones: self.zones,
                accent: self.accent,
            })
            .width(Length::Fill)
            .height(height)
            .into();
        }
        iced::widget::canvas(SampleView {
            track_id: self.track_id,
            slot: self.device.slot,
            audio: self.audio,
            markers: self.markers(),
            cuts: self.cuts(),
            editable: self.editable_cuts(),
            playheads: (self.playheads, th::track_color(hue::GRAINS)),
            frozen: (self.device.value(param::FREEZE) >= 0.5).then(|| {
                let (start, end) = (
                    self.device.value(param::START),
                    self.device.value(param::END),
                );
                let at = start + (end - start) * self.device.value(param::POSITION);
                (at, th::track_color(hue::GRAINS))
            }),
            accent: self.accent,
        })
        .width(Length::Fill)
        .height(height)
        .into()
    }

    fn sample(&self, layout: Layout) -> Element<'a, Message> {
        let mut header = row![container(self.sample_name_text())
            .width(Length::Fill)
            .clip(true)]
        .spacing(10)
        .align_y(Alignment::Center);
        if !layout.compact {
            let values = header_values(self.on_pad(), layout.section > 0.0);
            if let Some(length) = self.sample_length() {
                header = header.push(length);
            }
            for index in values {
                let param = self.param(index);
                header = header.push(
                    row![heading(param.name()), param.value_entry()]
                        .spacing(4)
                        .align_y(Alignment::Center),
                );
            }
            for item in self.sample_buttons(false) {
                header = header.push(item);
            }
        } else {
            for item in self.sample_actions(true) {
                header = header.push(item);
            }
        }
        let mut left = column![container(header)
            .height(SAMPLE_HEADER_H)
            .align_y(Alignment::Center)];
        if layout.wave > 0.0 {
            left = left.push(self.waveform(layout.wave));
        }
        if layout.compact {
            if layout.mode_line {
                left = left.push(
                    container(self.playback_line())
                        .height(MODE_LINE_H)
                        .align_y(Alignment::Center),
                );
            }
            return plot_band(left.width(Length::Fill), layout.sample, PAD);
        }
        let mut side = column![].spacing(SIDE_GAP).width(SIDE_W);
        for row in side_rows(layout.sample - PAD) {
            side = side.push(match row {
                Side::Mode => column![heading("Mode"), self.mode()].spacing(4).into(),
                Side::ModeAlone => self.mode(),
                Side::Reverse => self.param(param::REVERSE).switch("Reverse"),
                Side::Crossfade => self.param(param::CROSSFADE).line_item(),
            });
        }
        plot_band(
            row![left.width(Length::Fill), vertical_rule(), side].spacing(8),
            layout.sample,
            PAD,
        )
    }

    fn mode(&self) -> Element<'a, Message> {
        let (track_id, slot) = (self.track_id, self.device.slot);
        segmented(
            &Mode::ALL,
            Mode::of(self.device.params),
            move |mode| Message::Devices(slot.set_all(track_id, mode.updates())),
            self.accent,
        )
    }

    fn playback_line(&self) -> Element<'a, Message> {
        row![
            self.mode(),
            self.param(param::REVERSE).switch("Reverse"),
            self.param(param::CROSSFADE).line_item(),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
    }

    /// A section: its name and choice, its plot when there is room, and
    /// its knobs.
    fn section(
        &self,
        layout: Layout,
        header: Element<'a, Message>,
        plot: Option<Element<'a, Message>>,
        knobs: &[usize],
    ) -> Element<'a, Message> {
        let mut row_of_knobs = row![].spacing(6).align_y(Alignment::Center);
        for &index in knobs {
            row_of_knobs = row_of_knobs.push(if layout.knobs < KNOB_ROW_H {
                self.param(index).line_item()
            } else {
                container(self.param(index).column(KNOB))
                    .width(Length::Fill)
                    .max_width(110.0)
                    .align_x(Alignment::Center)
                    .into()
            });
        }
        let header = container(header)
            .height(HEADER_H)
            .align_y(Alignment::Center);
        let plot = plot.filter(|_| layout.plot > 0.0);
        if layout.beside {
            let body = layout.section - HEADER_H;
            let mut content = row![].spacing(14).align_y(Alignment::Center);
            if let Some(plot) = plot {
                content = content.push(
                    container(plot)
                        .height(body)
                        .width(Length::FillPortion(PLOT_SHARE)),
                );
            }
            content = content.push(
                container(row_of_knobs)
                    .width(Length::FillPortion(KNOBS_SHARE))
                    .height(body)
                    .center_y(body),
            );
            return column![header, content].width(Length::Fill).into();
        }
        let mut section = column![header];
        if let Some(plot) = plot {
            section = section.push(container(plot).height(layout.plot).width(Length::Fill));
        }
        section
            .push(
                container(row_of_knobs)
                    .height(layout.knobs)
                    .center_y(layout.knobs),
            )
            .width(Length::Fill)
            .into()
    }

    fn envelope_plot(&self, filter: bool) -> Element<'a, Message> {
        let [attack, decay, sustain, release] = envelope_params(filter);
        let editor = EnvelopeEditor::of(
            self.track_id,
            self.device,
            crate::widgets::envelope_editor::Adsr {
                attack,
                decay,
                sustain,
                release,
            },
            self.accent,
        );
        let mut editor = editor;
        editor.accent = th::track_color(if filter { hue::FILTER } else { hue::ENVELOPE });
        iced::widget::canvas(if filter {
            editor
        } else {
            editor.holding(param::HOLD)
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn filter_plot(&self) -> Element<'a, Message> {
        let kind = self.whole(param::FILTER_TYPE);
        iced::widget::canvas(FilterPlot {
            // The sampler's types follow its Off, in the synth's order.
            filter_type: (kind != filter_type::OFF).then(|| kind - 1),
            cutoff: self.device.value(param::CUTOFF),
            resonance: self.device.value(param::RESONANCE),
            accent: th::track_color(hue::FILTER),
            edit: CutoffEdit::of(self.track_id, self.device, param::CUTOFF),
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn envelope(&self, layout: Layout, filter: bool) -> Element<'a, Message> {
        let plot = self.envelope_plot(filter);
        let knobs = shown_knobs(filter, layout);
        let name = if filter {
            "Filter Envelope"
        } else {
            "Amp Envelope"
        };
        let hue = if filter { hue::FILTER } else { hue::ENVELOPE };
        let mut header = row![titled(name, hue), Space::with_width(Length::Fill)]
            .spacing(6)
            .align_y(Alignment::Center);
        if filter && layout.compact {
            header = header.push(self.filter_switch());
        }
        self.section(layout, header.into(), Some(plot), &knobs)
    }

    /// Switches a compact card's Filter tab between the filter and its
    /// envelope.
    fn filter_switch(&self) -> Element<'a, Message> {
        let track_id = self.track_id;
        segmented(
            &[(false, "Filter"), (true, "Envelope")],
            self.panel.second_envelope,
            move |envelope| {
                Message::InstrumentCard(InstrumentCardMsg::ShowSecondEnvelope(track_id, envelope))
            },
            self.accent,
        )
    }

    fn filter(&self, layout: Layout) -> Element<'a, Message> {
        let mut header = row![
            titled("Filter", hue::FILTER),
            Space::with_width(Length::Fill),
            container(self.param(param::FILTER_TYPE).choices(&FILTER_NAMES, 0)).width(CHOICE_W)
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        if layout.compact {
            header = header.push(self.filter_switch());
        }
        self.section(
            layout,
            header.into(),
            Some(self.filter_plot()),
            &[param::CUTOFF, param::RESONANCE, param::FILTER_ENV],
        )
    }

    fn page(&self, layout: Layout) -> Element<'a, Message> {
        let content: Element<'a, Message> = match SamplerPage::at(self.panel.page) {
            SamplerPage::Stretch => {
                self.section(layout, self.stretch_header(), None, &STRETCH_KNOBS)
            }
            SamplerPage::Slice => {
                let mut header = row![titled("Slice", hue::SLICE), Space::with_width(Length::Fill)]
                    .spacing(6)
                    .align_y(Alignment::Center);
                let reset = self.placed_cuts_reset();
                let control =
                    slice_control(self.whole(param::SLICE_MODE)).filter(|_| reset.is_none());
                if let Some(reset) = reset {
                    header = header.push(reset);
                }
                let header = header.push(self.slice_choice());
                self.section(layout, header.into(), None, control.as_slice())
            }
            SamplerPage::Sample => self.envelope(layout, false),
            SamplerPage::Zones => self.section(
                layout,
                heading("Key and Velocity Zone").into(),
                None,
                &[
                    param::KEY_LOW,
                    param::KEY_HIGH,
                    param::VELOCITY_LOW,
                    param::VELOCITY_HIGH,
                    param::VELOCITY_AMOUNT,
                ],
            ),
            SamplerPage::Pitch => {
                let mut knobs = pitch_controls(self.on_pad()).to_vec();
                // A compact card has no values beside the sample's name.
                if layout.compact {
                    knobs.push(param::GAIN);
                }
                self.section(layout, self.pitch_header(), None, &knobs)
            }
            SamplerPage::Filter if layout.compact && self.panel.second_envelope => {
                self.envelope(layout, true)
            }
            SamplerPage::Filter if layout.compact => self.filter(layout),
            SamplerPage::Filter => row![
                self.filter(layout),
                vertical_rule(),
                self.envelope(layout, true)
            ]
            .spacing(10)
            .into(),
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
                let plot = iced::widget::canvas(LfoPlot {
                    shape: self.whole(param::LFO_SHAPE),
                    accent: th::track_color(hue::LFO),
                })
                .width(Length::Fill)
                .height(Length::Fill);
                self.section(
                    layout,
                    header.into(),
                    Some(plot.into()),
                    &[param::LFO_RATE, param::LFO_AMOUNT],
                )
            }
        };
        container(content)
            .padding([0.0, PAD])
            .height(layout.section)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_volume_knob_sits_under_the_amp_envelope_only() {
        assert_eq!(envelope_knobs(false).last(), Some(&param::VOLUME));
        assert!(!envelope_knobs(true).contains(&param::VOLUME));
    }

    #[test]
    fn the_hold_sits_between_the_attack_and_the_decay_of_the_amp_alone() {
        assert_eq!(
            envelope_stages(false)[..3],
            [param::ATTACK, param::HOLD, param::DECAY]
        );
        assert!(!envelope_stages(true).contains(&param::HOLD));
    }

    #[test]
    fn only_a_short_compact_card_leaves_the_hold_out_and_keeps_the_volume() {
        for width in [COMPACT_W, MEDIUM_W, MAX_W] {
            for height in (56..=520).step_by(2).map(|height| height as f32) {
                let layout = arrange(Size::new(width, height));
                let knobs = shown_knobs(false, layout);
                let lined_up = layout.compact && layout.knobs < KNOB_ROW_H;
                assert_eq!(knobs.contains(&param::HOLD), !lined_up, "{width}x{height}");
                assert!(knobs.contains(&param::VOLUME), "{width}x{height}");
            }
        }
    }

    #[test]
    fn the_volume_is_never_shown_twice_nor_lost() {
        for pad in [false, true] {
            assert!(!header_values(pad, true).any(|index| index == param::VOLUME));
            assert!(header_values(pad, false).any(|index| index == param::VOLUME));
        }
    }

    #[test]
    fn every_supported_size_fits_without_scrolling() {
        for width in [COMPACT_W, MEDIUM_W, MAX_W] {
            for height in (56..=520).step_by(2).map(|height| height as f32) {
                let layout = arrange(Size::new(width, height));
                let context = format!("{width}x{height}: {layout:?}");
                let mut used = layout.sample;
                if layout.section > 0.0 {
                    used += 1.0 + TABS_H + 1.0 + layout.section;
                    assert!(layout.plot == 0.0 || layout.plot >= PLOT_MIN_H, "{context}");
                    assert!(layout.wave >= WAVE_MIN_H, "{context}");
                    assert!(
                        HEADER_H + layout.knobs <= layout.section + 0.01,
                        "{context}"
                    );
                }
                assert!(used <= height + 0.01, "{context}");
            }
        }
    }

    /// The playback line under a compact card's sample.
    fn mode_line(layout: Layout) -> f32 {
        if layout.mode_line {
            MODE_LINE_H
        } else {
            0.0
        }
    }

    /// The body an instrument card gets in the 180 px minimum detail
    /// panel, measured in the app.
    const MINIMUM_BODY_H: f32 = 68.0;

    #[test]
    fn the_sample_band_holds_everything_it_shows() {
        for width in [COMPACT_W, MEDIUM_W, MAX_W] {
            for height in (MINIMUM_BODY_H as usize..=520)
                .step_by(2)
                .map(|height| height as f32)
            {
                let layout = arrange(Size::new(width, height));
                // `plot_band` keeps 6 px clear above and below.
                let shown = 12.0 + SAMPLE_HEADER_H + layout.wave + mode_line(layout);
                assert!(
                    shown <= layout.sample + 0.01,
                    "{width}x{height}: {layout:?}"
                );
            }
        }
    }

    #[test]
    fn the_side_column_is_never_left_empty_while_a_line_fits() {
        // The wide card's sample band at the minimum panel.
        let room = arrange(Size::new(MEDIUM_W, MINIMUM_BODY_H)).sample - PAD;
        assert!(room >= LINE_H, "{room}");
        assert!(!side_rows(room).is_empty());
        assert!(side_rows(LINE_H - 1.0).is_empty());
    }

    #[test]
    fn the_shortest_card_still_shows_the_waveform() {
        let shortest = arrange(Size::new(MAX_W, 82.0));
        assert_eq!(shortest.section, 0.0);
        assert!(shortest.wave >= WAVE_ALONE_MIN_H, "{shortest:?}");
    }

    #[test]
    fn a_detail_panel_shows_the_waveform_and_a_section() {
        // A 360 px detail panel leaves a card about 250 px of body.
        let panel = arrange(Size::new(MEDIUM_W, 250.0));
        assert!(panel.wave > 0.0 && panel.section > 0.0, "{panel:?}");
        assert!(
            panel.plot > 0.0 && panel.knobs == KNOB_ROW_H,
            "the envelope beside its knobs"
        );
    }
}
