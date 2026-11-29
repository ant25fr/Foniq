//! What a native Analog Drums track is, for the device chain.

/// The track carries the built-in Analog Drums and no plugin instrument.
pub fn is_native_analog_drums(track: &crate::state::UiTrack) -> bool {
    track.has_instrument
        && track.instrument_kind == Some(vibez_core::midi::InstrumentKind::AnalogDrums)
        && track.plugin_instrument_name.is_none()
        && track.plugin_instrument_ref.is_none()
}
