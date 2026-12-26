//! The native Plucked String card on the visible device chain: one knob
//! column per parameter, like the simple built-in effects.

use foniq_core::id::TrackId;
use iced::{Color, Element};

use crate::message::Message;
use crate::state::UiTrack;
use crate::widgets::analog_drums_device::AnalogDrumsView;
use crate::widgets::granular_device::GranularView;
use crate::widgets::hybrid_device::HybridView;
use crate::widgets::mallets_device::MalletsView;
use crate::widgets::plucked_device::PluckedView;

use super::*;

impl App {
    /// The Plucked String card at `width`.
    pub(super) fn analog_drums_card<'a>(
        &'a self,
        track_id: TrackId,
        track: &'a UiTrack,
        accent: Color,
        width: f32,
    ) -> Element<'a, Message> {
        self.tabbed_instrument_card(
            "Analog Drums",
            track_id,
            track,
            accent,
            width,
            move |device, panel, entry, size| {
                AnalogDrumsView {
                    panel: panel.clone(),
                    track_id,
                    device,
                    accent,
                    entry,
                }
                .view(size)
            },
        )
    }

    /// The Mallets card at `width`.
    pub(super) fn mallets_card<'a>(
        &'a self,
        track_id: TrackId,
        track: &'a UiTrack,
        accent: Color,
        width: f32,
    ) -> Element<'a, Message> {
        self.tabbed_instrument_card(
            "Mallets",
            track_id,
            track,
            accent,
            width,
            move |device, _panel, entry, size| {
                MalletsView {
                    track_id,
                    device,
                    accent,
                    entry,
                }
                .view(size)
            },
        )
    }

    /// The Hybrid Synth card at `width`.
    pub(super) fn hybrid_card<'a>(
        &'a self,
        track_id: TrackId,
        track: &'a UiTrack,
        accent: Color,
        width: f32,
    ) -> Element<'a, Message> {
        self.tabbed_instrument_card(
            "Hybrid Synth",
            track_id,
            track,
            accent,
            width,
            move |device, panel, entry, size| {
                HybridView {
                    imported: track
                        .sample_audio
                        .as_ref()
                        .and_then(|audio| audio.channels.first())
                        .map(Vec::as_slice),
                    table_name: track.sample_name.as_deref(),
                    track_id,
                    device,
                    accent,
                    panel: panel.clone(),
                    entry,
                }
                .view(size)
            },
        )
    }

    /// The Granular Synth card at `width`.
    pub(super) fn granular_card<'a>(
        &'a self,
        track_id: TrackId,
        track: &'a UiTrack,
        accent: Color,
        width: f32,
    ) -> Element<'a, Message> {
        self.tabbed_instrument_card(
            "Granular Synth",
            track_id,
            track,
            accent,
            width,
            move |device, panel, entry, size| {
                GranularView {
                    // Only the metered channel reports its grains.
                    heads: if self.device_meters.channel == Some(track_id) {
                        self.device_meters.playheads
                    } else {
                        Default::default()
                    },
                    track_id,
                    device,
                    accent,
                    panel: panel.clone(),
                    entry,
                }
                .view(size)
            },
        )
    }

    pub(super) fn plucked_card<'a>(
        &'a self,
        track_id: TrackId,
        track: &'a UiTrack,
        accent: Color,
        width: f32,
    ) -> Element<'a, Message> {
        self.tabbed_instrument_card(
            "Plucked String",
            track_id,
            track,
            accent,
            width,
            move |device, _panel, entry, size| {
                PluckedView {
                    track_id,
                    device,
                    accent,
                    entry,
                    sample_rate: self.state.transport.sample_rate,
                }
                .view(size)
            },
        )
    }
}
