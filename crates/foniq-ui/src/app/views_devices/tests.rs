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
            crate::widgets::device_chrome::MOST_ACTIONS + 1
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
