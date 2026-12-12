//! Native Multiband Dynamics body: the per-band reduction scope above the
//! knob rows, which wrap to as many rows as the card is wide.

use std::time::{Duration, Instant};

use foniq_core::id::TrackId;
use iced::widget::{canvas, column, container, row};
use iced::{Color, Element, Length, Size};

use crate::domains::device_levels::ReadingHistory;
use crate::domains::multiband_dynamics::{MultibandPanelState, MultibandReading};
use crate::message::Message;
use crate::state::UiEffect;
use crate::theme as th;
use crate::widgets::effect_knob::{param_column, EffectKnobWidget};
use crate::widgets::multiband_dynamics_display::BandScope;
use crate::widgets::multiband_spectrum_display::SpectrumScope as MbSpectrumScope;

const PAD: f32 = 10.0;
/// One knob column's width, as the shared knob column draws it, and the gap
/// between two.
const KNOB_COL_W: f32 = crate::widgets::effect_knob::PARAM_COLUMN_WIDTH;
const KNOB_GAP: f32 = 6.0;
/// One knob row's height, matching the shared device layout.
const KNOB_ROW_H: f32 = crate::widgets::device_layout::KNOB_ROW_H;
/// The scope's smallest and largest height, so it follows the rack's
/// height like the other DSPs' plots.
const SCOPE_MIN_H: f32 = 64.0;
const SCOPE_MAX_H: f32 = 420.0;
/// From this scope height, the reduction over time shows under the spectrum.
const HISTORY_SPLIT_H: f32 = 150.0;
/// How far back the scope reaches.
const SCOPE_SPAN: Duration = Duration::from_secs(8);

pub const COMPACT_W: f32 = 420.0;
/// Two rows of knobs under the scope.
pub const MEDIUM_W: f32 = 640.0;
/// Three rows of knobs under the scope.
pub const FULL_W: f32 = 960.0;
pub const MAX_W: f32 = 1_200.0;

/// The widths this card lays itself out for.
pub const WIDTHS: crate::widgets::device_chrome::CardWidths =
    crate::widgets::device_chrome::CardWidths {
        compact: COMPACT_W,
        medium: MEDIUM_W,
        expanded: FULL_W,
        max: MAX_W,
    };

pub struct MultibandDynamicsView<'a> {
    pub track_id: TrackId,
    pub effect: &'a UiEffect,
    pub accent: Color,
    pub panel: &'a MultibandPanelState,
    pub now: Instant,
}

/// Knob columns that fit a card `width` wide.
fn knobs_per_row(width: f32) -> usize {
    (((width - PAD * 2.0 + KNOB_GAP) / (KNOB_COL_W + KNOB_GAP)).floor() as usize).max(1)
}

impl<'a> MultibandDynamicsView<'a> {
    /// The spectrum scope over, when there is height for both, the reduction
    /// over time: all of `height`. Also what is sent over the arrangement.
    pub fn scope(&self, height: f32) -> Element<'a, Message> {
        let (spectrum_h, history_h) = if height >= HISTORY_SPLIT_H {
            let spectrum = (height * 0.62).round();
            (spectrum, height - spectrum - 6.0)
        } else {
            (height, 0.0)
        };
        let edit = Some((self.track_id, self.effect.id));
        let spectrum = container(
            canvas(MbSpectrumScope {
                edit,
                params: &self.effect.params,
                spectra: self.panel.band_spectra.as_ref(),
                reduction_db: self.panel.band_reduction_db,
                bypass: self.effect.bypass,
                accent: self.accent,
            })
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fixed(spectrum_h.max(0.0)));
        let history = container(
            canvas(BandScope {
                track_id: self.track_id,
                effect_id: self.effect.id,
                params: &self.effect.params,
                history: &self.panel.bands,
                now: self.now,
                span: SCOPE_SPAN,
                bypass: self.effect.bypass,
                accent: self.accent,
            })
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fixed(history_h.max(0.0)));
        let mut scope = column![spectrum].spacing(6).width(Length::Fill);
        if history_h > 0.0 {
            scope = scope.push(history);
        }
        scope.into()
    }

    pub fn view(&self, size: Size) -> Element<'a, Message> {
        let knob_color = if self.effect.bypass {
            th::text_muted()
        } else {
            self.accent
        };

        // Knobs wrap to as many rows as fit the card's width.
        let per_row = knobs_per_row(size.width);
        let row_count = self.effect.descriptors.len().div_ceil(per_row);
        let knobs_h = row_count as f32 * KNOB_ROW_H + (row_count.saturating_sub(1)) as f32 * 6.0;
        // The scope takes whatever height the rack leaves above the knobs,
        // like the other DSPs' plots.
        let scope_h = (size.height - PAD * 2.0 - 8.0 - knobs_h)
            .clamp(SCOPE_MIN_H, SCOPE_MAX_H)
            .max(0.0);
        let scope = self.scope(scope_h);

        let mut knob_rows = column![].spacing(KNOB_GAP);
        for (chunk_index, chunk) in self.effect.descriptors.chunks(per_row).enumerate() {
            let offset = chunk_index * per_row;
            let mut knob_row = row![].spacing(KNOB_GAP);
            for (i, descriptor) in chunk.iter().enumerate() {
                let index = offset + i;
                let value = self
                    .effect
                    .params
                    .get(index)
                    .copied()
                    .unwrap_or(descriptor.default);
                let knob = EffectKnobWidget::new(
                    self.track_id,
                    self.effect.id,
                    index,
                    value,
                    descriptor.min,
                    descriptor.max,
                    descriptor.default,
                    knob_color,
                )
                .with_format(crate::domains::param_entry::wheel_format(
                    foniq_core::device_preset::DevicePresetKind::Effect(self.effect.effect_type),
                    index,
                    descriptor,
                    None,
                ));
                knob_row = knob_row.push(param_column(
                    knob,
                    descriptor.name.to_string(),
                    crate::widgets::effect_knob::format_value(value, descriptor.unit),
                ));
            }
            knob_rows = knob_rows.push(knob_row);
        }

        container(
            column![scope, knob_rows]
                .spacing(8)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .padding(PAD)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .into()
    }
}

/// Keep the history type nameable for the view's scope borrow.
pub type BandHistory = ReadingHistory<MultibandReading>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wide_cards_put_every_knob_on_one_row() {
        let count = foniq_dsp::multiband_dynamics::MULTIBAND_DYNAMICS_PARAMS.len();
        assert!(knobs_per_row(FULL_W) >= count);
        assert!(knobs_per_row(MAX_W) >= count);
        // The narrow cards still wrap rather than clip.
        assert!(knobs_per_row(COMPACT_W) < count);
        assert!(knobs_per_row(1.0) >= 1);
    }

    #[test]
    fn widths_grow_with_the_knob_rows() {
        const { assert!(COMPACT_W < MEDIUM_W && MEDIUM_W < FULL_W && FULL_W < MAX_W) };
        const { assert!(SCOPE_MIN_H < SCOPE_MAX_H) };
        assert!(SCOPE_SPAN <= crate::domains::multiband_dynamics::MULTIBAND_HISTORY);
    }
}
