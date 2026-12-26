use super::*;
use foniq_core::midi::InstrumentKind;

fn surge_device() -> foniq_core::effect::PluginDeviceInfo {
    foniq_core::effect::PluginDeviceInfo {
        format: "clap".to_string(),
        uid: "org.surge-synth-team.surge-xt".to_string(),
        path: "/usr/lib/clap/Surge XT.clap".into(),
        name: "Surge XT".to_string(),
        state_b64: Some("plugin-state".to_string()),
    }
}

#[test]
fn legacy_dual_instrument_record_replays_the_native_sampler() {
    let mut track = TrackInfo::new("MIDI 1");
    track.instrument = Some(InstrumentKind::Sampler);
    track.native_instrument = Some(InstrumentStateInfo::Sampler {
        zones: Vec::new(),
        params: Vec::new(),
        source: None,
        cuts: None,
    });
    track.plugin_instrument = Some(surge_device());

    assert!(plugin_instrument_for_replay(&track).is_none());
}

#[test]
fn plugin_only_record_still_replays_its_plugin() {
    let mut track = TrackInfo::new("Bass");
    track.plugin_instrument = Some(surge_device());

    assert_eq!(
        plugin_instrument_for_replay(&track)
            .as_ref()
            .map(|plugin| plugin.name.as_str()),
        Some("Surge XT")
    );
}

#[test]
fn legacy_one_bank_drum_racks_expand_without_moving_saved_pads() {
    let first = crate::state::UiDrumPad {
        name: Some("Kick".into()),
        ..Default::default()
    };
    let mut saved = vec![first.to_state()];
    saved.extend((1..16).map(|_| crate::state::UiDrumPad::default().to_state()));

    let expanded = expand_drum_rack_pads(&saved);

    assert_eq!(expanded.len(), foniq_core::track::DRUM_RACK_PAD_COUNT);
    assert_eq!(expanded[0].name.as_deref(), Some("Kick"));
    assert!(expanded[16..].iter().all(|pad| pad.source.is_none()));
}

#[test]
fn saving_a_multi_bank_rack_keeps_used_banks_without_serializing_empty_tail_banks() {
    let mut pads = crate::state::default_drum_rack_pads();
    pads[19].name = Some("Slice 20".into());

    let saved = drum_rack_pads_for_save(&pads);

    assert_eq!(saved.len(), 20);
    assert_eq!(saved[19].name.as_deref(), Some("Slice 20"));
}

/// A project saved with a stale Warp Marker map (anchors that no longer
/// match the clip's duration) must not replay it into the engine raw.
#[test]
fn stale_warp_markers_do_not_reach_the_engine_when_a_project_opens() {
    use foniq_core::audio_buffer::DecodedAudio;
    use foniq_core::id::ClipId;
    use foniq_core::track::ClipInfo;
    use foniq_core::warp_marker::WarpMarkers;
    use foniq_project::TimelineLocation;

    let mut app = super::test_support::app();
    let (commands, mut sent) = rtrb::RingBuffer::new(64);
    app.cmd_tx = crate::domains::EngineCommandQueue::new(
        commands,
        foniq_engine::transport_ring::transport_ring().0,
    );

    let track = TrackInfo::new("Breaks");
    let track_id = track.id;
    let audio = std::sync::Arc::new(DecodedAudio {
        channels: vec![vec![0.25; 480]; 2],
        sample_rate: 48_000,
    });
    let mut info = ClipInfo {
        gain_envelope: Default::default(),
        muted: false,
        stretch: Default::default(),
        id: ClipId::new(),
        track_id,
        name: "Stale warps".into(),
        position: 0,
        source_offset: 0,
        start_marker: None,
        duration: 256,
        source: None,
        file_path: None,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 256,
        gain_db: Default::default(),
        fades: Default::default(),
        playback_direction: Default::default(),
        transient_markers: Default::default(),
        warp_markers: WarpMarkers::default(),
        transpose: Default::default(),
        original_bpm: Some(120.0),
        warped: false,
        warped_to_bpm: None,
        color_index: None,
        take_lane: None,
    };
    // Valid anchors for a 128-frame clip, stale for the saved 256 duration.
    assert!(info.warp_markers.add(32, 64, 0, 128, 128));
    assert_eq!(info.warp_markers.as_slice().len(), 3);

    let project = foniq_project::Project {
        tracks: vec![track],
        ..Default::default()
    };
    app.rebuild_from_loaded_project(crate::message::ProjectLoadResult {
        path: "stale-warps.foniq".into(),
        project,
        clips: vec![crate::message::LoadedTimelineClip {
            location: TimelineLocation::Arrange,
            clip: crate::message::LoadedClipData {
                info,
                source: crate::state::UiClip::test_source(),
                audio,
                original_audio: None,
            },
        }],
        unresolved_clips: vec![],
        sampler_samples: vec![],
        sampler_zones: Vec::new(),
        drum_rack_pad_samples: vec![],
        warnings: vec![],
    });

    let replayed: Vec<_> = std::iter::from_fn(|| sent.pop().ok())
        .filter_map(|command| match command {
            EngineCommand::AddClip {
                warp_markers,
                clip_id,
                ..
            } => Some((clip_id, warp_markers)),
            _ => None,
        })
        .collect();
    assert_eq!(replayed.len(), 1);
    assert!(
        replayed[0].1.is_empty(),
        "stale warp markers must be sanitized before the engine replays them"
    );
}
