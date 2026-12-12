//! Split out of app.rs; inherent methods on [`super::App`].

use std::collections::HashMap;

use iced::widget::{column, container, mouse_area, row, scrollable, text};
use iced::{Color, Element, Length};

use foniq_core::automation::AutomationTarget;
use foniq_core::id::TrackId;

use crate::message::Message;
use crate::state::UiTrack;
use crate::theme as th;
use crate::widgets::device_chrome::{folded_card, FOLDED_W};
use crate::widgets::effect_slot::{view_effect_slot, view_sidechain, DeviceBody};

use super::*;

const CHAIN_SPACING: f32 = 6.0;
const PLACEHOLDER_W: f32 = 150.0;

/// Room kept after the last card, so a full chain still has somewhere to
/// right-click for the add menu.
const CHAIN_END_ROOM: f32 = 140.0;

/// Native devices that lay themselves out from the width they are given.
#[derive(Clone, Copy, Debug)]
enum Flexible {
    Grid,
    Gain,
    Eq,
    Compressor,
    Limiter,
    Filter,
    Gate,
    Drive,
    Saturator,
    Bitcrush,
    Delay,
    Echo,
    Reverb,
    AutoPan,
    Phaser,
    MultibandDynamics,
    Chorus,
    Flanger,
    StereoWidener,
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
    Duck,
    Maximizer,
    Spyglass,
    Rack,
    ParametricEq,
    /// The Vocoder, Cabinet, Vinyl and Convolution Reverb: a picture above
    /// the knobs.
    Picture(crate::widgets::picture_fx_device::Picture),
}

/// A built-in instrument whose card takes a flexible share like the
/// effects do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NativeInstrument {
    Synth,
    Sampler,
    DrumRack,
    Wavetable,
    Fm,
    Plucked,
    AnalogDrums,
    Mallets,
    Hybrid,
    Granular,
    Grid,
}

impl NativeInstrument {
    fn of(track: &UiTrack) -> Option<Self> {
        if crate::domains::synth::is_native_synth(track) {
            Some(Self::Synth)
        } else if crate::domains::sampler::is_native_sampler(track) {
            Some(Self::Sampler)
        } else if crate::domains::sampler::is_native_drum_rack(track) {
            Some(Self::DrumRack)
        } else if crate::domains::wavetable::is_native_wavetable(track) {
            Some(Self::Wavetable)
        } else if crate::domains::fm::is_native_fm(track) {
            Some(Self::Fm)
        } else if crate::domains::plucked::is_native_plucked(track) {
            Some(Self::Plucked)
        } else if crate::domains::analog_drums::is_native_analog_drums(track) {
            Some(Self::AnalogDrums)
        } else if crate::domains::mallets::is_native_mallets(track) {
            Some(Self::Mallets)
        } else if crate::domains::hybrid::is_native_hybrid(track) {
            Some(Self::Hybrid)
        } else if crate::domains::granular::is_native_granular(track) {
            Some(Self::Granular)
        } else if track.has_instrument
            && track.plugin_instrument_name.is_none()
            && track.instrument_kind == Some(foniq_core::midi::InstrumentKind::Grid)
        {
            Some(Self::Grid)
        } else {
            None
        }
    }

    /// The card's width given a `share` of a chain `available` wide.
    fn card_width(self, share: f32, available: f32) -> f32 {
        use crate::widgets::*;
        match self {
            Self::Synth => synth_device::WIDTHS,
            Self::Sampler => sampler_device::WIDTHS,
            Self::DrumRack => drum_rack_device::WIDTHS,
            Self::Wavetable | Self::Fm => instrument_bands::WIDTHS,
            Self::Grid => grid_card::INSTRUMENT_WIDTHS,
            Self::Plucked => plucked_device::WIDTHS,
            Self::AnalogDrums => analog_drums_device::WIDTHS,
            Self::Mallets => mallets_device::WIDTHS,
            Self::Hybrid => hybrid_device::WIDTHS,
            Self::Granular => granular_device::WIDTHS,
        }
        .chain_width(share, available)
    }
}

impl Flexible {
    /// The card's width given a `share` of a chain `available` wide.
    fn card_width(self, share: f32, available: f32) -> f32 {
        use crate::widgets::*;
        match self {
            Self::Gain => gain_device::WIDTHS,
            Self::Eq => eq_device::WIDTHS,
            Self::Compressor => compressor_device::WIDTHS,
            Self::Limiter => limiter_device::WIDTHS,
            Self::Maximizer => crate::widgets::maximizer_device::WIDTHS,
            Self::Spyglass => crate::widgets::spyglass_device::WIDTHS,
            Self::Filter => filter_device::WIDTHS,
            Self::Gate => gate_device::WIDTHS,
            Self::Drive => drive_device::WIDTHS,
            Self::Saturator => saturator_device::WIDTHS,
            Self::Bitcrush => bitcrush_device::WIDTHS,
            Self::Delay => delay_device::WIDTHS,
            Self::Echo => echo_device::WIDTHS,
            Self::Reverb => reverb_device::WIDTHS,
            Self::Phaser => phaser_device::WIDTHS,
            Self::AutoPan => auto_pan_device::WIDTHS,
            Self::Duck => duck_device::WIDTHS,
            Self::ParametricEq => parametric_eq_device::WIDTHS,
            Self::Grid => grid_card::WIDTHS,
            Self::Picture(picture) => picture.widths(),
            Self::MultibandDynamics => multiband_dynamics_device::WIDTHS,
            Self::Chorus
            | Self::Flanger
            | Self::PitchShifter
            | Self::RingModulator
            | Self::FrequencyShifter
            | Self::Tape
            | Self::Exciter
            | Self::Microshift
            | Self::Tremolo
            | Self::DeEsser
            | Self::TransientShaper
            | Self::Imager
            | Self::KeyFinder => {
                let count = self.simple_descriptors().map_or(0, <[_]>::len);
                simple_fx_device::SimpleKind::widths(count)
            }
            Self::StereoWidener => stereo_widener_device::WIDTHS,
            Self::Rack => crate::widgets::device_chrome::CardWidths {
                compact: crate::widgets::rack_device::RACK_CARD_W,
                medium: crate::widgets::rack_device::RACK_CARD_W,
                expanded: crate::widgets::rack_device::RACK_CARD_W,
                max: crate::widgets::rack_device::RACK_CARD_W,
            },
        }
        .chain_width(share, available)
    }
}

impl Flexible {
    /// The parameter descriptors of the simple effects this kind renders.
    fn simple_descriptors(self) -> Option<&'static [foniq_core::effect::ParamDescriptor]> {
        use foniq_dsp::{
            chorus, exciter, flanger, frequency_shifter, microshift, pitch_shifter, ring_modulator,
            tape,
        };
        match self {
            Self::Chorus => Some(chorus::CHORUS_PARAMS),
            Self::Flanger => Some(flanger::FLANGER_PARAMS),
            Self::PitchShifter => Some(pitch_shifter::PITCH_SHIFTER_PARAMS),
            Self::RingModulator => Some(ring_modulator::RING_MODULATOR_PARAMS),
            Self::FrequencyShifter => Some(frequency_shifter::FREQUENCY_SHIFTER_PARAMS),
            Self::Tape => Some(tape::TAPE_PARAMS),
            Self::Exciter => Some(exciter::EXCITER_PARAMS),
            Self::Microshift => Some(microshift::MICROSHIFT_PARAMS),
            Self::Tremolo => Some(foniq_dsp::tremolo::TREMOLO_PARAMS),
            Self::DeEsser => Some(foniq_dsp::de_esser::DE_ESSER_PARAMS),
            Self::TransientShaper => Some(foniq_dsp::transient_shaper::TRANSIENT_SHAPER_PARAMS),
            Self::Imager => Some(foniq_dsp::imager::IMAGER_PARAMS),
            Self::KeyFinder => Some(foniq_dsp::key_finder::KEY_FINDER_PARAMS),
            _ => None,
        }
    }

    fn simple_kind(self) -> Option<crate::widgets::simple_fx_device::SimpleKind> {
        use crate::widgets::simple_fx_device::SimpleKind;
        match self {
            Self::Chorus => Some(SimpleKind::Chorus),
            Self::Flanger => Some(SimpleKind::Flanger),
            Self::PitchShifter => Some(SimpleKind::PitchShifter),
            Self::RingModulator => Some(SimpleKind::RingModulator),
            Self::FrequencyShifter => Some(SimpleKind::FrequencyShifter),
            Self::Tape => Some(SimpleKind::Tape),
            Self::Exciter => Some(SimpleKind::Exciter),
            Self::Microshift => Some(SimpleKind::Microshift),
            Self::Tremolo => Some(SimpleKind::Tremolo),
            Self::DeEsser => Some(SimpleKind::DeEsser),
            Self::TransientShaper => Some(SimpleKind::TransientShaper),
            Self::Imager => Some(SimpleKind::Imager),
            Self::KeyFinder => Some(SimpleKind::KeyFinder),
            _ => None,
        }
    }
}

/// A built-in effect with no plugin behind it, matched by type alone.
pub(super) fn is_native_type(
    effect: &crate::state::UiEffect,
    effect_type: foniq_core::effect::EffectType,
) -> bool {
    effect.effect_type == effect_type && effect.plugin_ref.is_none() && effect.plugin_name.is_none()
}

/// The name a folded instrument card shows.
fn instrument_name(track: &UiTrack) -> String {
    track
        .plugin_instrument_name
        .clone()
        .or_else(|| track.instrument_kind.map(|kind| kind.name().to_string()))
        .unwrap_or_else(|| "Instrument".to_string())
}

/// Thickness of the line marking where a dragged device would land.
const DROP_LINE_W: f32 = 2.0;

/// `card`, `width` wide, with a line down `edge` where a dragged device would
/// land. The stack stays without a line, so the card keeps its widgets' state.
fn card_drop_line<'a>(
    card: Element<'a, Message>,
    edge: Option<iced::alignment::Horizontal>,
    width: f32,
) -> Element<'a, Message> {
    let line: Element<'a, Message> = match edge {
        Some(edge) => container(
            container(iced::widget::Space::new(
                Length::Fixed(DROP_LINE_W),
                Length::Fill,
            ))
            .style(|_theme: &Theme| container::Style {
                background: Some(th::accent().into()),
                ..Default::default()
            }),
        )
        .width(Length::Fixed(width))
        .height(Length::Fill)
        .align_x(edge)
        .into(),
        None => iced::widget::Space::new(Length::Shrink, Length::Shrink).into(),
    };
    iced::widget::stack![card, line]
        .width(Length::Fixed(width))
        .height(Length::Fill)
        .into()
}

impl App {
    /// The automation values at the playhead for one track's device
    /// controls, keyed by (device slot, param index). Lanes overridden by a
    /// manual touch or holding no value at the playhead are left out, so
    /// their knob keeps showing the manual value.
    fn automation_live_values(
        &self,
        track_id: TrackId,
    ) -> HashMap<(crate::domains::device_params::DeviceSlot, usize), f32> {
        use crate::domains::device_params::DeviceSlot;
        let mut map = HashMap::new();
        let Some(content) = self.state.active_timeline_content(track_id) else {
            return map;
        };
        let beat = self.state.transport.position_beats();
        for lane in &content.automation {
            let (slot, index) = match lane.target {
                AutomationTarget::EffectParam {
                    effect_id,
                    param_index,
                } => (DeviceSlot::Effect(effect_id), param_index),
                AutomationTarget::InstrumentParam { param_index } => {
                    (DeviceSlot::Instrument, param_index)
                }
                AutomationTarget::PluginParam {
                    effect_id: Some(id),
                    param_id,
                } => (DeviceSlot::Effect(id), param_id as usize),
                AutomationTarget::PluginParam {
                    effect_id: None,
                    param_id,
                } => (DeviceSlot::Instrument, param_id as usize),
                _ => continue,
            };
            if self
                .state
                .automation_ui
                .is_overridden(track_id, lane.target)
            {
                continue;
            }
            if let Some(norm) = lane.value_at(beat) {
                map.insert((slot, index), norm);
            }
        }
        map
    }

    /// Build the device chain for the detail panel.
    pub(super) fn view_device_chain<'a>(
        &'a self,
        track_id: TrackId,
        track: &'a UiTrack,
        track_color: Color,
    ) -> Element<'a, Message> {
        // Publish this track's automation values at the playhead for the
        // whole build, so every control in the chain follows its lane's
        // curve; the guard clears the stash on any return path.
        crate::widgets::device_controls::set_automation_live(
            track_id,
            self.automation_live_values(track_id),
        );
        crate::widgets::device_controls::set_modulation_ranges(
            track_id,
            crate::widgets::device_controls::modulation_ranges_of(&track.modulators),
        );
        struct LiveGuard;
        impl Drop for LiveGuard {
            fn drop(&mut self) {
                crate::widgets::device_controls::clear_automation_live();
            }
        }
        let _guard = LiveGuard;
        crate::widgets::device_chrome::set_late_plugins(
            self.silent_blocks_said
                .iter()
                .map(|(key, count)| (*key, *count)),
        );
        // The chain keeps the room under its cards itself, for its scrollbar.
        let content = iced::widget::responsive(move |size| {
            self.device_chain_row(track_id, track, track_color, size.width)
        });

        let highlighted = matches!(
            &self.state.browser.drag_target,
            Some(crate::state::BrowserDropTarget::DevicePanel { track_id: target, .. })
                if *target == track_id
        );
        use crate::widgets::device_chrome::CHAIN_PAD_BELOW;
        use crate::widgets::drop_highlight::{drop_highlight, CARD_ZONE_INSET, CARD_ZONE_RADIUS};
        let content = drop_highlight(
            content.into(),
            highlighted
                .then(|| self.state.browser.drop_zone())
                .flatten(),
            CARD_ZONE_RADIUS,
            iced::Padding::new(CARD_ZONE_INSET).bottom(CHAIN_PAD_BELOW + CARD_ZONE_INSET),
        );
        // Wrap in mouse_area for right-click context menu
        let panel = mouse_area(content).on_right_press(Message::Devices(
            crate::domains::devices::DevicesMsg::ShowContextMenu {
                x: crate::domains::view::AT_POINTER,
                y: crate::domains::view::AT_POINTER,
                track_id,
            },
        ));
        // Leaving the chain with a device in hand drops it nowhere; between
        // two cards it keeps the last place shown.
        let panel = if self.dragging_device_of(track_id) {
            panel.on_exit(Message::DeviceDragOver(None))
        } else {
            panel
        };
        // A dragged device lands on the rack itself.
        let panel = match self.device_drop_target(track, panel.into()) {
            Ok(target) => return target,
            Err(panel) => mouse_area(panel),
        };
        // Only while dragging, so an ordinary click's release still reaches
        // whatever the shell does with it.
        let drop =
            self.state.browser.drag_source.as_ref().and_then(|_| {
                crate::domains::device_panel_drop::DevicePanelDrop::for_channel(track)
            });
        let Some(drop) = drop else {
            return panel.into();
        };
        let left = Message::Browser(BrowserMsg::LeaveDragTarget(
            crate::state::BrowserDropTarget::DevicePanel {
                track_id,
                drop: drop.clone(),
            },
        ));
        panel
            .on_move(move |_| {
                Message::Browser(BrowserMsg::DragHoverDevicePanel {
                    track_id,
                    drop: drop.clone(),
                })
            })
            .on_exit(left)
            .on_release(Message::DropSampleOnDevicePanel { track_id })
            .into()
    }

    /// The cards of one channel, laid out for the section's measured width.
    fn device_chain_row<'a>(
        &'a self,
        track_id: TrackId,
        track: &'a UiTrack,
        track_color: Color,
        available_width: f32,
    ) -> Element<'a, Message> {
        use crate::widgets::effect_slot::card_width;
        // Every other card is built first and measured, so each flexible
        // device can take its share of whatever width the section has left.
        let mut cards: Vec<Option<Element<'a, Message>>> = Vec::new();
        let mut used = 0.0;
        let instrument = foniq_core::effect::FoldedDevice {
            track_id,
            effect_id: None,
            midi: false,
            modulators: false,
        };
        let instrument_folded = track.has_instrument && self.is_device_folded(instrument);
        let native = NativeInstrument::of(track).filter(|_| !instrument_folded);
        if instrument_folded {
            cards.push(Some(folded_card(
                &instrument_name(track),
                track_color,
                true,
                None,
                Message::DeviceTitlePressed(instrument),
            )));
            used += FOLDED_W;
        } else if native.is_some() {
            cards.push(None);
        } else if let Some((card, width)) = self.instrument_card(track_id, track, track_color) {
            cards.push(Some(card));
            used += width;
        }
        let mut flexible = Vec::new();
        // Where each effect's card sits among them, and how wide it is.
        let mut effect_cards = Vec::new();
        for effect in &track.effects {
            let folded = foniq_core::effect::FoldedDevice {
                track_id,
                effect_id: Some(effect.id),
                midi: false,
                modulators: false,
            };
            if self.is_device_folded(folded) {
                effect_cards.push((cards.len(), Some(FOLDED_W), false));
                used += FOLDED_W;
                cards.push(Some(folded_card(
                    effect
                        .plugin_name
                        .as_deref()
                        .unwrap_or_else(|| effect.effect_type.name()),
                    track_color,
                    !effect.bypass,
                    Some(Message::toggle_effect_bypass(track_id, effect.id)),
                    Message::DeviceGrabbed {
                        track_id,
                        effect_id: effect.id,
                    },
                )));
                continue;
            }
            let sidechain = view_sidechain(
                track_id,
                effect,
                &self.state.project_tracks.tracks,
                &self.state.project_tracks.buses,
                &self.state.devices,
            );
            let kind = if crate::domains::gain::is_native_gain(effect) {
                Some(Flexible::Gain)
            } else if crate::domains::eq::is_native_eq(effect) {
                Some(Flexible::Eq)
            } else if crate::domains::compressor::is_native_compressor(effect) {
                Some(Flexible::Compressor)
            } else if crate::domains::limiter::is_native_limiter(effect) {
                Some(Flexible::Limiter)
            } else if crate::domains::filter::is_native_filter(effect) {
                Some(Flexible::Filter)
            } else if crate::domains::gate::is_native_gate(effect) {
                Some(Flexible::Gate)
            } else if crate::domains::drive::is_native_drive(effect) {
                Some(Flexible::Drive)
            } else if crate::domains::saturator::is_native_saturator(effect) {
                Some(Flexible::Saturator)
            } else if crate::domains::bitcrush::is_native_bitcrush(effect) {
                Some(Flexible::Bitcrush)
            } else if crate::domains::delay::is_native_delay(effect) {
                Some(Flexible::Delay)
            } else if crate::domains::echo::is_native_echo(effect) {
                Some(Flexible::Echo)
            } else if crate::domains::reverb::is_native_reverb(effect) {
                Some(Flexible::Reverb)
            } else if crate::domains::auto_pan::is_native_auto_pan(effect) {
                Some(Flexible::AutoPan)
            } else if crate::domains::phaser::is_native_phaser(effect) {
                Some(Flexible::Phaser)
            } else if crate::domains::multiband_dynamics::is_native_multiband_dynamics(effect) {
                Some(Flexible::MultibandDynamics)
            } else if is_native_type(effect, foniq_core::effect::EffectType::Chorus) {
                Some(Flexible::Chorus)
            } else if is_native_type(effect, foniq_core::effect::EffectType::Flanger) {
                Some(Flexible::Flanger)
            } else if is_native_type(effect, foniq_core::effect::EffectType::StereoWidener) {
                Some(Flexible::StereoWidener)
            } else if is_native_type(effect, foniq_core::effect::EffectType::PitchShifter) {
                Some(Flexible::PitchShifter)
            } else if is_native_type(effect, foniq_core::effect::EffectType::RingModulator) {
                Some(Flexible::RingModulator)
            } else if is_native_type(effect, foniq_core::effect::EffectType::FrequencyShifter) {
                Some(Flexible::FrequencyShifter)
            } else if is_native_type(effect, foniq_core::effect::EffectType::Tape) {
                Some(Flexible::Tape)
            } else if is_native_type(effect, foniq_core::effect::EffectType::Exciter) {
                Some(Flexible::Exciter)
            } else if is_native_type(effect, foniq_core::effect::EffectType::Microshift) {
                Some(Flexible::Microshift)
            } else if is_native_type(effect, foniq_core::effect::EffectType::Tremolo) {
                Some(Flexible::Tremolo)
            } else if is_native_type(effect, foniq_core::effect::EffectType::DeEsser) {
                Some(Flexible::DeEsser)
            } else if is_native_type(effect, foniq_core::effect::EffectType::TransientShaper) {
                Some(Flexible::TransientShaper)
            } else if is_native_type(effect, foniq_core::effect::EffectType::Imager) {
                Some(Flexible::Imager)
            } else if is_native_type(effect, foniq_core::effect::EffectType::KeyFinder) {
                Some(Flexible::KeyFinder)
            } else if is_native_type(effect, foniq_core::effect::EffectType::Duck) {
                Some(Flexible::Duck)
            } else if is_native_type(effect, foniq_core::effect::EffectType::Maximizer) {
                Some(Flexible::Maximizer)
            } else if is_native_type(effect, foniq_core::effect::EffectType::Spyglass) {
                Some(Flexible::Spyglass)
            } else if is_native_type(effect, foniq_core::effect::EffectType::Rack) {
                Some(Flexible::Rack)
            } else if is_native_type(effect, foniq_core::effect::EffectType::Grid) {
                Some(Flexible::Grid)
            } else if is_native_type(effect, foniq_core::effect::EffectType::ParametricEq) {
                Some(Flexible::ParametricEq)
            } else if is_native_type(effect, foniq_core::effect::EffectType::Vocoder) {
                Some(Flexible::Picture(
                    crate::widgets::picture_fx_device::Picture::Vocoder,
                ))
            } else if is_native_type(effect, foniq_core::effect::EffectType::Cabinet) {
                Some(Flexible::Picture(
                    crate::widgets::picture_fx_device::Picture::Cabinet,
                ))
            } else if is_native_type(effect, foniq_core::effect::EffectType::Vinyl) {
                Some(Flexible::Picture(
                    crate::widgets::picture_fx_device::Picture::Vinyl,
                ))
            } else if is_native_type(effect, foniq_core::effect::EffectType::Convolution) {
                Some(Flexible::Picture(
                    crate::widgets::picture_fx_device::Picture::Convolution,
                ))
            } else {
                None
            };
            if let Some(kind) = kind {
                effect_cards.push((cards.len(), None, sidechain.is_some()));
                used += card_width(effect, Some(0.0), sidechain.is_some());
                flexible.push((cards.len(), effect, sidechain, kind));
                cards.push(None);
                continue;
            }
            let width = card_width(effect, None, sidechain.is_some());
            effect_cards.push((cards.len(), Some(width), sidechain.is_some()));
            used += width;
            cards.push(Some(view_effect_slot(
                track_id,
                effect,
                track_color,
                None,
                sidechain,
                self.state.transport.sample_rate,
            )));
        }
        let shares = flexible.len() + usize::from(native.is_some());
        // MIDI effects head an instrument track's chain, as in Live. Plugin
        // instruments take their notes directly.
        let midi_shown =
            track.kind.is_midi() && track.has_instrument && track.plugin_instrument_name.is_none();
        let midi_fold = foniq_core::effect::FoldedDevice::midi_effects(track.id);
        let midi_folded = self.is_device_folded(midi_fold);
        let midi_card = midi_shown.then(|| {
            if midi_folded {
                folded_card(
                    "MIDI Effects",
                    track_color,
                    !track.midi_effects.is_neutral(),
                    None,
                    Message::DeviceTitlePressed(midi_fold),
                )
            } else {
                self.view_midi_effects_card(track)
            }
        });
        if midi_card.is_some() {
            used += if midi_folded {
                FOLDED_W
            } else {
                super::midi_effect_devices::MIDI_CARD_W
            } + CHAIN_SPACING;
        }
        let modulator_width = self.modulator_card_width(track, available_width);
        used += modulator_width + CHAIN_SPACING;
        let spacing = CHAIN_SPACING * cards.len() as f32;
        let mut chain_width = used + spacing + CHAIN_END_ROOM;
        if shares > 0 {
            let share = flexible_share(available_width, used, cards.len(), shares);
            if let Some(native) = native {
                let width = native.card_width(share, available_width);
                chain_width += width;
                cards[0] = Some(match native {
                    NativeInstrument::Synth => self.synth_card(track_id, track, track_color, width),
                    NativeInstrument::Sampler => {
                        self.sampler_card(track_id, track, track_color, width)
                    }
                    NativeInstrument::DrumRack => {
                        self.drum_rack_card(track_id, track, track_color, width)
                    }
                    NativeInstrument::Wavetable => {
                        self.wavetable_card(track_id, track, track_color, width)
                    }
                    NativeInstrument::Fm => self.fm_card(track_id, track, track_color, width),
                    NativeInstrument::AnalogDrums => {
                        self.analog_drums_card(track_id, track, track_color, width)
                    }
                    NativeInstrument::Plucked => {
                        self.plucked_card(track_id, track, track_color, width)
                    }
                    NativeInstrument::Mallets => {
                        self.mallets_card(track_id, track, track_color, width)
                    }
                    NativeInstrument::Hybrid => {
                        self.hybrid_card(track_id, track, track_color, width)
                    }
                    NativeInstrument::Granular => {
                        self.granular_card(track_id, track, track_color, width)
                    }
                    NativeInstrument::Grid => {
                        self.grid_instrument_card(track_id, track, track_color, width)
                    }
                });
            }
            for (position, effect, sidechain, kind) in flexible {
                let width = kind.card_width(share, available_width);
                chain_width += width;
                if let Some(card) = effect_cards.iter_mut().find(|card| card.0 == position) {
                    card.1 = Some(card_width(effect, Some(width), card.2));
                }
                let body = match kind {
                    Flexible::Gain => self.gain_device_body(track_id, effect, track_color, width),
                    Flexible::Eq => self.eq_device_body(track_id, effect, track_color, width),
                    Flexible::Compressor => {
                        self.compressor_device_body(track_id, effect, track_color, width)
                    }
                    Flexible::Limiter => {
                        self.limiter_device_body(track_id, effect, track_color, width)
                    }
                    Flexible::Filter => {
                        self.filter_device_body(track_id, effect, track_color, width)
                    }
                    Flexible::Gate => self.gate_device_body(track_id, effect, track_color, width),
                    Flexible::Drive => self.drive_device_body(track_id, effect, track_color, width),
                    Flexible::Saturator => {
                        self.saturator_device_body(track_id, effect, track_color, width)
                    }
                    Flexible::Bitcrush => {
                        self.bitcrush_device_body(track_id, effect, track_color, width)
                    }
                    Flexible::Delay => self.delay_device_body(track_id, effect, track_color, width),
                    Flexible::Echo => self.echo_device_body(track_id, effect, track_color, width),
                    Flexible::Reverb => {
                        self.reverb_device_body(track_id, effect, track_color, width)
                    }
                    Flexible::Phaser => {
                        self.phaser_device_body(track_id, effect, track_color, width)
                    }
                    Flexible::Duck => self.duck_device_body(track_id, effect, track_color, width),
                    Flexible::ParametricEq => {
                        self.parametric_eq_device_body(track_id, effect, track_color, width)
                    }
                    Flexible::Spyglass => {
                        self.spyglass_device_body(track_id, effect, track_color, width)
                    }
                    Flexible::Maximizer => {
                        self.maximizer_device_body(track_id, effect, track_color, width)
                    }
                    Flexible::AutoPan => {
                        self.auto_pan_device_body(track_id, effect, track_color, width)
                    }
                    Flexible::StereoWidener => {
                        self.stereo_widener_device_body(track_id, effect, track_color, width)
                    }
                    Flexible::Picture(picture) => {
                        self.picture_fx_device_body(track_id, effect, track_color, width, picture)
                    }
                    Flexible::MultibandDynamics => {
                        self.multiband_dynamics_device_body(track_id, effect, track_color, width)
                    }
                    Flexible::Rack => {
                        let rack = effect.rack.as_ref();
                        DeviceBody {
                            content: rack.map_or_else(
                                || iced::widget::Space::new(0, 0).into(),
                                |rack| {
                                    crate::widgets::rack_device::body(
                                        track_id,
                                        effect,
                                        rack,
                                        track_color,
                                        self.state.rack_ui.selected(effect.id, rack),
                                    )
                                },
                            ),
                            width,
                            padding: iced::Padding::ZERO,
                            preset: Some(Box::new(move |selector_w| {
                                self.view_rack_preset_bar(
                                    track_id,
                                    effect.id,
                                    track_color,
                                    selector_w,
                                )
                            })),
                            advanced: None,
                            scope: None,
                        }
                    }
                    Flexible::Grid => DeviceBody {
                        content: crate::widgets::grid_card::body(
                            crate::domains::grid::GridTarget {
                                track_id,
                                effect_id: Some(effect.id),
                            },
                            effect.grid.as_ref(),
                        ),
                        width,
                        padding: iced::Padding::ZERO,
                        preset: None,
                        advanced: None,
                        scope: None,
                    },
                    kind => {
                        let Some(simple) = kind.simple_kind() else {
                            unreachable!("simple effect without a kind")
                        };
                        self.simple_fx_device_body(track_id, effect, track_color, width, simple)
                    }
                };
                cards[position] = Some(view_effect_slot(
                    track_id,
                    effect,
                    track_color,
                    Some(body),
                    sidechain,
                    self.state.transport.sample_rate,
                ));
            }
        }
        // Each effect's card takes a dragged device, as do the cards around
        // them for the two ends of the chain.
        let effect_count = effect_cards.len();
        let landing = self.device_landing(track_id).map(|(gap, _)| gap);
        for (index, (position, width, _)) in effect_cards.into_iter().enumerate() {
            let (Some(card), Some(width)) = (cards[position].take(), width) else {
                continue;
            };
            let edge = if landing == Some(index) {
                Some(iced::alignment::Horizontal::Left)
            } else if index + 1 == effect_count && landing == Some(effect_count) {
                Some(iced::alignment::Horizontal::Right)
            } else {
                None
            };
            let mut area = mouse_area(card_drop_line(card, edge, width));
            if self.dragging_device_of(track_id) {
                area = area.on_move(move |point| {
                    let after = usize::from(point.x >= width / 2.0);
                    Message::DeviceDragOver(Some(index + after))
                });
            }
            cards[position] = Some(area.into());
        }
        let dragging = self.dragging_device_of(track_id);
        let chain_end = move |card: Element<'a, Message>, gap: usize| -> Element<'a, Message> {
            let mut area = mouse_area(card);
            if dragging {
                area = area.on_move(move |_| Message::DeviceDragOver(Some(gap)));
            }
            area.into()
        };
        // The instrument stays ahead of the effects.
        if native.is_some() || track.has_instrument || track.kind.is_midi() {
            if let Some(card) = cards.first_mut().filter(|_| {
                native.is_some() || instrument_folded || self.instrument_card_shown(track)
            }) {
                *card = card.take().map(|card| chain_end(card, 0));
            }
        }
        let midi_card = midi_card.map(|card| chain_end(card, 0));
        // Modulators close the chain: they move it rather than pass through it.
        let modulator_card = chain_end(
            self.view_modulator_card(track, track_color, modulator_width),
            effect_count,
        );
        let devices_row = row(midi_card
            .into_iter()
            .chain(cards.into_iter().flatten())
            .chain(std::iter::once(modulator_card)))
        .push(chain_end(
            container(
                text(add_hint(track.kind.is_midi()))
                    .size(10)
                    .color(th::text_muted())
                    .align_x(iced::alignment::Horizontal::Center)
                    .width(Length::Fill),
            )
            .padding([0, 8])
            .width(CHAIN_END_ROOM)
            .center_y(Length::Fill)
            .into(),
            effect_count,
        ))
        .spacing(CHAIN_SPACING)
        .height(Length::Fill);

        use crate::widgets::device_chrome::{chain_bar_room, CHAIN_BAR_GAP, CHAIN_PAD_BELOW};
        use crate::widgets::quiet_scroll;
        let overflows = chain_bar_room(chain_width, available_width) > 0.0;
        let bar = if overflows {
            quiet_scroll::horizontal_scrollbar().spacing(CHAIN_BAR_GAP)
        } else {
            quiet_scroll::horizontal_scrollbar()
        };
        let chain = quiet_scroll::scroll(devices_row, scrollable::Direction::Horizontal(bar))
            .width(Length::Fill)
            .height(Length::Fill)
            .id(super::device_drag::device_chain_scroll_id());
        if overflows {
            chain.into()
        } else {
            column![chain, iced::widget::Space::with_height(CHAIN_PAD_BELOW)].into()
        }
    }

    /// Whether the chain opens with a plugin instrument or the placeholder
    /// offering one.
    fn instrument_card_shown(&self, track: &UiTrack) -> bool {
        if track.has_instrument {
            track.plugin_instrument_name.is_some()
        } else {
            track.kind.is_midi()
        }
    }

    /// The channel's instrument card and its width, or the placeholder that
    /// offers one on a MIDI track.
    fn instrument_card<'a>(
        &'a self,
        track_id: TrackId,
        track: &'a UiTrack,
        track_color: Color,
    ) -> Option<(Element<'a, Message>, f32)> {
        if !track.has_instrument {
            return track
                .kind
                .is_midi()
                .then(|| (self.view_add_instrument_placeholder(), PLACEHOLDER_W));
        }
        if track.plugin_instrument_name.is_some() {
            return Some((
                self.view_plugin_instrument_device(track_id, track, track_color),
                crate::widgets::device_chrome::PLUGIN_CARD_W,
            ));
        }
        // The native synth, sampler and drum rack are laid out with the
        // flexible cards.
        None
    }

    /// The Stereo Widener's body: the fan scope above its two knobs.
    fn stereo_widener_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let device = crate::domains::device_params::DeviceParams::from(effect);
        let view = move || crate::widgets::stereo_widener_device::StereoWidenerView {
            track_id,
            device,
            accent,
            entry: self.param_entry.as_ref(),
            spectrum: self.widener_devices.spectrum_for(effect.id),
        };
        DeviceBody {
            content: iced::widget::responsive(move |size| view().view(size)).into(),
            width,
            padding: iced::Padding::ZERO,
            preset: Some(Box::new(move |selector_w| {
                self.view_device_preset_bar(track_id, effect, accent, selector_w)
            })),
            advanced: None,
            scope: None,
        }
    }

    /// The Vocoder's, the Cabinet's or Vinyl's body: its picture over its
    /// knobs.
    fn picture_fx_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
        picture: crate::widgets::picture_fx_device::Picture,
    ) -> DeviceBody<'a> {
        let device = crate::domains::device_params::DeviceParams::from(effect);
        // The record turns with the song, and stands where it stopped.
        let transport = &self.state.transport;
        let played = if self.state.view.workspace == crate::state::Workspace::Perform {
            self.state.perform.performance_position_samples
        } else {
            transport.position_samples
        };
        let seconds = played as f64 / f64::from(transport.sample_rate.max(1));
        let view = move || crate::widgets::picture_fx_device::PictureFxView {
            picture,
            track_id,
            device,
            accent,
            entry: self.param_entry.as_ref(),
            seconds,
            scope: self.card_panels.panel(effect.id).scope,
        };
        DeviceBody {
            content: iced::widget::responsive(move |size| view().view(size)).into(),
            width,
            padding: iced::Padding::ZERO,
            preset: Some(Box::new(move |selector_w| {
                self.view_device_preset_bar(track_id, effect, accent, selector_w)
            })),
            advanced: None,
            scope: None,
        }
    }

    /// A simple built-in effect's body: one knob column per parameter.
    fn simple_fx_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
        kind: crate::widgets::simple_fx_device::SimpleKind,
    ) -> DeviceBody<'a> {
        let device = crate::domains::device_params::DeviceParams::from(effect);
        let view = move || crate::widgets::simple_fx_device::SimpleFxView {
            kind,
            track_id,
            device,
            accent,
            entry: self.param_entry.as_ref(),
            band_spectra: self.card_panels.panel(effect.id).band_spectra.as_ref(),
            key: self.card_panels.panel(effect.id).key,
            bpm: self.state.transport.bpm,
            reduction_db: self.card_panels.panel(effect.id).reduction_db,
        };
        DeviceBody {
            content: iced::widget::responsive(move |size| view().view(size)).into(),
            width,
            padding: iced::Padding::ZERO,
            preset: Some(Box::new(move |selector_w| {
                self.view_device_preset_bar(track_id, effect, accent, selector_w)
            })),
            advanced: None,
            scope: None,
        }
    }

    fn gain_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let panel = self
            .gain_devices
            .panels
            .get(&effect.id)
            .unwrap_or(&self.gain_devices.empty_panel);
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            crate::widgets::gain_device::advanced(effect, panel.advanced, accent),
            move |size| {
                crate::widgets::gain_device::view(
                    track_id,
                    effect,
                    accent,
                    panel,
                    self.param_entry.as_ref(),
                    size,
                )
            },
        )
    }

    /// A native effect's body, its preset controls and its Advanced switch
    /// for the card's header.
    fn native_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
        advanced: crate::widgets::device_chrome::Action,
        body: impl Fn(iced::Size) -> Element<'a, Message> + 'a,
    ) -> DeviceBody<'a> {
        DeviceBody {
            content: iced::widget::responsive(body).into(),
            width,
            padding: iced::Padding::ZERO,
            preset: Some(Box::new(move |selector_w| {
                self.view_device_preset_bar(track_id, effect, accent, selector_w)
            })),
            advanced: Some(advanced),
            scope: None,
        }
    }

    fn compressor_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::compressor_device::CompressorView {
            track_id,
            effect,
            accent,
            panel: self.compressor_devices.panel(effect.id),
            entry: self.param_entry.as_ref(),
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    fn reverb_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::reverb_device::ReverbView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            bpm: self.state.transport.bpm,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    fn phaser_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::phaser_device::PhaserView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            bpm: self.state.transport.bpm,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    fn auto_pan_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::auto_pan_device::AutoPanView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            bpm: self.state.transport.bpm,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    fn parametric_eq_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let panel = self.card_panels.panel(effect.id);
        let entry = self.param_entry.as_ref();
        let spectrum = self.eq_devices.spectrum_for(effect.id);
        let eq = self.eq_devices.panel(effect.id);
        DeviceBody {
            content: iced::widget::responsive(move |size| {
                crate::widgets::parametric_eq_device::ParametricEqView {
                    track_id,
                    effect,
                    accent,
                    panel,
                    entry,
                    eq,
                    spectrum,
                }
                .view(size)
            })
            .into(),
            width,
            padding: iced::Padding::ZERO,
            preset: Some(Box::new(move |selector_w| {
                self.view_device_preset_bar(track_id, effect, accent, selector_w)
            })),
            advanced: None,
            scope: Some(crate::widgets::device_chrome::scope(
                effect.id,
                self.scope == Some(effect.id),
                accent,
            )),
        }
    }

    fn duck_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::duck_device::DuckView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            bpm: self.state.transport.bpm,
        };
        let mut body = self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        );
        body.scope = Some(crate::widgets::device_chrome::scope(
            effect.id,
            self.scope == Some(effect.id),
            accent,
        ));
        body
    }

    fn delay_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::delay_device::DelayView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            bpm: self.state.transport.bpm,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    fn limiter_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let now = std::time::Instant::now();
        let view = move || crate::widgets::limiter_device::LimiterView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            now,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    fn maximizer_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let now = std::time::Instant::now();
        let view = move || crate::widgets::maximizer_device::MaximizerView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            now,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    fn spyglass_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let now = std::time::Instant::now();
        let view = move || crate::widgets::spyglass_device::SpyglassView {
            now,
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
        };
        DeviceBody {
            content: iced::widget::responsive(move |size| view().view(size)).into(),
            width,
            padding: iced::Padding::ZERO,
            preset: Some(Box::new(move |selector_w| {
                self.view_device_preset_bar(track_id, effect, accent, selector_w)
            })),
            advanced: None,
            scope: None,
        }
    }

    fn multiband_dynamics_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let now = std::time::Instant::now();
        let view = move || crate::widgets::multiband_dynamics_device::MultibandDynamicsView {
            track_id,
            effect,
            accent,
            panel: self.multiband_panels.panel(effect.id),
            now,
        };
        DeviceBody {
            content: iced::widget::responsive(move |size| view().view(size)).into(),
            width,
            padding: iced::Padding::ZERO,
            preset: Some(Box::new(move |selector_w| {
                self.view_device_preset_bar(track_id, effect, accent, selector_w)
            })),
            advanced: None,
            scope: Some(crate::widgets::device_chrome::scope(
                effect.id,
                self.scope == Some(effect.id),
                accent,
            )),
        }
    }

    fn echo_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::echo_device::EchoView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            bpm: self.state.transport.bpm,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    fn saturator_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::saturator_device::SaturatorView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    fn bitcrush_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::bitcrush_device::BitcrushView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            host_rate: self.state.transport.sample_rate,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    fn drive_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::drive_device::DriveView {
            track_id,
            effect,
            accent,
            panel: self.card_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    fn gate_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::gate_device::GateView {
            track_id,
            effect,
            accent,
            panel: self.gate_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    fn filter_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::filter_device::FilterView {
            track_id,
            effect,
            accent,
            panel: self.filter_panels.panel(effect.id),
            entry: self.param_entry.as_ref(),
            sample_rate: self.state.transport.sample_rate as f32,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    fn eq_device_body<'a>(
        &'a self,
        track_id: TrackId,
        effect: &'a crate::state::UiEffect,
        accent: Color,
        width: f32,
    ) -> DeviceBody<'a> {
        let view = move || crate::widgets::eq_device::EqView {
            track_id,
            effect,
            accent,
            panel: self.eq_devices.panel(effect.id),
            entry: self.param_entry.as_ref(),
            spectrum: self.eq_devices.spectrum_for(effect.id),
            sample_rate: self.state.transport.sample_rate as f32,
        };
        self.native_device_body(
            track_id,
            effect,
            accent,
            width,
            view().advanced_switch(),
            move |size| view().view(size),
        )
    }

    /// Device card for an external plugin instrument.
    pub(super) fn view_plugin_instrument_device<'a>(
        &'a self,
        track_id: TrackId,
        track: &'a UiTrack,
        track_color: Color,
    ) -> Element<'a, Message> {
        crate::widgets::device_chrome::plugin_instrument_card(
            track_id,
            track.plugin_instrument_name.as_deref().unwrap_or("Plugin"),
            track
                .plugin_instrument_ref
                .as_ref()
                .map(|device| device.format.as_str()),
            track.has_plugin_instrument_gui,
            crate::domains::device_latency::latency_label(
                track.instrument_latency_samples,
                self.state.transport.sample_rate,
            ),
            track_color,
        )
    }

    /// Placeholder card for MIDI tracks with no instrument attached.
    pub(super) fn view_add_instrument_placeholder(&self) -> Element<'_, Message> {
        let header = crate::widgets::device_chrome::Header::new(
            "No Instrument",
            th::text_muted(),
            "Right-click the device panel to add an instrument".into(),
        );
        let body = container(text("Right-click to add").size(9).color(th::text_muted()))
            .padding([8, 12])
            .width(Length::Fill);
        crate::widgets::device_chrome::shell(header, body, PLACEHOLDER_W)
    }
}

/// How to add a device to a channel. Instruments are only offered where
/// the add menu has its Instruments tab.
fn add_hint(is_midi: bool) -> &'static str {
    if is_midi {
        "Right-click to add an instrument or effect"
    } else {
        "Right-click to add an effect"
    }
}

/// The width each of `shares` flexible cards gets in a section `available`
/// wide, beside `cards` cards in all whose fixed ones take `used`, and the
/// chain's end room.
fn flexible_share(available: f32, used: f32, cards: usize, shares: usize) -> f32 {
    let spacing = CHAIN_SPACING * cards as f32;
    (available - used - spacing - CHAIN_END_ROOM) / shares as f32
}

#[cfg(test)]
mod width_tests {
    use super::{
        add_hint, flexible_share, Flexible, NativeInstrument, CHAIN_END_ROOM, CHAIN_SPACING,
    };
    use crate::widgets::device_chrome::CardWidths;

    const EFFECTS: [(Flexible, CardWidths); 19] = [
        (Flexible::Gain, crate::widgets::gain_device::WIDTHS),
        (Flexible::Eq, crate::widgets::eq_device::WIDTHS),
        (
            Flexible::Compressor,
            crate::widgets::compressor_device::WIDTHS,
        ),
        (Flexible::Limiter, crate::widgets::limiter_device::WIDTHS),
        (
            Flexible::Maximizer,
            crate::widgets::maximizer_device::WIDTHS,
        ),
        (Flexible::Spyglass, crate::widgets::spyglass_device::WIDTHS),
        (Flexible::Filter, crate::widgets::filter_device::WIDTHS),
        (Flexible::Gate, crate::widgets::gate_device::WIDTHS),
        (Flexible::Drive, crate::widgets::drive_device::WIDTHS),
        (
            Flexible::Saturator,
            crate::widgets::saturator_device::WIDTHS,
        ),
        (Flexible::Bitcrush, crate::widgets::bitcrush_device::WIDTHS),
        (Flexible::Delay, crate::widgets::delay_device::WIDTHS),
        (Flexible::Echo, crate::widgets::echo_device::WIDTHS),
        (Flexible::Reverb, crate::widgets::reverb_device::WIDTHS),
        (Flexible::Phaser, crate::widgets::phaser_device::WIDTHS),
        (Flexible::AutoPan, crate::widgets::auto_pan_device::WIDTHS),
        (Flexible::Duck, crate::widgets::duck_device::WIDTHS),
        (
            Flexible::MultibandDynamics,
            crate::widgets::multiband_dynamics_device::WIDTHS,
        ),
        (
            Flexible::ParametricEq,
            crate::widgets::parametric_eq_device::WIDTHS,
        ),
    ];

    const INSTRUMENTS: [(NativeInstrument, CardWidths); 5] = [
        (
            NativeInstrument::Synth,
            crate::widgets::synth_device::WIDTHS,
        ),
        (
            NativeInstrument::Sampler,
            crate::widgets::sampler_device::WIDTHS,
        ),
        (
            NativeInstrument::DrumRack,
            crate::widgets::drum_rack_device::WIDTHS,
        ),
        (
            NativeInstrument::Wavetable,
            crate::widgets::instrument_bands::WIDTHS,
        ),
        (
            NativeInstrument::Fm,
            crate::widgets::instrument_bands::WIDTHS,
        ),
    ];

    /// A device's name, its width for a share of a section, and its table.
    type Device = (String, Box<dyn Fn(f32, f32) -> f32>, CardWidths);

    fn every_device() -> Vec<Device> {
        let mut all: Vec<Device> = Vec::new();
        for (kind, widths) in EFFECTS {
            all.push((
                format!("{kind:?}"),
                Box::new(move |s, a| kind.card_width(s, a)),
                widths,
            ));
        }
        for (kind, widths) in INSTRUMENTS {
            all.push((
                format!("{kind:?}"),
                Box::new(move |s, a| kind.card_width(s, a)),
                widths,
            ));
        }
        all
    }

    #[test]
    fn every_device_header_fits_its_narrowest_card() {
        use crate::widgets::device_chrome::{header_min_w, MOST_ACTIONS};
        // The devices that send their scope out carry one button more.
        let with_scope = ["Duck", "MultibandDynamics", "ParametricEq"];
        for (name, _, widths) in every_device() {
            let most = if with_scope.contains(&name.as_str()) {
                crate::widgets::device_chrome::MOST_ACTIONS_WITH_SCOPE
            } else {
                MOST_ACTIONS
            };
            assert!(
                widths.compact >= header_min_w(most),
                "{name}: {} under {}",
                widths.compact,
                header_min_w(most)
            );
        }
    }

    #[test]
    fn a_crowded_chain_keeps_every_device_expanded_and_scrolls() {
        for (name, width, widths) in every_device() {
            assert!(
                width(100.0, 1_900.0) >= widths.expanded,
                "{name}: {} under {}",
                width(100.0, 1_900.0),
                widths.expanded
            );
        }
    }

    #[test]
    fn a_full_chain_leaves_room_after_its_last_card_to_right_click() {
        let fixed = 200.0;
        let share = flexible_share(1_000.0, fixed, 3, 2);
        let cards_end = fixed + 2.0 * share + 2.0 * CHAIN_SPACING;
        assert_eq!(1_000.0 - cards_end, CHAIN_SPACING + CHAIN_END_ROOM);
    }

    #[test]
    fn the_end_hint_offers_instruments_only_where_the_add_menu_does() {
        assert_eq!(add_hint(true), "Right-click to add an instrument or effect");
        assert_eq!(add_hint(false), "Right-click to add an effect");
    }

    #[test]
    fn a_roomy_chain_still_lets_every_device_grow_to_its_maximum() {
        for (name, width, widths) in every_device() {
            assert_eq!(width(5_000.0, 5_000.0), widths.max, "{name}");
        }
    }
}
