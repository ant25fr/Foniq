//! Factory presets of the echo, saturator, limiter, delay, reverb and phaser.

use super::*;

/// Sol's echoes, from a short slap to a long space.
pub(super) fn echo_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 8] = [
        ("Init", &[]),
        (
            "Worn Tape",
            &[
                ("character", 0.55),
                ("tone", 0.4),
                ("wear", 0.45),
                ("wow", 0.2),
                ("flutter", 0.12),
                ("saturation", 0.25),
                ("high_cut", 4500.0),
            ],
        ),
        (
            "Clean Slap",
            &[
                ("tape_character", 0.0),
                ("sync", 0.0),
                ("time_ms", 110.0),
                ("feedback", 0.15),
                ("mix", 0.2),
                ("low_cut", 120.0),
                ("high_cut", 12000.0),
            ],
        ),
        (
            "Dub Space",
            &[
                ("mode", 1.0),
                ("feedback", 0.7),
                ("mix", 0.3),
                ("tone", 0.35),
                ("saturation", 0.3),
                ("duck", 0.35),
                ("low_cut", 250.0),
                ("high_cut", 3500.0),
            ],
        ),
        (
            "Diffuse Wash",
            &[
                ("tape_character", 2.0),
                ("grid", 16.0),
                ("feedback", 0.65),
                ("character", 0.6),
                ("diffusion", 0.7),
                ("mix", 0.35),
                ("high_cut", 7000.0),
            ],
        ),
        (
            "Cassette Eighths",
            &[
                ("grid", 10.0),
                ("feedback", 0.4),
                ("character", 0.6),
                ("wear", 0.6),
                ("wow", 0.35),
                ("flutter", 0.2),
                ("saturation", 0.4),
                ("high_cut", 3800.0),
            ],
        ),
        (
            "Ping-Pong Sixteenths",
            &[
                ("tape_character", 0.0),
                ("mode", 1.0),
                ("grid", 7.0),
                ("feedback", 0.45),
                ("mix", 0.22),
            ],
        ),
        (
            "Ducked Vocal",
            &[
                ("grid", 12.0),
                ("feedback", 0.35),
                ("duck", 0.7),
                ("mix", 0.3),
                ("low_cut", 300.0),
                ("high_cut", 8000.0),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Echo),
        &ECHO_KEYS,
        foniq_dsp::echo::ECHO_PARAMS,
        &presets,
    )
}

pub(super) fn saturator_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 8] = [
        ("Init", &[]),
        (
            "Soft Harmonics",
            &[
                ("drive_db", 9.0),
                ("curve", 0.6),
                ("auto_gain", 1.0),
                ("output_db", 0.0),
            ],
        ),
        (
            "Warm Tube",
            &[
                ("shape", 1.0),
                ("drive_db", 12.0),
                ("asymmetry", 0.2),
                ("auto_gain", 1.0),
                ("output_db", 0.0),
                ("post_filter", 3.0),
            ],
        ),
        (
            "Even Glow",
            &[
                ("shape", 1.0),
                ("drive_db", 6.0),
                ("bias", 0.3),
                ("mix", 0.6),
                ("output_db", 0.0),
            ],
        ),
        (
            "Bass Grit",
            &[
                ("drive_db", 18.0),
                ("curve", 1.0),
                ("pre_filter", 2.0),
                ("post_filter", 4.0),
                ("mix", 0.7),
                ("auto_gain", 1.0),
                ("output_db", 0.0),
            ],
        ),
        (
            "Hard Clip",
            &[
                ("drive_db", 24.0),
                ("curve", 1.0),
                ("auto_gain", 1.0),
                ("output_db", -1.0),
            ],
        ),
        (
            "Wavefolder",
            &[
                ("shape", 2.0),
                ("drive_db", 9.0),
                ("curve", 0.5),
                ("post_filter", 2.0),
                ("output_db", -4.0),
            ],
        ),
        (
            "Crushed Custom",
            &[
                ("shape", 3.0),
                ("drive_db", 12.0),
                ("custom_low_db", -12.0),
                ("custom_mid_db", 3.0),
                ("custom_high_db", 4.0),
                ("output_db", -6.0),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Saturator),
        &SATURATOR_KEYS,
        foniq_dsp::saturator::SATURATOR_PARAMS,
        &presets,
    )
}

pub(super) fn limiter_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 7] = [
        ("Init", &[]),
        ("Transparent Ceiling", &[("input_db", 3.0)]),
        (
            "Streaming Master",
            &[("input_db", 4.0), ("lookahead_ms", 3.0)],
        ),
        (
            "Punchy Drums",
            &[
                ("style", 1.0),
                ("input_db", 6.0),
                ("release_ms", 60.0),
                ("lookahead_ms", 1.0),
                ("stereo_link", 0.6),
            ],
        ),
        ("Loud Master", &[("style", 2.0), ("input_db", 8.0)]),
        (
            "Safety Clip",
            &[
                ("ceiling_db", -0.3),
                ("lookahead_ms", 0.5),
                ("release_ms", 30.0),
            ],
        ),
        ("Gentle Bus", &[("input_db", 2.0), ("release_ms", 300.0)]),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Limiter),
        &LIMITER_KEYS,
        foniq_dsp::limiter::LIMITER_PARAMS,
        &presets,
    )
}

pub(super) fn delay_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 8] = [
        ("Init", &[]),
        (
            "Dotted Bounce",
            &[
                ("feedback", 0.35),
                ("mix", 0.22),
                ("sync", 1.0),
                ("left_division", 3.0),
                ("left_modifier", 1.0),
                ("right_division", 3.0),
                ("right_modifier", 1.0),
                ("feedback_hp_enabled", 1.0),
                ("feedback_lp_enabled", 1.0),
                ("duck", 0.2),
            ],
        ),
        (
            "Quarter Ping",
            &[
                ("feedback", 0.45),
                ("mix", 0.25),
                ("sync", 1.0),
                ("routing", 1.0),
                ("feedback_hp_enabled", 1.0),
                ("feedback_hp_hz", 180.0),
                ("feedback_lp_enabled", 1.0),
                ("feedback_lp_hz", 7000.0),
                ("duck", 0.35),
            ],
        ),
        (
            "Short Slap",
            &[
                ("time_ms", 90.0),
                ("feedback", 0.1),
                ("mix", 0.18),
                ("right_time_ms", 90.0),
                ("feedback_hp_enabled", 1.0),
                ("feedback_lp_enabled", 1.0),
                ("feedback_lp_hz", 10_000.0),
            ],
        ),
        (
            "Wide Eighths",
            &[
                ("feedback", 0.32),
                ("mix", 0.2),
                ("sync", 1.0),
                ("left_division", 3.0),
                ("link", 0.0),
                ("right_division", 3.0),
                ("right_modifier", 1.0),
                ("feedback_hp_enabled", 1.0),
                ("feedback_hp_hz", 150.0),
                ("feedback_lp_enabled", 1.0),
                ("feedback_lp_hz", 9000.0),
                ("duck", 0.1),
            ],
        ),
        (
            "Triplet Taps",
            &[
                ("feedback", 0.4),
                ("mix", 0.24),
                ("sync", 1.0),
                ("left_division", 3.0),
                ("left_modifier", 2.0),
                ("routing", 1.0),
                ("right_division", 3.0),
                ("right_modifier", 2.0),
                ("feedback_hp_enabled", 1.0),
                ("feedback_hp_hz", 160.0),
                ("feedback_lp_enabled", 1.0),
                ("duck", 0.15),
            ],
        ),
        (
            "Long Space",
            &[
                ("feedback", 0.65),
                ("mix", 0.18),
                ("sync", 1.0),
                ("left_division", 6.0),
                ("left_modifier", 1.0),
                ("right_division", 6.0),
                ("right_modifier", 1.0),
                ("feedback_hp_enabled", 1.0),
                ("feedback_hp_hz", 250.0),
                ("feedback_lp_enabled", 1.0),
                ("feedback_lp_hz", 4000.0),
                ("duck", 0.45),
            ],
        ),
        (
            "Wet Return",
            &[
                ("time_ms", 250.0),
                ("feedback", 0.25),
                ("mix", 1.0),
                ("right_time_ms", 250.0),
                ("feedback_hp_enabled", 1.0),
                ("feedback_hp_hz", 180.0),
                ("feedback_lp_enabled", 1.0),
                ("feedback_lp_hz", 6500.0),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Delay),
        &DELAY_KEYS,
        foniq_dsp::delay::DELAY_PARAMS,
        &presets,
    )
}

/// Sol's spaces, his decay times given as the room sizes that reach them.
pub(super) fn reverb_factory_presets() -> Vec<DevicePreset> {
    let room = foniq_dsp::reverb::room_for_decay;
    let presets: [(&str, Vec<(&str, f32)>); 8] = [
        ("Init", vec![]),
        (
            "Small Space",
            vec![
                ("room_size", room(0.45)),
                ("damping", 0.25),
                ("mix", 0.16),
                ("predelay_ms", 5.0),
                ("width", 0.65),
                ("low_cut_hz", 100.0),
                ("high_cut_hz", 14_000.0),
            ],
        ),
        (
            "Drum Room",
            vec![
                ("room_size", room(0.8)),
                ("damping", 0.4),
                ("mix", 0.18),
                ("predelay_ms", 12.0),
                ("width", 0.85),
                ("diffusion", 0.75),
                ("low_cut_hz", 150.0),
                ("high_cut_hz", 11_000.0),
            ],
        ),
        (
            "Warm Hall",
            vec![
                ("room_size", room(2.4)),
                ("damping", 0.6),
                ("mix", 0.22),
                ("predelay_ms", 24.0),
                ("diffusion", 0.8),
                ("low_cut_hz", 120.0),
                ("high_cut_hz", 10_000.0),
            ],
        ),
        (
            "Clear Hall",
            vec![
                ("room_size", room(2.0)),
                ("damping", 0.2),
                ("mix", 0.2),
                ("predelay_ms", 18.0),
                ("diffusion", 0.75),
                ("low_cut_hz", 80.0),
                ("high_cut_hz", 18_000.0),
            ],
        ),
        (
            "Long Cloud",
            vec![
                ("room_size", room(8.0)),
                ("damping", 0.55),
                ("mix", 0.25),
                ("predelay_ms", 40.0),
                ("diffusion", 0.9),
                ("low_cut_hz", 180.0),
                ("high_cut_hz", 12_000.0),
            ],
        ),
        (
            "Wide Ambience",
            vec![
                ("room_size", room(1.3)),
                ("damping", 0.3),
                ("mix", 0.17),
                ("predelay_ms", 8.0),
                ("diffusion", 0.65),
                ("low_cut_hz", 160.0),
                ("high_cut_hz", 16_000.0),
            ],
        ),
        (
            "Vocal Air",
            vec![
                ("room_size", room(1.8)),
                ("damping", 0.35),
                ("mix", 0.18),
                ("predelay_sync", 5.0),
                ("width", 0.9),
                ("diffusion", 0.8),
                ("low_cut_hz", 180.0),
                ("high_cut_hz", 15_000.0),
            ],
        ),
    ];
    let presets: Vec<(&str, &[(&str, f32)])> = presets
        .iter()
        .map(|(name, changes)| (*name, changes.as_slice()))
        .collect();
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Reverb),
        &REVERB_KEYS,
        foniq_dsp::reverb::REVERB_PARAMS,
        &presets,
    )
}

pub(super) fn phaser_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 8] = [
        ("Init", &[]),
        ("Slow Sweep", &[("depth", 0.6), ("stereo_phase", 90.0)]),
        (
            "Subtle Width",
            &[
                ("rate", 0.2),
                ("depth", 0.35),
                ("feedback", 0.1),
                ("mix", 0.3),
                ("stages", 0.0),
                ("stereo_phase", 120.0),
            ],
        ),
        (
            "Jet",
            &[
                ("rate", 0.15),
                ("depth", 0.9),
                ("feedback", 0.8),
                ("centre", 400.0),
                ("stages", 3.0),
            ],
        ),
        (
            "Deep Twelve",
            &[
                ("rate", 0.1),
                ("depth", 0.8),
                ("feedback", 0.5),
                ("centre", 300.0),
                ("stages", 4.0),
            ],
        ),
        (
            "Hollow",
            &[
                ("rate", 1.0),
                ("depth", 0.5),
                ("feedback", 0.7),
                ("centre", 1_200.0),
                ("stages", 2.0),
                ("polarity", 1.0),
            ],
        ),
        (
            "Quarter Swirl",
            &[
                ("depth", 0.5),
                ("feedback", 0.4),
                ("stereo_phase", 180.0),
                ("sync", 4.0),
            ],
        ),
        (
            "Wobble",
            &[
                ("rate", 4.0),
                ("depth", 0.4),
                ("feedback", 0.2),
                ("shape", 1.0),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Phaser),
        &PHASER_KEYS,
        foniq_dsp::phaser::PHASER_PARAMS,
        &presets,
    )
}

pub(super) fn auto_pan_factory_presets() -> Vec<DevicePreset> {
    use foniq_dsp::auto_pan::shape;
    let presets: [(&str, &[(&str, f32)]); 8] = [
        ("Init", &[]),
        (
            "Wide Eighths",
            &[("depth", 0.75), ("smoothing", 0.05), ("sync", 5.0)],
        ),
        ("Gentle Drift", &[("rate", 0.25), ("depth", 0.4)]),
        (
            "Slow Circle",
            &[
                ("depth", 0.6),
                ("phase", 90.0),
                ("sync", 2.0),
                ("retrigger", 1.0),
            ],
        ),
        (
            "Ping Sixteenths",
            &[
                ("depth", 1.0),
                ("shape", shape::SQUARE as f32),
                ("smoothing", 0.2),
                ("sync", 6.0),
                ("retrigger", 1.0),
            ],
        ),
        (
            "Quarter Chop",
            &[
                ("depth", 1.0),
                ("shape", shape::SQUARE as f32),
                ("mode", 1.0),
                ("phase", 0.0),
                ("smoothing", 0.1),
                ("sync", 4.0),
                ("retrigger", 1.0),
            ],
        ),
        (
            "Pump",
            &[
                ("depth", 0.8),
                ("shape", shape::SAW_DOWN as f32),
                ("mode", 1.0),
                ("phase", 0.0),
                ("offset", 0.5),
                ("smoothing", 0.1),
                ("sync", 4.0),
                ("retrigger", 1.0),
            ],
        ),
        (
            "Tremolo",
            &[("rate", 5.0), ("depth", 0.5), ("mode", 1.0), ("phase", 0.0)],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::AutoPan),
        &AUTO_PAN_KEYS,
        foniq_dsp::auto_pan::AUTO_PAN_PARAMS,
        &presets,
    )
}

