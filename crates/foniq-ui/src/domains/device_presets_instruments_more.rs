//! Hybrid and granular factory presets.

use super::*;

/// The Hybrid Synth's factory presets: a sound for each pairing of
/// oscillator and filter module it is built for.
pub(in crate::domains) fn hybrid_factory_presets() -> Vec<DevicePreset> {
    // Oscillators: 0 Classic, 1 Swarm, 2 Pulsar, 3 Sines, 4 Wavetable.
    // Filters: 0 Ladder, 1 SVF, 2 Comb, 3 Vowel, 4 Off.
    // Envelope modes: 0 ADSR, 1 AD, 2 AR. Voice modes: 0 Poly, 1 Mono,
    // 2 Legato.
    let presets: [(&str, &[(&str, f32)]); 14] = [
        ("Init", &[]),
        (
            "Warm Pad",
            &[
                ("oscillator", 1.0),
                ("shape", 0.45),
                ("timbre", 0.8),
                ("cutoff", 1_400.0),
                ("resonance", 0.15),
                ("filter_env", 0.6),
                ("filter_attack", 1.2),
                ("filter_decay", 2.0),
                ("attack", 0.8),
                ("decay", 1.5),
                ("sustain", 0.85),
                ("release", 1.8),
                ("volume", -12.0),
            ],
        ),
        (
            "Acid Line",
            &[
                ("shape", 0.67),
                ("cutoff", 380.0),
                ("resonance", 0.85),
                ("character", 0.5),
                ("filter_env", 3.2),
                ("filter_decay", 0.18),
                ("filter_sustain", 0.0),
                ("decay", 0.4),
                ("sustain", 0.6),
                ("release", 0.06),
                ("glide", 0.06),
                ("voice_mode", 2.0),
                ("octave", -1.0),
            ],
        ),
        (
            "Mono Bass",
            &[
                ("shape", 1.0),
                ("timbre", 0.3),
                ("sub", 0.6),
                ("cutoff", 600.0),
                ("resonance", 0.25),
                ("filter_env", 1.8),
                ("filter_decay", 0.25),
                ("filter_sustain", 0.1),
                ("voice_mode", 1.0),
                ("octave", -2.0),
                ("release", 0.08),
            ],
        ),
        (
            "Pulsar Bell",
            &[
                ("oscillator", 2.0),
                ("shape", 0.55),
                ("timbre", 0.6),
                ("filter", 1.0),
                ("cutoff", 5_000.0),
                ("character", 0.0),
                ("env_mode", 1.0),
                ("decay", 1.8),
                ("filter_env", 0.0),
            ],
        ),
        (
            "Glass Keys",
            &[
                ("oscillator", 3.0),
                ("shape", 0.4),
                ("timbre", 0.7),
                ("filter", 4.0),
                ("attack", 0.002),
                ("decay", 1.2),
                ("sustain", 0.3),
                ("release", 0.6),
            ],
        ),
        (
            "Talking Lead",
            &[
                ("shape", 0.67),
                ("filter", 3.0),
                ("cutoff", 1_200.0),
                ("resonance", 0.5),
                ("character", 0.2),
                ("filter_env", 1.5),
                ("filter_attack", 0.3),
                ("filter_decay", 0.8),
                ("voice_mode", 2.0),
                ("glide", 0.08),
            ],
        ),
        (
            "Comb Pluck",
            &[
                ("shape", 0.0),
                ("noise", 0.6),
                ("filter", 2.0),
                ("resonance", 0.9),
                ("character", 0.3),
                ("key_track", 1.0),
                ("cutoff", 261.6),
                ("filter_env", 0.0),
                ("env_mode", 1.0),
                ("decay", 1.2),
            ],
        ),
        (
            "Supersaw Stab",
            &[
                ("oscillator", 1.0),
                ("shape", 0.8),
                ("timbre", 1.0),
                ("filter", 1.0),
                ("cutoff", 2_500.0),
                ("filter_env", 1.0),
                ("filter_decay", 0.3),
                ("filter_sustain", 0.2),
                ("decay", 0.35),
                ("sustain", 0.0),
                ("release", 0.2),
                ("volume", -12.0),
            ],
        ),
        (
            "Table Sweep",
            &[
                ("oscillator", 4.0),
                ("shape", 0.3),
                ("timbre", 0.5),
                ("filter", 1.0),
                ("cutoff", 3_000.0),
                ("character", 0.5),
                ("resonance", 0.4),
                ("attack", 0.4),
                ("release", 1.2),
            ],
        ),
        (
            "Square Lead",
            &[
                ("shape", 1.0),
                ("timbre", 0.25),
                ("cutoff", 3_200.0),
                ("resonance", 0.3),
                ("filter_env", 0.8),
                ("voice_mode", 1.0),
                ("glide", 0.04),
                ("env_mode", 2.0),
                ("release", 0.15),
            ],
        ),
        (
            "Noise Sweep",
            &[
                ("shape", 0.0),
                ("noise", 1.0),
                ("filter", 1.0),
                ("character", 0.5),
                ("resonance", 0.7),
                ("cutoff", 300.0),
                ("filter_env", 4.0),
                ("filter_attack", 3.0),
                ("filter_decay", 3.0),
                ("attack", 1.5),
                ("release", 2.0),
                ("volume", -14.0),
            ],
        ),
        (
            "Organ Drawbars",
            &[
                ("oscillator", 3.0),
                ("shape", 0.0),
                ("timbre", 0.85),
                ("filter", 4.0),
                ("env_mode", 2.0),
                ("attack", 0.004),
                ("release", 0.05),
                ("velocity", 0.0),
            ],
        ),
        (
            "Sub Drop",
            &[
                ("shape", 0.0),
                ("sub", 1.0),
                ("octave", -2.0),
                ("filter", 0.0),
                ("cutoff", 900.0),
                ("glide", 0.4),
                ("voice_mode", 1.0),
                ("env_mode", 1.0),
                ("decay", 1.5),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Instrument(InstrumentKind::HybridSynth),
        &HYBRID_KEYS,
        foniq_instruments::hybrid::HYBRID_PARAMS,
        &presets,
    )
}

/// The Granular Synth's factory presets: a cloud for each of its sources and
/// a few for what the grains can do to them.
pub(in crate::domains) fn granular_factory_presets() -> Vec<DevicePreset> {
    // Sources: 0 Choir, 1 Strings, 2 Glass, 3 Breath, 4 Organ.
    // Filters: 0 Low, 1 Band, 2 High, 3 Off.
    let presets: [(&str, &[(&str, f32)]); 14] = [
        ("Init", &[]),
        (
            "Choir Cloud",
            &[
                ("size", 180.0),
                ("density", 30.0),
                ("spray", 0.3),
                ("attack", 0.8),
                ("release", 1.8),
            ],
        ),
        (
            "Glass Rain",
            &[
                ("source", 2.0),
                ("size", 40.0),
                ("density", 70.0),
                ("spray", 0.6),
                ("jitter", 200.0),
                ("spread", 1.0),
                ("cutoff", 9_000.0),
                ("release", 1.5),
            ],
        ),
        (
            "Frozen Strings",
            &[
                ("source", 1.0),
                ("position", 0.4),
                ("spray", 0.05),
                ("size", 300.0),
                ("density", 25.0),
                ("window", 0.3),
                ("attack", 1.0),
                ("release", 2.5),
            ],
        ),
        (
            "Slow Drift",
            &[
                ("source", 1.0),
                ("scan", 0.12),
                ("spray", 0.2),
                ("size", 250.0),
                ("attack", 1.1),
                ("release", 2.0),
            ],
        ),
        (
            "Breath Pad",
            &[
                ("source", 3.0),
                ("size", 200.0),
                ("density", 50.0),
                ("spray", 0.4),
                ("cutoff", 2_500.0),
                ("filter_env", 1.5),
                ("attack", 1.0),
                ("release", 2.0),
            ],
        ),
        (
            "Organ Haze",
            &[
                ("source", 4.0),
                ("size", 150.0),
                ("density", 45.0),
                ("jitter", 12.0),
                ("spray", 0.1),
                ("release", 1.2),
            ],
        ),
        (
            "Shimmer Octave",
            &[
                ("source", 2.0),
                ("octave", 1.0),
                ("size", 60.0),
                ("density", 90.0),
                ("jitter", 400.0),
                ("spread", 1.0),
                ("resonance", 0.3),
                ("release", 2.0),
            ],
        ),
        (
            "Reverse Swell",
            &[
                ("reverse", 1.0),
                ("size", 350.0),
                ("density", 20.0),
                ("skew", 0.85),
                ("attack", 1.2),
                ("release", 1.5),
            ],
        ),
        (
            "Grain Pluck",
            &[
                ("source", 4.0),
                ("spray", 0.1),
                ("size", 25.0),
                ("density", 120.0),
                ("skew", 0.1),
                ("attack", 0.002),
                ("decay", 0.3),
                ("sustain", 0.0),
                ("release", 0.3),
            ],
        ),
        (
            "Texture Bed",
            &[
                ("source", 3.0),
                ("spray", 1.0),
                ("size", 90.0),
                ("density", 150.0),
                ("spread", 1.0),
                ("filter", 1.0),
                ("cutoff", 1_800.0),
                ("resonance", 0.5),
                ("release", 1.5),
            ],
        ),
        (
            "Sub Cloud",
            &[
                ("source", 4.0),
                ("octave", -1.0),
                ("size", 220.0),
                ("density", 30.0),
                ("cutoff", 900.0),
                ("resonance", 0.2),
                ("filter_env", 1.5),
                ("release", 1.4),
            ],
        ),
        (
            "Gritty Choir",
            &[
                ("size", 12.0),
                ("density", 160.0),
                ("jitter", 300.0),
                ("window", 1.0),
                ("cutoff", 5_000.0),
                ("release", 1.0),
            ],
        ),
        (
            "Wide Pad",
            &[
                ("source", 1.0),
                ("spread", 1.0),
                ("jitter", 18.0),
                ("size", 140.0),
                ("attack", 0.9),
                ("release", 1.6),
            ],
        ),
    ];
    keyed_presets(
        DevicePresetKind::Instrument(InstrumentKind::GranularSynth),
        &GRANULAR_KEYS,
        foniq_instruments::granular::GRANULAR_PARAMS,
        &presets,
    )
}
