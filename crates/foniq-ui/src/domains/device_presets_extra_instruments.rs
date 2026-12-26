//! Extras of the instruments.

use super::*;

pub(super) fn instrument_extras(instrument: InstrumentKind) -> &'static [Extra] {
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
                    ("clap_decay", 0.112),
                    ("hat_decay", 0.02),
                ],
            ),
            (
                "Bright Snare",
                &[
                    ("snare_snap", 1.0),
                    ("snare_decay", 0.25),
                    ("clap_decay", 0.35),
                ],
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
