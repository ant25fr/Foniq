//! Every parameter of every built-in device, turned one wheel notch and read
//! back from the device itself.

use foniq_core::device_preset::DevicePresetKind;
use foniq_core::effect::{EffectType, ParamDescriptor};
use foniq_core::midi::InstrumentKind;

use super::{wheel_format, ParamFormat};

const RATE: u32 = 48_000;

/// The notches that left the reading as it was, as one line each.
fn dead_notches(
    kind: DevicePresetKind,
    name: &str,
    descriptors: &[ParamDescriptor],
    mut apply: impl FnMut(usize, f32) -> f32,
) -> Vec<String> {
    let mut dead = Vec::new();
    for (index, descriptor) in descriptors.iter().enumerate() {
        let format = wheel_format(kind, index, descriptor, Some(RATE));
        // A sample-rate divider reads in kilohertz, two of which round to
        // the same figure; the number typed for it tells them apart.
        let reading = |value| match format {
            ParamFormat::RateDivider { .. } => format.edit_text(value),
            _ => format.format(value),
        };
        let (min, max) = (descriptor.min, descriptor.max);
        for (start, direction) in [(min, 1.0), (descriptor.default, 1.0), (max, -1.0)] {
            let before = apply(index, start);
            let direction = if before >= max { -1.0 } else { direction };
            let turned = format.wheel(before, min, max, direction, false);
            let after = apply(index, turned);
            if reading(after) == reading(before) {
                dead.push(format!(
                    "{name} / {} [{index}] {min}..{max} {format:?}: {before} -> {turned} reads {}",
                    descriptor.name,
                    reading(after)
                ));
                break;
            }
        }
        apply(index, descriptor.default);
    }
    dead
}

#[test]
fn a_notch_changes_what_every_instrument_parameter_reads() {
    let mut dead = Vec::new();
    for &kind in InstrumentKind::all() {
        let mut device = foniq_instruments::create_instrument(kind, RATE as f32);
        dead.extend(dead_notches(
            DevicePresetKind::Instrument(kind),
            &format!("{kind:?}"),
            foniq_instruments::descriptors_for(kind),
            |index, value| {
                device.set_param(index, value);
                device.get_param(index)
            },
        ));
    }
    assert!(dead.is_empty(), "{}", dead.join("\n"));
}

#[test]
fn a_notch_changes_what_every_effect_parameter_reads() {
    let mut dead = Vec::new();
    for &effect in EffectType::all() {
        let mut device = foniq_dsp::factory::create_effect(effect, RATE as f32);
        dead.extend(dead_notches(
            DevicePresetKind::Effect(effect),
            &format!("{effect:?}"),
            crate::domains::rack::descriptors(effect),
            |index, value| {
                device.set_param(index, value);
                device.get_param(index)
            },
        ));
    }
    assert!(dead.is_empty(), "{}", dead.join("\n"));
}
