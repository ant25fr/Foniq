//! Factory presets of the built-in instruments.

use super::*;

pub(super) fn sampler_factory_presets() -> Vec<DevicePreset> {
    use foniq_instruments::sampler::filter_type;
    use foniq_instruments::synth::{lfo_shape, lfo_target};
    let presets: [(&str, &[(&str, f32)]); 9] = [
        ("Init", &[]),
        (
            "Warm Rhodes",
            &[
                ("attack", 0.012),
                ("decay", 0.18),
                ("sustain", 0.5),
                ("release", 1.2),
                ("volume", 0.7),
                ("filter_type", filter_type::LP24 as f32),
                ("cutoff", 3_200.0),
                ("filter_env", 1.5),
                ("filter_decay", 0.4),
                ("velocity_amount", 0.7),
            ],
        ),
        (
            "Pluck",
            &[
                ("decay", 0.25),
                ("sustain", 0.0),
                ("release", 0.15),
                ("filter_type", filter_type::LP12 as f32),
                ("cutoff", 900.0),
                ("resonance", 1.5),
                ("filter_env", 3.0),
                ("filter_decay", 0.15),
            ],
        ),
        (
            "Looped Pad",
            &[
                ("loop", 1.0),
                ("crossfade", 40.0),
                ("attack", 0.4),
                ("release", 2.0),
                ("filter_type", filter_type::LP12 as f32),
                ("cutoff", 2_500.0),
                ("lfo_rate", 0.3),
                ("lfo_amount", 0.15),
            ],
        ),
        (
            "Reverse Swell",
            &[("reverse", 1.0), ("attack", 1.0), ("release", 0.4)],
        ),
        (
            "One-shot Hit",
            &[
                ("one_shot", 1.0),
                ("release", 0.05),
                ("velocity_amount", 0.6),
            ],
        ),
        (
            "Lo-Fi",
            &[
                ("filter_type", filter_type::LP12 as f32),
                ("cutoff", 2_200.0),
                ("resonance", 1.2),
                ("fine", -15.0),
                ("lfo_target", lfo_target::PITCH as f32),
                ("lfo_rate", 0.7),
                ("lfo_amount", 0.008),
            ],
        ),
        (
            "Wobble",
            &[
                ("loop", 1.0),
                ("crossfade", 20.0),
                ("filter_type", filter_type::LP24 as f32),
                ("cutoff", 400.0),
                ("resonance", 3.0),
                ("lfo_rate", 3.0),
                ("lfo_amount", 0.6),
            ],
        ),
        (
            "Tremolo",
            &[
                ("lfo_shape", lfo_shape::TRIANGLE as f32),
                ("lfo_target", lfo_target::VOLUME as f32),
                ("lfo_rate", 5.0),
                ("lfo_amount", 0.5),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Instrument(InstrumentKind::Sampler),
        &sampler_keys(),
        foniq_instruments::sampler::SAMPLER_PARAMS,
        &presets,
    )
}

pub(super) fn wavetable_keys() -> Vec<PresetParam> {
    WAVETABLE_KEYS
        .iter()
        .enumerate()
        .map(|(index, key)| (index, *key, foniq_instruments::wavetable::is_whole(index)))
        .collect()
}

pub(super) fn wavetable_factory_presets() -> Vec<DevicePreset> {
    use foniq_instruments::wavetable::{dest, filter_type, lfo_shape};
    use foniq_instruments::wavetables::table;
    let presets: [(&str, &[(&str, f32)]); 8] = [
        ("Init", &[]),
        (
            "Glass Motion",
            &[
                ("osc_a_table", table::HARMONIC as f32),
                ("osc_a_position", 0.42),
                ("osc_a_warp", 0.18),
                ("osc_a_detune", 9.0),
                ("osc_a_unison", 4.0),
                ("osc_b_table", table::BASIC_SHAPES as f32),
                ("osc_b_position", 0.42),
                ("osc_b_warp", 0.18),
                ("osc_b_detune", 9.0),
                ("osc_b_unison", 4.0),
                ("osc_b_level", 0.5),
                ("cutoff", 2_400.0),
                ("resonance", 0.32),
                ("drive", 0.06),
                ("decay", 0.28),
                ("sustain", 0.62),
                ("release", 0.76),
                ("lfo_amount", 0.24),
                ("env2_amount", 0.46),
                ("env2_destination", dest::CUTOFF as f32),
            ],
        ),
        (
            "Supersaw",
            &[
                ("osc_a_table", table::BASIC_SHAPES as f32),
                ("osc_a_unison", 7.0),
                ("osc_a_detune", 25.0),
                ("osc_b_position", 0.66),
                ("osc_b_table", table::BASIC_SHAPES as f32),
                ("osc_b_octave", -1.0),
                ("osc_b_level", 0.4),
                ("cutoff", 6_000.0),
                ("release", 0.5),
            ],
        ),
        (
            "Vowel Pad",
            &[
                ("osc_a_table", table::FORMANT as f32),
                ("osc_a_position", 0.2),
                ("osc_a_unison", 3.0),
                ("osc_a_detune", 12.0),
                ("lfo_shape", lfo_shape::TRIANGLE as f32),
                ("lfo_rate", 0.2),
                ("lfo_amount", 0.6),
                ("lfo_destination", dest::OSC_A_POSITION as f32),
                ("attack", 0.6),
                ("release", 1.8),
            ],
        ),
        (
            "Pluck",
            &[
                ("osc_a_table", table::HARMONIC as f32),
                ("osc_a_position", 0.8),
                ("cutoff", 400.0),
                ("resonance", 0.25),
                ("sustain", 0.0),
                ("decay", 0.6),
                ("release", 0.4),
                ("env2_amount", 0.8),
                ("env2_decay", 0.25),
            ],
        ),
        (
            "Sync Bass",
            &[
                ("osc_a_table", table::SYNC as f32),
                ("osc_a_position", 0.35),
                ("osc_a_octave", -1.0),
                ("filter_type", filter_type::LP24 as f32),
                ("cutoff", 1_200.0),
                ("drive", 0.3),
                ("env2_amount", 0.5),
                ("env2_destination", dest::OSC_A_POSITION as f32),
                ("voices", 1.0),
            ],
        ),
        (
            "Bell",
            &[
                ("osc_a_table", table::HARMONIC as f32),
                ("osc_a_position", 0.3),
                ("osc_a_warp", 0.5),
                ("osc_b_table", table::HARMONIC as f32),
                ("osc_b_position", 0.7),
                ("osc_b_octave", 2.0),
                ("osc_b_level", 0.3),
                ("sustain", 0.0),
                ("decay", 1.8),
                ("release", 1.8),
            ],
        ),
        (
            "Pulse Lead",
            &[
                ("osc_a_table", table::PULSE as f32),
                ("osc_a_position", 0.3),
                ("lfo_rate", 5.0),
                ("lfo_amount", 0.15),
                ("lfo_destination", dest::OSC_A_POSITION as f32),
                ("cutoff", 5_000.0),
                ("voices", 1.0),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Instrument(InstrumentKind::WavetableSynth),
        &wavetable_keys(),
        foniq_instruments::wavetable::WAVETABLE_PARAMS,
        &presets,
    )
}

pub(super) fn fm_keys() -> Vec<PresetParam> {
    FM_KEYS
        .iter()
        .enumerate()
        .map(|(index, key)| (index, *key, foniq_instruments::fm::is_whole(index)))
        .collect()
}

pub(super) fn fm_factory_presets() -> Vec<DevicePreset> {
    use foniq_instruments::fm::{dest, lfo_shape};
    let presets: [(&str, &[(&str, f32)]); 8] = [
        ("Init", &[]),
        (
            "Bell Keys",
            &[
                ("op_a_decay", 1.6),
                ("op_a_sustain", 0.0),
                ("op_a_release", 0.9),
                ("op_b_ratio", 2.0),
                ("op_b_level", -6.0),
                ("op_b_key_track", 0.5),
                ("op_b_attack", 0.15),
                ("op_b_decay", 0.5),
                ("op_b_sustain", 0.0),
                ("op_c_ratio", 3.0),
                ("op_c_level", -12.0),
                ("op_c_decay", 0.4),
                ("op_c_sustain", 0.0),
                ("op_d_level", -18.0),
                ("op_d_feedback", 0.3),
                ("op_d_decay", 0.3),
                ("op_d_sustain", 0.0),
                ("brightness", 0.68),
                ("decay", 0.35),
                ("motion", 0.42),
                ("lfo_rate", 0.4),
            ],
        ),
        (
            "Electric Piano",
            &[
                ("algorithm", 4.0),
                ("op_a_decay", 2.5),
                ("op_a_sustain", 0.15),
                ("op_a_release", 0.4),
                ("op_b_level", -14.0),
                ("op_b_decay", 1.0),
                ("op_b_sustain", 0.0),
                ("op_c_level", -8.0),
                ("op_c_decay", 2.5),
                ("op_c_sustain", 0.15),
                ("op_c_release", 0.4),
                ("op_d_ratio", 14.0),
                ("op_d_level", -26.0),
                ("op_d_decay", 0.3),
                ("op_d_sustain", 0.0),
                ("velocity", 0.8),
            ],
        ),
        (
            "FM Bass",
            &[
                ("op_a_decay", 0.8),
                ("op_a_sustain", 0.6),
                ("op_a_release", 0.1),
                ("op_b_level", -6.0),
                ("op_b_feedback", 0.4),
                ("op_b_decay", 0.25),
                ("op_b_sustain", 0.1),
                ("brightness", 0.6),
                ("voices", 1.0),
            ],
        ),
        (
            "Brass",
            &[
                ("op_a_attack", 0.05),
                ("op_a_sustain", 0.9),
                ("op_a_release", 0.25),
                ("op_b_level", -8.0),
                ("op_b_feedback", 0.3),
                ("op_b_attack", 0.08),
                ("op_b_decay", 0.3),
                ("op_b_sustain", 0.6),
                ("motion", 0.1),
                ("lfo_destination", dest::PITCH as f32),
            ],
        ),
        (
            "Pluck",
            &[
                ("algorithm", 1.0),
                ("op_a_decay", 0.4),
                ("op_a_sustain", 0.0),
                ("op_b_ratio", 2.0),
                ("op_b_level", -10.0),
                ("op_b_decay", 0.15),
                ("op_b_sustain", 0.0),
                ("op_c_ratio", 5.0),
                ("op_c_level", -24.0),
                ("op_c_decay", 0.08),
                ("op_c_sustain", 0.0),
            ],
        ),
        (
            "Organ",
            &[
                ("algorithm", 7.0),
                ("op_a_ratio", 0.5),
                ("op_a_sustain", 1.0),
                ("op_a_release", 0.1),
                ("op_b_level", -3.0),
                ("op_b_sustain", 1.0),
                ("op_b_release", 0.1),
                ("op_c_ratio", 2.0),
                ("op_c_level", -6.0),
                ("op_c_sustain", 1.0),
                ("op_c_release", 0.1),
                ("op_d_ratio", 3.0),
                ("op_d_level", -9.0),
                ("op_d_sustain", 1.0),
                ("op_d_release", 0.1),
                ("motion", 0.12),
                ("lfo_rate", 6.0),
                ("lfo_destination", dest::VOLUME as f32),
            ],
        ),
        (
            "Metal Pad",
            &[
                ("algorithm", 5.0),
                ("op_a_attack", 0.8),
                ("op_a_sustain", 0.8),
                ("op_a_release", 2.0),
                ("op_b_fine", 0.01),
                ("op_b_level", -3.0),
                ("op_b_attack", 0.8),
                ("op_b_sustain", 0.8),
                ("op_b_release", 2.0),
                ("op_c_ratio", 2.0),
                ("op_c_level", -6.0),
                ("op_c_attack", 0.8),
                ("op_c_sustain", 0.8),
                ("op_c_release", 2.0),
                ("op_d_ratio", 3.5),
                ("op_d_fine", 0.07),
                ("op_d_level", -12.0),
                ("op_d_attack", 1.5),
                ("op_d_sustain", 0.8),
                ("op_d_release", 2.0),
                ("motion", 0.3),
                ("lfo_rate", 0.3),
                ("lfo_shape", lfo_shape::TRIANGLE as f32),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Instrument(InstrumentKind::FmSynth),
        &fm_keys(),
        foniq_instruments::fm::FM_PARAMS,
        &presets,
    )
}

pub(super) fn plucked_keys() -> Vec<PresetParam> {
    use foniq_instruments::plucked::param;
    [
        (param::ATTACK, "attack", false),
        (param::DECAY, "decay", false),
        (param::SUSTAIN, "sustain", false),
        (param::RELEASE, "release", false),
        (param::DAMPING, "damping", false),
        (param::STRETCH, "stretch", false),
        (param::VELOCITY, "velocity", false),
        (param::VOICES, "voices", true),
        (param::VOLUME_DB, "volume", false),
        (param::POSITION, "position", false),
        (param::BRIGHTNESS, "brightness", false),
        (param::FINE, "fine", false),
    ]
    .to_vec()
}

/// Mallets' factory presets: each body and what it is known for.
pub(super) fn mallets_factory_presets() -> Vec<DevicePreset> {
    // Types: 0 Marimba, 1 Vibes, 2 Glock, 3 Bell, 4 Tine, 5 Plate, 6 Membrane.
    let presets: [(&str, &[(&str, f32)]); 12] = [
        ("Init", &[]),
        (
            "Wooden Marimba",
            &[
                ("type", 0.0),
                ("hardness", 0.35),
                ("material", 0.7),
                ("decay", 1.0),
            ],
        ),
        (
            "Soft Marimba",
            &[
                ("type", 0.0),
                ("hardness", 0.1),
                ("noise", 0.0),
                ("material", 0.8),
            ],
        ),
        (
            "Vibraphone",
            &[
                ("type", 1.0),
                ("hardness", 0.4),
                ("material", 0.2),
                ("decay", 1.6),
                ("release", 0.8),
            ],
        ),
        (
            "Glockenspiel",
            &[
                ("type", 2.0),
                ("hardness", 0.9),
                ("material", 0.15),
                ("decay", 1.4),
                ("position", 0.3),
            ],
        ),
        (
            "Church Bell",
            &[
                ("type", 3.0),
                ("hardness", 0.8),
                ("material", 0.1),
                ("decay", 3.0),
                ("release", 3.0),
                ("tune", -12.0),
            ],
        ),
        (
            "Kalimba",
            &[
                ("type", 4.0),
                ("hardness", 0.55),
                ("material", 0.45),
                ("decay", 0.8),
                ("noise", 0.05),
            ],
        ),
        (
            "Steel Drum",
            &[
                ("type", 6.0),
                ("hardness", 0.6),
                ("material", 0.25),
                ("decay", 2.5),
                ("inharmonic", 0.3),
                ("position", 0.15),
            ],
        ),
        (
            "Gong Plate",
            &[
                ("type", 5.0),
                ("hardness", 0.3),
                ("material", 0.05),
                ("decay", 6.0),
                ("release", 4.0),
                ("inharmonic", 0.4),
            ],
        ),
        (
            "Tabla Hit",
            &[
                ("type", 6.0),
                ("hardness", 0.75),
                ("material", 0.9),
                ("decay", 0.6),
                ("noise", 0.25),
                ("position", 0.12),
            ],
        ),
        (
            "Music Box",
            &[
                ("type", 4.0),
                ("hardness", 1.0),
                ("material", 0.3),
                ("decay", 1.5),
                ("tune", 12.0),
                ("noise", 0.0),
            ],
        ),
        (
            "Glass Harmonics",
            &[
                ("type", 2.0),
                ("hardness", 0.2),
                ("material", 0.0),
                ("decay", 4.0),
                ("inharmonic", -0.3),
                ("release", 2.0),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Instrument(InstrumentKind::Mallets),
        &MALLETS_KEYS,
        foniq_instruments::mallets::MALLETS_PARAMS,
        &presets,
    )
}

#[path = "device_presets_instruments_more.rs"]
mod more;
pub(in crate::domains) use more::*;


pub(super) fn plucked_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 5] = [
        ("Init", &[]),
        (
            "Nylon Guitar",
            &[("damping", 0.35), ("sustain", 0.4), ("decay", 0.8)],
        ),
        (
            "Steel String",
            &[("damping", 0.15), ("sustain", 0.7), ("decay", 1.5)],
        ),
        (
            "Dull Bass",
            &[("damping", 0.85), ("sustain", 0.5), ("stretch", 0.3)],
        ),
        (
            "Bright Kalimba",
            &[("damping", 0.5), ("stretch", 0.6), ("decay", 0.25)],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Instrument(InstrumentKind::PluckedString),
        &plucked_keys(),
        foniq_instruments::plucked::PLUCKED_PARAMS,
        &presets,
    )
}

pub(super) fn synth_keys() -> Vec<PresetParam> {
    SYNTH_KEYS
        .iter()
        .enumerate()
        .map(|(index, key)| (index, *key, foniq_instruments::synth::is_whole(index)))
        .collect()
}

pub(super) fn synth_factory_presets() -> Vec<DevicePreset> {
    use foniq_instruments::synth::{filter_type, lfo_shape, lfo_target, voice_mode, Waveform};
    let wave = |waveform: Waveform| waveform as usize as f32;
    let presets: [(&str, &[(&str, f32)]); 9] = [
        ("Init", &[]),
        (
            "Soft Analog",
            &[
                ("waveform_2", wave(Waveform::Triangle)),
                ("octave_2", -1.0),
                ("level_2", 0.6),
                ("sub", 0.25),
                ("noise", 0.063),
                ("filter_type", filter_type::LP24 as f32),
                ("cutoff", 2_400.0),
                ("resonance", 1.5),
                ("attack", 0.012),
                ("decay", 0.24),
                ("sustain", 0.68),
                ("release", 0.42),
                ("lfo_amount", 0.35),
                ("volume", 0.5),
            ],
        ),
        (
            "Pluck",
            &[
                ("filter_type", filter_type::LP24 as f32),
                ("cutoff", 600.0),
                ("resonance", 2.0),
                ("filter_env", 3.5),
                ("filter_decay", 0.18),
                ("attack", 0.002),
                ("decay", 0.35),
                ("sustain", 0.0),
                ("release", 0.2),
            ],
        ),
        (
            "Warm Bass",
            &[
                ("waveform_2", wave(Waveform::Square)),
                ("octave_2", -1.0),
                ("level_2", 0.4),
                ("sub", 0.6),
                ("filter_type", filter_type::LP24 as f32),
                ("cutoff", 400.0),
                ("resonance", 1.2),
                ("filter_env", 2.0),
                ("filter_decay", 0.25),
                ("voice_mode", voice_mode::MONO as f32),
                ("glide", 40.0),
                ("attack", 0.003),
                ("decay", 0.3),
                ("sustain", 0.8),
                ("release", 0.1),
            ],
        ),
        (
            "Legato Lead",
            &[
                ("waveform_2", wave(Waveform::Saw)),
                ("detune_2", 0.12),
                ("level_2", 0.8),
                ("cutoff", 3_000.0),
                ("resonance", 2.0),
                ("voice_mode", voice_mode::LEGATO as f32),
                ("glide", 80.0),
                ("lfo_target", lfo_target::PITCH as f32),
                ("lfo_rate", 5.5),
                ("lfo_amount", 0.02),
                ("release", 0.25),
            ],
        ),
        (
            "Slow Pad",
            &[
                ("waveform_2", wave(Waveform::Saw)),
                ("detune_2", -0.1),
                ("level_2", 1.0),
                ("cutoff", 1_800.0),
                ("attack", 0.8),
                ("decay", 1.0),
                ("sustain", 0.8),
                ("release", 2.5),
                ("lfo_rate", 0.3),
                ("lfo_amount", 0.2),
                ("volume", 0.5),
            ],
        ),
        (
            "Wobble Bass",
            &[
                ("sub", 0.5),
                ("filter_type", filter_type::LP24 as f32),
                ("cutoff", 300.0),
                ("resonance", 4.0),
                ("voice_mode", voice_mode::MONO as f32),
                ("lfo_rate", 3.0),
                ("lfo_amount", 0.6),
            ],
        ),
        (
            "Square Keys",
            &[
                ("waveform", wave(Waveform::Square)),
                ("cutoff", 2_500.0),
                ("filter_env", 1.5),
                ("filter_decay", 0.4),
                ("attack", 0.002),
                ("decay", 0.6),
                ("sustain", 0.3),
            ],
        ),
        (
            "Noise Sweep",
            &[
                ("waveform", wave(Waveform::Sine)),
                ("noise", 1.0),
                ("filter_type", filter_type::BP12 as f32),
                ("cutoff", 800.0),
                ("resonance", 5.0),
                ("lfo_shape", lfo_shape::TRIANGLE as f32),
                ("lfo_rate", 0.2),
                ("lfo_amount", 0.7),
                ("attack", 0.5),
                ("release", 1.5),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Instrument(InstrumentKind::SubtractiveSynth),
        &synth_keys(),
        foniq_instruments::synth::SYNTH_PARAMS,
        &presets,
    )
}
