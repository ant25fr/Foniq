//! What a native Granular Synth track is, for the device chain.

/// The track carries the built-in Granular Synth and no plugin instrument.
pub fn is_native_granular(track: &crate::state::UiTrack) -> bool {
    track.has_instrument
        && track.instrument_kind == Some(foniq_core::midi::InstrumentKind::GranularSynth)
        && track.plugin_instrument_name.is_none()
        && track.plugin_instrument_ref.is_none()
}
