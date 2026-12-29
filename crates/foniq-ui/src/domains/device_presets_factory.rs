//! Factory presets of the built-in devices, kept apart from the preset
//! selection so that file stays readable.

use super::*;

pub(super) fn first_factory_presets(effect_type: EffectType) -> Vec<DevicePreset> {
    match effect_type {
        EffectType::Gain => gain_factory_presets(),
        EffectType::Eq => eq_factory_presets(),
        EffectType::Compressor => compressor_factory_presets(),
        EffectType::Filter => filter_factory_presets(),
        EffectType::Gate => gate_factory_presets(),
        EffectType::Drive => drive_factory_presets(),
        EffectType::Bitcrush => bitcrush_factory_presets(),
        EffectType::Delay => delay_factory_presets(),
        EffectType::Echo => echo_factory_presets(),
        EffectType::Limiter => limiter_factory_presets(),
        EffectType::Saturator => saturator_factory_presets(),
        EffectType::Reverb => reverb_factory_presets(),
        EffectType::AutoPan => auto_pan_factory_presets(),
        EffectType::Phaser => phaser_factory_presets(),
        EffectType::MultibandDynamics => multiband_dynamics_factory_presets(),
        EffectType::Chorus => chorus_factory_presets(),
        EffectType::Flanger => flanger_factory_presets(),
        EffectType::StereoWidener => stereo_widener_factory_presets(),
        EffectType::Imager => imager_factory_presets(),
        EffectType::KeyFinder => key_finder_factory_presets(),
        EffectType::KeyMatch => key_match_factory_presets(),
        EffectType::Distortion => distortion_factory_presets(),
        EffectType::PitchShifter => pitch_shifter_factory_presets(),
        EffectType::RingModulator => ring_modulator_factory_presets(),
        EffectType::FrequencyShifter => frequency_shifter_factory_presets(),
        EffectType::Tape => tape_factory_presets(),
        EffectType::Exciter => exciter_factory_presets(),
        EffectType::Microshift => microshift_factory_presets(),
        EffectType::Tremolo => tremolo_factory_presets(),
        EffectType::DeEsser => de_esser_factory_presets(),
        EffectType::TransientShaper => transient_shaper_factory_presets(),
        EffectType::Duck => duck_factory_presets(),
        EffectType::Maximizer => maximizer_factory_presets(),
        EffectType::Vocoder => vocoder_factory_presets(),
        EffectType::Cabinet => cabinet_factory_presets(),
        EffectType::Convolution => convolution_factory_presets(),
        EffectType::Vinyl => vinyl_factory_presets(),
        EffectType::Spyglass => spyglass_factory_presets(),
        EffectType::ParametricEq => parametric_eq_factory_presets(),
        EffectType::Rack | EffectType::Grid => Vec::new(),
    }
}

pub(super) fn tape_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 4] = [
        ("Init", &[]),
        (
            "Gentle Glue",
            &[
                ("drive", 4.0),
                ("wow", 0.08),
                ("flutter", 0.05),
                ("tone", 15_000.0),
            ],
        ),
        (
            "Worn Cassette",
            &[
                ("drive", 10.0),
                ("wow", 0.7),
                ("flutter", 0.45),
                ("tone", 6_000.0),
            ],
        ),
        (
            "Driven Reel",
            &[
                ("drive", 18.0),
                ("wow", 0.15),
                ("flutter", 0.1),
                ("tone", 10_000.0),
                ("mix", 0.8),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Tape),
        &TAPE_KEYS,
        foniq_dsp::tape::TAPE_PARAMS,
        &presets,
    )
}

pub(super) fn vocoder_factory_presets() -> Vec<DevicePreset> {
    use foniq_dsp::vocoder::carrier;
    let presets: [(&str, &[(&str, f32)]); 9] = [
        ("Init", &[]),
        (
            "Robot Voice",
            &[("pitch", 45.0), ("bands", 20.0), ("release", 40.0)],
        ),
        (
            "Whisper",
            &[
                ("carrier", carrier::NOISE as f32),
                ("bands", 24.0),
                ("high", 12_000.0),
            ],
        ),
        (
            "Deep Choir",
            &[
                ("pitch", 36.0),
                ("bands", 32.0),
                ("formant", -5.0),
                ("attack", 12.0),
                ("release", 180.0),
            ],
        ),
        (
            "Chipmunk",
            &[("pitch", 60.0), ("formant", 7.0), ("bands", 16.0)],
        ),
        (
            "Talking Synth",
            &[
                ("carrier", carrier::SIDECHAIN as f32),
                ("bands", 24.0),
                ("release", 50.0),
            ],
        ),
        (
            "Drum Noise",
            &[
                ("carrier", carrier::NOISE as f32),
                ("bands", 8.0),
                ("attack", 0.5),
                ("release", 20.0),
                ("mix", 0.6),
            ],
        ),
        (
            "Lo-Fi Radio",
            &[
                ("bands", 8.0),
                ("low", 300.0),
                ("high", 3_500.0),
                ("gain", 6.0),
            ],
        ),
        (
            "Pad Former",
            &[
                ("carrier", carrier::SIDECHAIN as f32),
                ("bands", 32.0),
                ("attack", 30.0),
                ("release", 400.0),
                ("mix", 0.8),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Vocoder),
        &VOCODER_KEYS,
        foniq_dsp::vocoder::VOCODER_PARAMS,
        &presets,
    )
}

pub(super) fn cabinet_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 9] = [
        ("Init", &[]),
        ("Combo Clean", &[("cabinet", 0.0), ("mic", 0.2)]),
        (
            "Open Back Jangle",
            &[("cabinet", 1.0), ("mic", 0.1), ("distance", 0.4)],
        ),
        ("Stack On Axis", &[("mic", 0.0), ("distance", 0.0)]),
        ("Stack Off Axis", &[("mic", 0.8), ("distance", 0.1)]),
        ("Bright Ten", &[("cabinet", 3.0), ("mic", 0.3)]),
        (
            "Bass Fridge",
            &[("cabinet", 4.0), ("mic", 0.2), ("distance", 0.3)],
        ),
        (
            "Room Mic",
            &[("cabinet", 1.0), ("mic", 0.5), ("distance", 1.0)],
        ),
        (
            "Parallel Grit",
            &[("cabinet", 0.0), ("mix", 0.5), ("output", 2.0)],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Cabinet),
        &CABINET_KEYS,
        foniq_dsp::cabinet::CABINET_PARAMS,
        &presets,
    )
}

pub(super) fn convolution_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 9] = [
        ("Init", &[]),
        (
            "Vocal Plate",
            &[
                ("space", 5.0),
                ("pre_delay", 25.0),
                ("time", 0.8),
                ("low_gain", -6.0),
                ("mix", 0.25),
            ],
        ),
        (
            "Drum Room",
            &[
                ("space", 0.0),
                ("size", 0.35),
                ("er_tail_mix", 0.35),
                ("mix", 0.2),
            ],
        ),
        (
            "Studio Ambience",
            &[("space", 1.0), ("pre_delay", 5.0), ("mix", 0.18)],
        ),
        (
            "String Chamber",
            &[
                ("space", 2.0),
                ("size", 0.7),
                ("pre_delay", 20.0),
                ("mix", 0.3),
            ],
        ),
        (
            "Big Hall",
            &[
                ("space", 3.0),
                ("time", 1.4),
                ("pre_delay", 30.0),
                ("width", 1.3),
            ],
        ),
        (
            "Cathedral Pad",
            &[
                ("space", 4.0),
                ("time", 1.2),
                ("pre_delay", 60.0),
                ("high_gain", -6.0),
                ("mix", 0.45),
            ],
        ),
        (
            "Spring Guitar",
            &[("space", 6.0), ("low_gain", -9.0), ("mix", 0.3)],
        ),
        (
            "Reverse Swell",
            &[
                ("space", 3.0),
                ("reverse", 1.0),
                ("time", 0.7),
                ("mix", 0.4),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Convolution),
        &CONVOLUTION_KEYS,
        foniq_dsp::convolution::CONVOLUTION_PARAMS,
        &presets,
    )
}

pub(super) fn vinyl_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 9] = [
        ("Init", &[]),
        (
            "Fresh Pressing",
            &[
                ("tracing", 0.1),
                ("crackle", 0.08),
                ("density", 0.2),
                ("age", 0.05),
                ("wow", 0.03),
            ],
        ),
        (
            "Dusty Crate",
            &[
                ("crackle", 0.7),
                ("density", 0.6),
                ("age", 0.55),
                ("wow", 0.2),
            ],
        ),
        (
            "Old 78",
            &[
                ("tracing", 0.6),
                ("crackle", 0.9),
                ("density", 0.8),
                ("age", 0.95),
                ("wow", 0.35),
            ],
        ),
        (
            "Warped Record",
            &[("wow", 1.0), ("crackle", 0.3), ("age", 0.4)],
        ),
        (
            "Pinched Groove",
            &[
                ("tracing", 0.5),
                ("pinch", 0.8),
                ("tracing_frequency", 5_000.0),
            ],
        ),
        (
            "Crackle Only",
            &[
                ("tracing", 0.0),
                ("crackle", 0.6),
                ("age", 0.0),
                ("wow", 0.0),
            ],
        ),
        (
            "Lo-Fi Beat",
            &[
                ("tracing", 0.4),
                ("crackle", 0.45),
                ("density", 0.5),
                ("age", 0.7),
                ("wow", 0.15),
                ("mix", 0.8),
            ],
        ),
        (
            "Sampled Loop",
            &[
                ("tracing", 0.25),
                ("crackle", 0.2),
                ("density", 0.3),
                ("age", 0.45),
                ("wow", 0.0),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Vinyl),
        &VINYL_KEYS,
        foniq_dsp::vinyl::VINYL_PARAMS,
        &presets,
    )
}

pub(super) fn exciter_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 4] = [
        ("Init", &[]),
        (
            "Air",
            &[("frequency", 8_000.0), ("drive", 10.0), ("amount", 0.35)],
        ),
        (
            "Presence",
            &[("frequency", 2_500.0), ("drive", 14.0), ("amount", 0.3)],
        ),
        (
            "Bright Drums",
            &[("frequency", 5_000.0), ("drive", 22.0), ("amount", 0.5)],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Exciter),
        &EXCITER_KEYS,
        foniq_dsp::exciter::EXCITER_PARAMS,
        &presets,
    )
}

pub(super) fn microshift_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 4] = [
        ("Init", &[]),
        (
            "Subtle Width",
            &[("detune", 5.0), ("delay", 8.0), ("mix", 0.35)],
        ),
        (
            "Wide Vocal",
            &[("detune", 12.0), ("delay", 18.0), ("mix", 0.5)],
        ),
        (
            "Detuned Stack",
            &[("detune", 28.0), ("delay", 4.0), ("mix", 0.6)],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Microshift),
        &MICROSHIFT_KEYS,
        foniq_dsp::microshift::MICROSHIFT_PARAMS,
        &presets,
    )
}

pub(super) fn tremolo_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 5] = [
        ("Init", &[]),
        ("Surf Amp", &[("rate", 6.5), ("depth", 0.7)]),
        ("Slow Pulse", &[("rate", 1.5), ("depth", 0.4)]),
        (
            "Helicopter",
            &[("rate", 11.0), ("depth", 1.0), ("shape", 0.9)],
        ),
        (
            "Stereo Sway",
            &[("rate", 2.0), ("depth", 0.6), ("spread", 180.0)],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Tremolo),
        &TREMOLO_KEYS,
        foniq_dsp::tremolo::TREMOLO_PARAMS,
        &presets,
    )
}

pub(super) fn de_esser_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 5] = [
        ("Init", &[]),
        (
            "Male Vocal",
            &[("frequency", 4_500.0), ("threshold", -28.0), ("range", 8.0)],
        ),
        (
            "Female Vocal",
            &[("frequency", 7_500.0), ("threshold", -30.0), ("range", 9.0)],
        ),
        (
            "Podcast Voice",
            &[
                ("frequency", 5_500.0),
                ("threshold", -34.0),
                ("range", 6.0),
                ("release", 80.0),
            ],
        ),
        (
            "Harsh Cymbals",
            &[
                ("frequency", 9_000.0),
                ("width", 0.8),
                ("threshold", -24.0),
                ("range", 6.0),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::DeEsser),
        &DE_ESSER_KEYS,
        foniq_dsp::de_esser::DE_ESSER_PARAMS,
        &presets,
    )
}

pub(super) fn imager_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 5] = [
        ("Init", &[]),
        (
            "Mono Bass",
            &[
                ("width_low", 0.0),
                ("width_high_mid", 1.2),
                ("width_high", 1.4),
            ],
        ),
        ("Open Top", &[("width_high_mid", 1.3), ("width_high", 1.7)]),
        (
            "Focused Mids",
            &[("width_low_mid", 0.6), ("width_high_mid", 0.7)],
        ),
        (
            "Wide Wash",
            &[
                ("width_low", 0.0),
                ("width_low_mid", 1.3),
                ("width_high_mid", 1.6),
                ("width_high", 1.9),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Imager),
        &IMAGER_KEYS,
        foniq_dsp::imager::IMAGER_PARAMS,
        &presets,
    )
}

pub(super) fn key_finder_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 5] = [
        ("Init", &[]),
        ("Quick Read", &[("memory", 6.0)]),
        ("Whole Song", &[("memory", 60.0)]),
        ("Baroque Pitch", &[("tuning", 415.0), ("auto_tune", 0.0)]),
        ("Bass Line", &[("low_cut", 40.0), ("memory", 30.0)]),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::KeyFinder),
        &KEY_FINDER_KEYS,
        foniq_dsp::key_finder::KEY_FINDER_PARAMS,
        &presets,
    )
}

pub(super) fn distortion_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 6] = [
        ("Init", &[]),
        (
            "Warm Overdrive",
            &[("type", 0.0), ("drive", 14.0), ("tone", 5000.0)],
        ),
        (
            "Heavy Riff",
            &[("drive", 34.0), ("tight", 180.0), ("output", -3.0)],
        ),
        (
            "Velcro Fuzz",
            &[("type", 2.0), ("drive", 30.0), ("bias", -0.6)],
        ),
        (
            "Wave Folder",
            &[("type", 3.0), ("drive", 16.0), ("tone", 9000.0)],
        ),
        (
            "Octave Up",
            &[("type", 4.0), ("tight", 220.0), ("mix", 0.7)],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Distortion),
        &DISTORTION_KEYS,
        foniq_dsp::distortion::DISTORTION_PARAMS,
        &presets,
    )
}

pub(super) fn key_match_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 5] = [
        ("Init", &[]),
        ("Hard Tune", &[("speed", 0.0)]),
        ("Natural Voice", &[("speed", 150.0), ("amount", 0.7)]),
        ("Loop To Key", &[("mode", 1.0)]),
        ("Vocal Double", &[("speed", 20.0), ("mix", 0.5)]),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::KeyMatch),
        &KEY_MATCH_KEYS,
        foniq_dsp::key_match::KEY_MATCH_PARAMS,
        &presets,
    )
}

pub(super) fn transient_shaper_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 5] = [
        ("Init", &[]),
        ("Punchy Kick", &[("attack", 8.0), ("length", 20.0)]),
        ("Tight Snare", &[("attack", 4.0), ("sustain", -8.0)]),
        ("Room Bloom", &[("sustain", 9.0), ("length", 60.0)]),
        (
            "Soft Attack",
            &[("attack", -10.0), ("length", 40.0), ("output", 2.0)],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::TransientShaper),
        &TRANSIENT_SHAPER_KEYS,
        foniq_dsp::transient_shaper::TRANSIENT_SHAPER_PARAMS,
        &presets,
    )
}

pub(super) fn analog_drums_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 4] = [
        ("Init", &[]),
        (
            "Deep Floor",
            &[
                ("tune", -3.0),
                ("kick_decay", 1.1),
                ("kick_sweep", 0.35),
                ("tom_decay", 0.6),
            ],
        ),
        (
            "Tight Box",
            &[
                ("tune", 2.0),
                ("kick_decay", 0.2),
                ("snare_decay", 0.09),
                ("clap_decay", 0.126),
                ("hat_decay", 0.025),
                ("tom_decay", 0.18),
                ("cymbal_decay", 0.6),
            ],
        ),
        (
            "Overdriven",
            &[
                ("kick_sweep", 0.8),
                ("snare_snap", 0.75),
                ("drive", 0.8),
                ("volume", -9.0),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Instrument(InstrumentKind::AnalogDrums),
        &ANALOG_DRUMS_KEYS,
        foniq_instruments::analog_drums::ANALOG_DRUMS_PARAMS,
        &presets,
    )
}

pub(super) fn duck_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 5] = [
        ("Init", &[]),
        (
            "Four to the Floor",
            &[("curve", 1.0), ("amount", 1.0), ("length", 0.6)],
        ),
        (
            "Pumping Pad",
            &[
                ("curve", 2.0),
                ("amount", 0.9),
                ("length", 1.0),
                ("attack", 8.0),
            ],
        ),
        (
            "Bass Under Kick",
            &[("amount", 1.0), ("length", 0.5), ("band", 1.0)],
        ),
        (
            "Follow the Kick",
            &[
                ("trigger", 1.0),
                ("amount", 0.85),
                ("hold", 20.0),
                ("release", 160.0),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Duck),
        &DUCK_KEYS,
        foniq_dsp::duck::DUCK_PARAMS,
        &presets,
    )
}

pub(super) fn maximizer_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 5] = [
        ("Init", &[]),
        (
            "Streaming Level",
            &[("threshold_db", -5.0), ("ceiling_db", -1.0)],
        ),
        (
            "Club Loud",
            &[
                ("threshold_db", -10.0),
                ("density", 0.25),
                ("character", 2.0),
            ],
        ),
        (
            "Dense Drums",
            &[
                ("threshold_db", -8.0),
                ("density", 0.6),
                ("character", 1.0),
                ("release_ms", 60.0),
                ("stereo_link", 0.7),
            ],
        ),
        (
            "Compare Matched",
            &[("threshold_db", -8.0), ("gain_match", 1.0)],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Maximizer),
        &MAXIMIZER_KEYS,
        foniq_dsp::maximizer::MAXIMIZER_PARAMS,
        &presets,
    )
}

pub(super) fn spyglass_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 5] = [
        ("Init", &[]),
        ("Fast", &[("speed", 0.85)]),
        ("Slow Average", &[("speed", 0.1), ("view", 2.0)]),
        ("Flat", &[("tilt", 0.0)]),
        ("History", &[("view", 4.0), ("speed", 0.75)]),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Spyglass),
        &SPYGLASS_KEYS,
        foniq_dsp::spyglass::SPYGLASS_PARAMS,
        &presets,
    )
}

pub(super) fn chorus_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 4] = [
        ("Init", &[]),
        (
            "Wide Choir",
            &[("rate", 0.4), ("depth", 0.8), ("delay", 25.0), ("mix", 0.6)],
        ),
        (
            "Shimmer",
            &[
                ("rate", 2.5),
                ("depth", 0.6),
                ("delay", 12.0),
                ("feedback", 0.35),
                ("mix", 0.5),
            ],
        ),
        (
            "Doubler",
            &[
                ("rate", 0.8),
                ("depth", 0.25),
                ("delay", 30.0),
                ("mix", 0.35),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Chorus),
        &CHORUS_KEYS,
        foniq_dsp::chorus::CHORUS_PARAMS,
        &presets,
    )
}

pub(super) fn flanger_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 4] = [
        ("Init", &[]),
        (
            "Jet",
            &[
                ("rate", 0.15),
                ("depth", 0.9),
                ("delay", 4.0),
                ("feedback", 0.7),
                ("mix", 0.5),
            ],
        ),
        (
            "Through Zero",
            &[
                ("rate", 0.5),
                ("depth", 1.0),
                ("delay", 1.5),
                ("feedback", -0.6),
                ("mix", 0.7),
            ],
        ),
        (
            "Soft Wash",
            &[
                ("rate", 1.2),
                ("depth", 0.4),
                ("feedback", 0.2),
                ("mix", 0.3),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Flanger),
        &FLANGER_KEYS,
        foniq_dsp::flanger::FLANGER_PARAMS,
        &presets,
    )
}

pub(super) fn stereo_widener_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 4] = [
        ("Init", &[]),
        ("Wide", &[("width", 1.5)]),
        ("Wide + Mono Bass", &[("width", 1.8), ("bass_mono", 120.0)]),
        ("Narrow", &[("width", 0.5)]),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::StereoWidener),
        &STEREO_WIDENER_KEYS,
        foniq_dsp::stereo_widener::STEREO_WIDENER_PARAMS,
        &presets,
    )
}

pub(super) fn pitch_shifter_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 5] = [
        ("Init", &[]),
        ("Up an Octave", &[("semitones", 12.0)]),
        ("Down a Fifth", &[("semitones", -7.0)]),
        ("Detune", &[("fine", 12.0), ("grain", 60.0)]),
        // The device has no Mix: a harmony needs it in a Rack beside the dry.
        ("Smooth Octave", &[("semitones", 12.0), ("grain", 100.0)]),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::PitchShifter),
        &PITCH_SHIFTER_KEYS,
        foniq_dsp::pitch_shifter::PITCH_SHIFTER_PARAMS,
        &presets,
    )
}

pub(super) fn ring_modulator_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 4] = [
        ("Init", &[]),
        ("Tremolo 30 Hz", &[("frequency", 30.0), ("mix", 1.0)]),
        ("Metallic 220 Hz", &[("frequency", 220.0), ("mix", 0.8)]),
        ("Radio Speaker", &[("frequency", 1_000.0), ("mix", 0.6)]),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::RingModulator),
        &RING_MODULATOR_KEYS,
        foniq_dsp::ring_modulator::RING_MODULATOR_PARAMS,
        &presets,
    )
}

pub(super) fn frequency_shifter_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 4] = [
        ("Init", &[]),
        ("Vibrato-ish +10 Hz", &[("shift", 10.0), ("mix", 0.5)]),
        ("Ring-ish +100 Hz", &[("shift", 100.0), ("mix", 1.0)]),
        ("Deep Down -500 Hz", &[("shift", -500.0), ("mix", 0.7)]),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::FrequencyShifter),
        &FREQUENCY_SHIFTER_KEYS,
        foniq_dsp::frequency_shifter::FREQUENCY_SHIFTER_PARAMS,
        &presets,
    )
}

pub(super) fn multiband_dynamics_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 3] = [
        ("Init", &[]),
        (
            "Glue the low end",
            &[
                ("low_threshold_db", -30.0),
                ("low_ratio", 6.0),
                ("low_makeup_db", 3.0),
                ("attack_ms", 20.0),
                ("release_ms", 300.0),
            ],
        ),
        (
            "De-ess the highs",
            &[
                ("high_threshold_db", -24.0),
                ("high_ratio", 8.0),
                ("xover_mid_high_hz", 5_000.0),
                ("attack_ms", 2.0),
                ("release_ms", 120.0),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::MultibandDynamics),
        &MULTIBAND_DYNAMICS_KEYS,
        foniq_dsp::multiband_dynamics::MULTIBAND_DYNAMICS_PARAMS,
        &presets,
    )
}
pub(super) fn gain_factory_presets() -> Vec<DevicePreset> {
    let effect_type = EffectType::Gain;
    [
        ("Unity", [1.0, 0.0, 0.0, 0.0, 0.0]),
        (
            "Minus 6 dB",
            [foniq_core::level::db_to_amplitude(-6.0), 0.0, 0.0, 0.0, 0.0],
        ),
        (
            "Minus 12 dB",
            [
                foniq_core::level::db_to_amplitude(-12.0),
                0.0,
                0.0,
                0.0,
                0.0,
            ],
        ),
        (
            "Boost 6 dB",
            [foniq_core::level::db_to_amplitude(6.0), 0.0, 0.0, 0.0, 0.0],
        ),
        ("Balance left 3 dB", [1.0, 0.0, -3.0, 0.0, 0.0]),
        ("Balance right 3 dB", [1.0, -3.0, 0.0, 0.0, 0.0]),
        ("Invert left", [1.0, 0.0, 0.0, 1.0, 0.0]),
        ("Invert right", [1.0, 0.0, 0.0, 0.0, 1.0]),
        ("Invert stereo", [1.0, 0.0, 0.0, 1.0, 1.0]),
    ]
    .into_iter()
    .filter_map(|(name, values)| {
        DevicePreset::new(
            DevicePresetKind::Effect(effect_type),
            name,
            GAIN_KEYS
                .iter()
                .zip(values)
                .map(|(key, value)| ((*key).into(), value))
                .collect(),
        )
        .ok()
    })
    .collect()
}
