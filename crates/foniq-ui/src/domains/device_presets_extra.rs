//! More factory presets for every built-in device, added after each device's
//! first ones. Each names only what it changes from the device's defaults.

use foniq_core::device_preset::DevicePresetKind;
use foniq_core::effect::EffectType;
use foniq_core::midi::InstrumentKind;

/// A preset's name and the parameters it changes.
pub(super) type Extra = (&'static str, &'static [(&'static str, f32)]);

/// The added presets of `kind`.
pub(super) fn extras(kind: DevicePresetKind) -> &'static [Extra] {
    match kind {
        DevicePresetKind::Effect(effect_type) => effect_extras(effect_type),
        DevicePresetKind::Instrument(instrument) => instrument_extras(instrument),
    }
}

fn effect_extras(effect_type: EffectType) -> &'static [Extra] {
    match effect_type {
        EffectType::Gain => &[
            ("Minus 3 dB", &[("gain", 0.708)]),
            ("Boost 3 dB", &[("gain", 1.413)]),
            ("Quiet Left Side", &[("left_trim_db", -6.0)]),
        ],
        EffectType::Filter => &[
            ("Warm Top", &[("cutoff_hz", 3_500.0), ("resonance_q", 0.8)]),
            ("Dark Drive", &[("cutoff_hz", 900.0), ("drive_db", 9.0)]),
            (
                "Slow Wobble",
                &[
                    ("cutoff_hz", 600.0),
                    ("resonance_q", 4.0),
                    ("mod_source", 1.0),
                    ("rate_hz", 0.5),
                    ("depth_octaves", 3.0),
                ],
            ),
            (
                "Synced Quarter Sweep",
                &[
                    ("cutoff_hz", 1_200.0),
                    ("resonance_q", 3.0),
                    ("mod_source", 1.0),
                    ("depth_octaves", 2.5),
                    ("sync", 3.0),
                ],
            ),
            (
                "Half Wet Grit",
                &[("cutoff_hz", 1_800.0), ("drive_db", 15.0), ("mix", 0.5)],
            ),
        ],
        EffectType::Eq => &[
            (
                "Low shelf boost",
                &[("lf_gain_db", 4.0), ("lf_frequency_hz", 100.0)],
            ),
            ("Smile", &[("lf_gain_db", 3.0), ("hf_gain_db", 3.0)]),
            (
                "Boxy cut",
                &[
                    ("lmf_gain_db", -5.0),
                    ("lmf_frequency_hz", 450.0),
                    ("lmf_q", 1.5),
                ],
            ),
            (
                "Harsh tame",
                &[
                    ("hmf_gain_db", -4.0),
                    ("hmf_frequency_hz", 3_200.0),
                    ("hmf_q", 2.0),
                ],
            ),
            (
                "Guitar bite",
                &[
                    ("hmf_gain_db", 4.0),
                    ("hmf_frequency_hz", 2_000.0),
                    ("low_cut_enabled", 1.0),
                    ("low_cut_hz", 90.0),
                ],
            ),
            (
                "Pad clean",
                &[
                    ("low_cut_enabled", 1.0),
                    ("low_cut_hz", 180.0),
                    ("lmf_gain_db", -2.0),
                ],
            ),
        ],
        EffectType::Compressor => &[
            (
                "Bass even",
                &[
                    ("threshold_db", -22.0),
                    ("ratio", 5.0),
                    ("attack_ms", 15.0),
                    ("release_ms", 120.0),
                ],
            ),
            (
                "Snare crack",
                &[
                    ("threshold_db", -20.0),
                    ("ratio", 6.0),
                    ("attack_ms", 12.0),
                    ("release_ms", 60.0),
                    ("makeup_db", 4.0),
                ],
            ),
            (
                "Room squash",
                &[
                    ("threshold_db", -35.0),
                    ("ratio", 12.0),
                    ("attack_ms", 1.0),
                    ("release_ms", 200.0),
                    ("makeup_db", 10.0),
                    ("mix", 0.4),
                ],
            ),
            (
                "Soft knee master",
                &[
                    ("threshold_db", -12.0),
                    ("ratio", 2.0),
                    ("attack_ms", 30.0),
                    ("release_ms", 300.0),
                    ("knee_db", 12.0),
                    ("makeup_db", 1.5),
                ],
            ),
            (
                "Acoustic",
                &[
                    ("threshold_db", -24.0),
                    ("ratio", 3.0),
                    ("attack_ms", 8.0),
                    ("auto_release", 1.0),
                ],
            ),
        ],
        EffectType::Limiter => &[
            (
                "Vocal Peaks",
                &[
                    ("input_db", 3.0),
                    ("ceiling_db", -3.0),
                    ("release_ms", 60.0),
                ],
            ),
            (
                "Bass Control",
                &[
                    ("input_db", 4.0),
                    ("ceiling_db", -2.0),
                    ("release_ms", 150.0),
                ],
            ),
            (
                "Long Lookahead",
                &[("lookahead_ms", 5.0), ("ceiling_db", -1.0)],
            ),
        ],
        EffectType::Maximizer => &[
            ("Gentle Lift", &[("threshold_db", -3.0)]),
            (
                "Wide Master",
                &[("threshold_db", -5.0), ("stereo_link", 0.5)],
            ),
            (
                "Hard Edge",
                &[
                    ("threshold_db", -9.0),
                    ("density", 0.6),
                    ("release_ms", 40.0),
                ],
            ),
            (
                "Slow Release",
                &[("threshold_db", -6.0), ("release_ms", 300.0)],
            ),
            (
                "Podcast",
                &[
                    ("threshold_db", -8.0),
                    ("ceiling_db", -1.0),
                    ("density", 0.3),
                ],
            ),
            (
                "Sample Peak Only",
                &[("threshold_db", -4.0), ("true_peak", 0.0)],
            ),
        ],
        EffectType::Gate => &[
            (
                "Kick Isolate",
                &[
                    ("threshold_db", -24.0),
                    ("attack_ms", 0.5),
                    ("hold_ms", 40.0),
                    ("release_ms", 80.0),
                    ("lp_enabled", 1.0),
                    ("lp_frequency_hz", 1_000.0),
                ],
            ),
            (
                "Hat Chop",
                &[
                    ("threshold_db", -30.0),
                    ("release_ms", 15.0),
                    ("hold_ms", 0.0),
                    ("hp_enabled", 1.0),
                    ("hp_frequency_hz", 2_000.0),
                ],
            ),
            (
                "Noise Floor",
                &[
                    ("threshold_db", -60.0),
                    ("release_ms", 200.0),
                    ("range_enabled", 1.0),
                    ("range_db", 20.0),
                ],
            ),
        ],
        EffectType::Drive => &[
            (
                "Fuzz Wall",
                &[
                    ("amount", 0.9),
                    ("character", 3.0),
                    ("tone", 0.6),
                    ("output", 0.6),
                ],
            ),
            (
                "Tape Warmth",
                &[("amount", 0.2), ("character", 2.0), ("tone", 0.4)],
            ),
            (
                "Lo Cut Crunch",
                &[
                    ("amount", 0.55),
                    ("pre_hp_enabled", 1.0),
                    ("pre_hp_frequency_hz", 200.0),
                ],
            ),
            (
                "Smooth Top",
                &[
                    ("amount", 0.45),
                    ("character", 1.0),
                    ("post_lp_enabled", 1.0),
                    ("post_lp_frequency_hz", 6_000.0),
                ],
            ),
        ],
        EffectType::Saturator => &[
            (
                "Analog Bus",
                &[("drive_db", 3.0), ("shape", 1.0), ("mix", 0.7)],
            ),
            (
                "Folded Lead",
                &[("drive_db", 18.0), ("shape", 2.0), ("output_db", -8.0)],
            ),
            (
                "Asymmetric Fuzz",
                &[("drive_db", 20.0), ("asymmetry", 0.6), ("output_db", -10.0)],
            ),
            (
                "Biased Warmth",
                &[("drive_db", 8.0), ("bias", 0.3), ("output_db", -4.0)],
            ),
        ],
        EffectType::Bitcrush => &[
            ("Eight Bit", &[("bits", 8.0)]),
            (
                "Telephone Crush",
                &[
                    ("bits", 6.0),
                    ("sr_reduce", 6.0),
                    ("post_lp_enabled", 1.0),
                    ("post_lp_frequency_hz", 3_400.0),
                ],
            ),
            ("Aliased Lead", &[("bits", 12.0), ("sr_reduce", 12.0)]),
            (
                "Subtle Dirt",
                &[("bits", 14.0), ("drive_db", 4.0), ("mix", 0.4)],
            ),
        ],
        EffectType::Delay => &[
            (
                "Eighth Feedback Wash",
                &[
                    ("sync", 1.0),
                    ("left_division", 3.0),
                    ("right_division", 3.0),
                    ("feedback", 0.75),
                    ("mix", 0.35),
                ],
            ),
            (
                "Dark Repeats",
                &[
                    ("feedback", 0.6),
                    ("feedback_lp_enabled", 1.0),
                    ("feedback_lp_hz", 2_500.0),
                ],
            ),
            (
                "Thin Repeats",
                &[
                    ("feedback", 0.55),
                    ("feedback_hp_enabled", 1.0),
                    ("feedback_hp_hz", 600.0),
                ],
            ),
            (
                "Ducked Throw",
                &[("feedback", 0.6), ("mix", 0.4), ("duck", 0.7)],
            ),
        ],
        EffectType::Echo => &[
            (
                "Clean Quarter",
                &[("character", 0.0), ("grid", 12.0), ("feedback", 0.4)],
            ),
            (
                "Endless Dub",
                &[
                    ("feedback", 0.85),
                    ("mix", 0.35),
                    ("wear", 0.3),
                    ("low_cut", 300.0),
                ],
            ),
            (
                "Space Wash",
                &[("feedback", 0.7), ("diffusion", 0.8), ("mix", 0.4)],
            ),
            (
                "Lo-Fi Tape",
                &[
                    ("character", 0.8),
                    ("wear", 0.6),
                    ("wow", 0.4),
                    ("flutter", 0.3),
                    ("high_cut", 3_500.0),
                ],
            ),
        ],
        EffectType::Reverb => &[
            (
                "Plate",
                &[
                    ("room_size", 0.55),
                    ("damping", 0.2),
                    ("diffusion", 0.85),
                    ("mix", 0.25),
                ],
            ),
            (
                "Dark Chamber",
                &[
                    ("room_size", 0.7),
                    ("damping", 0.8),
                    ("high_cut_hz", 5_000.0),
                ],
            ),
            (
                "Frozen Pad",
                &[("room_size", 0.95), ("freeze", 1.0), ("mix", 0.5)],
            ),
            (
                "Tight Booth",
                &[("room_size", 0.15), ("damping", 0.6), ("mix", 0.2)],
            ),
            (
                "Pre-delayed Vocal",
                &[
                    ("room_size", 0.6),
                    ("predelay_ms", 60.0),
                    ("low_cut_hz", 200.0),
                ],
            ),
        ],
        EffectType::Phaser => &[
            (
                "Slow Twelve",
                &[("stages", 3.0), ("rate", 0.15), ("feedback", 0.6)],
            ),
            (
                "Fast Shimmer",
                &[("rate", 5.0), ("depth", 0.4), ("mix", 0.35)],
            ),
            ("Stereo Spin", &[("stereo_phase", 180.0), ("rate", 0.8)]),
        ],
        EffectType::AutoPan => &[
            (
                "Triangle Drift",
                &[("shape", 2.0), ("rate", 0.5), ("depth", 0.5)],
            ),
            (
                "Saw Sweep",
                &[("shape", 3.0), ("rate", 1.0), ("depth", 0.8)],
            ),
            (
                "Wide Stereo Gate",
                &[
                    ("shape", 1.0),
                    ("depth", 1.0),
                    ("sync", 5.0),
                    ("smoothing", 0.3),
                ],
            ),
        ],
        EffectType::MultibandDynamics => &[
            (
                "Gentle master",
                &[
                    ("low_ratio", 2.0),
                    ("mid_ratio", 2.0),
                    ("high_ratio", 2.0),
                    ("low_threshold_db", -18.0),
                    ("mid_threshold_db", -18.0),
                    ("high_threshold_db", -18.0),
                ],
            ),
            (
                "Tame the mids",
                &[("mid_threshold_db", -30.0), ("mid_ratio", 5.0)],
            ),
            (
                "Bass tighten",
                &[
                    ("low_threshold_db", -30.0),
                    ("low_ratio", 6.0),
                    ("xover_low_mid_hz", 150.0),
                ],
            ),
            (
                "Bright lift",
                &[("high_makeup_db", 4.0), ("high_ratio", 3.0)],
            ),
            (
                "Drum bus",
                &[
                    ("low_threshold_db", -28.0),
                    ("mid_threshold_db", -26.0),
                    ("attack_ms", 20.0),
                    ("release_ms", 120.0),
                    ("output_db", 2.0),
                ],
            ),
            (
                "Vocal smooth",
                &[
                    ("xover_low_mid_hz", 300.0),
                    ("xover_mid_high_hz", 5_000.0),
                    ("mid_threshold_db", -28.0),
                    ("high_threshold_db", -30.0),
                ],
            ),
            (
                "Loud and dense",
                &[
                    ("low_threshold_db", -36.0),
                    ("mid_threshold_db", -36.0),
                    ("high_threshold_db", -36.0),
                    ("low_makeup_db", 6.0),
                    ("mid_makeup_db", 6.0),
                    ("high_makeup_db", 6.0),
                ],
            ),
        ],
        EffectType::Chorus => &[
            (
                "Slow Ensemble",
                &[("rate", 0.3), ("depth", 0.7), ("delay", 25.0)],
            ),
            (
                "Fast Vibrato",
                &[("rate", 5.0), ("depth", 0.3), ("mix", 1.0)],
            ),
            ("Thick Feedback", &[("feedback", 0.6), ("depth", 0.6)]),
            ("Subtle Width", &[("depth", 0.25), ("mix", 0.3)]),
            (
                "Eighties Keys",
                &[("rate", 0.8), ("depth", 0.6), ("delay", 12.0), ("mix", 0.6)],
            ),
            (
                "Bass Chorus",
                &[("rate", 0.6), ("depth", 0.4), ("mix", 0.35), ("delay", 8.0)],
            ),
        ],
        EffectType::Flanger => &[
            ("Slow Metal", &[("rate", 0.1), ("feedback", 0.85)]),
            ("Negative Hollow", &[("feedback", -0.8)]),
            ("Fast Swirl", &[("rate", 4.0), ("depth", 0.5)]),
            (
                "Short Comb",
                &[("delay", 1.0), ("feedback", 0.7), ("depth", 0.3)],
            ),
            ("Gentle Movement", &[("mix", 0.25), ("feedback", 0.2)]),
            (
                "Wide Jet",
                &[
                    ("rate", 0.25),
                    ("depth", 1.0),
                    ("feedback", 0.75),
                    ("mix", 0.6),
                ],
            ),
        ],
        EffectType::StereoWidener => &[
            ("Extra Wide", &[("width", 1.8)]),
            ("Mono", &[("width", 0.0)]),
            ("Slightly Wide", &[("width", 1.2)]),
            ("Club Safe", &[("width", 1.3), ("bass_mono", 150.0)]),
            ("Mono Below 200", &[("bass_mono", 200.0)]),
            ("Wide Pads", &[("width", 1.6), ("bass_mono", 250.0)]),
        ],
        EffectType::PitchShifter => &[
            ("Down an Octave", &[("semitones", -12.0)]),
            ("Up a Fifth", &[("semitones", 7.0)]),
            ("Up a Fourth", &[("semitones", 5.0)]),
            ("Wide Detune", &[("fine", -20.0), ("grain", 40.0)]),
            ("Grainy Down", &[("semitones", -5.0), ("grain", 20.0)]),
        ],
        EffectType::RingModulator => &[
            ("Low Growl", &[("frequency", 60.0)]),
            ("Bell Tones", &[("frequency", 1_200.0), ("mix", 0.6)]),
            ("Dalek", &[("frequency", 30.0), ("mix", 0.8)]),
            ("High Shimmer", &[("frequency", 4_000.0), ("mix", 0.3)]),
            ("Half Ring", &[("frequency", 330.0), ("mix", 0.5)]),
            ("Siren Base", &[("frequency", 880.0)]),
        ],
        EffectType::FrequencyShifter => &[
            ("Barber Up +3 Hz", &[("shift", 3.0), ("mix", 0.5)]),
            ("Inharmonic +250 Hz", &[("shift", 250.0)]),
            ("Detuned -7 Hz", &[("shift", -7.0), ("mix", 0.5)]),
            ("Alien +1000 Hz", &[("shift", 1_000.0), ("mix", 0.7)]),
            ("Sub Drop -60 Hz", &[("shift", -60.0)]),
            ("Wide Phasing +1 Hz", &[("shift", 1.0), ("mix", 0.5)]),
        ],
        EffectType::Tape => &[
            (
                "Clean Deck",
                &[("drive", 2.0), ("wow", 0.05), ("flutter", 0.05)],
            ),
            (
                "Hot Master",
                &[("drive", 12.0), ("wow", 0.1), ("flutter", 0.08)],
            ),
            (
                "Dull Cassette",
                &[("tone", 5_000.0), ("wow", 0.5), ("flutter", 0.4)],
            ),
            (
                "Warped VHS",
                &[
                    ("wow", 0.9),
                    ("flutter", 0.6),
                    ("tone", 7_000.0),
                    ("drive", 9.0),
                ],
            ),
            ("Saturated Drums", &[("drive", 18.0), ("mix", 0.6)]),
            (
                "Lo-Fi Keys",
                &[("tone", 6_000.0), ("wow", 0.35), ("drive", 8.0)],
            ),
        ],
        EffectType::Exciter => &[
            (
                "Vocal Shine",
                &[("frequency", 6_000.0), ("drive", 12.0), ("amount", 0.25)],
            ),
            (
                "Guitar Edge",
                &[("frequency", 3_000.0), ("drive", 18.0), ("amount", 0.35)],
            ),
            (
                "Bass Definition",
                &[("frequency", 1_200.0), ("drive", 16.0), ("amount", 0.4)],
            ),
            (
                "Master Sparkle",
                &[("frequency", 10_000.0), ("drive", 8.0), ("amount", 0.15)],
            ),
            (
                "Hard Bite",
                &[("frequency", 4_000.0), ("drive", 28.0), ("amount", 0.6)],
            ),
            (
                "Soft Air",
                &[("frequency", 9_000.0), ("drive", 6.0), ("amount", 0.2)],
            ),
        ],
        EffectType::Microshift => &[
            ("Tight Double", &[("detune", 5.0), ("delay", 6.0)]),
            (
                "Wide Lead",
                &[("detune", 15.0), ("delay", 18.0), ("mix", 0.6)],
            ),
            ("Chorus Like", &[("detune", 25.0), ("delay", 20.0)]),
            (
                "Thick Bass",
                &[("detune", 7.0), ("delay", 3.0), ("mix", 0.35)],
            ),
            (
                "Extreme Spread",
                &[("detune", 50.0), ("delay", 30.0), ("mix", 0.7)],
            ),
            (
                "Vocal Air",
                &[("detune", 10.0), ("delay", 15.0), ("mix", 0.3)],
            ),
        ],
        EffectType::Duck => &[
            ("Half Bar Pump", &[("rate", 1.0)]),
            ("Eighth Pump", &[("rate", 3.0), ("amount", 0.6)]),
            ("Gentle Ride", &[("amount", 0.4), ("length", 0.5)]),
            ("Deep Duck", &[("amount", 1.0), ("length", 0.9)]),
            (
                "Sidechain Fast",
                &[
                    ("trigger", 1.0),
                    ("attack", 1.0),
                    ("hold", 10.0),
                    ("release", 90.0),
                ],
            ),
            (
                "Sidechain Low Band",
                &[("trigger", 1.0), ("band", 1.0), ("crossover", 200.0)],
            ),
        ],
        EffectType::Spyglass => &[
            ("Fast Flat", &[("speed", 0.9), ("tilt", 0.0)]),
            ("Slow Tilted", &[("speed", 0.15), ("tilt", 4.5)]),
            ("Medium", &[("speed", 0.6)]),
            ("Pink Tilt", &[("tilt", 3.01)]),
            ("Bright Tilt", &[("tilt", 6.0)]),
        ],
        EffectType::Vocoder => &[
            ("Formant Up", &[("formant", 5.0)]),
            ("Few Bands", &[("bands", 6.0), ("release", 30.0)]),
        ],
        EffectType::Cabinet => &[("Dark Stack", &[("mic", 1.0), ("distance", 0.6)])],
        EffectType::Tremolo => &[("Deep Throb", &[("rate", 3.0), ("depth", 0.9)])],
        EffectType::DeEsser => &[("Gentle", &[("range", 4.0), ("release", 90.0)])],
        EffectType::TransientShaper => &[("Snap", &[("attack", 12.0), ("length", 10.0)])],
        EffectType::Convolution => &[(
            "Tunnel Echoes",
            &[("space", 7.0), ("size", 0.8), ("mix", 0.35)],
        )],
        EffectType::Vinyl => &[("Turntable Wow", &[("wow", 0.6), ("crackle", 0.1)])],
        EffectType::Imager => &[(
            "Bass Anchor",
            &[("xover_1", 200.0), ("width_low", 0.0), ("width_high", 1.5)],
        )],
        EffectType::KeyFinder => &[(
            "Choir Tuning",
            &[("tuning", 432.0), ("auto_tune", 0.0), ("memory", 25.0)],
        )],
        EffectType::Rack | EffectType::ParametricEq | EffectType::Grid => &[],
    }
}

fn instrument_extras(instrument: InstrumentKind) -> &'static [Extra] {
    match instrument {
        InstrumentKind::SubtractiveSynth => &[
            (
                "Sine Sub",
                &[("waveform", 0.0), ("cutoff", 800.0), ("release", 0.2)],
            ),
            (
                "Hoover Saw",
                &[
                    ("detune", 0.3),
                    ("level_2", 0.8),
                    ("waveform_2", 1.0),
                    ("detune_2", -0.3),
                    ("glide", 120.0),
                    ("cutoff", 3_000.0),
                ],
            ),
            (
                "Acid Line",
                &[
                    ("voice_mode", 2.0),
                    ("glide", 80.0),
                    ("cutoff", 600.0),
                    ("resonance", 7.0),
                    ("filter_env", 3.0),
                    ("filter_decay", 0.2),
                    ("filter_type", 1.0),
                ],
            ),
            (
                "Brass Stab",
                &[
                    ("attack", 0.03),
                    ("decay", 0.3),
                    ("sustain", 0.5),
                    ("filter_env", 2.0),
                    ("filter_attack", 0.04),
                    ("filter_decay", 0.4),
                    ("cutoff", 1_500.0),
                ],
            ),
            (
                "Hollow Square",
                &[("waveform", 2.0), ("filter_type", 3.0), ("cutoff", 1_200.0)],
            ),
            (
                "Thin Pluck",
                &[
                    ("filter_type", 2.0),
                    ("cutoff", 400.0),
                    ("sustain", 0.0),
                    ("decay", 0.25),
                ],
            ),
            (
                "Vibrato Lead",
                &[
                    ("voice_mode", 1.0),
                    ("lfo_target", 1.0),
                    ("lfo_rate", 5.5),
                    ("lfo_amount", 0.15),
                    ("glide", 40.0),
                ],
            ),
            (
                "Sub Bass Mono",
                &[
                    ("voice_mode", 1.0),
                    ("waveform", 3.0),
                    ("sub", 0.8),
                    ("cutoff", 400.0),
                    ("octave", -1.0),
                ],
            ),
            (
                "Noisy Hat",
                &[
                    ("noise", 1.0),
                    ("level_2", 0.0),
                    ("volume", 0.5),
                    ("sustain", 0.0),
                    ("decay", 0.06),
                    ("release", 0.05),
                    ("filter_type", 2.0),
                    ("cutoff", 7_000.0),
                ],
            ),
            (
                "Fifth Stack",
                &[("level_2", 0.7), ("detune_2", 7.0), ("waveform_2", 1.0)],
            ),
        ],
        InstrumentKind::Sampler => &[
            ("Soft Attack", &[("attack", 0.08), ("release", 0.4)]),
            ("Octave Down", &[("tune", -12.0)]),
            ("Octave Up", &[("tune", 12.0)]),
            ("Dark Filter", &[("filter_type", 1.0), ("cutoff", 1_500.0)]),
            (
                "Filter Pluck",
                &[
                    ("filter_type", 1.0),
                    ("cutoff", 500.0),
                    ("filter_env", 3.0),
                    ("filter_decay", 0.25),
                ],
            ),
            ("Gliding Mono", &[("glide", 150.0)]),
            ("Velocity Flat", &[("velocity_amount", 0.0)]),
            (
                "Detuned Tape",
                &[
                    ("fine", -25.0),
                    ("lfo_target", 1.0),
                    ("lfo_rate", 0.7),
                    ("lfo_amount", 0.1),
                ],
            ),
        ],
        InstrumentKind::WavetableSynth => &[
            (
                "Formant Lead",
                &[
                    ("osc_a_table", 2.0),
                    ("osc_a_position", 0.4),
                    ("lfo_amount", 0.3),
                    ("lfo_rate", 0.5),
                    ("lfo_destination", 1.0),
                ],
            ),
            (
                "Pulse Bass",
                &[
                    ("osc_a_table", 3.0),
                    ("osc_a_position", 0.5),
                    ("osc_a_octave", -1.0),
                    ("cutoff", 1_200.0),
                    ("voices", 1.0),
                ],
            ),
            (
                "Wide Unison",
                &[("osc_a_unison", 6.0), ("osc_a_detune", 25.0)],
            ),
            (
                "Two Oscillator Pad",
                &[
                    ("osc_b_level", 0.6),
                    ("osc_b_detune", 12.0),
                    ("attack", 0.6),
                    ("release", 1.5),
                ],
            ),
            (
                "Warped Growl",
                &[
                    ("osc_a_warp", 0.8),
                    ("drive", 0.6),
                    ("cutoff", 2_500.0),
                    ("resonance", 0.4),
                ],
            ),
            (
                "Soft Keys",
                &[
                    ("osc_a_table", 0.0),
                    ("osc_a_position", 0.2),
                    ("decay", 0.8),
                    ("sustain", 0.3),
                ],
            ),
            (
                "Sync Sweep",
                &[
                    ("osc_a_table", 4.0),
                    ("env2_amount", 0.8),
                    ("env2_destination", 0.0),
                    ("env2_decay", 0.6),
                ],
            ),
            (
                "Harmonic Bell",
                &[
                    ("osc_a_table", 1.0),
                    ("osc_a_position", 0.9),
                    ("attack", 0.002),
                    ("decay", 1.2),
                    ("sustain", 0.0),
                    ("release", 1.0),
                ],
            ),
        ],
        InstrumentKind::FmSynth => &[
            (
                "Glass Bell",
                &[
                    ("op_b_ratio", 3.5),
                    ("op_b_level", -10.0),
                    ("op_a_decay", 2.0),
                    ("op_a_sustain", 0.0),
                    ("op_a_release", 1.5),
                ],
            ),
            (
                "Wood Mallet",
                &[
                    ("op_b_ratio", 4.0),
                    ("op_b_level", -14.0),
                    ("op_b_decay", 0.08),
                    ("op_a_decay", 0.4),
                    ("op_a_sustain", 0.0),
                ],
            ),
            (
                "Growl Bass",
                &[
                    ("op_b_ratio", 0.5),
                    ("op_b_level", -6.0),
                    ("op_b_feedback", 0.4),
                    ("voices", 1.0),
                ],
            ),
            (
                "Soft Sine Pad",
                &[
                    ("op_a_attack", 0.6),
                    ("op_a_release", 1.5),
                    ("op_b_level", -30.0),
                ],
            ),
            (
                "Metallic Hit",
                &[
                    ("op_b_ratio", 7.1),
                    ("op_b_level", -4.0),
                    ("op_a_decay", 0.3),
                    ("op_a_sustain", 0.0),
                ],
            ),
            (
                "Feedback Lead",
                &[
                    ("op_a_feedback", 0.5),
                    ("op_b_level", -24.0),
                    ("voices", 1.0),
                ],
            ),
            (
                "Bright Clav",
                &[
                    ("op_b_ratio", 2.0),
                    ("op_b_level", -8.0),
                    ("op_b_decay", 0.2),
                    ("op_b_sustain", 0.2),
                    ("op_a_decay", 0.5),
                    ("op_a_sustain", 0.2),
                ],
            ),
            ("Wobbling Motion", &[("motion", 0.7), ("lfo_rate", 2.0)]),
        ],
        InstrumentKind::PluckedString => &[
            (
                "Harp",
                &[("damping", 0.3), ("decay", 1.5), ("release", 1.0)],
            ),
            (
                "Muted Pluck",
                &[("damping", 0.9), ("decay", 0.15), ("sustain", 0.0)],
            ),
            (
                "Koto",
                &[("damping", 0.45), ("stretch", 0.3), ("decay", 0.8)],
            ),
            (
                "Sitar Buzz",
                &[("stretch", 0.8), ("damping", 0.2), ("decay", 1.2)],
            ),
            ("Soft Velocity", &[("velocity", 0.3)]),
            (
                "Long Sustain",
                &[("sustain", 1.0), ("decay", 3.0), ("release", 2.0)],
            ),
            (
                "Mono Bass Pick",
                &[("voices", 1.0), ("damping", 0.75), ("volume", 0.0)],
            ),
            (
                "Bright Mandolin",
                &[("damping", 0.1), ("decay", 0.3), ("sustain", 0.2)],
            ),
        ],
        InstrumentKind::AnalogDrums => &[
            (
                "Long Boom",
                &[("kick_decay", 1.2), ("kick_sweep", 0.7), ("tune", -3.0)],
            ),
            (
                "Short Click Kit",
                &[
                    ("kick_decay", 0.15),
                    ("snare_decay", 0.08),
                    ("hat_decay", 0.02),
                ],
            ),
            (
                "Bright Snare",
                &[("snare_snap", 1.0), ("snare_decay", 0.25)],
            ),
            ("Open Hats", &[("hat_decay", 0.18), ("cymbal_decay", 2.5)]),
            ("Tuned Up", &[("tune", 5.0)]),
            ("Deep Toms", &[("tom_decay", 0.9), ("tune", -5.0)]),
            (
                "Lo-Fi Crunch",
                &[("drive", 0.7), ("hat_decay", 0.04), ("volume", -9.0)],
            ),
            (
                "Trap Kick",
                &[
                    ("kick_decay", 1.4),
                    ("kick_sweep", 0.3),
                    ("snare_snap", 0.8),
                ],
            ),
            (
                "Soft Jazz",
                &[
                    ("drive", 0.0),
                    ("snare_snap", 0.3),
                    ("cymbal_decay", 3.0),
                    ("kick_decay", 0.3),
                ],
            ),
        ],
        _ => &[],
    }
}
