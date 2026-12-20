//! Drum rack device tests.

use super::*;

#[test]
fn the_pads_fit_and_a_side_by_side_sampler_keeps_its_narrowest_width() {
    for width in [
        COMPACT_W,
        SIDE_BY_SIDE_W - 1.0,
        SIDE_BY_SIDE_W,
        900.0,
        MAX_W,
    ] {
        for height in (MINIMUM_BODY_H as usize..=520)
            .step_by(2)
            .map(|height| height as f32)
        {
            let layout = arrange(Size::new(width, height));
            let context = format!("{width}x{height}: {layout:?}");
            let tabs = if layout.side_by_side {
                0.0
            } else {
                TABS_H + 1.0
            };
            let rows = layout.rows as f32;
            let pads = if layout.short {
                SHORT_HEADER_H + 1.0 + SHORT_PAD_V * 2.0
            } else if layout.rail {
                tabs + PAD * 2.0
            } else {
                tabs + PAD * 2.0 + KIT_ROW_H + BANK_ROW_H + GAP * 2.0
            } + layout.pad_h * rows
                + GAP * (rows - 1.0);
            assert!(pads <= height + 0.01, "{context}");
            assert!(
                layout.grid_w >= GRID_MIN_W.min(width - PAD * 2.0),
                "{context}"
            );
            if layout.side_by_side {
                assert!(layout.sampler.width >= SAMPLER_MIN_W - 0.01, "{context}");
            }
            assert_eq!(DRUM_RACK_BANK_SIZE % layout.rows, 0, "{context}");
        }
    }
}

/// The body the card gets in the 180 px minimum detail panel, measured
/// in the app.
const MINIMUM_BODY_H: f32 = 68.0;
/// A pad still showing a name.
const USABLE_PAD_H: f32 = 14.0;
/// The Sampler's sample line.
const USABLE_SAMPLER_H: f32 = 24.0;

#[test]
fn every_panel_height_keeps_usable_pads_and_sampler() {
    for width in [COMPACT_W, 460.0, SIDE_BY_SIDE_W, 900.0, MAX_W] {
        for height in (MINIMUM_BODY_H as usize..=520).step_by(2).map(|h| h as f32) {
            let layout = arrange(Size::new(width, height));
            let context = format!("{width}x{height}: {layout:?}");
            assert!(layout.pad_h >= USABLE_PAD_H, "{context}");
            assert!(layout.sampler.height >= USABLE_SAMPLER_H, "{context}");
        }
    }
}

#[test]
fn a_short_pads_tab_moves_the_kit_and_banks_beside_the_grid() {
    let short = arrange(Size::new(460.0, 230.0));
    assert!(!short.side_by_side && short.rail, "{short:?}");
    assert!(short.grid_w >= GRID_MIN_W, "{short:?}");
    let stacked = (230.0 - TABS_H - 1.0 - PAD * 2.0 - KIT_ROW_H - BANK_ROW_H - GAP * 5.0) / 4.0;
    assert!(short.pad_h > stacked + 10.0, "{short:?}");
    let tall = arrange(Size::new(460.0, 420.0));
    assert!(!tall.rail, "{tall:?}");
}

#[test]
fn the_minimum_panel_shows_two_rows_of_pads_and_the_default_the_full_card() {
    for width in [COMPACT_W, 460.0, SIDE_BY_SIDE_W] {
        let minimum = arrange(Size::new(width, MINIMUM_BODY_H));
        assert!(minimum.short && minimum.rows == 2, "{width}: {minimum:?}");
        // The default 280 px panel's body keeps the strip and the grid.
        let default = arrange(Size::new(width, 168.0));
        assert!(!default.short && default.rows == 4, "{width}: {default:?}");
    }
    assert!(arrange(Size::new(SIDE_BY_SIDE_W, 168.0)).side_by_side);
}

#[test]
fn a_bank_names_its_notes() {
    assert_eq!(first_and_last(0), "C2 to D#3");
    assert_eq!(first_and_last(3), "C6 to D#7");
}
