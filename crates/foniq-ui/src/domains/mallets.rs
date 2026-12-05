//! What a native Mallets track is, for the device chain.

/// The track carries the built-in Mallets and no plugin instrument.
pub fn is_native_mallets(track: &crate::state::UiTrack) -> bool {
    track.has_instrument
        && track.instrument_kind == Some(foniq_core::midi::InstrumentKind::Mallets)
        && track.plugin_instrument_name.is_none()
        && track.plugin_instrument_ref.is_none()
}
