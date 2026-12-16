//! Native sample commands return complete owners while preserving musical behavior.

use super::*;
use foniq_core::midi::InstrumentKind;
use graph_test_support::{graph_engine, routing_channel};

/// A pad from legacy settings sits 3 dB down in a mono render, as
/// `foniq_instruments::drum_rack::pad_params` keeps its stereo level.
const PAD: f32 = std::f32::consts::FRAC_1_SQRT_2;

fn audio(value: f32) -> Arc<DecodedAudio> {
    Arc::new(DecodedAudio {
        channels: vec![vec![value; 4096]],
        sample_rate: 1000,
    })
}


#[path = "engine_instrument_media_retirement_tests_sampler_and_drum_replacement.rs"]
mod sampler_and_drum_replacement;

#[path = "engine_instrument_media_retirement_tests_pad_state_and_media_guard.rs"]
mod pad_state_and_media_guard;

#[path = "engine_instrument_media_retirement_tests_rejection_and_survival.rs"]
mod rejection_and_survival;
