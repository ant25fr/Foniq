//! Factory presets of the EQs, compressor, filter, gate, drive and bitcrusher.

use super::*;

/// Starting points for common mixing jobs, each a change from flat.
pub(super) fn eq_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 8] = [
        ("Flat", &[]),
        (
            "Vocal presence",
            &[
                ("low_cut_enabled", 1.0),
                ("low_cut_hz", 90.0),
                ("lmf_gain_db", -2.0),
                ("lmf_frequency_hz", 300.0),
                ("lmf_q", 1.0),
                ("hmf_gain_db", 3.0),
                ("hmf_frequency_hz", 3500.0),
                ("hmf_q", 0.9),
                ("hf_gain_db", 2.0),
                ("hf_frequency_hz", 10_000.0),
            ],
        ),
        (
            "Kick punch",
            &[
                ("lf_bell", 1.0),
                ("lf_gain_db", 3.0),
                ("lf_frequency_hz", 60.0),
                ("lmf_gain_db", -4.0),
                ("lmf_frequency_hz", 350.0),
                ("lmf_q", 1.4),
                ("hmf_gain_db", 2.0),
                ("hmf_frequency_hz", 3000.0),
                ("hmf_q", 1.2),
            ],
        ),
        (
            "Tight bass",
            &[
                ("low_cut_enabled", 1.0),
                ("low_cut_hz", 35.0),
                ("lf_gain_db", 2.0),
                ("lf_frequency_hz", 80.0),
                ("lmf_gain_db", -3.0),
                ("lmf_frequency_hz", 250.0),
                ("lmf_q", 1.0),
            ],
        ),
        (
            "Clean hats",
            &[
                ("low_cut_enabled", 1.0),
                ("low_cut_hz", 300.0),
                ("hmf_gain_db", -2.0),
                ("hmf_frequency_hz", 5500.0),
                ("hmf_q", 1.5),
                ("hf_gain_db", 2.0),
                ("hf_frequency_hz", 12_000.0),
            ],
        ),
        (
            "Mud cut",
            &[
                ("lmf_gain_db", -4.0),
                ("lmf_frequency_hz", 300.0),
                ("lmf_q", 1.2),
            ],
        ),
        (
            "Bus air",
            &[
                ("lf_gain_db", 1.0),
                ("lf_frequency_hz", 50.0),
                ("hf_gain_db", 1.5),
                ("hf_frequency_hz", 12_000.0),
            ],
        ),
        (
            "Telephone",
            &[
                ("low_cut_enabled", 1.0),
                ("low_cut_hz", 400.0),
                ("high_cut_enabled", 1.0),
                ("high_cut_hz", 3500.0),
                ("hmf_gain_db", 4.0),
                ("hmf_frequency_hz", 1500.0),
                ("hmf_q", 1.0),
                ("output_db", 3.0),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Eq),
        &EQ_KEYS,
        foniq_dsp::eq::EQ_PARAMS,
        &presets,
    )
}

/// The stored name of each of the Parametric EQ's parameters: the output, then
/// `b1_on`, `b1_type`, `b1_frequency_hz` and so on for each band.
pub(super) fn parametric_eq_keys() -> &'static [PresetParam] {
    use foniq_dsp::parametric_eq::{band_param, field, BANDS, PER_BAND};
    static KEYS: std::sync::OnceLock<Vec<PresetParam>> = std::sync::OnceLock::new();
    KEYS.get_or_init(|| {
        let names = [
            (field::ENABLED, "on", true),
            (field::KIND, "type", true),
            (field::FREQUENCY, "frequency_hz", false),
            (field::GAIN, "gain_db", false),
            (field::Q, "q", false),
            (field::CHANNEL, "channel", true),
            (field::MODE, "mode", true),
            (field::THRESHOLD, "threshold_db", false),
            (field::RANGE, "range_db", false),
            (field::ATTACK, "attack_ms", false),
            (field::RELEASE, "release_ms", false),
        ];
        debug_assert_eq!(names.len(), PER_BAND);
        let mut keys: Vec<PresetParam> = vec![(0, "output_db", false)];
        for band in 0..BANDS {
            for (offset, name, whole) in names {
                let key: &'static str = Box::leak(format!("b{}_{name}", band + 1).into());
                keys.push((band_param(band, offset), key, whole));
            }
        }
        for band in 0..BANDS {
            let key: &'static str = Box::leak(format!("b{}_spectral", band + 1).into());
            keys.push((foniq_dsp::parametric_eq::spectral_param(band), key, true));
        }
        keys
    })
}

/// What one band of a Parametric EQ preset does.
struct EqBand {
    kind: f32,
    hz: f32,
    gain_db: f32,
    q: f32,
    channel: f32,
    /// A dynamic band's threshold and range.
    dynamic: Option<(f32, f32)>,
    /// Applied to the spectrum, with no phase shift and some latency.
    spectral: bool,
}

const fn eq_band(kind: f32, hz: f32, gain_db: f32, q: f32) -> EqBand {
    EqBand {
        kind,
        hz,
        gain_db,
        q,
        channel: 0.0,
        dynamic: None,
        spectral: false,
    }
}

impl EqBand {
    const fn on(self, channel: f32) -> Self {
        Self { channel, ..self }
    }

    const fn spectral(self) -> Self {
        Self {
            spectral: true,
            ..self
        }
    }

    const fn dynamic(self, threshold_db: f32, range_db: f32) -> Self {
        Self {
            dynamic: Some((threshold_db, range_db)),
            ..self
        }
    }
}

/// Bell, low shelf, high shelf, low cut, high cut, notch: the band types.
const BELL: f32 = 0.0;
const LOW_SHELF: f32 = 1.0;
const HIGH_SHELF: f32 = 2.0;
const LOW_CUT: f32 = 3.0;
const HIGH_CUT: f32 = 4.0;
const NOTCH: f32 = 5.0;
const MID: f32 = 3.0;
const SIDE: f32 = 4.0;

pub(super) fn parametric_eq_factory_presets() -> Vec<DevicePreset> {
    let sets: [(&str, Vec<EqBand>); 10] = [
        ("Init", vec![]),
        (
            "Vocal Clean",
            vec![
                eq_band(LOW_CUT, 90.0, 0.0, 0.7),
                eq_band(BELL, 300.0, -2.5, 1.0),
                eq_band(BELL, 3_500.0, 2.5, 0.9),
                eq_band(HIGH_SHELF, 10_000.0, 2.0, 0.7),
            ],
        ),
        (
            "Kick Punch",
            vec![
                eq_band(BELL, 60.0, 3.5, 1.0),
                eq_band(BELL, 350.0, -4.0, 1.4),
                eq_band(BELL, 3_000.0, 2.0, 1.2),
            ],
        ),
        (
            "Tight Bass",
            vec![
                eq_band(LOW_CUT, 35.0, 0.0, 0.7),
                eq_band(BELL, 80.0, 2.0, 1.0),
                eq_band(BELL, 250.0, -3.0, 1.1),
            ],
        ),
        (
            "Wide Sides",
            vec![
                eq_band(HIGH_SHELF, 8_000.0, 3.0, 0.7).on(SIDE),
                eq_band(LOW_CUT, 150.0, 0.0, 0.7).on(SIDE),
                eq_band(LOW_SHELF, 120.0, 1.5, 0.7).on(MID),
            ],
        ),
        (
            "Mud Tamer",
            vec![eq_band(BELL, 250.0, 0.0, 1.5).dynamic(-24.0, -6.0)],
        ),
        (
            "De-Harsh",
            vec![
                eq_band(BELL, 3_200.0, 0.0, 2.0).dynamic(-26.0, -5.0),
                eq_band(BELL, 6_500.0, 0.0, 2.5).dynamic(-28.0, -4.0),
            ],
        ),
        (
            "Hum Notch",
            vec![
                eq_band(NOTCH, 50.0, 0.0, 12.0),
                eq_band(NOTCH, 100.0, 0.0, 12.0),
                eq_band(NOTCH, 150.0, 0.0, 12.0),
            ],
        ),
        (
            "Linear Air",
            vec![
                eq_band(HIGH_SHELF, 12_000.0, 2.5, 0.7).spectral(),
                eq_band(BELL, 250.0, -2.0, 1.0).spectral(),
                eq_band(LOW_SHELF, 60.0, 1.5, 0.7).spectral(),
            ],
        ),
        (
            "Telephone",
            vec![
                eq_band(LOW_CUT, 400.0, 0.0, 0.8),
                eq_band(HIGH_CUT, 3_500.0, 0.0, 0.8),
                eq_band(BELL, 1_500.0, 4.0, 1.0),
            ],
        ),
    ];
    let named: Vec<(&str, Vec<(String, f32)>)> = sets
        .iter()
        .map(|(name, bands)| {
            let mut changes = Vec::new();
            for (index, band) in bands.iter().enumerate() {
                let key = |suffix: &str| format!("b{}_{suffix}", index + 1);
                changes.push((key("on"), 1.0));
                changes.push((key("type"), band.kind));
                changes.push((key("frequency_hz"), band.hz));
                changes.push((key("gain_db"), band.gain_db));
                changes.push((key("q"), band.q));
                changes.push((key("channel"), band.channel));
                if band.spectral {
                    changes.push((key("spectral"), 1.0));
                }
                if let Some((threshold, range)) = band.dynamic {
                    changes.push((key("mode"), 1.0));
                    changes.push((key("threshold_db"), threshold));
                    changes.push((key("range_db"), range));
                }
            }
            (*name, changes)
        })
        .collect();
    let borrowed: Vec<Vec<(&str, f32)>> = named
        .iter()
        .map(|(_, changes)| {
            changes
                .iter()
                .map(|(key, value)| (key.as_str(), *value))
                .collect()
        })
        .collect();
    let presets: Vec<(&str, &[(&str, f32)])> = named
        .iter()
        .zip(&borrowed)
        .map(|((name, _), changes)| (*name, changes.as_slice()))
        .collect();
    keyed_presets(
        DevicePresetKind::Effect(EffectType::ParametricEq),
        parametric_eq_keys(),
        foniq_dsp::parametric_eq::params(),
        &presets,
    )
}

/// Starting points for common dynamics jobs, after Sol's tuning.
pub(super) fn compressor_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 8] = [
        ("Init", &[]),
        (
            "Clean bus",
            &[
                ("threshold_db", -16.0),
                ("ratio", 2.0),
                ("attack_ms", 20.0),
                ("release_ms", 150.0),
                ("makeup_db", 1.0),
                ("knee_db", 6.0),
                ("hp_enabled", 1.0),
            ],
        ),
        (
            "Drum punch",
            &[
                ("threshold_db", -18.0),
                ("ratio", 4.0),
                ("attack_ms", 25.0),
                ("release_ms", 80.0),
                ("knee_db", 3.0),
                ("hp_enabled", 1.0),
                ("hp_frequency_hz", 60.0),
            ],
        ),
        (
            "Vocal level",
            &[
                ("threshold_db", -24.0),
                ("ratio", 3.0),
                ("attack_ms", 4.0),
                ("release_ms", 120.0),
                ("makeup_db", 5.0),
                ("knee_db", 9.0),
                ("detector_mode", 1.0),
                ("auto_release", 1.0),
                ("hp_enabled", 1.0),
                ("hp_frequency_hz", 100.0),
            ],
        ),
        (
            "Gentle glue",
            &[
                ("threshold_db", -16.0),
                ("ratio", 1.8),
                ("attack_ms", 30.0),
                ("release_ms", 200.0),
                ("makeup_db", 1.0),
                ("knee_db", 12.0),
                ("auto_release", 1.0),
                ("hp_enabled", 1.0),
                ("hp_frequency_hz", 90.0),
            ],
        ),
        (
            "Parallel crush",
            &[
                ("threshold_db", -30.0),
                ("ratio", 10.0),
                ("attack_ms", 15.0),
                ("release_ms", 140.0),
                ("makeup_db", 12.0),
                ("mix", 0.25),
                ("knee_db", 3.0),
                ("range_enabled", 1.0),
                ("range_db", 24.0),
            ],
        ),
        (
            "Kick duck",
            &[
                ("threshold_db", -24.0),
                ("ratio", 8.0),
                ("attack_ms", 2.0),
                ("release_ms", 140.0),
                ("makeup_db", 0.0),
                ("knee_db", 3.0),
                ("lp_enabled", 1.0),
                ("lp_frequency_hz", 1800.0),
            ],
        ),
        (
            "Smooth limit",
            &[
                ("threshold_db", -6.0),
                ("ratio", 20.0),
                ("attack_ms", 1.0),
                ("release_ms", 60.0),
                ("knee_db", 2.0),
                ("auto_release", 1.0),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Compressor),
        &COMPRESSOR_KEYS,
        foniq_dsp::compressor::COMPRESSOR_PARAMS,
        &presets,
    )
}

/// Sol's starting points, with Gentle Sweep moving as its name and the
/// concept say.
pub(super) fn filter_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 8] = [
        ("Init", &[]),
        (
            "Gentle Sweep",
            &[
                ("cutoff_hz", 1200.0),
                ("slope", 1.0),
                ("mod_source", 1.0),
                ("sync", 3.0),
                ("depth_octaves", 1.1),
            ],
        ),
        (
            "Subsonic Cut",
            &[("cutoff_hz", 80.0), ("mode", 1.0), ("slope", 1.0)],
        ),
        (
            "Telephone",
            &[
                ("resonance_q", 0.5),
                ("mode", 2.0),
                ("drive_db", 2.0),
                ("mix", 0.8),
            ],
        ),
        (
            "Resonant Edge",
            &[("cutoff_hz", 2200.0), ("resonance_q", 3.0)],
        ),
        (
            "Hum Notch",
            &[
                ("cutoff_hz", 50.0),
                ("resonance_q", 5.0),
                ("mode", 3.0),
                ("slope", 1.0),
            ],
        ),
        (
            "Envelope Wah",
            &[
                ("cutoff_hz", 400.0),
                ("resonance_q", 1.0),
                ("slope", 1.0),
                ("mod_source", 2.0),
                ("depth_octaves", 3.0),
                ("envelope_release_ms", 200.0),
            ],
        ),
        (
            "Stereo Eighths",
            &[
                ("cutoff_hz", 1800.0),
                ("resonance_q", 0.9),
                ("slope", 1.0),
                ("mod_source", 1.0),
                ("depth_octaves", 2.0),
                ("sync", 4.0),
                ("stereo_phase_degrees", 90.0),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Filter),
        &FILTER_KEYS,
        foniq_dsp::filter::FILTER_PARAMS,
        &presets,
    )
}

/// Sol's starting points for drums, vocals and keyed gating.
pub(super) fn gate_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 8] = [
        ("Init", &[]),
        (
            "Tight Drums",
            &[
                ("threshold_db", -32.0),
                ("hold_ms", 60.0),
                ("release_ms", 120.0),
                ("hysteresis_db", 6.0),
                ("range_enabled", 1.0),
                ("range_db", 60.0),
            ],
        ),
        (
            "Gentle Cleanup",
            &[
                ("threshold_db", -48.0),
                ("attack_ms", 3.0),
                ("hold_ms", 30.0),
                ("release_ms", 180.0),
                ("hysteresis_db", 4.0),
                ("range_enabled", 1.0),
                ("range_db", 18.0),
            ],
        ),
        (
            "Snare Body",
            &[
                ("threshold_db", -28.0),
                ("attack_ms", 0.5),
                ("hold_ms", 85.0),
                ("release_ms", 170.0),
                ("hysteresis_db", 5.0),
                ("hp_enabled", 1.0),
                ("hp_frequency_hz", 160.0),
                ("lp_enabled", 1.0),
                ("lp_frequency_hz", 6000.0),
                ("range_enabled", 1.0),
                ("range_db", 48.0),
            ],
        ),
        (
            "Short Percussion",
            &[
                ("threshold_db", -34.0),
                ("attack_ms", 0.2),
                ("hold_ms", 12.0),
                ("release_ms", 35.0),
                ("hysteresis_db", 3.0),
                ("range_enabled", 1.0),
                ("range_db", 72.0),
            ],
        ),
        (
            "Vocal Expander",
            &[
                ("threshold_db", -42.0),
                ("attack_ms", 4.0),
                ("hold_ms", 35.0),
                ("release_ms", 210.0),
                ("hysteresis_db", 2.0),
                ("mode", 1.0),
                ("expansion_ratio", 2.0),
                ("range_enabled", 1.0),
                ("range_db", 15.0),
                ("hp_enabled", 1.0),
                ("hp_frequency_hz", 100.0),
            ],
        ),
        (
            "External Trigger",
            &[
                ("threshold_db", -24.0),
                ("attack_ms", 0.2),
                ("hold_ms", 45.0),
                ("release_ms", 90.0),
                ("hysteresis_db", 4.0),
                ("hp_enabled", 1.0),
                ("hp_frequency_hz", 40.0),
                ("lp_enabled", 1.0),
                ("lp_frequency_hz", 1800.0),
            ],
        ),
        (
            "Soft Floor",
            &[
                ("threshold_db", -38.0),
                ("attack_ms", 8.0),
                ("hold_ms", 20.0),
                ("release_ms", 250.0),
                ("hysteresis_db", 5.0),
                ("range_enabled", 1.0),
                ("range_db", 12.0),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Gate),
        &GATE_KEYS,
        foniq_dsp::gate::GATE_PARAMS,
        &presets,
    )
}

/// Sol's starting points, his drive amounts given as dB of gain into the
/// shaper.
pub(super) fn drive_factory_presets() -> Vec<DevicePreset> {
    use foniq_dsp::drive::character::{HARD, SOFT, WARM};
    let amount =
        |db: f32| foniq_dsp::drive::amount_for_gain(foniq_core::level::db_to_amplitude(db));
    let level = foniq_core::level::db_to_amplitude;
    let presets: [(&str, Vec<(&str, f32)>); 8] = [
        ("Init", vec![]),
        (
            "Warm Edge",
            vec![
                ("character", SOFT as f32),
                ("amount", amount(6.0)),
                ("tone", 0.55),
                ("output", level(-3.0)),
                ("mix", 0.8),
            ],
        ),
        (
            "Drum Bite",
            vec![
                ("character", WARM as f32),
                ("amount", amount(16.0)),
                ("tone", 0.6),
                ("output", level(-6.0)),
                ("mix", 0.7),
                ("pre_hp_enabled", 1.0),
                ("pre_hp_frequency_hz", 40.0),
                ("post_lp_enabled", 1.0),
                ("post_lp_frequency_hz", 16_000.0),
            ],
        ),
        (
            "Soft Bass",
            vec![
                ("character", SOFT as f32),
                ("amount", amount(10.0)),
                ("tone", 0.38),
                ("output", level(-4.0)),
                ("pre_hp_enabled", 1.0),
                ("pre_hp_frequency_hz", 25.0),
                ("post_lp_enabled", 1.0),
                ("post_lp_frequency_hz", 8_000.0),
            ],
        ),
        (
            "Bright Percussion",
            vec![
                ("character", SOFT as f32),
                ("amount", amount(12.0)),
                ("tone", 0.65),
                ("output", level(-5.0)),
                ("mix", 0.6),
                ("pre_hp_enabled", 1.0),
                ("pre_hp_frequency_hz", 120.0),
                ("post_lp_enabled", 1.0),
                ("post_lp_frequency_hz", 18_000.0),
            ],
        ),
        (
            "Parallel Crunch",
            vec![
                ("character", HARD as f32),
                ("amount", amount(24.0)),
                ("tone", 0.55),
                ("output", level(-8.0)),
                ("mix", 0.35),
                ("pre_hp_enabled", 1.0),
                ("pre_hp_frequency_hz", 80.0),
                ("post_lp_enabled", 1.0),
                ("post_lp_frequency_hz", 10_000.0),
            ],
        ),
        (
            "Controlled Hard",
            vec![
                ("character", HARD as f32),
                ("amount", amount(18.0)),
                ("output", level(-6.0)),
                ("pre_hp_enabled", 1.0),
                ("pre_hp_frequency_hz", 40.0),
                ("post_lp_enabled", 1.0),
                ("post_lp_frequency_hz", 8_500.0),
            ],
        ),
        (
            "Edge Lead",
            vec![
                ("character", WARM as f32),
                ("amount", amount(14.0)),
                ("tone", 0.6),
                ("output", level(-5.0)),
                ("mix", 0.85),
                ("pre_hp_enabled", 1.0),
                ("pre_hp_frequency_hz", 100.0),
                ("post_lp_enabled", 1.0),
                ("post_lp_frequency_hz", 14_000.0),
            ],
        ),
    ];
    let presets: Vec<(&str, &[(&str, f32)])> = presets
        .iter()
        .map(|(name, changes)| (*name, changes.as_slice()))
        .collect();
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Drive),
        &DRIVE_KEYS,
        foniq_dsp::drive::DRIVE_PARAMS,
        &presets,
    )
}

/// Sol's lo-fi starting points; the rates are dividers of the host rate.
pub(super) fn bitcrush_factory_presets() -> Vec<DevicePreset> {
    let presets: [(&str, &[(&str, f32)]); 8] = [
        ("Init", &[]),
        (
            "Crunchy 12",
            &[
                ("bits", 12.0),
                ("sr_reduce", 4.0),
                ("mix", 0.65),
                ("drive_db", 2.0),
            ],
        ),
        (
            "Drum Crunch",
            &[
                ("bits", 8.0),
                ("sr_reduce", 3.0),
                ("mix", 0.55),
                ("drive_db", 6.0),
            ],
        ),
        (
            "Dusty Bass",
            &[
                ("sr_reduce", 6.0),
                ("mix", 0.7),
                ("drive_db", 3.0),
                ("post_lp_enabled", 1.0),
                ("post_lp_frequency_hz", 3500.0),
            ],
        ),
        (
            "Pocket Sampler",
            &[("bits", 8.0), ("sr_reduce", 4.0), ("dither", 1.0)],
        ),
        (
            "Broken Clock",
            &[
                ("bits", 12.0),
                ("sr_reduce", 8.0),
                ("mix", 0.75),
                ("drive_db", 2.0),
                ("jitter", 0.35),
                ("post_lp_enabled", 1.0),
                ("post_lp_frequency_hz", 6000.0),
            ],
        ),
        (
            "Parallel Arcade",
            &[
                ("bits", 4.0),
                ("sr_reduce", 10.0),
                ("mix", 0.3),
                ("drive_db", 8.0),
                ("rounding", 2.0),
            ],
        ),
        (
            "Digital Air",
            &[("bits", 6.0), ("mix", 0.2), ("dither", 1.0)],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Effect(EffectType::Bitcrush),
        &BITCRUSH_KEYS,
        foniq_dsp::bitcrush::BITCRUSH_PARAMS,
        &presets,
    )
}
