//! The stored parameter keys of every built-in device.

use super::*;

pub(super) const GAIN_KEYS: [&str; 5] = [
    "gain",
    "left_trim_db",
    "right_trim_db",
    "left_polarity",
    "right_polarity",
];

/// Native EQ parameters a preset stores: everything but the soloed band,
/// which is a listening aid rather than part of the sound. Switches must be
/// exactly on or off.
pub(super) const EQ_KEYS: [(usize, &str, bool); 21] = {
    use foniq_dsp::eq::param::*;
    [
        (GAIN[0], "lf_gain_db", false),
        (FREQUENCY[0], "lf_frequency_hz", false),
        (SHAPE[0], "lf_bell", true),
        (GAIN[1], "lmf_gain_db", false),
        (FREQUENCY[1], "lmf_frequency_hz", false),
        (SHAPE[1], "lmf_q", false),
        (GAIN[2], "hmf_gain_db", false),
        (FREQUENCY[2], "hmf_frequency_hz", false),
        (SHAPE[2], "hmf_q", false),
        (GAIN[3], "hf_gain_db", false),
        (FREQUENCY[3], "hf_frequency_hz", false),
        (SHAPE[3], "hf_bell", true),
        (ENABLE[0], "lf_enabled", true),
        (ENABLE[1], "lmf_enabled", true),
        (ENABLE[2], "hmf_enabled", true),
        (ENABLE[3], "hf_enabled", true),
        (HP_ENABLED, "low_cut_enabled", true),
        (HP_FREQUENCY, "low_cut_hz", false),
        (LP_ENABLED, "high_cut_enabled", true),
        (LP_FREQUENCY, "high_cut_hz", false),
        (OUTPUT, "output_db", false),
    ]
};

/// Native Compressor parameters a preset stores: everything but detector
/// listening, which is a monitoring aid rather than part of the sound.
pub(super) const COMPRESSOR_KEYS: [(usize, &str, bool); 16] = {
    use foniq_dsp::compressor::param::*;
    [
        (THRESHOLD, "threshold_db", false),
        (RATIO, "ratio", false),
        (ATTACK, "attack_ms", false),
        (RELEASE, "release_ms", false),
        (MAKEUP, "makeup_db", false),
        (MIX, "mix", false),
        (KNEE, "knee_db", false),
        (HP_ENABLED, "hp_enabled", true),
        (HP_FREQUENCY, "hp_frequency_hz", false),
        (LP_ENABLED, "lp_enabled", true),
        (LP_FREQUENCY, "lp_frequency_hz", false),
        (DETECTOR_MODE, "detector_mode", true),
        (AUTO_RELEASE, "auto_release", true),
        (STEREO_LINK, "stereo_link", true),
        (RANGE_ENABLED, "range_enabled", true),
        (RANGE, "range_db", false),
    ]
};

/// Every native Filter parameter; its type, slope, source and sync are
/// choices.
pub(super) const FILTER_KEYS: [(usize, &str, bool); 13] = {
    use foniq_dsp::filter::param::*;
    [
        (CUTOFF, "cutoff_hz", false),
        (RESONANCE, "resonance_q", false),
        (MODE, "mode", true),
        (SLOPE, "slope", true),
        (DRIVE, "drive_db", false),
        (MIX, "mix", false),
        (MOD_SOURCE, "mod_source", true),
        (RATE, "rate_hz", false),
        (DEPTH, "depth_octaves", false),
        (SYNC, "sync", true),
        (STEREO_PHASE, "stereo_phase_degrees", false),
        (ENV_ATTACK, "envelope_attack_ms", false),
        (ENV_RELEASE, "envelope_release_ms", false),
    ]
};

/// Native Gate parameters a preset stores: everything but detector
/// audition, which is a listening aid rather than part of the sound.
pub(super) const GATE_KEYS: [(usize, &str, bool); 14] = {
    use foniq_dsp::gate::param::*;
    [
        (THRESHOLD, "threshold_db", false),
        (ATTACK, "attack_ms", false),
        (RELEASE, "release_ms", false),
        (HOLD, "hold_ms", false),
        (HYSTERESIS, "hysteresis_db", false),
        (RANGE_ENABLED, "range_enabled", true),
        (RANGE, "range_db", false),
        (MODE, "mode", true),
        (EXPANSION_RATIO, "expansion_ratio", false),
        (HP_ENABLED, "hp_enabled", true),
        (HP_FREQUENCY, "hp_frequency_hz", false),
        (LP_ENABLED, "lp_enabled", true),
        (LP_FREQUENCY, "lp_frequency_hz", false),
        (MIX, "mix", false),
    ]
};

/// Every native Drive parameter; its character, oversampling and filter
/// switches are choices.
pub(super) const DRIVE_KEYS: [(usize, &str, bool); 10] = {
    use foniq_dsp::drive::param::*;
    [
        (AMOUNT, "amount", false),
        (TONE, "tone", false),
        (OUTPUT, "output", false),
        (MIX, "mix", false),
        (CHARACTER, "character", true),
        (QUALITY, "quality", true),
        (PRE_HP_ENABLED, "pre_hp_enabled", true),
        (PRE_HP_FREQUENCY, "pre_hp_frequency_hz", false),
        (POST_LP_ENABLED, "post_lp_enabled", true),
        (POST_LP_FREQUENCY, "post_lp_frequency_hz", false),
    ]
};

/// Every native Bitcrush parameter; its rounding, dither and filter
/// switches are choices.
pub(super) const BITCRUSH_KEYS: [(usize, &str, bool); 9] = {
    use foniq_dsp::bitcrush::param::*;
    [
        (BITS, "bits", false),
        (SR_REDUCE, "sr_reduce", false),
        (MIX, "mix", false),
        (DRIVE_DB, "drive_db", false),
        (ROUNDING, "rounding", true),
        (DITHER, "dither", true),
        (JITTER, "jitter", false),
        (POST_LP_ENABLED, "post_lp_enabled", true),
        (POST_LP_HZ, "post_lp_frequency_hz", false),
    ]
};

/// Every native Delay parameter; its sync, divisions, modifiers, routing,
/// link, filter switches and time change are choices.
pub(super) const DELAY_KEYS: [(usize, &str, bool); 17] = {
    use foniq_dsp::delay::param::*;
    [
        (TIME_MS, "time_ms", false),
        (FEEDBACK, "feedback", false),
        (MIX, "mix", false),
        (SYNC, "sync", true),
        (LEFT_DIVISION, "left_division", true),
        (LEFT_MODIFIER, "left_modifier", true),
        (ROUTING, "routing", true),
        (LINK, "link", true),
        (RIGHT_TIME_MS, "right_time_ms", false),
        (RIGHT_DIVISION, "right_division", true),
        (RIGHT_MODIFIER, "right_modifier", true),
        (FEEDBACK_HP_ENABLED, "feedback_hp_enabled", true),
        (FEEDBACK_HP_HZ, "feedback_hp_hz", false),
        (FEEDBACK_LP_ENABLED, "feedback_lp_enabled", true),
        (FEEDBACK_LP_HZ, "feedback_lp_hz", false),
        (DUCK, "duck", false),
        (TIME_CHANGE, "time_change", true),
    ]
};

/// Every native Echo parameter.
pub(super) const ECHO_KEYS: [(usize, &str, bool); 17] = {
    use foniq_dsp::echo::param::*;
    [
        (TIME_MS, "time_ms", false),
        (SYNC, "sync", true),
        (GRID, "grid", true),
        (FEEDBACK, "feedback", false),
        (MIX, "mix", false),
        (MODE, "mode", true),
        (CHARACTER, "character", false),
        (TONE, "tone", false),
        (STYLE, "tape_character", true),
        (WEAR, "wear", false),
        (WOW, "wow", false),
        (FLUTTER, "flutter", false),
        (SATURATION, "saturation", false),
        (DIFFUSION, "diffusion", false),
        (DUCK, "duck", false),
        (LOW_CUT, "low_cut", false),
        (HIGH_CUT, "high_cut", false),
    ]
};

/// Every native Saturator parameter.
pub(super) const SATURATOR_KEYS: [(usize, &str, bool); 15] = {
    use foniq_dsp::saturator::param::*;
    [
        (DRIVE_DB, "drive_db", false),
        (BIAS, "bias", false),
        (OUTPUT_DB, "output_db", false),
        (MIX, "mix", false),
        (AUTO_GAIN, "auto_gain", true),
        (SHAPE, "shape", true),
        (CURVE, "curve", false),
        (ASYMMETRY, "asymmetry", false),
        (PRE_FILTER, "pre_filter", true),
        (POST_FILTER, "post_filter", true),
        (DC_REMOVAL, "dc_removal", true),
        (QUALITY, "quality", true),
        (CUSTOM_LOW, "custom_low_db", false),
        (CUSTOM_MID, "custom_mid_db", false),
        (CUSTOM_HIGH, "custom_high_db", false),
    ]
};

/// Every native Limiter parameter.
/// Native Multiband Dynamics parameters a preset stores: all of them.
pub(super) const MULTIBAND_DYNAMICS_KEYS: [(usize, &str, bool); 14] = {
    use foniq_dsp::multiband_dynamics::param::*;
    [
        (XOVER_LOW_MID, "xover_low_mid_hz", false),
        (XOVER_MID_HIGH, "xover_mid_high_hz", false),
        (ATTACK, "attack_ms", false),
        (RELEASE, "release_ms", false),
        (OUTPUT_DB, "output_db", false),
        (LOW_THRESHOLD, "low_threshold_db", false),
        (LOW_RATIO, "low_ratio", false),
        (LOW_MAKEUP, "low_makeup_db", false),
        (MID_THRESHOLD, "mid_threshold_db", false),
        (MID_RATIO, "mid_ratio", false),
        (MID_MAKEUP, "mid_makeup_db", false),
        (HIGH_THRESHOLD, "high_threshold_db", false),
        (HIGH_RATIO, "high_ratio", false),
        (HIGH_MAKEUP, "high_makeup_db", false),
    ]
};

pub(super) const LIMITER_KEYS: [(usize, &str, bool); 8] = {
    use foniq_dsp::limiter::param::*;
    [
        (INPUT_DB, "input_db", false),
        (CEILING_DB, "ceiling_db", false),
        (RELEASE_MS, "release_ms", false),
        (STYLE, "style", true),
        (LOOKAHEAD_MS, "lookahead_ms", false),
        (STEREO_LINK, "stereo_link", false),
        (QUALITY, "quality", true),
        (TRUE_PEAK, "true_peak", true),
    ]
};

pub(super) const MAXIMIZER_KEYS: [(usize, &str, bool); 8] = {
    use foniq_dsp::maximizer::param::*;
    [
        (THRESHOLD_DB, "threshold_db", false),
        (CEILING_DB, "ceiling_db", false),
        (RELEASE_MS, "release_ms", false),
        (DENSITY, "density", false),
        (CHARACTER, "character", true),
        (STEREO_LINK, "stereo_link", false),
        (TRUE_PEAK, "true_peak", true),
        (GAIN_MATCH, "gain_match", true),
    ]
};

/// A preset sets how Spyglass shows the signal; Reset is not a setting.
pub(super) const SPYGLASS_KEYS: [(usize, &str, bool); 3] = {
    use foniq_dsp::spyglass::param::*;
    [
        (SPEED, "speed", false),
        (TILT, "tilt", false),
        (VIEW, "view", true),
    ]
};

/// Every native Reverb parameter; its sync and freeze are choices.
pub(super) const REVERB_KEYS: [(usize, &str, bool); 10] = {
    use foniq_dsp::reverb::param::*;
    [
        (ROOM_SIZE, "room_size", false),
        (DAMPING, "damping", false),
        (MIX, "mix", false),
        (PREDELAY_MS, "predelay_ms", false),
        (PREDELAY_SYNC, "predelay_sync", true),
        (WIDTH, "width", false),
        (DIFFUSION, "diffusion", false),
        (LOW_CUT_HZ, "low_cut_hz", false),
        (HIGH_CUT_HZ, "high_cut_hz", false),
        (FREEZE, "freeze", true),
    ]
};

pub(super) const PHASER_KEYS: [(usize, &str, bool); 10] = {
    use foniq_dsp::phaser::param::*;
    [
        (RATE, "rate", false),
        (DEPTH, "depth", false),
        (FEEDBACK, "feedback", false),
        (MIX, "mix", false),
        (CENTRE, "centre", false),
        (STAGES, "stages", true),
        (STEREO_PHASE, "stereo_phase", false),
        (POLARITY, "polarity", true),
        (SHAPE, "shape", true),
        (SYNC, "sync", true),
    ]
};

pub(super) const CHORUS_KEYS: [(usize, &str, bool); 5] = {
    use foniq_dsp::chorus::param::*;
    [
        (RATE, "rate", false),
        (DEPTH, "depth", false),
        (DELAY, "delay", false),
        (FEEDBACK, "feedback", false),
        (MIX, "mix", false),
    ]
};

pub(super) const FLANGER_KEYS: [(usize, &str, bool); 5] = {
    use foniq_dsp::flanger::param::*;
    [
        (RATE, "rate", false),
        (DEPTH, "depth", false),
        (DELAY, "delay", false),
        (FEEDBACK, "feedback", false),
        (MIX, "mix", false),
    ]
};

pub(super) const STEREO_WIDENER_KEYS: [(usize, &str, bool); 2] = {
    use foniq_dsp::stereo_widener::param::*;
    [(WIDTH, "width", false), (BASS_MONO, "bass_mono", false)]
};

pub(super) const PITCH_SHIFTER_KEYS: [(usize, &str, bool); 3] = {
    use foniq_dsp::pitch_shifter::param::*;
    [
        (SEMITONES, "semitones", false),
        (FINE, "fine", false),
        (GRAIN, "grain", false),
    ]
};

pub(super) const RING_MODULATOR_KEYS: [(usize, &str, bool); 2] = {
    use foniq_dsp::ring_modulator::param::*;
    [(FREQUENCY, "frequency", false), (MIX, "mix", false)]
};

pub(super) const TAPE_KEYS: [(usize, &str, bool); 5] = {
    use foniq_dsp::tape::param::*;
    [
        (DRIVE_DB, "drive", false),
        (WOW, "wow", false),
        (FLUTTER, "flutter", false),
        (TONE, "tone", false),
        (MIX, "mix", false),
    ]
};

pub(super) const EXCITER_KEYS: [(usize, &str, bool); 3] = {
    use foniq_dsp::exciter::param::*;
    [
        (FREQUENCY, "frequency", false),
        (DRIVE_DB, "drive", false),
        (AMOUNT, "amount", false),
    ]
};

pub(super) const VOCODER_KEYS: [(usize, &str, bool); 10] = {
    use foniq_dsp::vocoder::param::*;
    [
        (CARRIER, "carrier", true),
        (PITCH, "pitch", false),
        (BANDS, "bands", true),
        (LOW, "low", false),
        (HIGH, "high", false),
        (FORMANT, "formant", false),
        (ATTACK, "attack", false),
        (RELEASE, "release", false),
        (MIX, "mix", false),
        (GAIN, "gain", false),
    ]
};

pub(super) const CABINET_KEYS: [(usize, &str, bool); 5] = {
    use foniq_dsp::cabinet::param::*;
    [
        (MODEL, "cabinet", true),
        (MIC, "mic", false),
        (DISTANCE, "distance", false),
        (MIX, "mix", false),
        (OUTPUT, "output", false),
    ]
};

pub(super) const CONVOLUTION_KEYS: [(usize, &str, bool); 16] = {
    use foniq_dsp::convolution::param::*;
    [
        (SPACE, "space", true),
        (TIME, "time", false),
        (SIZE, "size", false),
        (PRE_DELAY, "pre_delay", false),
        (ER_TAIL_SPLIT, "er_tail_split", false),
        (ER_TAIL_MIX, "er_tail_mix", false),
        (REVERSE, "reverse", true),
        (WIDTH, "width", false),
        (LOW_FREQ, "low_freq", false),
        (LOW_GAIN, "low_gain", false),
        (MID_FREQ, "mid_freq", false),
        (MID_GAIN, "mid_gain", false),
        (HIGH_FREQ, "high_freq", false),
        (HIGH_GAIN, "high_gain", false),
        (MIX, "mix", false),
        (OUTPUT, "output", false),
    ]
};

pub(super) const VINYL_KEYS: [(usize, &str, bool); 8] = {
    use foniq_dsp::vinyl::param::*;
    [
        (TRACING, "tracing", false),
        (TRACING_FREQUENCY, "tracing_frequency", false),
        (PINCH, "pinch", false),
        (CRACKLE, "crackle", false),
        (DENSITY, "density", false),
        (AGE, "age", false),
        (WOW, "wow", false),
        (MIX, "mix", false),
    ]
};

pub(super) const MICROSHIFT_KEYS: [(usize, &str, bool); 3] = {
    use foniq_dsp::microshift::param::*;
    [
        (DETUNE_CENTS, "detune", false),
        (DELAY_MS, "delay", false),
        (MIX, "mix", false),
    ]
};

pub(super) const TREMOLO_KEYS: [(usize, &str, bool); 6] = {
    use foniq_dsp::tremolo::param::*;
    [
        (RATE, "rate", false),
        (DEPTH, "depth", false),
        (SHAPE, "shape", false),
        (SPREAD, "spread", false),
        (OUTPUT, "output", false),
        (SYNC, "sync", true),
    ]
};

pub(super) const DE_ESSER_KEYS: [(usize, &str, bool); 7] = {
    use foniq_dsp::de_esser::param::*;
    [
        (FREQUENCY, "frequency", false),
        (THRESHOLD, "threshold", false),
        (RANGE, "range", false),
        (WIDTH, "width", false),
        (RELEASE, "release", false),
        (OUTPUT, "output", false),
        (LISTEN, "listen", true),
    ]
};

pub(super) const TRANSIENT_SHAPER_KEYS: [(usize, &str, bool); 5] = {
    use foniq_dsp::transient_shaper::param::*;
    [
        (ATTACK, "attack", false),
        (LENGTH, "length", false),
        (SUSTAIN, "sustain", false),
        (OUTPUT, "output", false),
        (MIX, "mix", false),
    ]
};

pub(super) const IMAGER_KEYS: [(usize, &str, bool); 7] = {
    use foniq_dsp::imager::param::*;
    [
        (XOVER_1, "xover_1", false),
        (XOVER_2, "xover_2", false),
        (XOVER_3, "xover_3", false),
        (WIDTH_LOW, "width_low", false),
        (WIDTH_LOW_MID, "width_low_mid", false),
        (WIDTH_HIGH_MID, "width_high_mid", false),
        (WIDTH_HIGH, "width_high", false),
    ]
};

pub(super) const DISTORTION_KEYS: [(usize, &str, bool); 7] = {
    use foniq_dsp::distortion::param::*;
    [
        (TYPE, "type", true),
        (DRIVE, "drive", false),
        (TONE, "tone", false),
        (TIGHT, "tight", false),
        (BIAS, "bias", false),
        (OUTPUT, "output", false),
        (MIX, "mix", false),
    ]
};

pub(super) const KEY_MATCH_KEYS: [(usize, &str, bool); 6] = {
    use foniq_dsp::key_match::param::*;
    [
        (MODE, "mode", true),
        (KEY, "key", true),
        (SCALE, "scale", true),
        (SPEED, "speed", false),
        (AMOUNT, "amount", false),
        (MIX, "mix", false),
    ]
};

pub(super) const KEY_FINDER_KEYS: [(usize, &str, bool); 5] = {
    use foniq_dsp::key_finder::param::*;
    [
        (MEMORY, "memory", false),
        (TUNING, "tuning", false),
        (LOW_CUT, "low_cut", false),
        (PROFILE, "profile", false),
        (AUTO_TUNE, "auto_tune", false),
    ]
};

pub(super) const DUCK_KEYS: [(usize, &str, bool); 11] = {
    use foniq_dsp::duck::param::*;
    [
        (TRIGGER, "trigger", true),
        (RATE, "rate", true),
        (CURVE, "curve", true),
        (AMOUNT, "amount", false),
        (LENGTH, "length", false),
        (ATTACK, "attack", false),
        (HOLD, "hold", false),
        (RELEASE, "release", false),
        (THRESHOLD, "threshold", false),
        (BAND, "band", true),
        (CROSSOVER, "crossover", false),
    ]
};

pub(super) const ANALOG_DRUMS_KEYS: [(usize, &str, bool); 45] = {
    use foniq_instruments::analog_drums::param::*;
    [
        (TUNE, "tune", false),
        (KICK_DECAY, "kick_decay", false),
        (KICK_SWEEP, "kick_sweep", false),
        (SNARE_DECAY, "snare_decay", false),
        (SNARE_SNAP, "snare_snap", false),
        (HAT_DECAY, "hat_decay", false),
        (TOM_DECAY, "tom_decay", false),
        (CYMBAL_DECAY, "cymbal_decay", false),
        (DRIVE, "drive", false),
        (VOLUME_DB, "volume", false),
        (KICK_PITCH, "kick_pitch", false),
        (KICK_CLICK, "kick_click", false),
        (SNARE_TONE, "snare_tone", false),
        (HAT_TONE, "hat_tone", false),
        (KICK_LEVEL, "kick_level", false),
        (SNARE_LEVEL, "snare_level", false),
        (CLAP_LEVEL, "clap_level", false),
        (HAT_LEVEL, "hat_level", false),
        (TOM_LEVEL, "tom_level", false),
        (CYMBAL_LEVEL, "cymbal_level", false),
        (CLAP_TONE, "clap_tone", false),
        (CLAP_SPREAD, "clap_spread", false),
        (OPEN_HAT, "open_hat", false),
        (TOM_TUNE, "tom_tune", false),
        (TOM_SWEEP, "tom_sweep", false),
        (CYMBAL_TONE, "cymbal_tone", false),
        (KICK_ATTACK, "kick_attack", false),
        (KICK_SUSTAIN, "kick_sustain", false),
        (KICK_RELEASE, "kick_release", false),
        (SNARE_ATTACK, "snare_attack", false),
        (SNARE_SUSTAIN, "snare_sustain", false),
        (SNARE_RELEASE, "snare_release", false),
        (CLAP_ATTACK, "clap_attack", false),
        (CLAP_SUSTAIN, "clap_sustain", false),
        (CLAP_RELEASE, "clap_release", false),
        (HAT_ATTACK, "hat_attack", false),
        (HAT_SUSTAIN, "hat_sustain", false),
        (HAT_RELEASE, "hat_release", false),
        (TOM_ATTACK, "tom_attack", false),
        (TOM_SUSTAIN, "tom_sustain", false),
        (TOM_RELEASE, "tom_release", false),
        (CYMBAL_ATTACK, "cymbal_attack", false),
        (CYMBAL_SUSTAIN, "cymbal_sustain", false),
        (CYMBAL_RELEASE, "cymbal_release", false),
        (CLAP_DECAY, "clap_decay", false),
    ]
};

pub(super) const MALLETS_KEYS: [(usize, &str, bool); 12] = {
    use foniq_instruments::mallets::param::*;
    [
        (TYPE, "type", true),
        (HARDNESS, "hardness", false),
        (NOISE, "noise", false),
        (POSITION, "position", false),
        (DECAY, "decay", false),
        (MATERIAL, "material", false),
        (INHARMONIC, "inharmonic", false),
        (RELEASE, "release", false),
        (TUNE, "tune", false),
        (VELOCITY, "velocity", false),
        (VOICES, "voices", true),
        (VOLUME_DB, "volume", false),
    ]
};

pub(super) const HYBRID_KEYS: [(usize, &str, bool); 28] = {
    use foniq_instruments::hybrid::param::*;
    [
        (OSCILLATOR, "oscillator", true),
        (SHAPE, "shape", false),
        (TIMBRE, "timbre", false),
        (OCTAVE, "octave", true),
        (TUNE, "tune", false),
        (SUB, "sub", false),
        (NOISE, "noise", false),
        (FILTER, "filter", true),
        (CUTOFF, "cutoff", false),
        (RESONANCE, "resonance", false),
        (CHARACTER, "character", false),
        (KEY_TRACK, "key_track", false),
        (FILTER_ENV, "filter_env", false),
        (F_ATTACK, "filter_attack", false),
        (F_DECAY, "filter_decay", false),
        (F_SUSTAIN, "filter_sustain", false),
        (F_RELEASE, "filter_release", false),
        (ENV_MODE, "env_mode", true),
        (ATTACK, "attack", false),
        (DECAY, "decay", false),
        (SUSTAIN, "sustain", false),
        (RELEASE, "release", false),
        (GLIDE, "glide", false),
        (VOICES, "voices", true),
        (VOICE_MODE, "voice_mode", true),
        (VELOCITY, "velocity", false),
        (VOLUME_DB, "volume", false),
        (TABLE, "table", true),
    ]
};

pub(super) const GRANULAR_KEYS: [(usize, &str, bool); 28] = {
    use foniq_instruments::granular::param::*;
    [
        (SOURCE, "source", true),
        (POSITION, "position", false),
        (SCAN, "scan", false),
        (SPRAY, "spray", false),
        (REVERSE, "reverse", false),
        (SIZE, "size", false),
        (DENSITY, "density", false),
        (SKEW, "skew", false),
        (WINDOW, "window", false),
        (JITTER, "jitter", false),
        (SPREAD, "spread", false),
        (OCTAVE, "octave", true),
        (TUNE, "tune", false),
        (FILTER_TYPE, "filter", true),
        (CUTOFF, "cutoff", false),
        (RESONANCE, "resonance", false),
        (FILTER_ENV, "filter_env", false),
        (F_ATTACK, "filter_attack", false),
        (F_DECAY, "filter_decay", false),
        (F_SUSTAIN, "filter_sustain", false),
        (F_RELEASE, "filter_release", false),
        (ATTACK, "attack", false),
        (DECAY, "decay", false),
        (SUSTAIN, "sustain", false),
        (RELEASE, "release", false),
        (VOICES, "voices", true),
        (VELOCITY, "velocity", false),
        (VOLUME_DB, "volume", false),
    ]
};

pub(super) const FREQUENCY_SHIFTER_KEYS: [(usize, &str, bool); 2] = {
    use foniq_dsp::frequency_shifter::param::*;
    [(SHIFT, "shift", false), (MIX, "mix", false)]
};

/// Shape is stored as it is, since older projects can sit between two
/// shapes.
pub(super) const AUTO_PAN_KEYS: [(usize, &str, bool); 9] = {
    use foniq_dsp::auto_pan::param::*;
    [
        (RATE, "rate", false),
        (DEPTH, "depth", false),
        (SHAPE, "shape", false),
        (MODE, "mode", true),
        (PHASE, "phase", false),
        (OFFSET, "offset", false),
        (SMOOTHING, "smoothing", false),
        (SYNC, "sync", true),
        (RETRIGGER, "retrigger", true),
    ]
};

/// Every Subtractive Synth control. Shapes, types, modes and counts are
/// whole.
/// Every FM Synth parameter, in index order.
pub(super) const FM_KEYS: [&str; foniq_instruments::fm::param::COUNT] = [
    "op_a_ratio",
    "op_a_fine",
    "op_a_level",
    "op_a_feedback",
    "op_a_key_track",
    "op_a_attack",
    "op_a_decay",
    "op_a_sustain",
    "op_a_release",
    "op_b_ratio",
    "op_b_fine",
    "op_b_level",
    "op_b_feedback",
    "op_b_key_track",
    "op_b_attack",
    "op_b_decay",
    "op_b_sustain",
    "op_b_release",
    "op_c_ratio",
    "op_c_fine",
    "op_c_level",
    "op_c_feedback",
    "op_c_key_track",
    "op_c_attack",
    "op_c_decay",
    "op_c_sustain",
    "op_c_release",
    "op_d_ratio",
    "op_d_fine",
    "op_d_level",
    "op_d_feedback",
    "op_d_key_track",
    "op_d_attack",
    "op_d_decay",
    "op_d_sustain",
    "op_d_release",
    "algorithm",
    "brightness",
    "decay",
    "motion",
    "lfo_shape",
    "lfo_rate",
    "lfo_destination",
    "velocity",
    "voices",
    "volume",
];

/// Every Wavetable Synth parameter, in index order.
pub(super) const WAVETABLE_KEYS: [&str; foniq_instruments::wavetable::param::COUNT] = [
    "osc_a_table",
    "osc_a_position",
    "osc_a_warp",
    "osc_a_detune",
    "osc_a_unison",
    "osc_a_level",
    "osc_a_octave",
    "osc_b_table",
    "osc_b_position",
    "osc_b_warp",
    "osc_b_detune",
    "osc_b_unison",
    "osc_b_level",
    "osc_b_octave",
    "filter_type",
    "cutoff",
    "resonance",
    "drive",
    "attack",
    "decay",
    "sustain",
    "release",
    "lfo_shape",
    "lfo_rate",
    "lfo_amount",
    "lfo_destination",
    "env2_attack",
    "env2_decay",
    "env2_sustain",
    "env2_release",
    "env2_amount",
    "env2_destination",
    "voices",
    "output_db",
];

pub(super) const SYNTH_KEYS: [&str; foniq_instruments::synth::param::COUNT] = [
    "waveform",
    "attack",
    "decay",
    "sustain",
    "release",
    "cutoff",
    "resonance",
    "volume",
    "octave",
    "detune",
    "waveform_2",
    "octave_2",
    "detune_2",
    "level_2",
    "sub",
    "noise",
    "filter_type",
    "voice_mode",
    "voices",
    "glide",
    "lfo_shape",
    "lfo_target",
    "lfo_rate",
    "lfo_amount",
    "filter_env",
    "filter_attack",
    "filter_decay",
    "filter_sustain",
    "filter_release",
];

/// How a Sampler plays its sample. The root, trim and loop points belong
/// to the sample itself, so a preset leaves them where they are.
pub(super) const SAMPLER_KEYS: [(usize, &str); 41] = {
    use foniq_instruments::sampler::param::*;
    [
        (ATTACK, "attack"),
        (HOLD, "hold"),
        (DECAY, "decay"),
        (SUSTAIN, "sustain"),
        (RELEASE, "release"),
        (LOOP, "loop"),
        (ONE_SHOT, "one_shot"),
        (VOLUME, "volume"),
        (REVERSE, "reverse"),
        (CROSSFADE, "crossfade"),
        (TUNE, "tune"),
        (FINE, "fine"),
        (GLIDE, "glide"),
        (KEY_LOW, "key_low"),
        (KEY_HIGH, "key_high"),
        (VELOCITY_LOW, "velocity_low"),
        (VELOCITY_HIGH, "velocity_high"),
        (VELOCITY_AMOUNT, "velocity_amount"),
        (FILTER_TYPE, "filter_type"),
        (CUTOFF, "cutoff"),
        (RESONANCE, "resonance"),
        (FILTER_ENV, "filter_env"),
        (FILTER_ATTACK, "filter_attack"),
        (FILTER_DECAY, "filter_decay"),
        (FILTER_SUSTAIN, "filter_sustain"),
        (FILTER_RELEASE, "filter_release"),
        (LFO_SHAPE, "lfo_shape"),
        (LFO_TARGET, "lfo_target"),
        (LFO_RATE, "lfo_rate"),
        (LFO_AMOUNT, "lfo_amount"),
        (SLICE_MODE, "slice_mode"),
        (SLICE_COUNT, "slice_count"),
        (SLICE_SENSITIVITY, "slice_sensitivity"),
        (STRETCH, "stretch"),
        (SPEED, "speed"),
        (GRAIN, "grain"),
        (FREEZE, "freeze"),
        (POSITION, "position"),
        (MOTION, "motion"),
        (DENSITY, "density"),
        (SNAP, "snap"),
    ]
};

pub(super) fn sampler_keys() -> Vec<PresetParam> {
    SAMPLER_KEYS
        .iter()
        .map(|(index, key)| (*index, *key, foniq_instruments::sampler::is_whole(*index)))
        .collect()
}
