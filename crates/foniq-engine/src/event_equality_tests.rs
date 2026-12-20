//! Characterizes value comparisons and identity-only ownership returns in engine events.

use super::*;

#[test]
fn meter_equality_compares_every_channel_and_level() {
    let meter = |peak_l, peak_r, rms_l, rms_r| {
        EngineEvent::Metering(MeteringEvent {
            peak_l,
            peak_r,
            rms_l,
            rms_r,
        })
    };
    let expected = meter(0.5, 0.4, 0.3, 0.2);
    assert_eq!(expected, meter(0.5, 0.4, 0.3, 0.2));
    assert_ne!(expected, meter(0.6, 0.4, 0.3, 0.2));
    assert_ne!(expected, meter(0.5, 0.6, 0.3, 0.2));
    assert_ne!(expected, meter(0.5, 0.4, 0.6, 0.2));
    assert_ne!(expected, meter(0.5, 0.4, 0.3, 0.6));
    assert_ne!(
        meter(f32::NAN, 0.4, 0.3, 0.2),
        meter(f32::NAN, 0.4, 0.3, 0.2)
    );
}

#[test]
fn unsupported_ownership_and_failure_variants_remain_uncomparable() {
    let failure = EngineEvent::CompensationFailed {
        reason: "failure".into(),
    };
    assert_ne!(&failure, std::hint::black_box(&failure));
    let owner = EngineEvent::ClipRequestRetired(PreparedClipPlayback::stop(TrackId::new(), 1));
    assert_ne!(&owner, std::hint::black_box(&owner));
}
