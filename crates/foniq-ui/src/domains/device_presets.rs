//! Built-in device preset selection and validated parameter changes.

use foniq_core::device_preset::{DevicePreset, DevicePresetKind};
use foniq_core::effect::EffectType;
use foniq_core::id::TrackId;
use foniq_core::midi::InstrumentKind;

use crate::domains::device_params::{DeviceParams, DeviceSlot};
#[cfg(test)]
use crate::state::UiEffect;

#[derive(Debug, Clone)]
pub enum DevicePresetMsg {
    Load(TrackId, DeviceSlot),
    Save(TrackId, DeviceSlot),
    Loaded(PresetLoadRequest, Result<Option<DevicePreset>, String>),
    Saved(PresetSaveRequest, Result<Option<DevicePreset>, String>),
}

#[derive(Debug, Clone)]
pub struct PresetSaveRequest {
    pub token: u64,
    pub track_id: TrackId,
    pub slot: DeviceSlot,
    pub preset: DevicePreset,
}

#[derive(Debug, Clone)]
pub struct PresetLoadRequest {
    pub token: u64,
    pub track_id: TrackId,
    pub slot: DeviceSlot,
    pub expected: DevicePreset,
}

const GAIN_KEYS: [&str; 5] = [
    "gain",
    "left_trim_db",
    "right_trim_db",
    "left_polarity",
    "right_polarity",
];

/// Native EQ parameters a preset stores: everything but the soloed band,
/// which is a listening aid rather than part of the sound. Switches must be
/// exactly on or off.
const EQ_KEYS: [(usize, &str, bool); 21] = {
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
const COMPRESSOR_KEYS: [(usize, &str, bool); 16] = {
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
const FILTER_KEYS: [(usize, &str, bool); 13] = {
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
const GATE_KEYS: [(usize, &str, bool); 14] = {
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
const DRIVE_KEYS: [(usize, &str, bool); 10] = {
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
const BITCRUSH_KEYS: [(usize, &str, bool); 9] = {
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
const DELAY_KEYS: [(usize, &str, bool); 17] = {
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
const ECHO_KEYS: [(usize, &str, bool); 17] = {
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
const SATURATOR_KEYS: [(usize, &str, bool); 15] = {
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
const MULTIBAND_DYNAMICS_KEYS: [(usize, &str, bool); 14] = {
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

const LIMITER_KEYS: [(usize, &str, bool); 8] = {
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

const MAXIMIZER_KEYS: [(usize, &str, bool); 8] = {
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
const SPYGLASS_KEYS: [(usize, &str, bool); 3] = {
    use foniq_dsp::spyglass::param::*;
    [
        (SPEED, "speed", false),
        (TILT, "tilt", false),
        (VIEW, "view", true),
    ]
};

/// Every native Reverb parameter; its sync and freeze are choices.
const REVERB_KEYS: [(usize, &str, bool); 10] = {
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

const PHASER_KEYS: [(usize, &str, bool); 10] = {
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

const CHORUS_KEYS: [(usize, &str, bool); 5] = {
    use foniq_dsp::chorus::param::*;
    [
        (RATE, "rate", false),
        (DEPTH, "depth", false),
        (DELAY, "delay", false),
        (FEEDBACK, "feedback", false),
        (MIX, "mix", false),
    ]
};

const FLANGER_KEYS: [(usize, &str, bool); 5] = {
    use foniq_dsp::flanger::param::*;
    [
        (RATE, "rate", false),
        (DEPTH, "depth", false),
        (DELAY, "delay", false),
        (FEEDBACK, "feedback", false),
        (MIX, "mix", false),
    ]
};

const STEREO_WIDENER_KEYS: [(usize, &str, bool); 2] = {
    use foniq_dsp::stereo_widener::param::*;
    [(WIDTH, "width", false), (BASS_MONO, "bass_mono", false)]
};

const PITCH_SHIFTER_KEYS: [(usize, &str, bool); 3] = {
    use foniq_dsp::pitch_shifter::param::*;
    [
        (SEMITONES, "semitones", false),
        (FINE, "fine", false),
        (GRAIN, "grain", false),
    ]
};

const RING_MODULATOR_KEYS: [(usize, &str, bool); 2] = {
    use foniq_dsp::ring_modulator::param::*;
    [(FREQUENCY, "frequency", false), (MIX, "mix", false)]
};

const TAPE_KEYS: [(usize, &str, bool); 5] = {
    use foniq_dsp::tape::param::*;
    [
        (DRIVE_DB, "drive", false),
        (WOW, "wow", false),
        (FLUTTER, "flutter", false),
        (TONE, "tone", false),
        (MIX, "mix", false),
    ]
};

const EXCITER_KEYS: [(usize, &str, bool); 3] = {
    use foniq_dsp::exciter::param::*;
    [
        (FREQUENCY, "frequency", false),
        (DRIVE_DB, "drive", false),
        (AMOUNT, "amount", false),
    ]
};

const VOCODER_KEYS: [(usize, &str, bool); 10] = {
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

const CABINET_KEYS: [(usize, &str, bool); 5] = {
    use foniq_dsp::cabinet::param::*;
    [
        (MODEL, "cabinet", true),
        (MIC, "mic", false),
        (DISTANCE, "distance", false),
        (MIX, "mix", false),
        (OUTPUT, "output", false),
    ]
};

const CONVOLUTION_KEYS: [(usize, &str, bool); 16] = {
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

const VINYL_KEYS: [(usize, &str, bool); 8] = {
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

const MICROSHIFT_KEYS: [(usize, &str, bool); 3] = {
    use foniq_dsp::microshift::param::*;
    [
        (DETUNE_CENTS, "detune", false),
        (DELAY_MS, "delay", false),
        (MIX, "mix", false),
    ]
};

const TREMOLO_KEYS: [(usize, &str, bool); 6] = {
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

const DE_ESSER_KEYS: [(usize, &str, bool); 7] = {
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

const TRANSIENT_SHAPER_KEYS: [(usize, &str, bool); 5] = {
    use foniq_dsp::transient_shaper::param::*;
    [
        (ATTACK, "attack", false),
        (LENGTH, "length", false),
        (SUSTAIN, "sustain", false),
        (OUTPUT, "output", false),
        (MIX, "mix", false),
    ]
};

const IMAGER_KEYS: [(usize, &str, bool); 7] = {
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

const KEY_FINDER_KEYS: [(usize, &str, bool); 5] = {
    use foniq_dsp::key_finder::param::*;
    [
        (MEMORY, "memory", false),
        (TUNING, "tuning", false),
        (LOW_CUT, "low_cut", false),
        (PROFILE, "profile", false),
        (AUTO_TUNE, "auto_tune", false),
    ]
};

const DUCK_KEYS: [(usize, &str, bool); 11] = {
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

const ANALOG_DRUMS_KEYS: [(usize, &str, bool); 14] = {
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
    ]
};

const MALLETS_KEYS: [(usize, &str, bool); 12] = {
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

const HYBRID_KEYS: [(usize, &str, bool); 27] = {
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
    ]
};

const GRANULAR_KEYS: [(usize, &str, bool); 28] = {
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

const FREQUENCY_SHIFTER_KEYS: [(usize, &str, bool); 2] = {
    use foniq_dsp::frequency_shifter::param::*;
    [(SHIFT, "shift", false), (MIX, "mix", false)]
};

/// Shape is stored as it is, since older projects can sit between two
/// shapes.
const AUTO_PAN_KEYS: [(usize, &str, bool); 9] = {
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
const FM_KEYS: [&str; foniq_instruments::fm::param::COUNT] = [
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
const WAVETABLE_KEYS: [&str; foniq_instruments::wavetable::param::COUNT] = [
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

const SYNTH_KEYS: [&str; foniq_instruments::synth::param::COUNT] = [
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
const SAMPLER_KEYS: [(usize, &str); 29] = {
    use foniq_instruments::sampler::param::*;
    [
        (ATTACK, "attack"),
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
    ]
};

fn sampler_keys() -> Vec<PresetParam> {
    SAMPLER_KEYS
        .iter()
        .map(|(index, key)| (*index, *key, foniq_instruments::sampler::is_whole(*index)))
        .collect()
}

/// One stored parameter: its index, preset key and whether it only takes
/// whole numbers, as switches and choices do.
type PresetParam = (usize, &'static str, bool);

pub struct PresetPresentation {
    pub options: Vec<DevicePreset>,
    pub selected: Option<DevicePreset>,
    pub modified: bool,
    pub previous: Option<DevicePreset>,
    pub next: Option<DevicePreset>,
}

pub fn presentation<'a>(
    device: impl Into<DeviceParams<'a>>,
    remembered: Option<&DevicePreset>,
) -> PresetPresentation {
    let device = device.into();
    let presets = presets_for(device.kind);
    let selected = remembered.cloned().or_else(|| {
        presets
            .iter()
            .find(|preset| prepare_updates(device, preset).is_ok_and(|updates| updates.is_empty()))
            .cloned()
    });
    let position = selected
        .as_ref()
        .and_then(|selected| presets.iter().position(|preset| preset == selected));
    let adjacent = |forward: bool| {
        if presets.is_empty() {
            return None;
        }
        let index = match (position, forward) {
            (Some(index), true) => (index + 1) % presets.len(),
            (Some(index), false) => (index + presets.len() - 1) % presets.len(),
            (None, true) => 0,
            (None, false) => presets.len() - 1,
        };
        Some(presets[index].clone())
    };
    let previous = adjacent(false);
    let next = adjacent(true);
    let modified = selected.as_ref().is_some_and(|preset| {
        prepare_updates(device, preset).map_or(true, |updates| !updates.is_empty())
    });
    PresetPresentation {
        options: presets,
        selected,
        modified,
        previous,
        next,
    }
}

fn parameter_keys(device: &DeviceParams) -> Result<Vec<PresetParam>, String> {
    if device.plugin {
        return Err("Use the plugin's own preset controls for this device".into());
    }
    let effect_type = match device.kind {
        DevicePresetKind::Effect(effect_type) => effect_type,
        DevicePresetKind::Instrument(InstrumentKind::SubtractiveSynth) => {
            return Ok(synth_keys());
        }
        DevicePresetKind::Instrument(InstrumentKind::Sampler) => {
            return Ok(sampler_keys());
        }
        DevicePresetKind::Instrument(InstrumentKind::WavetableSynth) => {
            return Ok(wavetable_keys());
        }
        DevicePresetKind::Instrument(InstrumentKind::FmSynth) => {
            return Ok(fm_keys());
        }
        DevicePresetKind::Instrument(InstrumentKind::PluckedString) => {
            return Ok(plucked_keys());
        }
        DevicePresetKind::Instrument(InstrumentKind::AnalogDrums) => {
            return Ok(ANALOG_DRUMS_KEYS.to_vec());
        }
        DevicePresetKind::Instrument(InstrumentKind::Mallets) => {
            return Ok(MALLETS_KEYS.to_vec());
        }
        DevicePresetKind::Instrument(InstrumentKind::HybridSynth) => {
            return Ok(HYBRID_KEYS.to_vec());
        }
        DevicePresetKind::Instrument(InstrumentKind::GranularSynth) => {
            return Ok(GRANULAR_KEYS.to_vec());
        }
        DevicePresetKind::Instrument(_) => {
            return Err("Presets are not yet supported by this built-in device".into());
        }
    };
    match effect_type {
        EffectType::Gain => Ok(GAIN_KEYS
            .iter()
            .enumerate()
            .map(|(index, key)| {
                let whole = foniq_dsp::gain::param::POLARITY.contains(&index);
                (index, *key, whole)
            })
            .collect()),
        EffectType::Eq => Ok(EQ_KEYS.to_vec()),
        EffectType::Compressor => Ok(COMPRESSOR_KEYS.to_vec()),
        EffectType::Filter => Ok(FILTER_KEYS.to_vec()),
        EffectType::Gate => Ok(GATE_KEYS.to_vec()),
        EffectType::Drive => Ok(DRIVE_KEYS.to_vec()),
        EffectType::Bitcrush => Ok(BITCRUSH_KEYS.to_vec()),
        EffectType::Delay => Ok(DELAY_KEYS.to_vec()),
        EffectType::Echo => Ok(ECHO_KEYS.to_vec()),
        EffectType::Limiter => Ok(LIMITER_KEYS.to_vec()),
        EffectType::Saturator => Ok(SATURATOR_KEYS.to_vec()),
        EffectType::Reverb => Ok(REVERB_KEYS.to_vec()),
        EffectType::AutoPan => Ok(AUTO_PAN_KEYS.to_vec()),
        EffectType::MultibandDynamics => Ok(MULTIBAND_DYNAMICS_KEYS.to_vec()),
        EffectType::Phaser => Ok(PHASER_KEYS.to_vec()),
        EffectType::Chorus => Ok(CHORUS_KEYS.to_vec()),
        EffectType::Flanger => Ok(FLANGER_KEYS.to_vec()),
        EffectType::StereoWidener => Ok(STEREO_WIDENER_KEYS.to_vec()),
        EffectType::Imager => Ok(IMAGER_KEYS.to_vec()),
        EffectType::KeyFinder => Ok(KEY_FINDER_KEYS.to_vec()),
        EffectType::PitchShifter => Ok(PITCH_SHIFTER_KEYS.to_vec()),
        EffectType::RingModulator => Ok(RING_MODULATOR_KEYS.to_vec()),
        EffectType::FrequencyShifter => Ok(FREQUENCY_SHIFTER_KEYS.to_vec()),
        EffectType::Tape => Ok(TAPE_KEYS.to_vec()),
        EffectType::Exciter => Ok(EXCITER_KEYS.to_vec()),
        EffectType::Microshift => Ok(MICROSHIFT_KEYS.to_vec()),
        EffectType::Tremolo => Ok(TREMOLO_KEYS.to_vec()),
        EffectType::DeEsser => Ok(DE_ESSER_KEYS.to_vec()),
        EffectType::TransientShaper => Ok(TRANSIENT_SHAPER_KEYS.to_vec()),
        EffectType::Duck => Ok(DUCK_KEYS.to_vec()),
        EffectType::Maximizer => Ok(MAXIMIZER_KEYS.to_vec()),
        EffectType::Vocoder => Ok(VOCODER_KEYS.to_vec()),
        EffectType::Cabinet => Ok(CABINET_KEYS.to_vec()),
        EffectType::Convolution => Ok(CONVOLUTION_KEYS.to_vec()),
        EffectType::Vinyl => Ok(VINYL_KEYS.to_vec()),
        EffectType::Spyglass => Ok(SPYGLASS_KEYS.to_vec()),
        EffectType::Rack => Err("Racks have no presets yet".into()),
        EffectType::ParametricEq => Ok(parametric_eq_keys().to_vec()),
        // A patch is more than its knobs.
        EffectType::Grid => Err("Grids have no presets yet".into()),
    }
}

pub fn capture<'a>(
    device: impl Into<DeviceParams<'a>>,
    name: &str,
) -> Result<DevicePreset, String> {
    let device = device.into();
    let parameters = parameter_keys(&device)?
        .into_iter()
        .map(|(index, key, _)| {
            let descriptor = device
                .descriptors
                .get(index)
                .ok_or_else(|| "The device's parameters are unavailable".to_string())?;
            let value = device
                .params
                .get(index)
                .copied()
                .unwrap_or(descriptor.default);
            Ok((key.to_owned(), value))
        })
        .collect::<Result<_, String>>()?;
    DevicePreset::new(device.kind, name, parameters).map_err(|error| error.to_string())
}

pub fn prepare_updates<'a>(
    device: impl Into<DeviceParams<'a>>,
    preset: &DevicePreset,
) -> Result<Vec<(usize, f32)>, String> {
    let device = device.into();
    let keys = parameter_keys(&device)?;
    if preset.kind() != device.kind {
        return Err("This preset belongs to a different device".into());
    }
    if preset.parameters().len() != keys.len() {
        return Err("The preset does not contain this device's complete parameter set".into());
    }
    let mut updates = Vec::new();
    for (index, key, whole) in keys {
        let value = *preset
            .parameters()
            .get(key)
            .ok_or_else(|| format!("The preset is missing parameter {key}"))?;
        let descriptor = device
            .descriptors
            .get(index)
            .ok_or_else(|| "The device's parameters are unavailable".to_string())?;
        if !value.is_finite()
            || !(descriptor.min..=descriptor.max).contains(&value)
            || (whole && value.fract() != 0.0)
        {
            return Err(format!(
                "Preset parameter {key} is outside its supported range"
            ));
        }
        if device
            .params
            .get(index)
            .copied()
            .unwrap_or(descriptor.default)
            != value
        {
            updates.push((index, value));
        }
    }
    Ok(updates)
}

/// Every built-in device's factory presets, by kind.
pub fn presets_for(kind: DevicePresetKind) -> Vec<DevicePreset> {
    match kind {
        DevicePresetKind::Effect(effect_type) => factory_presets(effect_type),
        DevicePresetKind::Instrument(instrument) => with_extras(
            kind,
            match instrument {
                InstrumentKind::SubtractiveSynth => synth_factory_presets(),
                InstrumentKind::Sampler => sampler_factory_presets(),
                InstrumentKind::WavetableSynth => wavetable_factory_presets(),
                InstrumentKind::FmSynth => fm_factory_presets(),
                InstrumentKind::PluckedString => plucked_factory_presets(),
                InstrumentKind::AnalogDrums => analog_drums_factory_presets(),
                InstrumentKind::Mallets => mallets_factory_presets(),
                InstrumentKind::HybridSynth => hybrid_factory_presets(),
                InstrumentKind::GranularSynth => granular_factory_presets(),
                _ => return Vec::new(),
            },
        ),
    }
}

fn sampler_factory_presets() -> Vec<DevicePreset> {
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

fn wavetable_keys() -> Vec<PresetParam> {
    WAVETABLE_KEYS
        .iter()
        .enumerate()
        .map(|(index, key)| (index, *key, foniq_instruments::wavetable::is_whole(index)))
        .collect()
}

fn wavetable_factory_presets() -> Vec<DevicePreset> {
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

fn fm_keys() -> Vec<PresetParam> {
    FM_KEYS
        .iter()
        .enumerate()
        .map(|(index, key)| (index, *key, foniq_instruments::fm::is_whole(index)))
        .collect()
}

fn fm_factory_presets() -> Vec<DevicePreset> {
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

fn plucked_keys() -> Vec<PresetParam> {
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
fn mallets_factory_presets() -> Vec<DevicePreset> {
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

/// The Hybrid Synth's factory presets: a sound for each pairing of
/// oscillator and filter module it is built for.
fn hybrid_factory_presets() -> Vec<DevicePreset> {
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
fn granular_factory_presets() -> Vec<DevicePreset> {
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

fn plucked_factory_presets() -> Vec<DevicePreset> {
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

fn synth_keys() -> Vec<PresetParam> {
    SYNTH_KEYS
        .iter()
        .enumerate()
        .map(|(index, key)| (index, *key, foniq_instruments::synth::is_whole(index)))
        .collect()
}

fn synth_factory_presets() -> Vec<DevicePreset> {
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

pub fn factory_presets(effect_type: EffectType) -> Vec<DevicePreset> {
    let kind = DevicePresetKind::Effect(effect_type);
    with_extras(kind, first_factory_presets(effect_type))
}

/// `presets` followed by the presets [`extra`] adds for `kind`.
fn with_extras(kind: DevicePresetKind, mut presets: Vec<DevicePreset>) -> Vec<DevicePreset> {
    let extras = extra::extras(kind);
    if extras.is_empty() {
        return presets;
    }
    let descriptors = match kind {
        DevicePresetKind::Effect(effect_type) => foniq_dsp::factory::param_descriptors(effect_type),
        DevicePresetKind::Instrument(instrument) => foniq_instruments::descriptors_for(instrument),
    };
    let defaults: Vec<f32> = descriptors
        .iter()
        .map(|descriptor| descriptor.default)
        .collect();
    let device = DeviceParams {
        slot: crate::domains::device_params::DeviceSlot::Instrument,
        kind,
        params: &defaults,
        descriptors,
        bypass: false,
        plugin: false,
    };
    let Ok(keys) = parameter_keys(&device) else {
        return presets;
    };
    presets.extend(keyed_presets(kind, &keys, descriptors, extras));
    presets
}

#[path = "device_presets_extra.rs"]
mod extra;

fn first_factory_presets(effect_type: EffectType) -> Vec<DevicePreset> {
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

fn tape_factory_presets() -> Vec<DevicePreset> {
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

fn vocoder_factory_presets() -> Vec<DevicePreset> {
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

fn cabinet_factory_presets() -> Vec<DevicePreset> {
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

fn convolution_factory_presets() -> Vec<DevicePreset> {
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

fn vinyl_factory_presets() -> Vec<DevicePreset> {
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

fn exciter_factory_presets() -> Vec<DevicePreset> {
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

fn microshift_factory_presets() -> Vec<DevicePreset> {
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

fn tremolo_factory_presets() -> Vec<DevicePreset> {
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

fn de_esser_factory_presets() -> Vec<DevicePreset> {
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

fn imager_factory_presets() -> Vec<DevicePreset> {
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

fn key_finder_factory_presets() -> Vec<DevicePreset> {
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

fn transient_shaper_factory_presets() -> Vec<DevicePreset> {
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

fn analog_drums_factory_presets() -> Vec<DevicePreset> {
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

fn duck_factory_presets() -> Vec<DevicePreset> {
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

fn maximizer_factory_presets() -> Vec<DevicePreset> {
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

fn spyglass_factory_presets() -> Vec<DevicePreset> {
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

fn chorus_factory_presets() -> Vec<DevicePreset> {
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

fn flanger_factory_presets() -> Vec<DevicePreset> {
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

fn stereo_widener_factory_presets() -> Vec<DevicePreset> {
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

fn pitch_shifter_factory_presets() -> Vec<DevicePreset> {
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

fn ring_modulator_factory_presets() -> Vec<DevicePreset> {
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

fn frequency_shifter_factory_presets() -> Vec<DevicePreset> {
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

fn multiband_dynamics_factory_presets() -> Vec<DevicePreset> {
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
fn gain_factory_presets() -> Vec<DevicePreset> {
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
    .map(|(name, values)| {
        DevicePreset::new(
            DevicePresetKind::Effect(effect_type),
            name,
            GAIN_KEYS
                .iter()
                .zip(values)
                .map(|(key, value)| ((*key).into(), value))
                .collect(),
        )
        .expect("Factory preset values are valid")
    })
    .collect()
}

/// Starting points for common mixing jobs, each a change from flat.
fn eq_factory_presets() -> Vec<DevicePreset> {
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
fn parametric_eq_keys() -> &'static [PresetParam] {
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

fn parametric_eq_factory_presets() -> Vec<DevicePreset> {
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
fn compressor_factory_presets() -> Vec<DevicePreset> {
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
fn filter_factory_presets() -> Vec<DevicePreset> {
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
fn gate_factory_presets() -> Vec<DevicePreset> {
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
fn drive_factory_presets() -> Vec<DevicePreset> {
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
fn bitcrush_factory_presets() -> Vec<DevicePreset> {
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

/// Sol's echoes, from a short slap to a long space.
fn echo_factory_presets() -> Vec<DevicePreset> {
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

fn saturator_factory_presets() -> Vec<DevicePreset> {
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

fn limiter_factory_presets() -> Vec<DevicePreset> {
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

fn delay_factory_presets() -> Vec<DevicePreset> {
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
fn reverb_factory_presets() -> Vec<DevicePreset> {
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

fn phaser_factory_presets() -> Vec<DevicePreset> {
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

fn auto_pan_factory_presets() -> Vec<DevicePreset> {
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

/// Presets that start from the device's defaults and change the named keys.
fn keyed_presets(
    kind: DevicePresetKind,
    keys: &[PresetParam],
    descriptors: &[foniq_core::effect::ParamDescriptor],
    presets: &[(&str, &[(&str, f32)])],
) -> Vec<DevicePreset> {
    presets
        .iter()
        .map(|(name, changes)| {
            debug_assert!(
                changes
                    .iter()
                    .all(|(changed, _)| keys.iter().any(|(_, key, _)| key == changed)),
                "{name} names a parameter the device does not store"
            );
            let parameters = keys
                .iter()
                .map(|(index, key, _)| {
                    let value = changes
                        .iter()
                        .find(|(changed, _)| changed == key)
                        .map_or(descriptors[*index].default, |(_, value)| *value);
                    ((*key).to_owned(), value)
                })
                .collect();
            DevicePreset::new(kind, *name, parameters).expect("Factory preset values are valid")
        })
        .collect()
}

#[cfg(test)]
mod presentation_tests {
    use super::*;
    use foniq_core::id::EffectId;

    #[test]
    fn gain_factory_presets_cover_balance_and_single_channel_polarity() {
        let presets = factory_presets(EffectType::Gain);
        let values = |name: &str| {
            let preset = presets
                .iter()
                .find(|preset| preset.name() == name)
                .unwrap_or_else(|| panic!("missing {name}"));
            GAIN_KEYS.map(|key| preset.parameters()[key])
        };
        assert_eq!(values("Balance left 3 dB"), [1.0, 0.0, -3.0, 0.0, 0.0]);
        assert_eq!(values("Balance right 3 dB"), [1.0, -3.0, 0.0, 0.0, 0.0]);
        assert_eq!(values("Invert left"), [1.0, 0.0, 0.0, 1.0, 0.0]);
        assert_eq!(values("Invert right"), [1.0, 0.0, 0.0, 0.0, 1.0]);
        assert!(values("Boost 6 dB")[0] > 1.99);
        let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), presets.len(), "names are unique");
    }

    fn gain() -> UiEffect {
        let descriptors =
            foniq_dsp::factory::create_effect(EffectType::Gain, 44_100.0).param_descriptors();
        UiEffect {
            grid: None,
            rack: None,
            reconfiguration_failed: false,
            latency_samples: Some(0),
            id: EffectId::new(),
            effect_type: EffectType::Gain,
            bypass: false,
            params: descriptors
                .iter()
                .map(|descriptor| descriptor.default)
                .collect(),
            descriptors,
            plugin_name: None,
            has_plugin_gui: false,
            plugin_ref: None,
            sidechains: Vec::new(),
            inactive_sidechains: Vec::new(),
            external_inputs: Vec::new(),
        }
    }

    #[test]
    fn matching_factory_selection_cycles_in_both_directions() {
        let mut effect = gain();
        let initial = presentation(&effect, None);
        assert_eq!(initial.selected, Some(initial.options[0].clone()));
        assert!(!initial.modified);
        assert_eq!(initial.previous, initial.options.last().cloned());
        assert_eq!(initial.next, Some(initial.options[1].clone()));

        let last = initial.previous.unwrap();
        for (index, value) in prepare_updates(&effect, &last).unwrap() {
            effect.params[index] = value;
        }
        let inverted = presentation(&effect, None);
        assert_eq!(inverted.selected, Some(last));
        assert!(!inverted.modified);
        assert_eq!(inverted.next, Some(initial.options[0].clone()));
        assert_eq!(
            inverted.previous,
            Some(initial.options[initial.options.len() - 2].clone())
        );
    }

    #[test]
    fn edited_factory_and_user_presets_keep_their_selection_and_modified_state() {
        let mut effect = gain();
        let unity = factory_presets(EffectType::Gain)[0].clone();
        effect.params[0] = 0.25;
        let edited = presentation(&effect, Some(&unity));
        assert_eq!(edited.selected, Some(unity));
        assert!(edited.modified);
        assert_eq!(edited.next, Some(edited.options[1].clone()));

        let user = capture(&effect, "Quiet bass").unwrap();
        let unchanged = presentation(&effect, Some(&user));
        assert_eq!(unchanged.selected, Some(user));
        assert!(!unchanged.modified);
        assert_eq!(unchanged.previous, unchanged.options.last().cloned());
        assert_eq!(unchanged.next, unchanged.options.first().cloned());

        let custom = presentation(&effect, None);
        assert!(custom.selected.is_none());
        assert!(!custom.modified);
        assert_eq!(custom.previous, custom.options.last().cloned());
        assert_eq!(custom.next, custom.options.first().cloned());
    }

    fn eq() -> UiEffect {
        let descriptors =
            foniq_dsp::factory::create_effect(EffectType::Eq, 44_100.0).param_descriptors();
        UiEffect {
            effect_type: EffectType::Eq,
            params: descriptors
                .iter()
                .map(|descriptor| descriptor.default)
                .collect(),
            descriptors,
            ..gain()
        }
    }

    #[test]
    fn eq_factory_presets_are_valid_distinct_and_start_from_flat() {
        let effect = eq();
        let presets = factory_presets(EffectType::Eq);
        assert!(presets.len() >= 6);
        assert_eq!(presets[0].name(), "Flat");
        assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
        for preset in &presets[1..] {
            let updates = prepare_updates(&effect, preset).unwrap();
            assert!(!updates.is_empty(), "{} changes nothing", preset.name());
        }
        let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), presets.len(), "names are unique");
    }

    #[test]
    fn eq_presets_leave_the_soloed_band_alone() {
        let audition = foniq_dsp::eq::param::AUDITION;
        let mut effect = eq();
        effect.params[audition] = 3.0;
        let captured = capture(&effect, "Soloed").unwrap();
        effect.params[audition] = 0.0;
        assert_eq!(prepare_updates(&effect, &captured), Ok(Vec::new()));
        for preset in factory_presets(EffectType::Eq) {
            let updates = prepare_updates(&effect, &preset).unwrap();
            assert!(updates.iter().all(|(index, _)| *index != audition));
        }
    }

    #[test]
    fn eq_switches_in_a_preset_must_be_on_or_off() {
        let effect = eq();
        let mut parameters = capture(&effect, "Half").unwrap().parameters().clone();
        parameters.insert("lf_bell".into(), 0.5);
        let half = DevicePreset::new(DevicePresetKind::Effect(EffectType::Eq), "Half", parameters)
            .unwrap();
        assert!(prepare_updates(&effect, &half).is_err());
    }

    fn compressor() -> UiEffect {
        let descriptors =
            foniq_dsp::factory::create_effect(EffectType::Compressor, 44_100.0).param_descriptors();
        UiEffect {
            effect_type: EffectType::Compressor,
            params: descriptors
                .iter()
                .map(|descriptor| descriptor.default)
                .collect(),
            descriptors,
            ..gain()
        }
    }

    #[test]
    fn compressor_factory_presets_are_valid_distinct_and_start_from_init() {
        let effect = compressor();
        let presets = factory_presets(EffectType::Compressor);
        assert!(presets.len() >= 6);
        assert_eq!(presets[0].name(), "Init");
        assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
        for preset in &presets[1..] {
            assert!(!prepare_updates(&effect, preset).unwrap().is_empty());
        }
        let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), presets.len(), "names are unique");
    }

    #[test]
    fn compressor_presets_leave_detector_listening_alone() {
        let listen = foniq_dsp::compressor::param::DETECTOR_LISTEN;
        let mut effect = compressor();
        effect.params[listen] = 1.0;
        let captured = capture(&effect, "Listening").unwrap();
        effect.params[listen] = 0.0;
        assert_eq!(prepare_updates(&effect, &captured), Ok(Vec::new()));
    }

    fn filter() -> UiEffect {
        let descriptors =
            foniq_dsp::factory::create_effect(EffectType::Filter, 44_100.0).param_descriptors();
        UiEffect {
            effect_type: EffectType::Filter,
            params: descriptors
                .iter()
                .map(|descriptor| descriptor.default)
                .collect(),
            descriptors,
            ..gain()
        }
    }

    #[test]
    fn filter_factory_presets_are_valid_distinct_and_start_from_init() {
        let effect = filter();
        let presets = factory_presets(EffectType::Filter);
        assert!(presets.len() >= 6);
        assert_eq!(presets[0].name(), "Init");
        assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
        for preset in &presets[1..] {
            let mut applied = filter();
            for (index, value) in prepare_updates(&effect, preset).unwrap() {
                applied.params[index] = value;
            }
            assert_ne!(applied.params, effect.params, "{}", preset.name());
            assert_eq!(capture(&applied, preset.name()).as_ref(), Ok(preset));
        }
        let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), presets.len(), "names are unique");
    }

    #[test]
    fn filter_choices_in_a_preset_must_be_whole() {
        use foniq_dsp::filter::param;
        let effect = filter();
        let captured = capture(&effect, "Current").unwrap();
        for key in ["mode", "slope", "mod_source", "sync"] {
            let mut parameters = captured.parameters().clone();
            assert!(parameters.contains_key(key), "{key}");
            parameters.insert(key.into(), 0.5);
            let fractional = DevicePreset::new(captured.kind(), "Fractional", parameters).unwrap();
            assert!(prepare_updates(&effect, &fractional).is_err(), "{key}");
        }
        let mut parameters = captured.parameters().clone();
        parameters.insert("sync".into(), 7.0);
        let synced = DevicePreset::new(captured.kind(), "Synced", parameters).unwrap();
        assert_eq!(
            prepare_updates(&effect, &synced),
            Ok(vec![(param::SYNC, 7.0)])
        );
    }

    fn gate() -> UiEffect {
        let descriptors =
            foniq_dsp::factory::create_effect(EffectType::Gate, 44_100.0).param_descriptors();
        UiEffect {
            effect_type: EffectType::Gate,
            params: descriptors
                .iter()
                .map(|descriptor| descriptor.default)
                .collect(),
            descriptors,
            ..gain()
        }
    }

    #[test]
    fn gate_factory_presets_are_valid_distinct_and_start_from_init() {
        let effect = gate();
        let presets = factory_presets(EffectType::Gate);
        assert!(presets.len() >= 6);
        assert_eq!(presets[0].name(), "Init");
        assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
        for preset in &presets[1..] {
            let mut applied = gate();
            for (index, value) in prepare_updates(&effect, preset).unwrap() {
                applied.params[index] = value;
            }
            assert_ne!(applied.params, effect.params, "{}", preset.name());
            assert_eq!(capture(&applied, preset.name()).as_ref(), Ok(preset));
        }
        let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), presets.len(), "names are unique");
    }

    #[test]
    fn gate_presets_leave_detector_audition_alone() {
        let listen = foniq_dsp::gate::param::DETECTOR_LISTEN;
        let mut effect = gate();
        effect.params[listen] = 1.0;
        let captured = capture(&effect, "Auditioning").unwrap();
        effect.params[listen] = 0.0;
        assert_eq!(prepare_updates(&effect, &captured), Ok(Vec::new()));
        let mut parameters = captured.parameters().clone();
        parameters.insert("mode".into(), 0.5);
        let half = DevicePreset::new(captured.kind(), "Half", parameters).unwrap();
        assert!(prepare_updates(&effect, &half).is_err());
    }

    fn drive() -> UiEffect {
        let descriptors =
            foniq_dsp::factory::create_effect(EffectType::Drive, 44_100.0).param_descriptors();
        UiEffect {
            effect_type: EffectType::Drive,
            params: descriptors
                .iter()
                .map(|descriptor| descriptor.default)
                .collect(),
            descriptors,
            ..gain()
        }
    }

    #[test]
    fn drive_factory_presets_are_valid_distinct_and_start_from_init() {
        let effect = drive();
        let presets = factory_presets(EffectType::Drive);
        assert!(presets.len() >= 6);
        assert_eq!(presets[0].name(), "Init");
        assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
        for preset in &presets[1..] {
            let mut applied = drive();
            for (index, value) in prepare_updates(&effect, preset).unwrap() {
                applied.params[index] = value;
            }
            assert_ne!(applied.params, effect.params, "{}", preset.name());
            assert_eq!(capture(&applied, preset.name()).as_ref(), Ok(preset));
        }
        let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), presets.len(), "names are unique");
    }

    #[test]
    fn drive_choices_in_a_preset_must_be_whole() {
        let effect = drive();
        let captured = capture(&effect, "Current").unwrap();
        for key in ["character", "quality", "pre_hp_enabled", "post_lp_enabled"] {
            let mut parameters = captured.parameters().clone();
            assert!(parameters.contains_key(key), "{key}");
            parameters.insert(key.into(), 0.5);
            let fractional = DevicePreset::new(captured.kind(), "Fractional", parameters).unwrap();
            assert!(prepare_updates(&effect, &fractional).is_err(), "{key}");
        }
    }

    fn bitcrush() -> UiEffect {
        let descriptors =
            foniq_dsp::factory::create_effect(EffectType::Bitcrush, 44_100.0).param_descriptors();
        UiEffect {
            effect_type: EffectType::Bitcrush,
            params: descriptors
                .iter()
                .map(|descriptor| descriptor.default)
                .collect(),
            descriptors,
            ..gain()
        }
    }

    #[test]
    fn bitcrush_factory_presets_are_valid_distinct_and_start_from_init() {
        let effect = bitcrush();
        let presets = factory_presets(EffectType::Bitcrush);
        assert!(presets.len() >= 6);
        assert_eq!(presets[0].name(), "Init");
        assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
        for preset in &presets[1..] {
            let mut applied = bitcrush();
            for (index, value) in prepare_updates(&effect, preset).unwrap() {
                applied.params[index] = value;
            }
            assert_ne!(applied.params, effect.params, "{}", preset.name());
            assert_eq!(capture(&applied, preset.name()).as_ref(), Ok(preset));
        }
        let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), presets.len(), "names are unique");
    }

    #[test]
    fn bitcrush_switches_in_a_preset_must_be_whole() {
        let effect = bitcrush();
        let captured = capture(&effect, "Current").unwrap();
        for key in ["rounding", "dither", "post_lp_enabled"] {
            let mut parameters = captured.parameters().clone();
            assert!(parameters.contains_key(key), "{key}");
            parameters.insert(key.into(), 0.5);
            let fractional = DevicePreset::new(captured.kind(), "Fractional", parameters).unwrap();
            assert!(prepare_updates(&effect, &fractional).is_err(), "{key}");
        }
    }

    fn delay() -> UiEffect {
        let descriptors =
            foniq_dsp::factory::create_effect(EffectType::Delay, 44_100.0).param_descriptors();
        UiEffect {
            effect_type: EffectType::Delay,
            params: descriptors
                .iter()
                .map(|descriptor| descriptor.default)
                .collect(),
            descriptors,
            ..gain()
        }
    }

    #[test]
    fn delay_factory_presets_are_valid_distinct_and_start_from_init() {
        let effect = delay();
        let presets = factory_presets(EffectType::Delay);
        assert!(presets.len() >= 6);
        assert_eq!(presets[0].name(), "Init");
        assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
        for preset in &presets[1..] {
            let mut applied = delay();
            for (index, value) in prepare_updates(&effect, preset).unwrap() {
                applied.params[index] = value;
            }
            assert_ne!(applied.params, effect.params, "{}", preset.name());
            assert_eq!(capture(&applied, preset.name()).as_ref(), Ok(preset));
        }
        let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), presets.len(), "names are unique");
    }

    fn echo() -> UiEffect {
        let descriptors =
            foniq_dsp::factory::create_effect(EffectType::Echo, 44_100.0).param_descriptors();
        UiEffect {
            effect_type: EffectType::Echo,
            params: descriptors
                .iter()
                .map(|descriptor| descriptor.default)
                .collect(),
            descriptors,
            ..gain()
        }
    }

    #[test]
    fn echo_factory_presets_are_valid_distinct_and_start_from_init() {
        let effect = echo();
        let presets = factory_presets(EffectType::Echo);
        assert!(presets.len() >= 6);
        assert_eq!(presets[0].name(), "Init");
        assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
        assert!(presets.iter().any(|preset| preset.name() == "Worn Tape"));
        for preset in &presets[1..] {
            let mut applied = echo();
            for (index, value) in prepare_updates(&effect, preset).unwrap() {
                applied.params[index] = value;
            }
            assert_ne!(applied.params, effect.params, "{}", preset.name());
            assert_eq!(capture(&applied, preset.name()).as_ref(), Ok(preset));
        }
        let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), presets.len(), "names are unique");
    }

    #[test]
    fn saturator_factory_presets_are_valid_distinct_and_start_from_init() {
        let descriptors =
            foniq_dsp::factory::create_effect(EffectType::Saturator, 44_100.0).param_descriptors();
        let saturator = || UiEffect {
            effect_type: EffectType::Saturator,
            params: descriptors
                .iter()
                .map(|descriptor| descriptor.default)
                .collect(),
            descriptors,
            ..gain()
        };
        let effect = saturator();
        let presets = factory_presets(EffectType::Saturator);
        assert_eq!(presets[0].name(), "Init");
        assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
        assert!(presets
            .iter()
            .any(|preset| preset.name() == "Soft Harmonics"));
        for preset in &presets[1..] {
            let mut applied = saturator();
            for (index, value) in prepare_updates(&effect, preset).unwrap() {
                applied.params[index] = value;
            }
            assert_ne!(applied.params, effect.params, "{}", preset.name());
            assert_eq!(capture(&applied, preset.name()).as_ref(), Ok(preset));
        }
        let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), presets.len(), "names are unique");
    }

    #[test]
    fn limiter_factory_presets_are_valid_distinct_and_start_from_init() {
        let descriptors =
            foniq_dsp::factory::create_effect(EffectType::Limiter, 44_100.0).param_descriptors();
        let limiter = || UiEffect {
            effect_type: EffectType::Limiter,
            params: descriptors
                .iter()
                .map(|descriptor| descriptor.default)
                .collect(),
            descriptors,
            ..gain()
        };
        let effect = limiter();
        let presets = factory_presets(EffectType::Limiter);
        assert_eq!(presets[0].name(), "Init");
        assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
        assert!(presets
            .iter()
            .any(|preset| preset.name() == "Transparent Ceiling"));
        for preset in &presets[1..] {
            let mut applied = limiter();
            for (index, value) in prepare_updates(&effect, preset).unwrap() {
                applied.params[index] = value;
            }
            assert_ne!(applied.params, effect.params, "{}", preset.name());
            assert_eq!(capture(&applied, preset.name()).as_ref(), Ok(preset));
        }
        let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), presets.len(), "names are unique");
    }

    #[test]
    fn delay_choices_in_a_preset_must_be_whole() {
        let effect = delay();
        let captured = capture(&effect, "Current").unwrap();
        for key in ["sync", "left_division", "routing", "link", "time_change"] {
            let mut parameters = captured.parameters().clone();
            assert!(parameters.contains_key(key), "{key}");
            parameters.insert(key.into(), 0.5);
            let fractional = DevicePreset::new(captured.kind(), "Fractional", parameters).unwrap();
            assert!(prepare_updates(&effect, &fractional).is_err(), "{key}");
        }
    }

    fn reverb() -> UiEffect {
        let descriptors =
            foniq_dsp::factory::create_effect(EffectType::Reverb, 44_100.0).param_descriptors();
        UiEffect {
            effect_type: EffectType::Reverb,
            params: descriptors
                .iter()
                .map(|descriptor| descriptor.default)
                .collect(),
            descriptors,
            ..gain()
        }
    }

    #[test]
    fn reverb_factory_presets_are_valid_distinct_and_start_from_init() {
        let effect = reverb();
        let presets = factory_presets(EffectType::Reverb);
        assert!(presets.len() >= 6);
        assert_eq!(presets[0].name(), "Init");
        assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
        for preset in &presets[1..] {
            let mut applied = reverb();
            for (index, value) in prepare_updates(&effect, preset).unwrap() {
                applied.params[index] = value;
            }
            assert_ne!(applied.params, effect.params, "{}", preset.name());
            assert_eq!(capture(&applied, preset.name()).as_ref(), Ok(preset));
        }
        let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), presets.len(), "names are unique");
    }

    #[test]
    fn reverb_choices_in_a_preset_must_be_whole() {
        let effect = reverb();
        let captured = capture(&effect, "Current").unwrap();
        for key in ["predelay_sync", "freeze"] {
            let mut parameters = captured.parameters().clone();
            assert!(parameters.contains_key(key), "{key}");
            parameters.insert(key.into(), 0.5);
            let fractional = DevicePreset::new(captured.kind(), "Fractional", parameters).unwrap();
            assert!(prepare_updates(&effect, &fractional).is_err(), "{key}");
        }
    }

    fn auto_pan() -> UiEffect {
        let descriptors =
            foniq_dsp::factory::create_effect(EffectType::AutoPan, 44_100.0).param_descriptors();
        UiEffect {
            effect_type: EffectType::AutoPan,
            params: descriptors
                .iter()
                .map(|descriptor| descriptor.default)
                .collect(),
            descriptors,
            ..gain()
        }
    }

    /// A built-in effect of `effect_type` at its defaults.
    fn native(effect_type: EffectType) -> UiEffect {
        let descriptors =
            foniq_dsp::factory::create_effect(effect_type, 44_100.0).param_descriptors();
        UiEffect {
            effect_type,
            params: descriptors
                .iter()
                .map(|descriptor| descriptor.default)
                .collect(),
            descriptors,
            ..gain()
        }
    }

    #[test]
    fn every_instrument_has_presets_that_apply_and_read_back() {
        use crate::domains::device_params::DeviceSlot;
        for instrument in [
            InstrumentKind::SubtractiveSynth,
            InstrumentKind::Sampler,
            InstrumentKind::WavetableSynth,
            InstrumentKind::FmSynth,
            InstrumentKind::PluckedString,
            InstrumentKind::AnalogDrums,
            InstrumentKind::Mallets,
            InstrumentKind::HybridSynth,
            InstrumentKind::GranularSynth,
        ] {
            let kind = DevicePresetKind::Instrument(instrument);
            let descriptors = foniq_instruments::descriptors_for(instrument);
            let defaults: Vec<f32> = descriptors.iter().map(|d| d.default).collect();
            fn device<'a>(
                kind: DevicePresetKind,
                params: &'a [f32],
                descriptors: &'static [foniq_core::effect::ParamDescriptor],
            ) -> DeviceParams<'a> {
                DeviceParams {
                    slot: DeviceSlot::Instrument,
                    kind,
                    params,
                    descriptors,
                    bypass: false,
                    plugin: false,
                }
            }
            let presets = presets_for(kind);
            assert!(presets.len() >= 12, "{instrument:?}: {}", presets.len());
            let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), presets.len(), "{instrument:?} repeats a name");
            for preset in &presets[1..] {
                let mut applied = defaults.clone();
                for (index, value) in
                    prepare_updates(device(kind, &defaults, descriptors), preset).unwrap()
                {
                    applied[index] = value;
                }
                assert_ne!(applied, defaults, "{instrument:?} {}", preset.name());
                assert_eq!(
                    capture(device(kind, &applied, descriptors), preset.name()).as_ref(),
                    Ok(preset),
                    "{instrument:?} {}",
                    preset.name()
                );
            }
        }
    }

    /// What a listen through the presets would catch first, measured: a
    /// preset that is silent, overloads, or puts out something not a number.
    #[test]
    fn every_factory_preset_sounds_without_silence_overload_or_nan() {
        use crate::domains::device_params::DeviceSlot;
        const RATE: f32 = 48_000.0;
        let mut faults = Vec::new();
        let peak = |samples: &[f32]| samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        for instrument in [
            InstrumentKind::SubtractiveSynth,
            InstrumentKind::WavetableSynth,
            InstrumentKind::FmSynth,
            InstrumentKind::PluckedString,
            InstrumentKind::AnalogDrums,
            InstrumentKind::Mallets,
            InstrumentKind::HybridSynth,
            InstrumentKind::GranularSynth,
        ] {
            let kind = DevicePresetKind::Instrument(instrument);
            let descriptors = foniq_instruments::descriptors_for(instrument);
            let defaults: Vec<f32> = descriptors.iter().map(|d| d.default).collect();
            for preset in presets_for(kind) {
                let device = DeviceParams {
                    slot: DeviceSlot::Instrument,
                    kind,
                    params: &defaults,
                    descriptors,
                    bypass: false,
                    plugin: false,
                };
                let mut values = defaults.clone();
                for (index, value) in prepare_updates(device, &preset).unwrap() {
                    values[index] = value;
                }
                let mut synth = foniq_instruments::create_instrument(instrument, RATE);
                for (index, value) in values.iter().enumerate() {
                    synth.set_param(index, *value);
                }
                let notes: &[u8] = if instrument == InstrumentKind::AnalogDrums {
                    &[36, 38, 42]
                } else {
                    &[48, 60, 64]
                };
                for &note in notes {
                    synth.note_on(note, 100);
                }
                let mut held = vec![0.0f32; RATE as usize * 2];
                synth.render(&mut held, 2);
                for &note in notes {
                    synth.note_off(note);
                }
                let mut tail = vec![0.0f32; RATE as usize * 2];
                synth.render(&mut tail, 2);
                let top = peak(&held).max(peak(&tail));
                if !held.iter().chain(&tail).all(|s| s.is_finite()) {
                    faults.push(format!("{instrument:?} {}: not a number", preset.name()));
                } else if top < 1e-3 {
                    faults.push(format!("{instrument:?} {}: silent ({top})", preset.name()));
                } else if top > 4.0 {
                    faults.push(format!("{instrument:?} {}: peak {top:.2}", preset.name()));
                }
            }
        }
        // A tone and bursts of noise at -12 dBFS, through every effect preset.
        let mut seed = 7u32;
        let input: Vec<f32> = (0..RATE as usize)
            .flat_map(|i| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let noise = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
                let burst = if i % 12_000 < 2_400 { noise } else { 0.0 };
                let tone = (std::f32::consts::TAU * 220.0 * i as f32 / RATE).sin();
                let sample = 0.25 * (0.7 * tone + 0.3 * burst);
                [sample, sample]
            })
            .collect();
        for &effect_type in EffectType::all() {
            if matches!(effect_type, EffectType::Rack | EffectType::Grid) {
                continue;
            }
            let effect = native(effect_type);
            for preset in factory_presets(effect_type) {
                let mut values = effect.params.clone();
                for (index, value) in prepare_updates(&effect, &preset).unwrap() {
                    values[index] = value;
                }
                let mut fx =
                    foniq_dsp::factory::create_effect_with_params(effect_type, RATE, &values);
                let mut output = input.clone();
                for block in output.chunks_mut(1024) {
                    fx.process(block, 2);
                }
                let top = peak(&output);
                if !output.iter().all(|s| s.is_finite()) {
                    faults.push(format!("{effect_type:?} {}: not a number", preset.name()));
                } else if top > 4.0 {
                    faults.push(format!("{effect_type:?} {}: peak {top:.2}", preset.name()));
                } else if top < 1e-4 && !matches!(effect_type, EffectType::Gate) {
                    faults.push(format!("{effect_type:?} {}: silent", preset.name()));
                }
            }
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    #[test]
    fn every_effect_has_presets_that_apply_and_read_back() {
        for &effect_type in EffectType::all() {
            if matches!(effect_type, EffectType::Rack | EffectType::Grid) {
                continue;
            }
            let effect = native(effect_type);
            let presets = factory_presets(effect_type);
            assert!(presets.len() >= 6, "{effect_type:?}: {}", presets.len());
            // The first is where the device starts: Init, or Unity for Gain.
            assert_eq!(
                prepare_updates(&effect, &presets[0]),
                Ok(Vec::new()),
                "{effect_type:?}"
            );
            let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), presets.len(), "{effect_type:?} repeats a name");
            for preset in &presets[1..] {
                let mut applied = native(effect_type);
                for (index, value) in prepare_updates(&effect, preset).unwrap() {
                    applied.params[index] = value;
                }
                assert_ne!(
                    applied.params,
                    effect.params,
                    "{effect_type:?} {}",
                    preset.name()
                );
                assert_eq!(
                    capture(&applied, preset.name()).as_ref(),
                    Ok(preset),
                    "{effect_type:?} {}",
                    preset.name()
                );
            }
        }
    }

    #[test]
    fn auto_pan_factory_presets_are_valid_distinct_and_start_from_init() {
        let effect = auto_pan();
        let presets = factory_presets(EffectType::AutoPan);
        assert!(presets.len() >= 6);
        assert_eq!(presets[0].name(), "Init");
        assert!(presets.iter().any(|preset| preset.name() == "Wide Eighths"));
        assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
        for preset in &presets[1..] {
            let mut applied = auto_pan();
            for (index, value) in prepare_updates(&effect, preset).unwrap() {
                applied.params[index] = value;
            }
            assert_ne!(applied.params, effect.params, "{}", preset.name());
            assert_eq!(capture(&applied, preset.name()).as_ref(), Ok(preset));
        }
        let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), presets.len(), "names are unique");
    }

    #[test]
    fn auto_pan_choices_in_a_preset_must_be_whole() {
        let effect = auto_pan();
        let captured = capture(&effect, "Current").unwrap();
        for key in ["mode", "sync", "retrigger"] {
            let mut parameters = captured.parameters().clone();
            assert!(parameters.contains_key(key), "{key}");
            parameters.insert(key.into(), 0.5);
            let fractional = DevicePreset::new(captured.kind(), "Fractional", parameters).unwrap();
            assert!(prepare_updates(&effect, &fractional).is_err(), "{key}");
        }
    }

    /// A track holding the native `kind` at its defaults.
    fn instrument_track(kind: InstrumentKind) -> crate::state::ProjectTrack {
        let mut track = crate::state::ProjectTrack::new(TrackId::new(), "Keys".into(), 0);
        track.has_instrument = true;
        track.instrument_kind = Some(kind);
        track.instrument_params = foniq_instruments::descriptors_for(kind)
            .iter()
            .map(|descriptor| descriptor.default)
            .collect();
        track
    }

    /// `kind`'s factory presets start from Init and include `named`; each
    /// of the others changes something and survives being captured again,
    /// and no two share a name.
    fn assert_instrument_presets(kind: InstrumentKind, named: &str) {
        let track = instrument_track(kind);
        let device = DeviceParams::instrument(&track).unwrap();
        let presets = presets_for(device.kind);
        assert!(presets.len() >= 6);
        assert_eq!(presets[0].name(), "Init");
        assert!(presets.iter().any(|preset| preset.name() == named));
        assert_eq!(prepare_updates(device, &presets[0]), Ok(Vec::new()));
        for preset in &presets[1..] {
            let mut applied = instrument_track(kind);
            for (index, value) in prepare_updates(device, preset).unwrap() {
                applied.instrument_params[index] = value;
            }
            assert_ne!(
                applied.instrument_params,
                track.instrument_params,
                "{}",
                preset.name()
            );
            let captured = capture(DeviceParams::instrument(&applied).unwrap(), preset.name());
            assert_eq!(captured.as_ref(), Ok(preset));
        }
        let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), presets.len(), "names are unique");
    }

    #[test]
    fn sampler_factory_presets_are_valid_distinct_and_start_from_init() {
        assert_instrument_presets(InstrumentKind::Sampler, "Warm Rhodes");
    }

    #[test]
    fn a_sampler_preset_leaves_the_sample_s_own_points_alone() {
        use foniq_instruments::sampler::param;
        let mut track = instrument_track(InstrumentKind::Sampler);
        for (index, value) in [
            (param::ROOT_NOTE, 48.0),
            (param::START, 0.2),
            (param::END, 0.8),
            (param::LOOP_START, 0.3),
            (param::LOOP_END, 0.7),
        ] {
            track.instrument_params[index] = value;
        }
        let device = DeviceParams::instrument(&track).unwrap();
        for preset in presets_for(device.kind) {
            for (index, _) in prepare_updates(device, &preset).unwrap() {
                assert!(
                    ![
                        param::ROOT_NOTE,
                        param::START,
                        param::END,
                        param::LOOP_START,
                        param::LOOP_END
                    ]
                    .contains(&index),
                    "{} moves {index}",
                    preset.name()
                );
            }
        }
        let captured = capture(device, "Current").unwrap();
        for key in ["root_note", "start", "end", "loop_start", "loop_end"] {
            assert!(!captured.parameters().contains_key(key), "{key}");
        }
        for key in ["loop", "one_shot", "reverse", "filter_type", "key_low"] {
            let mut parameters = captured.parameters().clone();
            assert!(parameters.contains_key(key), "{key}");
            parameters.insert(key.into(), 0.5);
            let fractional = DevicePreset::new(captured.kind(), "Fractional", parameters).unwrap();
            assert!(prepare_updates(device, &fractional).is_err(), "{key}");
        }
    }

    #[test]
    fn fm_factory_presets_are_valid_distinct_and_start_from_init() {
        assert_instrument_presets(InstrumentKind::FmSynth, "Bell Keys");
    }

    #[test]
    fn wavetable_factory_presets_are_valid_distinct_and_start_from_init() {
        assert_instrument_presets(InstrumentKind::WavetableSynth, "Glass Motion");
    }

    #[test]
    fn synth_factory_presets_are_valid_distinct_and_start_from_init() {
        assert_instrument_presets(InstrumentKind::SubtractiveSynth, "Soft Analog");
    }

    #[test]
    fn synth_choices_in_a_preset_must_be_whole() {
        let track = instrument_track(InstrumentKind::SubtractiveSynth);
        let device = DeviceParams::instrument(&track).unwrap();
        let captured = capture(device, "Current").unwrap();
        for key in [
            "waveform",
            "octave",
            "filter_type",
            "voice_mode",
            "voices",
            "lfo_target",
        ] {
            let mut parameters = captured.parameters().clone();
            assert!(parameters.contains_key(key), "{key}");
            parameters.insert(key.into(), 0.5);
            let fractional = DevicePreset::new(captured.kind(), "Fractional", parameters).unwrap();
            assert!(prepare_updates(device, &fractional).is_err(), "{key}");
        }
    }

    fn phaser() -> UiEffect {
        let descriptors =
            foniq_dsp::factory::create_effect(EffectType::Phaser, 44_100.0).param_descriptors();
        UiEffect {
            effect_type: EffectType::Phaser,
            params: descriptors
                .iter()
                .map(|descriptor| descriptor.default)
                .collect(),
            descriptors,
            ..gain()
        }
    }

    #[test]
    fn phaser_factory_presets_are_valid_distinct_and_start_from_init() {
        let effect = phaser();
        let presets = factory_presets(EffectType::Phaser);
        assert!(presets.len() >= 6);
        assert_eq!(presets[0].name(), "Init");
        assert!(presets.iter().any(|preset| preset.name() == "Slow Sweep"));
        assert_eq!(prepare_updates(&effect, &presets[0]), Ok(Vec::new()));
        for preset in &presets[1..] {
            let mut applied = phaser();
            for (index, value) in prepare_updates(&effect, preset).unwrap() {
                applied.params[index] = value;
            }
            assert_ne!(applied.params, effect.params, "{}", preset.name());
            assert_eq!(capture(&applied, preset.name()).as_ref(), Ok(preset));
        }
        let mut names: Vec<_> = presets.iter().map(DevicePreset::name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), presets.len(), "names are unique");
    }

    #[test]
    fn phaser_choices_in_a_preset_must_be_whole() {
        let effect = phaser();
        let captured = capture(&effect, "Current").unwrap();
        for key in ["stages", "polarity", "shape", "sync"] {
            let mut parameters = captured.parameters().clone();
            assert!(parameters.contains_key(key), "{key}");
            parameters.insert(key.into(), 0.5);
            let fractional = DevicePreset::new(captured.kind(), "Fractional", parameters).unwrap();
            assert!(prepare_updates(&effect, &fractional).is_err(), "{key}");
        }
    }
}
