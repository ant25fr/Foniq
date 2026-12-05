//! The meters' clip witness: digital full scale lights it; as in Live it
//! stays lit until clicked, and a new project lets it go. (It used to go
//! out after three seconds; BUGS.md listed that as a gap with Live.)

use foniq_core::id::TrackId;

#[test]
fn a_clip_at_full_scale_lights_the_meter_witness_until_it_is_clicked() {
    let mut app = super::super::test_support::app();
    let track = TrackId::new();
    let now = std::time::Instant::now();

    // Below full scale nothing lights.
    app.observe_track_meter(track, 0.9, 0.0);
    assert!(!app.track_clipped(track, now));

    // Full scale lights the witness, and it holds however long it waits.
    app.observe_track_meter(track, 0.0, 1.0);
    assert!(app.track_clipped(track, now));
    assert!(app.track_clipped(track, now + std::time::Duration::from_secs(60)));

    // A click on it puts it out, and only its own.
    let other = TrackId::new();
    app.observe_track_meter(other, 1.0, 1.0);
    let _ = app.update(crate::message::Message::ClearClipWitness(track));
    assert!(!app.track_clipped(track, now));
    assert!(app.track_clipped(other, now));
}

#[test]
fn a_clipped_input_lights_the_armed_track_s_witness() {
    let mut recording = crate::domains::audio_recording::AudioRecordingState::default();
    let now = std::time::Instant::now();
    recording.observe_input_meter(0.5, 0.5, now);
    assert!(!recording.input_clipped(now));
    recording.observe_input_meter(0.2, 1.0, now);
    recording.observe_input_meter(0.0, 0.0, now);
    assert!(recording.input_clipped(now + std::time::Duration::from_secs(2)));
    assert!(!recording.input_clipped(now + std::time::Duration::from_secs(4)));
}

#[test]
fn opening_another_project_releases_the_clip_witnesses() {
    let mut app = super::super::test_support::app();
    let track = TrackId::new();
    app.observe_track_meter(track, 1.5, 0.0);
    assert!(app.track_clipped(track, std::time::Instant::now()));

    app.clear_project_runtime();
    assert!(!app.track_clipped(track, std::time::Instant::now()));
}
