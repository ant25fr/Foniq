//! The names of the choices and switches of an effect held in a rack, which
//! draws every parameter as a knob: each reads as its own card names it,
//! never as the number it is stored as.

use foniq_core::device_preset::DevicePresetKind;
use foniq_core::effect::{EffectType as E, ParamDescriptor};

use crate::domains::param_entry::{wheel_format, ParamFormat};
use crate::domains::{auto_pan, bitcrush, delay, drive, echo, filter, phaser, reverb};

const SWITCH: &[&str] = &["Off", "On"];
const TIMING: &[&str] = &["Free", "Sync"];
const PING_PONG: &[&str] = &["Stereo", "Ping-pong"];
const BELL: &[&str] = &["Shelf", "Bell"];

/// How a rack reads, steps and takes a typed value for a parameter.
pub fn rack_format(effect: E, index: usize, descriptor: &ParamDescriptor) -> ParamFormat {
    match choice_names(effect, descriptor.name) {
        Some(names) => ParamFormat::Names(names),
        None => wheel_format(DevicePresetKind::Effect(effect), index, descriptor, None),
    }
}

/// The names a choice reads as, for those `param_format` does not name.
fn choice_names(effect: E, name: &str) -> Option<&'static [&'static str]> {
    Some(match (effect, name) {
        (E::Gain, "L Polarity" | "R Polarity") => &["Normal", "Inverted"],
        (E::Filter, "Type") => &filter::MODE_NAMES,
        (E::Filter, "Slope") => &["12 dB", "24 dB"],
        (E::Filter, "Mod Source") => &filter::SOURCE_NAMES,
        (E::Filter, "Sync") => &filter::SYNC_NAMES,
        (E::Eq, "LF Bell" | "HF Bell") => BELL,
        (E::Eq, "Audition") => &["Off", "LF", "LMF", "HMF", "HF"],
        (E::Eq, _) if name.ends_with(" Enabled") => SWITCH,
        // Band parameters are named "B3 Type" and so on.
        (E::ParametricEq, _) => match name.split_once(' ')?.1 {
            "On" | "Spectral" => SWITCH,
            "Type" => &foniq_dsp::parametric_eq::KINDS,
            "Channel" => &foniq_dsp::parametric_eq::CHANNELS,
            "Mode" => &foniq_dsp::parametric_eq::MODES,
            _ => return None,
        },
        (
            E::Compressor,
            "Detector HP" | "Detector LP" | "Auto Release" | "Stereo Link" | "Detector Listen"
            | "Range Enabled",
        ) => SWITCH,
        (E::Compressor, "Detector Mode") => &["Peak", "RMS"],
        (E::Gate, "Detector HP" | "Detector LP" | "Detector Listen" | "Range Enabled") => SWITCH,
        (E::Gate, "Mode") => &["Gate", "Expand"],
        (E::Limiter, "Quality") => &["1x", "4x"],
        (E::Limiter, "True Peak") => SWITCH,
        (E::DeEsser, "Listen") => SWITCH,
        (E::Drive, "Character") => &drive::CHARACTER_NAMES,
        (E::Drive, "Oversampling") => &drive::QUALITY_NAMES,
        (E::Drive, "Pre Filter" | "Post Filter") => SWITCH,
        (E::Saturator, "Auto Gain" | "DC Removal") => SWITCH,
        (E::Bitcrush, "Rounding") => &bitcrush::ROUNDING_NAMES,
        (E::Bitcrush, "Dither" | "Post LP Enabled") => SWITCH,
        (E::Delay, "Sync") => TIMING,
        (E::Delay, "Left Division" | "Right Division") => &delay::DIVISION_NAMES,
        (E::Delay, "Left Modifier" | "Right Modifier") => &delay::MODIFIER_NAMES,
        (E::Delay, "Routing") => PING_PONG,
        (E::Delay, "L/R Link" | "Feedback HP Enabled" | "Feedback LP Enabled") => SWITCH,
        (E::Delay, "Time Change") => &["Fade", "Glide"],
        (E::Echo, "Sync") => TIMING,
        (E::Echo, "Mode") => PING_PONG,
        (E::Echo, "Tape Character") => &echo::STYLE_NAMES,
        (E::Reverb, "Pre-delay Sync") => &reverb::PREDELAY_SYNC_NAMES,
        (E::Reverb, "Freeze") => SWITCH,
        (E::Convolution, "Reverse") => SWITCH,
        (E::Phaser, "Stages") => &["2", "4", "6", "8", "12"],
        (E::Phaser, "FB Polarity") => &phaser::POLARITY_NAMES,
        (E::Phaser, "LFO Shape") => &phaser::SHAPE_NAMES,
        (E::Phaser, "Sync") => &phaser::SYNC_NAMES,
        (E::AutoPan, "Mode") => &auto_pan::MODE_NAMES,
        (E::AutoPan, "Shape") => &auto_pan::SHAPE_NAMES,
        (E::AutoPan, "Retrigger") => &auto_pan::RETRIGGER_NAMES,
        (E::AutoPan | E::Tremolo, "Sync") => &auto_pan::SYNC_NAMES,
        (E::KeyFinder, "Profile") => &foniq_dsp::key_finder::PROFILE_NAMES,
        (E::KeyFinder, "Auto Tune") => SWITCH,
        (E::KeyMatch, "Mode") => &foniq_dsp::key_match::MODE_NAMES,
        (E::KeyMatch, "Key") => &foniq_dsp::key_finder::NOTE_NAMES,
        (E::KeyMatch, "Scale") => &foniq_dsp::key_match::SCALE_NAMES,
        (E::Distortion, "Type") => &foniq_dsp::distortion::TYPE_NAMES,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_of_a_rack_effect_has_a_name_for_each_of_its_values() {
        let held = E::all()
            .iter()
            .copied()
            .filter(|effect| !matches!(effect, E::Rack | E::Grid));
        for effect in held {
            let descriptors = crate::domains::rack::descriptors(effect);
            for (index, descriptor) in descriptors.iter().enumerate() {
                let shown = format!("{effect:?} {}", descriptor.name);
                match rack_format(effect, index, descriptor) {
                    // A whole step with no name would read as a number.
                    ParamFormat::Stepped(_) => panic!("{shown} has no names"),
                    ParamFormat::Names(names) => {
                        assert_eq!(descriptor.min, 0.0, "{shown}");
                        assert_eq!(names.len(), descriptor.max as usize + 1, "{shown}");
                    }
                    _ => {}
                }
            }
        }
    }

    #[test]
    fn a_rack_names_the_space_the_cabinet_and_the_carrier() {
        for (effect, name, value, read) in [
            (E::Convolution, "Space", 0.0, "Room"),
            (E::Cabinet, "Cabinet", 1.0, foniq_dsp::cabinet::MODELS[1]),
            (E::Vocoder, "Carrier", 2.0, "Sidechain"),
        ] {
            let descriptors = crate::domains::rack::descriptors(effect);
            let (index, descriptor) = descriptors
                .iter()
                .enumerate()
                .find(|(_, d)| d.name == name)
                .unwrap();
            assert_eq!(
                rack_format(effect, index, descriptor).format(value),
                read,
                "{effect:?}"
            );
        }
    }

    #[test]
    fn a_delay_in_a_rack_reads_its_routing_by_name() {
        let descriptors = crate::domains::rack::descriptors(E::Delay);
        let (index, routing) = descriptors
            .iter()
            .enumerate()
            .find(|(_, d)| d.name == "Routing")
            .unwrap();
        assert_eq!(
            rack_format(E::Delay, index, routing).format(1.0),
            "Ping-pong"
        );
    }
}

#[cfg(test)]
mod whole_tests {
    use super::*;
    use crate::domains::param_entry::{wheel_format, ParamFormat};
    use foniq_core::midi::InstrumentKind as I;

    /// Voices and octaves move in whole steps: a fraction stored in the
    /// project would be refused when saved in a preset and loaded back.
    #[test]
    fn voices_and_octaves_step_whole_on_every_instrument() {
        for kind in [
            I::PluckedString,
            I::Mallets,
            I::HybridSynth,
            I::GranularSynth,
        ] {
            for (index, descriptor) in foniq_instruments::descriptors_for(kind).iter().enumerate() {
                if !matches!(descriptor.name, "Voices" | "Octave") {
                    continue;
                }
                let format =
                    wheel_format(DevicePresetKind::Instrument(kind), index, descriptor, None);
                assert!(
                    matches!(format, ParamFormat::Stepped(_)),
                    "{kind:?} {}",
                    descriptor.name
                );
            }
        }
    }
}
